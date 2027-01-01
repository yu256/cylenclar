import json
import sqlite3
import unittest
from uuid import uuid4

from check_billing import MIGRATIONS, inspect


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
