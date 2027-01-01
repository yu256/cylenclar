-- Populate forecast_import on the verified, stopped database before applying this
-- migration. A fresh install has no legacy rows and needs no import.
CREATE TABLE IF NOT EXISTS forecast_import (
    contract_id TEXT PRIMARY KEY, owner_id TEXT NOT NULL, terms_id TEXT NOT NULL,
    version INTEGER NOT NULL, updated_at TEXT NOT NULL,
    state TEXT NOT NULL, schedule TEXT NOT NULL, paused_since TEXT,
    cancellation TEXT, sent_keys TEXT NOT NULL, prices TEXT
) STRICT;

CREATE TABLE IF NOT EXISTS forecast_notice_snapshot (
    id TEXT PRIMARY KEY, owner_id TEXT NOT NULL, source_id TEXT NOT NULL,
    status TEXT NOT NULL, delivered INTEGER NOT NULL,
    contract_id TEXT NOT NULL, kind TEXT NOT NULL, local_at TEXT NOT NULL, zone TEXT NOT NULL
) STRICT;

CREATE TABLE forecast_guard (valid INTEGER NOT NULL CHECK (valid=1)) STRICT;
INSERT INTO forecast_guard SELECT
    (SELECT count(*) FROM contracts)=(SELECT count(*) FROM forecast_import)
    AND (SELECT count(*) FROM contract_terms)=(SELECT count(*) FROM forecast_import)
    AND (SELECT count(*) FROM notification_targets WHERE source_type='contract_occurrence')
        =(SELECT count(*) FROM forecast_notice_snapshot)
    AND NOT EXISTS (
        SELECT 1 FROM notification_targets n
        LEFT JOIN contract_occurrences o ON o.id=n.source_id AND o.owner_id=n.owner_id
        LEFT JOIN forecast_notice_snapshot s ON s.id=n.id
        WHERE n.source_type='contract_occurrence' AND (
            s.id IS NULL OR s.owner_id IS NOT n.owner_id OR s.source_id IS NOT n.source_id
            OR s.status IS NOT n.status OR s.contract_id IS NOT o.contract_id
            OR s.kind IS NOT o.occurrence_kind OR s.local_at IS NOT o.occurs_local_at
            OR s.zone IS NOT o.timezone_id OR s.delivered IS NOT EXISTS (
                SELECT 1 FROM notification_dispatches d WHERE d.notification_target_id=n.id
                AND d.owner_id=n.owner_id AND d.status='sent'
            )
        )
    )
    AND NOT EXISTS (
       SELECT 1 FROM contracts c
       LEFT JOIN contract_terms t ON t.contract_id=c.id AND t.owner_id=c.owner_id
       LEFT JOIN forecast_import f ON f.contract_id=c.id AND f.owner_id=c.owner_id
       WHERE t.id IS NULL OR f.terms_id IS NOT t.id OR f.version IS NOT t.version
       OR f.updated_at IS NOT c.updated_at OR json(f.prices) IS NOT json(c.pricing_schedule)
    );
DROP TABLE forecast_guard;
DROP TABLE forecast_notice_snapshot;

CREATE TABLE contract_terms_next (
  id TEXT PRIMARY KEY, contract_id TEXT NOT NULL UNIQUE REFERENCES contracts(id) ON DELETE CASCADE,
  owner_id TEXT NOT NULL, timezone_id TEXT NOT NULL,
  schedule_config TEXT NOT NULL CHECK(json_valid(schedule_config)),
  service_start_at TEXT, free_trial_end_at TEXT, service_end_at TEXT,
  cancellation_scheduled_at TEXT, paused_since TEXT,
  cancellation_json TEXT CHECK(cancellation_json IS NULL OR json_valid(cancellation_json)),
  version INTEGER NOT NULL CHECK(version BETWEEN 1 AND 4294967295),
  updated_at TEXT NOT NULL, refresh_at INTEGER NOT NULL
) STRICT;
INSERT INTO contract_terms_next
SELECT t.id,t.contract_id,t.owner_id,t.timezone_id,f.schedule,t.service_start_at,
       t.free_trial_end_at,t.service_end_at,
       CASE WHEN f.state!='cancelled' THEN t.cancellation_scheduled_at END,
       f.paused_since,f.cancellation,t.version,t.updated_at,0
FROM contract_terms t JOIN forecast_import f ON t.id=f.terms_id;
UPDATE contracts SET state=f.state FROM forecast_import f WHERE contracts.id=f.contract_id;
DROP TABLE contract_terms;
ALTER TABLE contract_terms_next RENAME TO contract_terms;
CREATE INDEX idx_terms_refresh ON contract_terms(refresh_at,contract_id);

ALTER TABLE notification_targets ADD COLUMN contract_id TEXT;
ALTER TABLE notification_targets ADD COLUMN subject_json TEXT;
ALTER TABLE notification_targets ADD COLUMN expires_at INTEGER;
ALTER TABLE notification_targets ADD COLUMN available_at INTEGER;
ALTER TABLE contracts ADD COLUMN recurring_notice_enabled INTEGER NOT NULL DEFAULT 1 CHECK(recurring_notice_enabled IN (0,1));
ALTER TABLE contracts ADD COLUMN recurring_enabled_since INTEGER;
CREATE INDEX idx_notice_contract ON notification_targets(owner_id,contract_id);
CREATE INDEX idx_notice_ready ON notification_targets(status,available_at);
ALTER TABLE notification_preferences ADD COLUMN contract_enabled_since INTEGER;

-- One sent target is enough to suppress a merged billing/renewal reminder.
UPDATE notification_targets AS n SET contract_id=f.contract_id,
    dedupe_key=k.value,status='sent',claim_token=NULL,claim_until_utc_at=NULL
FROM forecast_import f, json_each(f.sent_keys) k
WHERE n.id=k.key AND n.owner_id=f.owner_id AND n.source_type='contract_occurrence';
UPDATE notification_targets SET status='cancelled'
WHERE source_type='contract_occurrence' AND contract_id IS NULL AND status!='sent';
DROP TABLE contract_occurrences;
DROP TABLE forecast_import;
