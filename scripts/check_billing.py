"""Read a restored SQLite copy and print one JSON comparison or issue per record.

From backend/, build with cargo build --locked --example check_billing, then run
python3 ../scripts/check_billing.py COPY.sqlite 2027-01-01T00:00:00Z 2027-04-01T00:00:00Z
The dates of stored occurrences reflect the previous projection horizon. Review
differences before cutover. This check neither sends messages nor writes to D1.
"""
from datetime import datetime
import json
import sqlite3
import subprocess
import sys
from pathlib import Path
from uuid import UUID

BACKEND = Path(__file__).resolve().parents[1] / "backend"
MIGRATIONS = BACKEND / "worker/migrations"


def converted_price(old, migrated):
    if old is None:
        return None
    data = json.loads(old)
    if migrated:
        if not isinstance(data, dict) or not isinstance(data.get("limited"), list):
            raise ValueError("pricing_schedule: expected migrated object with limited array")
        return data
    # Exercise the actual migration in isolation so one bad row cannot hide later issues.
    with sqlite3.connect(":memory:") as scratch:
        scratch.execute("CREATE TABLE contracts (id TEXT PRIMARY KEY, pricing_schedule TEXT)")
        scratch.execute("INSERT INTO contracts VALUES ('sample', ?)", (old,))
        scratch.executescript((MIGRATIONS / "0002_pricing.sql").read_text())
        price = json.loads(scratch.execute("SELECT pricing_schedule FROM contracts").fetchone()[0])
    phases = [dict(**p["price"], duration={"type": "limited", "cycles": p["cycles"]})
              for p in price["limited"]]
    phases.append(dict(**price["ongoing"], duration={"type": "ongoing"}))
    if phases != data:
        raise ValueError("pricing_schedule: lossy conversion")
    return price


NOTICE_ROWS = """SELECT n.id,n.owner_id,n.source_id,n.status,
                EXISTS(SELECT 1 FROM notification_dispatches d WHERE d.notification_target_id=n.id
                       AND d.owner_id=n.owner_id AND d.status='sent') AS delivered,
                o.contract_id,o.occurrence_kind,o.occurs_local_at,o.timezone_id
            FROM notification_targets n JOIN contract_occurrences o ON o.id=n.source_id
            WHERE n.source_type='contract_occurrence'"""


def sent_keys(db, row, candidate):
    keys = {}
    now = datetime.fromisoformat(candidate["detail"]["summary"]["as_of"].replace("Z", "+00:00"))
    active = {n["key"] for n in candidate["notices"]
              if datetime.fromisoformat(n["start"].replace("Z", "+00:00")) <= now}
    uncertain = {}
    linked = candidate["detail"]["terms"]["renewal"]["kind"] == "with_billing"
    for n in db.execute(NOTICE_ROWS + " AND o.contract_id=? ORDER BY n.id", (row["contract"],)):
        kind = n["occurrence_kind"]
        subject = n["occurs_local_at"][:10]
        if kind == "cancellation_deadline":
            subject = f'{n["occurs_local_at"]}:{n["timezone_id"]}'
        purpose = {"first_charge": "charge", "billing": "charge", "free_trial_end": "trial_end",
                   "cancellation_scheduled": "plan", "cancellation_deadline": "deadline",
                   "renewal": "charge" if linked else "renewal"}.get(kind, kind)
        key = f'v1:{row["owner"]}:{row["contract"]}:{purpose}:{subject}'
        if n["delivered"] or n["status"] == "sent":
            # Preserve every dispatch, assigning the unique new key to one target.
            keys.setdefault(key, n["id"])
        elif key in active and n["status"] in ("claimed", "queued", "retry_waiting"):
            uncertain[key] = n["id"]
    unresolved = [target for key, target in uncertain.items() if key not in keys]
    if unresolved:
        raise ValueError(f"verify delivery before cutover: {unresolved}")
    return {target: key for key, target in keys.items()}


