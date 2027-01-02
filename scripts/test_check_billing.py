import json
import sqlite3
import unittest
from uuid import uuid4

from check_billing import MIGRATIONS, inspect, prepare


class BillingMigration(unittest.TestCase):
    def setUp(self):
        self.db = sqlite3.connect(":memory:")
        self.addCleanup(self.db.close)
        self.db.executescript((MIGRATIONS / "0001_initial.sql").read_text())

    def contract(self, every=1):
        key, owner = str(uuid4()), str(uuid4())
        prices = json.dumps([
            {"amount": "0", "currency": "JPY", "duration": {"type": "limited", "cycles": 1}},
            {"amount": "1.23", "currency": "USD", "duration": {"type": "limited", "cycles": 2}},
            {"amount": "1200", "currency": "JPY", "duration": {"type": "ongoing"}},
        ])
        rule = json.dumps({"every": every, "unit": "months", "anchor_at": "2027-02-01",
                           "anchor_kind": "month_start"})
        self.db.execute("""INSERT INTO contracts VALUES (?, ?, 'sample', NULL, 'active', ?,
                         '2027-01-01T00:00:00Z', '2027-01-01T00:00:00Z')""", (key, owner, prices))
        self.db.execute("""INSERT INTO contract_terms (id, contract_id, owner_id, timezone_id,
            schedule_config, service_start_at, first_charge_at, billing_rule, renewal_rule,
            cancellation_deadline_hours_before, version, updated_at)
            VALUES (?, ?, ?, 'Asia/Tokyo', '{"mode":"manual"}', '2027-01-01', '2027-01-10',
            ?, ?, 48, 1, '2027-01-01T00:00:00Z')""", (str(uuid4()), key, owner, rule, rule))
        return key

    def results(self):
        return {r["id"]: r for r in inspect(self.db, "2026-12-31T15:00:00Z", "2027-04-30T15:00:00Z")}

    def test_invalid_interval_does_not_hide_other_contracts(self):
        bad = self.contract(0)
        good = self.contract()
        self.db.execute("PRAGMA query_only=ON")
        results = self.results()
        self.assertIn("interval", results[bad]["issue"])
        candidate = results[good]["candidate"]
        self.assertEqual([(c["on"], c["price"]["amount"], c["price"]["currency"])
                          for c in candidate["charges"]["confirmed"]],
                         [("2027-01-10", "0", "JPY"), ("2027-02-01", "1.23", "USD"),
                          ("2027-03-01", "1.23", "USD"), ("2027-04-01", "1200", "JPY")])
        self.assertEqual(candidate["deadlines"][0],
                         {"renewal": "2027-03-01", "at": "2027-02-27T15:00:00Z"})

    def test_migrated_prices_are_not_converted_twice(self):
        key = self.contract()
        before = self.results()[key]["candidate"]
        self.db.executescript((MIGRATIONS / "0002_pricing.sql").read_text())
        self.db.executescript("""CREATE TABLE d1_migrations(name TEXT);
                                 INSERT INTO d1_migrations VALUES ('0002_pricing.sql');""")
        self.assertEqual(self.results()[key]["candidate"], before)

    def test_staged_cutover_keeps_sent_charge_and_independent_renewal(self):
        key = self.contract()
        owner, = self.db.execute("SELECT owner_id FROM contracts").fetchone()
        for kind in ("billing", "renewal"):
            self.db.execute("""INSERT INTO contract_occurrences VALUES
                (?,?,?,?, '2027-03-01T00:00:00','Asia/Tokyo','active','pending',NULL,NULL,NULL,
                1,?,'2027-01-01','2027-01-01')""", (kind, owner, key, kind, kind))
            self.db.execute("""INSERT INTO notification_targets VALUES
                (?,?,'contract_occurrence',?,'contract_reminder','2027-02-27T00:00:00','Asia/Tokyo',
                '2027-02-26T15:00:00Z','sent',NULL,NULL,1,?,NULL,'2027-01-01','2027-01-01')""",
                (kind, owner, kind, kind))
        sql = prepare(self.db, "2027-02-27T00:00:00Z", "2027-04-30T15:00:00Z")
        self.db.executescript((MIGRATIONS / "0002_pricing.sql").read_text())
        self.db.executescript(sql)
        self.db.executescript((MIGRATIONS / "0003_forecast.sql").read_text())
        keys = {r[0] for r in self.db.execute("SELECT dedupe_key FROM notification_targets WHERE status='sent'")}
        self.assertEqual(keys, {f"v1:{owner}:{key}:{kind}:2027-03-01" for kind in ("charge", "renewal")})
        schedule, = self.db.execute("SELECT schedule_config FROM contract_terms").fetchone()
        self.assertEqual(json.loads(schedule)["billing"]["following"]["first"], "2027-02-01")
        self.assertEqual(list(self.db.execute("PRAGMA foreign_key_check")), [])

    def test_delivery_after_snapshot_blocks_cutover(self):
        key = self.contract()
        owner, = self.db.execute("SELECT owner_id FROM contracts").fetchone()
        self.db.execute("""INSERT INTO contract_occurrences VALUES
            ('occ',?,?,'billing','2027-02-01T00:00:00','Asia/Tokyo','active','pending',
             NULL,NULL,NULL,1,'k','2027-01-01','2027-01-01')""", (owner, key))
        self.db.execute("""INSERT INTO notification_targets VALUES
            ('nt',?,'contract_occurrence','occ','contract_reminder','2027-01-30T00:00:00',
            'Asia/Tokyo','2027-01-29T15:00:00Z','pending',NULL,NULL,0,'old',NULL,
            '2027-01-01','2027-01-01')""", (owner,))
        sql = prepare(self.db, "2027-01-31T00:00:00Z", "2027-02-10T00:00:00Z")
        self.db.execute("UPDATE notification_targets SET status='sent'")
        self.db.executescript((MIGRATIONS / "0002_pricing.sql").read_text() + sql)
        with self.assertRaises(sqlite3.IntegrityError):
            self.db.executescript((MIGRATIONS / "0003_forecast.sql").read_text())
        self.assertEqual(self.db.execute("SELECT id FROM contract_occurrences").fetchone()[0], "occ")

    def test_invalid_interval_identifies_which_rule(self):
        key = self.contract()
        for name in ("billing_rule", "renewal_rule"):
            self.db.execute(f"UPDATE contract_terms SET {name}=json_set({name},'$.every',0)")
            self.assertIn(name, self.results()[key]["issue"])
            self.db.execute(f"UPDATE contract_terms SET {name}=json_set({name},'$.every',1)")

    def test_stale_import_fails_before_dropping_legacy_tables(self):
        self.contract()
        sql = prepare(self.db, "2027-02-27T00:00:00Z", "2027-04-30T15:00:00Z")
        self.db.executescript((MIGRATIONS / "0002_pricing.sql").read_text())
        self.db.executescript(sql)
        self.db.execute("UPDATE contract_terms SET version=2")
        with self.assertRaises(sqlite3.IntegrityError):
            self.db.executescript((MIGRATIONS / "0003_forecast.sql").read_text())
        self.assertEqual(self.db.execute("SELECT version FROM contract_terms").fetchone()[0], 2)
        self.assertEqual(self.db.execute("SELECT count(*) FROM contract_occurrences").fetchone()[0], 0)

    def test_corrupt_phase_aborts_before_any_update(self):
        self.contract()
        key = self.contract()
        self.db.execute("UPDATE contracts SET pricing_schedule='[]' WHERE id=?", (key,))
        with self.assertRaises(sqlite3.IntegrityError):
            self.db.executescript((MIGRATIONS / "0002_pricing.sql").read_text())
        count, = self.db.execute("SELECT count(*) FROM contracts WHERE json_type(pricing_schedule)='array'").fetchone()
        self.assertEqual(count, 2)


if __name__ == "__main__":
    unittest.main()
