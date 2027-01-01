"""Read a restored SQLite copy and print one JSON comparison or issue per record.

From backend/, build with cargo build --locked --example check_billing, then run
python3 ../scripts/check_billing.py COPY.sqlite 2027-01-01T00:00:00Z 2027-04-01T00:00:00Z
The dates of stored occurrences reflect the previous projection horizon. Review
differences before cutover. This check neither sends messages nor writes to D1.
"""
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


def inspect(db, start, end):
    db.row_factory = sqlite3.Row
    migrated = db.execute("SELECT 1 FROM sqlite_master WHERE type='table' AND name='d1_migrations'").fetchone()
    if migrated:
        migrated = db.execute("SELECT 1 FROM d1_migrations WHERE name='0002_pricing.sql'").fetchone()
    for row in db.execute("""SELECT t.id FROM contract_terms t
            LEFT JOIN contracts c ON c.id=t.contract_id WHERE c.id IS NULL"""):
        yield {"id": row["id"], "issue": "orphan contract_terms"}

    inputs = []
    for record in db.execute("""SELECT c.id AS contract, c.owner_id AS owner, c.state,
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
            old = db.execute("""SELECT occurrence_kind, occurs_local_at, amount_snapshot,
                                currency_snapshot FROM contract_occurrences
                                WHERE contract_id=? AND owner_id=? AND projection_state='active'
                                AND occurrence_kind IN ('first_charge','billing','renewal','cancellation_deadline')
                                ORDER BY occurs_local_at, occurrence_kind""", (key, row["owner"]))
            yield {"id": key, "stored": [dict(item) for item in old], "candidate": candidate}


if __name__ == "__main__":
    path, start, end = sys.argv[1:]
    issues = 0
    with sqlite3.connect(Path(path).resolve().as_uri() + "?mode=ro", uri=True) as db:
        for result in inspect(db, start, end):
            print(json.dumps(result, ensure_ascii=False))
            issues += "issue" in result
    sys.exit(int(issues != 0))