def inspect(db, start, end, staging=None):
    for target, in db.execute("""SELECT n.id FROM notification_targets n
        LEFT JOIN contract_occurrences o ON n.source_id=o.id AND n.owner_id=o.owner_id
        LEFT JOIN contracts c ON o.contract_id=c.id AND o.owner_id=c.owner_id
        WHERE n.source_type='contract_occurrence' AND c.id IS NULL"""):
        yield {"id": target, "issue": "missing notification source or owner mismatch"}
    db.row_factory = sqlite3.Row
    migrated = db.execute("SELECT 1 FROM sqlite_master WHERE type='table' AND name='d1_migrations'").fetchone()
    if migrated:
        migrated = db.execute("SELECT 1 FROM d1_migrations WHERE name='0002_pricing.sql'").fetchone()
    for row in db.execute("""SELECT t.id FROM contract_terms t
            LEFT JOIN contracts c ON c.id=t.contract_id WHERE c.id IS NULL"""):
        yield {"id": row["id"], "issue": "orphan contract_terms"}

    inputs = []
    for record in db.execute("""SELECT c.id AS contract, c.owner_id AS owner, c.state,c.title,c.notes,c.created_at,c.updated_at AS contract_updated,
            c.pricing_schedule, t.*, count(t.id) OVER (PARTITION BY c.id) AS terms_count
            FROM contracts c LEFT JOIN contract_terms t ON c.id=t.contract_id ORDER BY c.id"""):
        row = dict(record)
        key = row["contract"]
        try:
            if row["terms_count"] != 1 or row["owner"] != row["owner_id"]:
                raise ValueError("missing, duplicate or mismatched contract_terms")
            for field in ("contract", "owner", "id"):
                UUID(row[field])
            if not 1 <= row["version"] <= 4294967295:
                raise ValueError("invalid terms version")
            for field in ("schedule_config", "billing_rule", "renewal_rule"):
                if row[field] is not None:
                    row[field] = json.loads(row[field])
                    if not isinstance(row[field], dict):
                        raise ValueError(f"{field}: expected object")
            field = "pricing_schedule"
            row[field] = converted_price(row[field], migrated)
            inputs.append((key, row))
        except (ValueError, TypeError, sqlite3.Error, KeyError) as exc:
            yield {"id": key, "issue": str(exc)}
    for event in db.execute("""SELECT id, notification_minutes_before FROM ordinary_events
                               WHERE notification_minutes_before IS NOT NULL"""):
        inputs.append(tuple(event))
    result = subprocess.run([BACKEND / "target/debug/examples/check_billing", start, end],
                            input="".join(json.dumps(row) + "\n" for _, row in inputs),
                            text=True, check=True, capture_output=True)
    for (key, row), line in zip(inputs, result.stdout.splitlines(), strict=True):
        candidate = json.loads(line)
        if isinstance(candidate, str):
            yield {"id": key, "issue": candidate}
        elif candidate is not None:
            imported = candidate.pop("import")
            try:
                keys = sent_keys(db, row, candidate)
            except ValueError as exc:
                yield {"id": key, "issue": str(exc)}
                continue
            if staging is not None:
                staging.append((key, row["owner"], row["id"], row["version"], row["contract_updated"],
                                imported["state"], imported["schedule"], imported["paused_since"],
                                imported["cancellation"], keys, row["pricing_schedule"]))
            old = db.execute("""SELECT occurrence_kind, occurs_local_at, amount_snapshot,
                                currency_snapshot FROM contract_occurrences
                                WHERE contract_id=? AND owner_id=? AND projection_state='active'
                                AND occurrence_kind IN ('first_charge','billing','renewal','cancellation_deadline')
                                ORDER BY occurs_local_at, occurrence_kind""", (key, row["owner"]))
            yield {"id": key, "sent_keys": keys, "stored": [dict(item) for item in old], "candidate": candidate}


def prepare(db, start, end):
    staging = []
    problems = [r for r in inspect(db, start, end, staging) if "issue" in r]
    if problems:
        raise ValueError(json.dumps(problems, ensure_ascii=False))
    header = (MIGRATIONS / "0003_forecast.sql").read_text().split("CREATE TABLE forecast_guard")[0]
    statements = [header]
    def insert(table, values):
        quoted = []
        for value in values:
            if isinstance(value, dict):
                value = json.dumps(value, ensure_ascii=False, separators=(",", ":"))
            quoted.append(db.execute("SELECT quote(?)", (value,)).fetchone()[0])
        statements.append(f"INSERT INTO {table} VALUES (" + ",".join(quoted) + ");")

    for values in staging:
        insert("forecast_import", values)
    for notice in db.execute(NOTICE_ROWS):
        insert("forecast_notice_snapshot", notice)
    return "\n".join(statements)


if __name__ == "__main__":
    path, start, end, *options = sys.argv[1:]
    issues = 0
    with sqlite3.connect(Path(path).resolve().as_uri() + "?mode=ro", uri=True) as db:
        # Keep the sent keys and migration guard on the same SQLite snapshot.
        db.execute("BEGIN")
        if options == ["--prepare"]:
            print(prepare(db, start, end))
        elif options:
            sys.exit("unexpected option")
        else:
            for result in inspect(db, start, end):
                print(json.dumps(result, ensure_ascii=False))
                issues += "issue" in result
    sys.exit(int(issues != 0))
