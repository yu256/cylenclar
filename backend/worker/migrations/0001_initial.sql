CREATE TABLE IF NOT EXISTS ordinary_events (
    id TEXT PRIMARY KEY,
    owner_id TEXT NOT NULL,
    title TEXT NOT NULL,
    description TEXT,
    event_kind TEXT NOT NULL CHECK (event_kind IN ('meeting', 'appointment', 'reminder', 'deadline', 'anniversary', 'travel', 'general')),
    local_at TEXT NOT NULL,
    timezone_id TEXT NOT NULL,
    notification_minutes_before INTEGER,
    action_state TEXT NOT NULL CHECK (action_state IN ('pending', 'completed')),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
) STRICT;
CREATE INDEX IF NOT EXISTS idx_ordinary_events_owner_local_at ON ordinary_events(owner_id, local_at);

CREATE TABLE IF NOT EXISTS contracts (
    id TEXT PRIMARY KEY,
    owner_id TEXT NOT NULL,
    title TEXT NOT NULL,
    notes TEXT,
    state TEXT NOT NULL CHECK (state IN ('trial', 'active', 'cancellation_scheduled', 'cancelled', 'paused')),
    pricing_schedule TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
) STRICT;
CREATE INDEX IF NOT EXISTS idx_contracts_owner ON contracts(owner_id);

CREATE TABLE IF NOT EXISTS contract_terms (
    id TEXT PRIMARY KEY,
    contract_id TEXT NOT NULL UNIQUE REFERENCES contracts(id) ON DELETE CASCADE,
    owner_id TEXT NOT NULL,
    timezone_id TEXT NOT NULL,
    schedule_config TEXT NOT NULL,
    service_start_at TEXT NOT NULL,
    free_trial_end_at TEXT,
    first_charge_at TEXT,
    billing_rule TEXT,
    renewal_rule TEXT,
    cancellation_deadline_at TEXT,
    cancellation_deadline_hours_before INTEGER,
    cancellation_deadline_target_month INTEGER,
    cancellation_deadline_anchor INTEGER,
    cancellation_scheduled_at TEXT,
    service_end_at TEXT,
    version INTEGER NOT NULL,
    updated_at TEXT NOT NULL
) STRICT;

CREATE TABLE IF NOT EXISTS contract_occurrences (
    id TEXT PRIMARY KEY,
    owner_id TEXT NOT NULL,
    contract_id TEXT NOT NULL REFERENCES contracts(id) ON DELETE CASCADE,
    occurrence_kind TEXT NOT NULL CHECK (occurrence_kind IN ('free_trial_end', 'first_charge', 'billing', 'renewal', 'cancellation_deadline', 'cancellation_scheduled', 'service_end')),
    occurs_local_at TEXT NOT NULL,
    timezone_id TEXT NOT NULL,
    projection_state TEXT NOT NULL CHECK (projection_state IN ('active', 'invalidated')),
    action_state TEXT NOT NULL CHECK (action_state IN ('pending', 'completed', 'paid', 'renewed', 'cancellation_done')),
    notification_minutes_before INTEGER,
    amount_snapshot TEXT,
    currency_snapshot TEXT,
    terms_version INTEGER NOT NULL,
    natural_key TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE(owner_id, natural_key)
) STRICT;
CREATE INDEX IF NOT EXISTS idx_contract_occurrences_owner_local_at ON contract_occurrences(owner_id, occurs_local_at);
CREATE INDEX IF NOT EXISTS idx_contract_occurrences_contract_local_at ON contract_occurrences(contract_id, occurs_local_at);
CREATE INDEX IF NOT EXISTS idx_contract_occurrences_owner_contract ON contract_occurrences(owner_id, contract_id);

CREATE TABLE IF NOT EXISTS notification_preferences (
    owner_id TEXT PRIMARY KEY,
    ordinary_event_enabled INTEGER NOT NULL,
    contract_enabled INTEGER NOT NULL,
    updated_at TEXT NOT NULL
) STRICT;

CREATE TABLE IF NOT EXISTS push_subscriptions (
    id TEXT PRIMARY KEY,
    owner_id TEXT NOT NULL,
    endpoint TEXT NOT NULL,
    p256dh TEXT NOT NULL,
    auth TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
) STRICT;
CREATE INDEX IF NOT EXISTS idx_push_subscriptions_owner ON push_subscriptions(owner_id);

CREATE TABLE IF NOT EXISTS notification_targets (
    id TEXT PRIMARY KEY,
    owner_id TEXT NOT NULL,
    source_type TEXT NOT NULL CHECK (source_type IN ('ordinary_event', 'contract_occurrence')),
    source_id TEXT NOT NULL,
    notification_kind TEXT NOT NULL CHECK (notification_kind IN ('ordinary_event_reminder', 'contract_reminder')),
    scheduled_local_at TEXT NOT NULL,
    timezone_id TEXT NOT NULL,
    scheduled_utc_at TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('pending', 'claimed', 'queued', 'sent', 'retry_waiting', 'failed', 'cancelled')),
    claim_token TEXT,
    claim_until_utc_at TEXT,
    attempt_count INTEGER NOT NULL,
    dedupe_key TEXT NOT NULL UNIQUE,
    last_error TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
) STRICT;
CREATE INDEX IF NOT EXISTS idx_notification_targets_owner_source ON notification_targets(owner_id, source_type, source_id);
CREATE INDEX IF NOT EXISTS idx_notification_targets_actionable ON notification_targets(scheduled_utc_at) WHERE status IN ('pending', 'retry_waiting');

CREATE TABLE IF NOT EXISTS notification_dispatches (
    id TEXT PRIMARY KEY,
    notification_target_id TEXT NOT NULL REFERENCES notification_targets(id) ON DELETE CASCADE,
    owner_id TEXT NOT NULL,
    push_subscription_id TEXT NOT NULL REFERENCES push_subscriptions(id) ON DELETE CASCADE,
    attempt_number INTEGER NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('pending', 'sent', 'failed')),
    attempted_utc_at TEXT NOT NULL,
    response_code INTEGER,
    provider_error TEXT
) STRICT;
CREATE INDEX IF NOT EXISTS idx_notification_dispatches_target_subscription ON notification_dispatches(notification_target_id, push_subscription_id, attempt_number);
