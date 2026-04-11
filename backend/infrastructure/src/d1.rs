use async_trait::async_trait;
use cylenclar_application::{
    AutoCompleteReader, ContractOccurrenceReader, ContractOccurrenceWriter, ContractRecordReader,
    ContractRecordWriter, EventReader, EventWriter, NotificationDispatchWriter,
    NotificationPreferencesReader, NotificationPreferencesWriter, NotificationTargetReader,
    NotificationTargetWriter, PushSubscriptionReader, PushSubscriptionWriter, RepositoryError,
};
use cylenclar_domain::{
    CancellationDeadline, CancellationDeadlineOffset, ClaimToken, ContractId, ContractOccurrence,
    ContractOccurrenceId, ContractRecord, ContractTerms, DedupeKey, EventId, LocalDate,
    LocalDateTime, NaturalKey, NotificationDispatch, NotificationPreferences, NotificationSourceId,
    NotificationTarget, NotificationTargetId, OrdinaryEvent, PricingSchedule, PushSubscription,
    PushSubscriptionId, SourceType, TrialEndOffset, UserId, UtcDateTime,
};
use serde::{de::DeserializeOwned, Serialize};
use worker::wasm_bindgen::JsValue;
use worker::{d1::serde_wasm_bindgen, D1Database};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
enum AnchorKind {
    Renewal = 0,
    TrialEnd = 1,
}

impl AnchorKind {
    fn from_u8(value: u8) -> Option<Self> {
        match value {
            0 => Some(Self::Renewal),
            1 => Some(Self::TrialEnd),
            _ => None,
        }
    }
}

pub struct D1Repository {
    database: D1Database,
}

#[derive(serde::Deserialize)]
struct ContractRecordRow {
    // contracts columns
    id: ContractId,
    owner_id: UserId,
    title: cylenclar_domain::Title,
    notes: Option<cylenclar_domain::SanitizedText>,
    state: cylenclar_domain::ContractState,
    pricing_schedule: Option<String>,
    created_at: UtcDateTime,
    updated_at: UtcDateTime,
    // contract_terms columns (aliased)
    terms_id: cylenclar_domain::ContractTermsId,
    terms_owner_id: UserId,
    timezone_id: cylenclar_domain::TimezoneId,
    schedule_config: String,
    service_start_at: LocalDate,
    free_trial_end_at: Option<LocalDate>,
    first_charge_at: Option<LocalDate>,
    billing_rule: Option<String>,
    renewal_rule: Option<String>,
    cancellation_deadline_at: Option<LocalDateTime>,
    cancellation_deadline_hours_before: Option<u32>,
    cancellation_deadline_target_month: Option<u8>,
    cancellation_deadline_anchor: Option<u8>,
    cancellation_scheduled_at: Option<LocalDate>,
    service_end_at: Option<LocalDate>,
    version: u32,
    terms_updated_at: UtcDateTime,
}

#[derive(serde::Deserialize)]
struct NotificationTargetRow {
    id: NotificationTargetId,
    owner_id: UserId,
    source_type: SourceType,
    source_id: String,
    notification_kind: cylenclar_domain::NotificationKind,
    scheduled_local_at: cylenclar_domain::LocalDateTime,
    timezone_id: cylenclar_domain::TimezoneId,
    scheduled_utc_at: UtcDateTime,
    status: cylenclar_domain::NotificationStatus,
    claim_token: Option<ClaimToken>,
    claim_until_utc_at: Option<UtcDateTime>,
    attempt_count: u32,
    dedupe_key: DedupeKey,
    last_error: Option<String>,
    created_at: UtcDateTime,
    updated_at: UtcDateTime,
}

#[derive(serde::Deserialize)]
struct NotificationPreferencesRow {
    owner_id: UserId,
    ordinary_event_enabled: i64,
    contract_enabled: i64,
    updated_at: UtcDateTime,
}

#[derive(serde::Deserialize)]
struct PushSubscriptionRow {
    id: PushSubscriptionId,
    owner_id: UserId,
    endpoint: String,
    p256dh: String,
    auth: String,
    created_at: UtcDateTime,
    updated_at: UtcDateTime,
}

fn decode_notification_target_row(
    row: NotificationTargetRow,
) -> Result<NotificationTarget, RepositoryError> {
    let source = match row.source_type {
        SourceType::OrdinaryEvent => {
            let id: cylenclar_domain::EventId = row
                .source_id
                .parse()
                .map_err(|e: cylenclar_domain::DomainError| RepositoryError::new(e.to_string()))?;
            NotificationSourceId::OrdinaryEvent(id)
        }
        SourceType::ContractOccurrence => {
            let id: cylenclar_domain::ContractOccurrenceId = row
                .source_id
                .parse()
                .map_err(|e: cylenclar_domain::DomainError| RepositoryError::new(e.to_string()))?;
            NotificationSourceId::ContractOccurrence(id)
        }
    };
    Ok(NotificationTarget {
        id: row.id,
        owner_id: row.owner_id,
        source,
        notification_kind: row.notification_kind,
        scheduled_local_at: row.scheduled_local_at,
        timezone_id: row.timezone_id,
        scheduled_utc_at: row.scheduled_utc_at,
        status: row.status,
        claim_token: row.claim_token,
        claim_until_utc_at: row.claim_until_utc_at,
        attempt_count: row.attempt_count,
        dedupe_key: row.dedupe_key,
        last_error: row.last_error,
        created_at: row.created_at,
        updated_at: row.updated_at,
    })
}

impl D1Repository {
    pub fn new(database: D1Database) -> Self {
        Self { database }
    }

    fn prepare_statement(
        &self,
        sql: &str,
        values: &[JsValue],
    ) -> Result<worker::d1::D1PreparedStatement, RepositoryError> {
        self.database
            .prepare(sql)
            .bind(values)
            .map_err(repository_error)
    }

    async fn query_first<T: DeserializeOwned>(
        &self,
        sql: &str,
        values: &[JsValue],
    ) -> Result<Option<T>, RepositoryError> {
        self.prepare_statement(sql, values)?
            .first(None)
            .await
            .map_err(repository_error)
    }

    async fn query_many<T: DeserializeOwned>(
        &self,
        sql: &str,
        values: &[JsValue],
    ) -> Result<Vec<T>, RepositoryError> {
        let result = self
            .prepare_statement(sql, values)?
            .all()
            .await
            .map_err(repository_error)?;
        result.results::<T>().map_err(repository_error)
    }

    async fn run_statement(&self, sql: &str, values: &[JsValue]) -> Result<(), RepositoryError> {
        self.prepare_statement(sql, values)?
            .run()
            .await
            .map_err(repository_error)?;
        Ok(())
    }
}

impl D1Repository {
    async fn save_event(&self, event: &OrdinaryEvent) -> Result<(), RepositoryError> {
        let values = vec![
            to_js(&event.id)?,
            to_js(&event.owner_id)?,
            to_js(&event.title)?,
            to_js(&event.description)?,
            to_js(&event.event_kind)?,
            to_js(&event.local_at)?,
            to_js(&event.timezone_id)?,
            to_js(&event.notification_minutes_before)?,
            to_js(&event.action_state)?,
            to_js(&event.created_at)?,
            to_js(&event.updated_at)?,
        ];
        self.run_statement(
            "INSERT INTO ordinary_events
                (id, owner_id, title, description, event_kind, local_at, timezone_id, notification_minutes_before, action_state, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(id) DO UPDATE SET
                owner_id = excluded.owner_id,
                title = excluded.title,
                description = excluded.description,
                event_kind = excluded.event_kind,
                local_at = excluded.local_at,
                timezone_id = excluded.timezone_id,
                notification_minutes_before = excluded.notification_minutes_before,
                action_state = excluded.action_state,
                updated_at = excluded.updated_at",
            &values,
        )
        .await
    }

    async fn delete_event(
        &self,
        owner_id: UserId,
        event_id: EventId,
    ) -> Result<(), RepositoryError> {
        self.run_statement(
            "DELETE FROM ordinary_events WHERE owner_id = ? AND id = ?",
            &[to_js(&owner_id)?, to_js(&event_id)?],
        )
        .await
    }

    async fn get_event(
        &self,
        owner_id: UserId,
        event_id: EventId,
    ) -> Result<Option<OrdinaryEvent>, RepositoryError> {
        self.query_first(
            "SELECT id, owner_id, title, description, event_kind, local_at, timezone_id, notification_minutes_before, action_state, created_at, updated_at
             FROM ordinary_events WHERE owner_id = ? AND id = ?",
            &[to_js(&owner_id)?, to_js(&event_id)?],
        )
        .await
    }

    async fn list_events_in_range(
        &self,
        owner_id: UserId,
        from: LocalDateTime,
        to: LocalDateTime,
    ) -> Result<Vec<OrdinaryEvent>, RepositoryError> {
        self.query_many(
            "SELECT id, owner_id, title, description, event_kind, local_at, timezone_id, notification_minutes_before, action_state, created_at, updated_at
             FROM ordinary_events
             WHERE owner_id = ? AND local_at BETWEEN ? AND ?
             ORDER BY local_at",
            &[to_js(&owner_id)?, to_js(&from)?, to_js(&to)?],
        )
        .await
    }

    async fn list_all_events(
        &self,
        owner_id: UserId,
    ) -> Result<Vec<OrdinaryEvent>, RepositoryError> {
        self.query_many(
            "SELECT id, owner_id, title, description, event_kind, local_at, timezone_id, notification_minutes_before, action_state, created_at, updated_at
             FROM ordinary_events WHERE owner_id = ? ORDER BY local_at",
            &[to_js(&owner_id)?],
        )
        .await
    }

    async fn save_contract_record(&self, record: &ContractRecord) -> Result<(), RepositoryError> {
        let contract = &record.contract;
        let pricing_schedule_json = serialize_json_option(&contract.pricing_schedule)?;
        let contract_stmt = self.prepare_statement(
            "INSERT INTO contracts (id, owner_id, title, notes, state, pricing_schedule, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(id) DO UPDATE SET
                owner_id = excluded.owner_id,
                title = excluded.title,
                notes = excluded.notes,
                state = excluded.state,
                pricing_schedule = excluded.pricing_schedule,
                updated_at = excluded.updated_at",
            &[
                to_js(&contract.id)?,
                to_js(&contract.owner_id)?,
                to_js(&contract.title)?,
                to_js(&contract.notes)?,
                to_js(&contract.state)?,
                to_js(&pricing_schedule_json)?,
                to_js(&contract.created_at)?,
                to_js(&contract.updated_at)?,
            ],
        )?;

        let terms = &record.terms;
        let (
            cancellation_deadline_at,
            cancellation_deadline_hours_before,
            cancellation_deadline_target_month,
            cancellation_deadline_anchor,
        ) = match &terms.cancellation_deadline {
            Some(CancellationDeadline::Absolute(at)) => {
                (Some(*at), None::<u32>, None::<u8>, None::<u8>)
            }
            Some(CancellationDeadline::TrialEnd(offset)) => (
                None,
                Some(offset.hours()),
                None,
                Some(AnchorKind::TrialEnd as u8),
            ),
            Some(CancellationDeadline::Renewal(offset)) => (
                None,
                Some(offset.hours()),
                offset.target_month().map(|m| m.number()),
                Some(AnchorKind::Renewal as u8),
            ),
            None => (None, None, None, None),
        };
        let terms_stmt = self.prepare_statement(
            "INSERT INTO contract_terms
                (id, contract_id, owner_id, timezone_id, schedule_config, service_start_at, free_trial_end_at, first_charge_at, billing_rule, renewal_rule, cancellation_deadline_at, cancellation_deadline_hours_before, cancellation_deadline_target_month, cancellation_deadline_anchor, cancellation_scheduled_at, service_end_at, version, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(contract_id) DO UPDATE SET
                owner_id = excluded.owner_id,
                timezone_id = excluded.timezone_id,
                schedule_config = excluded.schedule_config,
                service_start_at = excluded.service_start_at,
                free_trial_end_at = excluded.free_trial_end_at,
                first_charge_at = excluded.first_charge_at,
                billing_rule = excluded.billing_rule,
                renewal_rule = excluded.renewal_rule,
                cancellation_deadline_at = excluded.cancellation_deadline_at,
                cancellation_deadline_hours_before = excluded.cancellation_deadline_hours_before,
                cancellation_deadline_target_month = excluded.cancellation_deadline_target_month,
                cancellation_deadline_anchor = excluded.cancellation_deadline_anchor,
                cancellation_scheduled_at = excluded.cancellation_scheduled_at,
                service_end_at = excluded.service_end_at,
                version = excluded.version,
                updated_at = excluded.updated_at",
            &[
                to_js(&terms.id)?,
                to_js(&terms.contract_id)?,
                to_js(&terms.owner_id)?,
                to_js(&terms.timezone_id)?,
                to_js(&serialize_json(&terms.schedule_config)?)?,
                to_js(&terms.service_start_at)?,
                to_js(&terms.free_trial_end_at)?,
                to_js(&terms.first_charge_at)?,
                to_js(&serialize_json_option(&terms.billing_rule)?)?,
                to_js(&serialize_json_option(&terms.renewal_rule)?)?,
                to_js(&cancellation_deadline_at)?,
                to_js(&cancellation_deadline_hours_before)?,
                to_js(&cancellation_deadline_target_month)?,
                to_js(&cancellation_deadline_anchor)?,
                to_js(&terms.cancellation_scheduled_at)?,
                to_js(&terms.service_end_at)?,
                to_js(&terms.version)?,
                to_js(&terms.updated_at)?,
            ],
        )?;

        self.database
            .batch(vec![contract_stmt, terms_stmt])
            .await
            .map_err(repository_error)?;
        Ok(())
    }

    async fn delete_contract(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
    ) -> Result<(), RepositoryError> {
        self.run_statement(
            "DELETE FROM contracts WHERE owner_id = ? AND id = ?",
            &[to_js(&owner_id)?, to_js(&contract_id)?],
        )
        .await
    }

    async fn get_contract_record(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
    ) -> Result<Option<ContractRecord>, RepositoryError> {
        let row = self
            .query_first::<ContractRecordRow>(
                "SELECT c.id, c.owner_id, c.title, c.notes, c.state,
                        c.pricing_schedule, c.created_at, c.updated_at,
                        ct.id AS terms_id, ct.owner_id AS terms_owner_id,
                        ct.timezone_id, ct.schedule_config, ct.service_start_at, ct.free_trial_end_at,
                        ct.first_charge_at, ct.billing_rule, ct.renewal_rule,
                        ct.cancellation_deadline_at, ct.cancellation_deadline_hours_before,
                        ct.cancellation_deadline_target_month, ct.cancellation_deadline_anchor,
                        ct.cancellation_scheduled_at,
                        ct.service_end_at, ct.version, ct.updated_at AS terms_updated_at
                 FROM contracts c
                 JOIN contract_terms ct ON c.id = ct.contract_id
                 WHERE c.owner_id = ? AND c.id = ?",
                &[to_js(&owner_id)?, to_js(&contract_id)?],
            )
            .await?;
        row.map(decode_contract_record_row).transpose()
    }

    async fn list_contract_records(
        &self,
        owner_id: UserId,
    ) -> Result<Vec<ContractRecord>, RepositoryError> {
        let rows = self
            .query_many::<ContractRecordRow>(
                "SELECT c.id, c.owner_id, c.title, c.notes, c.state,
                        c.pricing_schedule, c.created_at, c.updated_at,
                        ct.id AS terms_id, ct.owner_id AS terms_owner_id,
                        ct.timezone_id, ct.schedule_config, ct.service_start_at, ct.free_trial_end_at,
                        ct.first_charge_at, ct.billing_rule, ct.renewal_rule,
                        ct.cancellation_deadline_at, ct.cancellation_deadline_hours_before,
                        ct.cancellation_deadline_target_month, ct.cancellation_deadline_anchor,
                        ct.cancellation_scheduled_at,
                        ct.service_end_at, ct.version, ct.updated_at AS terms_updated_at
                 FROM contracts c
                 JOIN contract_terms ct ON c.id = ct.contract_id
                 WHERE c.owner_id = ?
                 ORDER BY c.title",
                &[to_js(&owner_id)?],
            )
            .await?;
        rows.into_iter().map(decode_contract_record_row).collect()
    }

    async fn list_contract_titles(
        &self,
        owner_id: UserId,
        contract_ids: &[ContractId],
    ) -> Result<Vec<(ContractId, cylenclar_domain::Title)>, RepositoryError> {
        if contract_ids.is_empty() {
            return Ok(Vec::new());
        }
        let placeholders = (0..contract_ids.len())
            .map(|_| "?")
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "SELECT id, title FROM contracts WHERE owner_id = ? AND id IN ({placeholders})"
        );
        let mut values = vec![to_js(&owner_id)?];
        for id in contract_ids {
            values.push(to_js(id)?);
        }
        #[derive(serde::Deserialize)]
        struct ContractTitleRow {
            id: ContractId,
            title: cylenclar_domain::Title,
        }
        let rows = self.query_many::<ContractTitleRow>(&sql, &values).await?;
        Ok(rows.into_iter().map(|r| (r.id, r.title)).collect())
    }

    async fn save_occurrences(
        &self,
        occurrences: &[ContractOccurrence],
    ) -> Result<(), RepositoryError> {
        if occurrences.is_empty() {
            return Ok(());
        }
        let sql = "INSERT INTO contract_occurrences
                    (id, owner_id, contract_id, occurrence_kind, occurs_local_at, timezone_id, projection_state, action_state, notification_minutes_before, amount_snapshot, currency_snapshot, terms_version, natural_key, created_at, updated_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                 ON CONFLICT(id) DO UPDATE SET
                    owner_id = excluded.owner_id,
                    contract_id = excluded.contract_id,
                    occurrence_kind = excluded.occurrence_kind,
                    occurs_local_at = excluded.occurs_local_at,
                    timezone_id = excluded.timezone_id,
                    projection_state = excluded.projection_state,
                    action_state = excluded.action_state,
                    notification_minutes_before = excluded.notification_minutes_before,
                    amount_snapshot = excluded.amount_snapshot,
                    currency_snapshot = excluded.currency_snapshot,
                    terms_version = excluded.terms_version,
                    natural_key = excluded.natural_key,
                    updated_at = excluded.updated_at";
        let mut stmts = Vec::with_capacity(occurrences.len());
        for occurrence in occurrences {
            stmts.push(self.prepare_statement(
                sql,
                &[
                    to_js(&occurrence.id)?,
                    to_js(&occurrence.owner_id)?,
                    to_js(&occurrence.contract_id)?,
                    to_js(&occurrence.occurrence_kind)?,
                    to_js(&occurrence.occurs_local_at)?,
                    to_js(&occurrence.timezone_id)?,
                    to_js(&occurrence.projection_state)?,
                    to_js(&occurrence.action_state)?,
                    to_js(&occurrence.notification_minutes_before)?,
                    to_js(&occurrence.amount_snapshot)?,
                    to_js(&occurrence.currency_snapshot)?,
                    to_js(&occurrence.terms_version)?,
                    to_js(&occurrence.natural_key)?,
                    to_js(&occurrence.created_at)?,
                    to_js(&occurrence.updated_at)?,
                ],
            )?);
        }
        self.database.batch(stmts).await.map_err(repository_error)?;
        Ok(())
    }

    async fn update_occurrence(
        &self,
        occurrence: &ContractOccurrence,
    ) -> Result<(), RepositoryError> {
        self.save_occurrences(std::slice::from_ref(occurrence))
            .await
    }

    async fn delete_occurrences_for_contract(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
    ) -> Result<(), RepositoryError> {
        self.run_statement(
            "DELETE FROM contract_occurrences WHERE owner_id = ? AND contract_id = ?",
            &[to_js(&owner_id)?, to_js(&contract_id)?],
        )
        .await
    }

    async fn list_occurrences_for_contract(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
    ) -> Result<Vec<ContractOccurrence>, RepositoryError> {
        self.query_many(
            "SELECT id, owner_id, contract_id, occurrence_kind, occurs_local_at, timezone_id, projection_state, action_state, notification_minutes_before, amount_snapshot, currency_snapshot, terms_version, natural_key, created_at, updated_at
             FROM contract_occurrences WHERE owner_id = ? AND contract_id = ? ORDER BY occurs_local_at",
            &[to_js(&owner_id)?, to_js(&contract_id)?],
        )
        .await
    }

    async fn list_occurrences_in_range(
        &self,
        owner_id: UserId,
        from: LocalDateTime,
        to: LocalDateTime,
    ) -> Result<Vec<ContractOccurrence>, RepositoryError> {
        self.query_many(
            "SELECT id, owner_id, contract_id, occurrence_kind, occurs_local_at, timezone_id, projection_state, action_state, notification_minutes_before, amount_snapshot, currency_snapshot, terms_version, natural_key, created_at, updated_at
             FROM contract_occurrences
             WHERE owner_id = ? AND occurs_local_at BETWEEN ? AND ? AND projection_state = 'active'
             ORDER BY occurs_local_at",
            &[to_js(&owner_id)?, to_js(&from)?, to_js(&to)?],
        )
        .await
    }

    async fn list_all_occurrences(
        &self,
        owner_id: UserId,
    ) -> Result<Vec<ContractOccurrence>, RepositoryError> {
        self.query_many(
            "SELECT id, owner_id, contract_id, occurrence_kind, occurs_local_at, timezone_id, projection_state, action_state, notification_minutes_before, amount_snapshot, currency_snapshot, terms_version, natural_key, created_at, updated_at
             FROM contract_occurrences WHERE owner_id = ? AND projection_state = 'active' ORDER BY occurs_local_at",
            &[to_js(&owner_id)?],
        )
        .await
    }

    async fn get_occurrence(
        &self,
        owner_id: UserId,
        occurrence_id: ContractOccurrenceId,
    ) -> Result<Option<ContractOccurrence>, RepositoryError> {
        self.query_first(
            "SELECT id, owner_id, contract_id, occurrence_kind, occurs_local_at, timezone_id, projection_state, action_state, notification_minutes_before, amount_snapshot, currency_snapshot, terms_version, natural_key, created_at, updated_at
             FROM contract_occurrences WHERE owner_id = ? AND id = ?",
            &[to_js(&owner_id)?, to_js(&occurrence_id)?],
        )
        .await
    }

    async fn invalidate_missing_occurrences(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
        retain_natural_keys: &[NaturalKey],
        cutoff_at: LocalDateTime,
        now: UtcDateTime,
    ) -> Result<(), RepositoryError> {
        if retain_natural_keys.is_empty() {
            return self
                .run_statement(
                    "UPDATE contract_occurrences
                     SET projection_state = ?, updated_at = ?
                     WHERE owner_id = ? AND contract_id = ? AND occurs_local_at >= ?",
                    &[
                        to_js(&cylenclar_domain::ProjectionState::Invalidated)?,
                        to_js(&now)?,
                        to_js(&owner_id)?,
                        to_js(&contract_id)?,
                        to_js(&cutoff_at)?,
                    ],
                )
                .await;
        }

        let placeholders = (0..retain_natural_keys.len())
            .map(|_| "?")
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "UPDATE contract_occurrences
             SET projection_state = ?, updated_at = ?
             WHERE owner_id = ? AND contract_id = ? AND occurs_local_at >= ? AND natural_key NOT IN ({placeholders})"
        );
        let mut values = vec![
            to_js(&cylenclar_domain::ProjectionState::Invalidated)?,
            to_js(&now)?,
            to_js(&owner_id)?,
            to_js(&contract_id)?,
            to_js(&cutoff_at)?,
        ];
        for key in retain_natural_keys {
            values.push(to_js(key)?);
        }
        self.run_statement(&sql, &values).await
    }

    async fn invalidate_stale_occurrences(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
        current_terms_version: u32,
        now: UtcDateTime,
    ) -> Result<(), RepositoryError> {
        self.run_statement(
            "UPDATE contract_occurrences
             SET projection_state = ?, updated_at = ?
             WHERE owner_id = ? AND contract_id = ? AND terms_version < ? AND projection_state = ? AND action_state = ?",
            &[
                to_js(&cylenclar_domain::ProjectionState::Invalidated)?,
                to_js(&now)?,
                to_js(&owner_id)?,
                to_js(&contract_id)?,
                to_js(&current_terms_version)?,
                to_js(&cylenclar_domain::ProjectionState::Active)?,
                to_js(&cylenclar_domain::OccurrenceActionState::Pending)?,
            ],
        )
        .await
    }

    async fn get_notification_preferences(
        &self,
        owner_id: UserId,
    ) -> Result<Option<NotificationPreferences>, RepositoryError> {
        self.query_first::<NotificationPreferencesRow>(
            "SELECT owner_id, ordinary_event_enabled, contract_enabled, updated_at
             FROM notification_preferences WHERE owner_id = ?",
            &[to_js(&owner_id)?],
        )
        .await?
        .map(decode_notification_preferences_row)
        .transpose()
    }

    async fn save_notification_preferences(
        &self,
        preferences: &NotificationPreferences,
    ) -> Result<(), RepositoryError> {
        self.run_statement(
            "INSERT INTO notification_preferences (owner_id, ordinary_event_enabled, contract_enabled, updated_at)
             VALUES (?, ?, ?, ?)
             ON CONFLICT(owner_id) DO UPDATE SET
                ordinary_event_enabled = excluded.ordinary_event_enabled,
                contract_enabled = excluded.contract_enabled,
                updated_at = excluded.updated_at",
            &[
                to_js(&preferences.owner_id)?,
                to_js(&preferences.ordinary_event_enabled)?,
                to_js(&preferences.contract_enabled)?,
                to_js(&preferences.updated_at)?,
            ],
        )
        .await
    }

    async fn list_push_subscriptions(
        &self,
        owner_id: UserId,
    ) -> Result<Vec<PushSubscription>, RepositoryError> {
        let rows = self
            .query_many::<PushSubscriptionRow>(
                "SELECT id, owner_id, endpoint, p256dh, auth, created_at, updated_at
             FROM push_subscriptions WHERE owner_id = ? ORDER BY created_at",
                &[to_js(&owner_id)?],
            )
            .await?;
        rows.into_iter().map(decode_push_subscription_row).collect()
    }

    async fn save_push_subscription(
        &self,
        subscription: &PushSubscription,
    ) -> Result<(), RepositoryError> {
        self.run_statement(
            "INSERT INTO push_subscriptions (id, owner_id, endpoint, p256dh, auth, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(id) DO UPDATE SET
                owner_id = excluded.owner_id,
                endpoint = excluded.endpoint,
                p256dh = excluded.p256dh,
                auth = excluded.auth,
                updated_at = excluded.updated_at",
            &[
                to_js(&subscription.id)?,
                to_js(&subscription.owner_id)?,
                to_js(&subscription.endpoint)?,
                to_js(&subscription.p256dh)?,
                to_js(&subscription.auth)?,
                to_js(&subscription.created_at)?,
                to_js(&subscription.updated_at)?,
            ],
        )
        .await
    }

    async fn delete_push_subscription(
        &self,
        owner_id: UserId,
        subscription_id: PushSubscriptionId,
    ) -> Result<bool, RepositoryError> {
        let existing = self
            .query_first::<PushSubscriptionRow>(
                "SELECT id, owner_id, endpoint, p256dh, auth, created_at, updated_at
                 FROM push_subscriptions WHERE owner_id = ? AND id = ?",
                &[to_js(&owner_id)?, to_js(&subscription_id)?],
            )
            .await?;
        if existing.is_none() {
            return Ok(false);
        }
        self.run_statement(
            "DELETE FROM push_subscriptions WHERE owner_id = ? AND id = ?",
            &[to_js(&owner_id)?, to_js(&subscription_id)?],
        )
        .await?;
        Ok(true)
    }

    async fn replace_notification_targets(
        &self,
        owner_id: UserId,
        source: NotificationSourceId,
        targets: Vec<NotificationTarget>,
    ) -> Result<(), RepositoryError> {
        let source_type = source.source_type();
        let source_id = source.to_string();
        let mut stmts = vec![self.prepare_statement(
            "DELETE FROM notification_targets WHERE owner_id = ? AND source_type = ? AND source_id = ?",
            &[to_js(&owner_id)?, to_js(&source_type)?, to_js(&source_id)?],
        )?];
        let insert_sql = "INSERT INTO notification_targets
                (id, owner_id, source_type, source_id, notification_kind, scheduled_local_at, timezone_id, scheduled_utc_at, status, claim_token, claim_until_utc_at, attempt_count, dedupe_key, last_error, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(id) DO UPDATE SET
                owner_id = excluded.owner_id,
                source_type = excluded.source_type,
                source_id = excluded.source_id,
                notification_kind = excluded.notification_kind,
                scheduled_local_at = excluded.scheduled_local_at,
                timezone_id = excluded.timezone_id,
                scheduled_utc_at = excluded.scheduled_utc_at,
                status = excluded.status,
                claim_token = excluded.claim_token,
                claim_until_utc_at = excluded.claim_until_utc_at,
                attempt_count = excluded.attempt_count,
                dedupe_key = excluded.dedupe_key,
                last_error = excluded.last_error,
                updated_at = excluded.updated_at";
        for target in &targets {
            let target_source_type = target.source.source_type();
            let target_source_id = target.source.to_string();
            stmts.push(self.prepare_statement(
                insert_sql,
                &[
                    to_js(&target.id)?,
                    to_js(&target.owner_id)?,
                    to_js(&target_source_type)?,
                    to_js(&target_source_id)?,
                    to_js(&target.notification_kind)?,
                    to_js(&target.scheduled_local_at)?,
                    to_js(&target.timezone_id)?,
                    to_js(&target.scheduled_utc_at)?,
                    to_js(&target.status)?,
                    to_js(&target.claim_token)?,
                    to_js(&target.claim_until_utc_at)?,
                    to_js(&target.attempt_count)?,
                    to_js(&target.dedupe_key)?,
                    to_js(&target.last_error)?,
                    to_js(&target.created_at)?,
                    to_js(&target.updated_at)?,
                ],
            )?);
        }
        self.database.batch(stmts).await.map_err(repository_error)?;
        Ok(())
    }

    async fn list_due_notification_targets(
        &self,
        due_before: UtcDateTime,
        limit: usize,
    ) -> Result<Vec<NotificationTarget>, RepositoryError> {
        let rows = self
            .query_many::<NotificationTargetRow>(
                "SELECT id, owner_id, source_type, source_id, notification_kind, scheduled_local_at, timezone_id, scheduled_utc_at, status, claim_token, claim_until_utc_at, attempt_count, dedupe_key, last_error, created_at, updated_at
                 FROM notification_targets
                 WHERE status IN ('pending', 'retry_waiting') AND scheduled_utc_at <= ?
                 ORDER BY scheduled_utc_at
                 LIMIT ?",
                &[to_js(&due_before)?, to_js(&(limit as u32))?],
            )
            .await?;
        rows.into_iter()
            .map(decode_notification_target_row)
            .collect()
    }

    async fn get_notification_target(
        &self,
        target_id: NotificationTargetId,
    ) -> Result<Option<NotificationTarget>, RepositoryError> {
        let row = self
            .query_first::<NotificationTargetRow>(
                "SELECT id, owner_id, source_type, source_id, notification_kind, scheduled_local_at, timezone_id, scheduled_utc_at, status, claim_token, claim_until_utc_at, attempt_count, dedupe_key, last_error, created_at, updated_at
                 FROM notification_targets WHERE id = ?",
                &[to_js(&target_id)?],
            )
            .await?;
        row.map(decode_notification_target_row).transpose()
    }

    async fn save_notification_target(
        &self,
        target: &NotificationTarget,
    ) -> Result<(), RepositoryError> {
        let source_type = target.source.source_type();
        let source_id = target.source.to_string();
        self.run_statement(
            "INSERT INTO notification_targets
                (id, owner_id, source_type, source_id, notification_kind, scheduled_local_at, timezone_id, scheduled_utc_at, status, claim_token, claim_until_utc_at, attempt_count, dedupe_key, last_error, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(id) DO UPDATE SET
                owner_id = excluded.owner_id,
                source_type = excluded.source_type,
                source_id = excluded.source_id,
                notification_kind = excluded.notification_kind,
                scheduled_local_at = excluded.scheduled_local_at,
                timezone_id = excluded.timezone_id,
                scheduled_utc_at = excluded.scheduled_utc_at,
                status = excluded.status,
                claim_token = excluded.claim_token,
                claim_until_utc_at = excluded.claim_until_utc_at,
                attempt_count = excluded.attempt_count,
                dedupe_key = excluded.dedupe_key,
                last_error = excluded.last_error,
                updated_at = excluded.updated_at",
            &[
                to_js(&target.id)?,
                to_js(&target.owner_id)?,
                to_js(&source_type)?,
                to_js(&source_id)?,
                to_js(&target.notification_kind)?,
                to_js(&target.scheduled_local_at)?,
                to_js(&target.timezone_id)?,
                to_js(&target.scheduled_utc_at)?,
                to_js(&target.status)?,
                to_js(&target.claim_token)?,
                to_js(&target.claim_until_utc_at)?,
                to_js(&target.attempt_count)?,
                to_js(&target.dedupe_key)?,
                to_js(&target.last_error)?,
                to_js(&target.created_at)?,
                to_js(&target.updated_at)?,
            ],
        )
        .await
    }

    async fn replace_notification_targets_batch(
        &self,
        owner_id: UserId,
        replacements: &[(NotificationSourceId, Vec<NotificationTarget>)],
    ) -> Result<(), RepositoryError> {
        if replacements.is_empty() {
            return Ok(());
        }
        let capacity = replacements
            .iter()
            .map(|(_, targets)| 1 + targets.len())
            .sum();
        let mut stmts = Vec::with_capacity(capacity);
        let insert_sql = "INSERT INTO notification_targets
                (id, owner_id, source_type, source_id, notification_kind, scheduled_local_at, timezone_id, scheduled_utc_at, status, claim_token, claim_until_utc_at, attempt_count, dedupe_key, last_error, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(id) DO UPDATE SET
                owner_id = excluded.owner_id,
                source_type = excluded.source_type,
                source_id = excluded.source_id,
                notification_kind = excluded.notification_kind,
                scheduled_local_at = excluded.scheduled_local_at,
                timezone_id = excluded.timezone_id,
                scheduled_utc_at = excluded.scheduled_utc_at,
                status = excluded.status,
                claim_token = excluded.claim_token,
                claim_until_utc_at = excluded.claim_until_utc_at,
                attempt_count = excluded.attempt_count,
                dedupe_key = excluded.dedupe_key,
                last_error = excluded.last_error,
                updated_at = excluded.updated_at";
        for (source, targets) in replacements {
            let source_type = source.source_type();
            let source_id = source.to_string();
            stmts.push(self.prepare_statement(
                "DELETE FROM notification_targets WHERE owner_id = ? AND source_type = ? AND source_id = ?",
                &[to_js(&owner_id)?, to_js(&source_type)?, to_js(&source_id)?],
            )?);
            for target in targets {
                let target_source_type = target.source.source_type();
                let target_source_id = target.source.to_string();
                stmts.push(self.prepare_statement(
                    insert_sql,
                    &[
                        to_js(&target.id)?,
                        to_js(&target.owner_id)?,
                        to_js(&target_source_type)?,
                        to_js(&target_source_id)?,
                        to_js(&target.notification_kind)?,
                        to_js(&target.scheduled_local_at)?,
                        to_js(&target.timezone_id)?,
                        to_js(&target.scheduled_utc_at)?,
                        to_js(&target.status)?,
                        to_js(&target.claim_token)?,
                        to_js(&target.claim_until_utc_at)?,
                        to_js(&target.attempt_count)?,
                        to_js(&target.dedupe_key)?,
                        to_js(&target.last_error)?,
                        to_js(&target.created_at)?,
                        to_js(&target.updated_at)?,
                    ],
                )?);
            }
        }
        self.database.batch(stmts).await.map_err(repository_error)?;
        Ok(())
    }

    async fn save_notification_targets(
        &self,
        targets: &[NotificationTarget],
    ) -> Result<(), RepositoryError> {
        if targets.is_empty() {
            return Ok(());
        }
        let insert_sql = "INSERT INTO notification_targets
                (id, owner_id, source_type, source_id, notification_kind, scheduled_local_at, timezone_id, scheduled_utc_at, status, claim_token, claim_until_utc_at, attempt_count, dedupe_key, last_error, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(id) DO UPDATE SET
                owner_id = excluded.owner_id,
                source_type = excluded.source_type,
                source_id = excluded.source_id,
                notification_kind = excluded.notification_kind,
                scheduled_local_at = excluded.scheduled_local_at,
                timezone_id = excluded.timezone_id,
                scheduled_utc_at = excluded.scheduled_utc_at,
                status = excluded.status,
                claim_token = excluded.claim_token,
                claim_until_utc_at = excluded.claim_until_utc_at,
                attempt_count = excluded.attempt_count,
                dedupe_key = excluded.dedupe_key,
                last_error = excluded.last_error,
                updated_at = excluded.updated_at";
        let mut stmts = Vec::with_capacity(targets.len());
        for target in targets {
            let source_type = target.source.source_type();
            let source_id = target.source.to_string();
            stmts.push(self.prepare_statement(
                insert_sql,
                &[
                    to_js(&target.id)?,
                    to_js(&target.owner_id)?,
                    to_js(&source_type)?,
                    to_js(&source_id)?,
                    to_js(&target.notification_kind)?,
                    to_js(&target.scheduled_local_at)?,
                    to_js(&target.timezone_id)?,
                    to_js(&target.scheduled_utc_at)?,
                    to_js(&target.status)?,
                    to_js(&target.claim_token)?,
                    to_js(&target.claim_until_utc_at)?,
                    to_js(&target.attempt_count)?,
                    to_js(&target.dedupe_key)?,
                    to_js(&target.last_error)?,
                    to_js(&target.created_at)?,
                    to_js(&target.updated_at)?,
                ],
            )?);
        }
        self.database.batch(stmts).await.map_err(repository_error)?;
        Ok(())
    }

    async fn save_notification_dispatch(
        &self,
        dispatch: &NotificationDispatch,
    ) -> Result<(), RepositoryError> {
        self.run_statement(
            "INSERT INTO notification_dispatches
                (id, notification_target_id, owner_id, push_subscription_id, attempt_number, status, attempted_utc_at, response_code, provider_error)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(id) DO UPDATE SET
                notification_target_id = excluded.notification_target_id,
                owner_id = excluded.owner_id,
                push_subscription_id = excluded.push_subscription_id,
                attempt_number = excluded.attempt_number,
                status = excluded.status,
                attempted_utc_at = excluded.attempted_utc_at,
                response_code = excluded.response_code,
                provider_error = excluded.provider_error",
            &[
                to_js(&dispatch.id)?,
                to_js(&dispatch.notification_target_id)?,
                to_js(&dispatch.owner_id)?,
                to_js(&dispatch.push_subscription_id)?,
                to_js(&dispatch.attempt_number)?,
                to_js(&dispatch.status)?,
                to_js(&dispatch.attempted_utc_at)?,
                to_js(&dispatch.response_code)?,
                to_js(&dispatch.provider_error)?,
            ],
        )
        .await
    }
    async fn list_owners_with_pending_expired_events(
        &self,
        cutoff: LocalDateTime,
    ) -> Result<Vec<UserId>, RepositoryError> {
        let rows: Vec<OwnerIdRow> = self
            .query_many(
                "SELECT DISTINCT owner_id FROM ordinary_events WHERE action_state = 'pending' AND local_at < ?",
                &[to_js(&cutoff)?],
            )
            .await?;
        Ok(rows.into_iter().map(|row| row.owner_id).collect())
    }

    async fn list_owners_with_pending_expired_occurrences(
        &self,
        cutoff: LocalDateTime,
    ) -> Result<Vec<UserId>, RepositoryError> {
        let rows: Vec<OwnerIdRow> = self
            .query_many(
                "SELECT DISTINCT owner_id FROM contract_occurrences WHERE projection_state = 'active' AND action_state = 'pending' AND occurs_local_at < ?",
                &[to_js(&cutoff)?],
            )
            .await?;
        Ok(rows.into_iter().map(|row| row.owner_id).collect())
    }
}

#[derive(serde::Deserialize)]
struct OwnerIdRow {
    owner_id: UserId,
}

#[async_trait(?Send)]
impl EventWriter for D1Repository {
    async fn save_event(&self, event: &OrdinaryEvent) -> Result<(), RepositoryError> {
        D1Repository::save_event(self, event).await
    }

    async fn delete_event(
        &self,
        owner_id: UserId,
        event_id: EventId,
    ) -> Result<(), RepositoryError> {
        D1Repository::delete_event(self, owner_id, event_id).await
    }
}

#[async_trait(?Send)]
impl EventReader for D1Repository {
    async fn get_event(
        &self,
        owner_id: UserId,
        event_id: EventId,
    ) -> Result<Option<OrdinaryEvent>, RepositoryError> {
        D1Repository::get_event(self, owner_id, event_id).await
    }

    async fn list_events_in_range(
        &self,
        owner_id: UserId,
        from: LocalDateTime,
        to: LocalDateTime,
    ) -> Result<Vec<OrdinaryEvent>, RepositoryError> {
        D1Repository::list_events_in_range(self, owner_id, from, to).await
    }

    async fn list_all_events(
        &self,
        owner_id: UserId,
    ) -> Result<Vec<OrdinaryEvent>, RepositoryError> {
        D1Repository::list_all_events(self, owner_id).await
    }
}

#[async_trait(?Send)]
impl ContractRecordWriter for D1Repository {
    async fn save_contract_record(&self, record: &ContractRecord) -> Result<(), RepositoryError> {
        D1Repository::save_contract_record(self, record).await
    }

    async fn delete_contract(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
    ) -> Result<(), RepositoryError> {
        D1Repository::delete_contract(self, owner_id, contract_id).await
    }
}

#[async_trait(?Send)]
impl ContractRecordReader for D1Repository {
    async fn get_contract_record(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
    ) -> Result<Option<ContractRecord>, RepositoryError> {
        D1Repository::get_contract_record(self, owner_id, contract_id).await
    }

    async fn list_contract_records(
        &self,
        owner_id: UserId,
    ) -> Result<Vec<ContractRecord>, RepositoryError> {
        D1Repository::list_contract_records(self, owner_id).await
    }

    async fn list_contract_titles(
        &self,
        owner_id: UserId,
        contract_ids: &[ContractId],
    ) -> Result<Vec<(ContractId, cylenclar_domain::Title)>, RepositoryError> {
        D1Repository::list_contract_titles(self, owner_id, contract_ids).await
    }
}

#[async_trait(?Send)]
impl ContractOccurrenceWriter for D1Repository {
    async fn save_occurrences(
        &self,
        occurrences: &[ContractOccurrence],
    ) -> Result<(), RepositoryError> {
        D1Repository::save_occurrences(self, occurrences).await
    }

    async fn update_occurrence(
        &self,
        occurrence: &ContractOccurrence,
    ) -> Result<(), RepositoryError> {
        D1Repository::update_occurrence(self, occurrence).await
    }

    async fn delete_occurrences_for_contract(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
    ) -> Result<(), RepositoryError> {
        D1Repository::delete_occurrences_for_contract(self, owner_id, contract_id).await
    }

    async fn invalidate_missing_occurrences(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
        retain_natural_keys: &[NaturalKey],
        cutoff_at: LocalDateTime,
        now: UtcDateTime,
    ) -> Result<(), RepositoryError> {
        D1Repository::invalidate_missing_occurrences(
            self,
            owner_id,
            contract_id,
            retain_natural_keys,
            cutoff_at,
            now,
        )
        .await
    }

    async fn invalidate_stale_occurrences(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
        current_terms_version: u32,
        now: UtcDateTime,
    ) -> Result<(), RepositoryError> {
        D1Repository::invalidate_stale_occurrences(
            self,
            owner_id,
            contract_id,
            current_terms_version,
            now,
        )
        .await
    }
}

#[async_trait(?Send)]
impl ContractOccurrenceReader for D1Repository {
    async fn list_occurrences_for_contract(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
    ) -> Result<Vec<ContractOccurrence>, RepositoryError> {
        D1Repository::list_occurrences_for_contract(self, owner_id, contract_id).await
    }

    async fn list_occurrences_in_range(
        &self,
        owner_id: UserId,
        from: LocalDateTime,
        to: LocalDateTime,
    ) -> Result<Vec<ContractOccurrence>, RepositoryError> {
        D1Repository::list_occurrences_in_range(self, owner_id, from, to).await
    }

    async fn list_all_occurrences(
        &self,
        owner_id: UserId,
    ) -> Result<Vec<ContractOccurrence>, RepositoryError> {
        D1Repository::list_all_occurrences(self, owner_id).await
    }

    async fn get_occurrence(
        &self,
        owner_id: UserId,
        occurrence_id: ContractOccurrenceId,
    ) -> Result<Option<ContractOccurrence>, RepositoryError> {
        D1Repository::get_occurrence(self, owner_id, occurrence_id).await
    }
}

#[async_trait(?Send)]
impl NotificationPreferencesReader for D1Repository {
    async fn get_notification_preferences(
        &self,
        owner_id: UserId,
    ) -> Result<Option<NotificationPreferences>, RepositoryError> {
        D1Repository::get_notification_preferences(self, owner_id).await
    }
}

#[async_trait(?Send)]
impl NotificationPreferencesWriter for D1Repository {
    async fn save_notification_preferences(
        &self,
        preferences: &NotificationPreferences,
    ) -> Result<(), RepositoryError> {
        D1Repository::save_notification_preferences(self, preferences).await
    }
}

#[async_trait(?Send)]
impl PushSubscriptionReader for D1Repository {
    async fn list_push_subscriptions(
        &self,
        owner_id: UserId,
    ) -> Result<Vec<PushSubscription>, RepositoryError> {
        D1Repository::list_push_subscriptions(self, owner_id).await
    }
}

#[async_trait(?Send)]
impl PushSubscriptionWriter for D1Repository {
    async fn save_push_subscription(
        &self,
        subscription: &PushSubscription,
    ) -> Result<(), RepositoryError> {
        D1Repository::save_push_subscription(self, subscription).await
    }

    async fn delete_push_subscription(
        &self,
        owner_id: UserId,
        subscription_id: PushSubscriptionId,
    ) -> Result<bool, RepositoryError> {
        D1Repository::delete_push_subscription(self, owner_id, subscription_id).await
    }
}

#[async_trait(?Send)]
impl NotificationTargetReader for D1Repository {
    async fn list_due_notification_targets(
        &self,
        due_before: UtcDateTime,
        limit: usize,
    ) -> Result<Vec<NotificationTarget>, RepositoryError> {
        D1Repository::list_due_notification_targets(self, due_before, limit).await
    }

    async fn get_notification_target(
        &self,
        target_id: NotificationTargetId,
    ) -> Result<Option<NotificationTarget>, RepositoryError> {
        D1Repository::get_notification_target(self, target_id).await
    }
}

#[async_trait(?Send)]
impl NotificationTargetWriter for D1Repository {
    async fn replace_notification_targets(
        &self,
        owner_id: UserId,
        source: NotificationSourceId,
        targets: Vec<NotificationTarget>,
    ) -> Result<(), RepositoryError> {
        D1Repository::replace_notification_targets(self, owner_id, source, targets).await
    }

    async fn replace_notification_targets_batch(
        &self,
        owner_id: UserId,
        replacements: &[(NotificationSourceId, Vec<NotificationTarget>)],
    ) -> Result<(), RepositoryError> {
        D1Repository::replace_notification_targets_batch(self, owner_id, replacements).await
    }

    async fn save_notification_target(
        &self,
        target: &NotificationTarget,
    ) -> Result<(), RepositoryError> {
        D1Repository::save_notification_target(self, target).await
    }

    async fn save_notification_targets(
        &self,
        targets: &[NotificationTarget],
    ) -> Result<(), RepositoryError> {
        D1Repository::save_notification_targets(self, targets).await
    }
}

#[async_trait(?Send)]
impl NotificationDispatchWriter for D1Repository {
    async fn save_notification_dispatch(
        &self,
        dispatch: &NotificationDispatch,
    ) -> Result<(), RepositoryError> {
        D1Repository::save_notification_dispatch(self, dispatch).await
    }
}

#[async_trait(?Send)]
impl AutoCompleteReader for D1Repository {
    async fn list_owners_with_pending_expired_events(
        &self,
        cutoff: LocalDateTime,
    ) -> Result<Vec<UserId>, RepositoryError> {
        D1Repository::list_owners_with_pending_expired_events(self, cutoff).await
    }

    async fn list_owners_with_pending_expired_occurrences(
        &self,
        cutoff: LocalDateTime,
    ) -> Result<Vec<UserId>, RepositoryError> {
        D1Repository::list_owners_with_pending_expired_occurrences(self, cutoff).await
    }
}

fn to_js<T: Serialize>(value: &T) -> Result<JsValue, RepositoryError> {
    value
        .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        .map_err(repository_error)
}

fn repository_error(error: impl std::fmt::Display) -> RepositoryError {
    RepositoryError::new(error.to_string())
}

fn decode_sqlite_bool(column: &'static str, value: i64) -> Result<bool, RepositoryError> {
    match value {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(RepositoryError::new(format!(
            "invalid boolean value in {column}: {value}"
        ))),
    }
}

fn serialize_json_option<T: Serialize>(
    value: &Option<T>,
) -> Result<Option<String>, RepositoryError> {
    value
        .as_ref()
        .map(|item| simd_json::to_string(item).map_err(repository_error))
        .transpose()
}

fn deserialize_json_option<T: DeserializeOwned>(
    value: Option<String>,
) -> Result<Option<T>, RepositoryError> {
    value
        .map(|item| {
            simd_json::from_slice(item.into_bytes().as_mut_slice()).map_err(repository_error)
        })
        .transpose()
}

fn serialize_json<T: Serialize>(value: &T) -> Result<String, RepositoryError> {
    simd_json::to_string(value).map_err(repository_error)
}

fn deserialize_json<T: DeserializeOwned>(value: String) -> Result<T, RepositoryError> {
    simd_json::from_slice(value.into_bytes().as_mut_slice()).map_err(repository_error)
}

fn decode_cancellation_deadline(
    at: Option<LocalDateTime>,
    hours_before: Option<u32>,
    target_month: Option<u8>,
    anchor: Option<u8>,
) -> Result<Option<CancellationDeadline>, RepositoryError> {
    let anchor = anchor.and_then(AnchorKind::from_u8);
    match (at, hours_before, anchor) {
        (Some(at), _, _) => Ok(Some(CancellationDeadline::Absolute(at))),
        (_, Some(hours), Some(AnchorKind::TrialEnd)) => Ok(Some(CancellationDeadline::TrialEnd(
            TrialEndOffset::new(hours).map_err(|e| RepositoryError::new(e.to_string()))?,
        ))),
        (_, Some(hours), _) => {
            // AnchorKind::Renewal or None (backward compat for rows before migration)
            let month = target_month
                .map(cylenclar_domain::Month::new)
                .transpose()
                .map_err(|e| RepositoryError::new(e.to_string()))?;
            Ok(Some(CancellationDeadline::Renewal(
                CancellationDeadlineOffset::with_target_month(hours, month)
                    .map_err(|e| RepositoryError::new(e.to_string()))?,
            )))
        }
        _ => Ok(None),
    }
}

fn decode_contract_record_row(row: ContractRecordRow) -> Result<ContractRecord, RepositoryError> {
    let billing_rule = deserialize_json_option(row.billing_rule)?;
    let renewal_rule = deserialize_json_option(row.renewal_rule)?;
    let schedule_config = deserialize_json(row.schedule_config)?;
    let cancellation_deadline = decode_cancellation_deadline(
        row.cancellation_deadline_at,
        row.cancellation_deadline_hours_before,
        row.cancellation_deadline_target_month,
        row.cancellation_deadline_anchor,
    )?;
    let pricing_schedule: Option<PricingSchedule> = deserialize_json_option(row.pricing_schedule)?;
    Ok(ContractRecord {
        contract: cylenclar_domain::Contract {
            id: row.id,
            owner_id: row.owner_id,
            title: row.title,
            notes: row.notes,
            state: row.state,
            pricing_schedule,
            created_at: row.created_at,
            updated_at: row.updated_at,
        },
        terms: ContractTerms {
            id: row.terms_id,
            contract_id: row.id,
            owner_id: row.terms_owner_id,
            timezone_id: row.timezone_id,
            schedule_config,
            service_start_at: row.service_start_at,
            free_trial_end_at: row.free_trial_end_at,
            first_charge_at: row.first_charge_at,
            billing_rule,
            renewal_rule,
            cancellation_deadline,
            cancellation_scheduled_at: row.cancellation_scheduled_at,
            service_end_at: row.service_end_at,
            version: row.version,
            updated_at: row.terms_updated_at,
        },
    })
}

fn decode_notification_preferences_row(
    row: NotificationPreferencesRow,
) -> Result<NotificationPreferences, RepositoryError> {
    Ok(NotificationPreferences {
        owner_id: row.owner_id,
        ordinary_event_enabled: decode_sqlite_bool(
            "ordinary_event_enabled",
            row.ordinary_event_enabled,
        )?,
        contract_enabled: decode_sqlite_bool("contract_enabled", row.contract_enabled)?,
        updated_at: row.updated_at,
    })
}

fn decode_push_subscription_row(
    row: PushSubscriptionRow,
) -> Result<PushSubscription, RepositoryError> {
    Ok(PushSubscription {
        id: row.id,
        owner_id: row.owner_id,
        endpoint: row.endpoint,
        p256dh: row.p256dh,
        auth: row.auth,
        created_at: row.created_at,
        updated_at: row.updated_at,
    })
}

#[cfg(test)]
mod tests {
    use super::{
        decode_contract_record_row, decode_notification_preferences_row,
        decode_push_subscription_row, serialize_json, serialize_json_option, AnchorKind,
        ContractRecordRow, NotificationPreferencesRow, PushSubscriptionRow,
    };
    use cylenclar_domain::{
        Amount, CancellationDeadline, Contract, ContractBillingAnchorKind, ContractBillingCadence,
        ContractRecord, ContractScheduleConfig, ContractState, ContractTerms, CurrencyCode,
        LocalDate, LocalDateTime, NotificationPreferences, PhaseDuration, PricingPhase,
        PricingSchedule, PushSubscription, RecurrenceAnchorKind, RecurrenceRule, RecurrenceUnit,
        TimezoneId, Title, Trimmed, UtcDateTime,
    };

    #[test]
    fn schedule_config_serializes_for_d1_storage() {
        let actual = serialize_json(&ContractScheduleConfig::Auto {
            auto_schedule: monthly_month_end_schedule(),
        });

        assert_eq!(
            actual,
            Ok(
                "{\"mode\":\"auto\",\"auto_schedule\":{\"cadence\":\"monthly\",\"anchor_kind\":\"month_end\"}}"
                    .to_owned()
            )
        );
    }

    #[test]
    fn decode_contract_record_row_restores_persisted_schedule_config() {
        let row = sample_record_row();
        let expected = Ok(expected_record());

        let actual = decode_contract_record_row(row);

        assert_eq!(actual, expected);
    }

    #[test]
    fn decode_notification_preferences_row_restores_integer_booleans() {
        let row = sample_notification_preferences_row();
        let expected = Ok(expected_notification_preferences());

        let actual = decode_notification_preferences_row(row);

        assert_eq!(actual, expected);
    }

    #[test]
    fn decode_notification_preferences_row_rejects_non_boolean_integer() {
        let mut row = sample_notification_preferences_row();
        row.ordinary_event_enabled = 2;

        let actual = decode_notification_preferences_row(row);

        assert_eq!(
            actual.map(|_| ()),
            Err(cylenclar_application::RepositoryError::new(
                "invalid boolean value in ordinary_event_enabled: 2"
            ))
        );
    }

    #[test]
    fn decode_push_subscription_row_restores_integer_booleans() {
        let row = sample_push_subscription_row();
        let expected = Ok(expected_push_subscription());

        let actual = decode_push_subscription_row(row);

        assert_eq!(actual, expected);
    }

    fn sample_record_row() -> ContractRecordRow {
        let expected = expected_record();
        ContractRecordRow {
            id: expected.contract.id,
            owner_id: expected.contract.owner_id,
            title: expected.contract.title,
            notes: expected.contract.notes,
            state: expected.contract.state,
            pricing_schedule: serialize_json_option(&expected.contract.pricing_schedule).unwrap(),
            created_at: expected.contract.created_at,
            updated_at: expected.contract.updated_at,
            terms_id: expected.terms.id,
            terms_owner_id: expected.terms.owner_id,
            timezone_id: expected.terms.timezone_id,
            schedule_config: serialize_json(&expected.terms.schedule_config).unwrap(),
            service_start_at: expected.terms.service_start_at,
            free_trial_end_at: expected.terms.free_trial_end_at,
            first_charge_at: expected.terms.first_charge_at,
            billing_rule: serialize_json_option(&expected.terms.billing_rule).unwrap(),
            renewal_rule: serialize_json_option(&expected.terms.renewal_rule).unwrap(),
            cancellation_deadline_at: match expected.terms.cancellation_deadline {
                Some(CancellationDeadline::Absolute(at)) => Some(at),
                _ => None,
            },
            cancellation_deadline_hours_before: match expected.terms.cancellation_deadline {
                Some(CancellationDeadline::Renewal(offset)) => Some(offset.hours()),
                Some(CancellationDeadline::TrialEnd(offset)) => Some(offset.hours()),
                _ => None,
            },
            cancellation_deadline_target_month: match expected.terms.cancellation_deadline {
                Some(CancellationDeadline::Renewal(offset)) => {
                    offset.target_month().map(|m| m.number())
                }
                _ => None,
            },
            cancellation_deadline_anchor: match expected.terms.cancellation_deadline {
                Some(CancellationDeadline::TrialEnd(_)) => Some(AnchorKind::TrialEnd as u8),
                Some(CancellationDeadline::Renewal(_)) => Some(AnchorKind::Renewal as u8),
                _ => None,
            },
            cancellation_scheduled_at: expected.terms.cancellation_scheduled_at,
            service_end_at: expected.terms.service_end_at,
            version: expected.terms.version,
            terms_updated_at: expected.terms.updated_at,
        }
    }

    fn sample_notification_preferences_row() -> NotificationPreferencesRow {
        let expected = expected_notification_preferences();
        NotificationPreferencesRow {
            owner_id: expected.owner_id,
            ordinary_event_enabled: 1,
            contract_enabled: 0,
            updated_at: expected.updated_at,
        }
    }

    fn sample_push_subscription_row() -> PushSubscriptionRow {
        let expected = expected_push_subscription();
        PushSubscriptionRow {
            id: expected.id,
            owner_id: expected.owner_id,
            endpoint: expected.endpoint,
            p256dh: expected.p256dh,
            auth: expected.auth,
            created_at: expected.created_at,
            updated_at: expected.updated_at,
        }
    }

    fn expected_record() -> ContractRecord {
        let terms = expected_terms();
        let owner_id = terms.owner_id;
        let contract_id = terms.contract_id;
        ContractRecord {
            contract: Contract {
                id: contract_id,
                owner_id,
                title: Title::parse(
                    Trimmed("Pro plan".to_owned()),
                    cylenclar_domain::EntityKind::Contract,
                )
                .unwrap(),
                notes: None,
                state: ContractState::Active,
                pricing_schedule: Some(
                    PricingSchedule::new(vec![PricingPhase {
                        amount: Amount::parse(Trimmed("980".to_owned())).unwrap(),
                        currency: CurrencyCode::parse(Trimmed("JPY".to_owned()))
                            .unwrap()
                            .unwrap(),
                        duration: PhaseDuration::Ongoing,
                    }])
                    .unwrap(),
                ),
                created_at: UtcDateTime::parse("2026-03-01T00:00:00Z").unwrap(),
                updated_at: UtcDateTime::parse("2026-03-02T00:00:00Z").unwrap(),
            },
            terms,
        }
    }

    fn expected_terms() -> ContractTerms {
        ContractTerms {
            id: "11111111-1111-1111-1111-111111111111".parse().unwrap(),
            contract_id: "22222222-2222-2222-2222-222222222222".parse().unwrap(),
            owner_id: "33333333-3333-3333-3333-333333333333".parse().unwrap(),
            timezone_id: TimezoneId::parse("Asia/Tokyo").unwrap(),
            schedule_config: ContractScheduleConfig::Auto {
                auto_schedule: monthly_month_end_schedule(),
            },
            service_start_at: LocalDate::parse("2026-03-01").unwrap(),
            free_trial_end_at: Some(LocalDate::parse("2026-03-14").unwrap()),
            first_charge_at: Some(LocalDate::parse("2026-03-15").unwrap()),
            billing_rule: Some(
                RecurrenceRule::new_with_anchor_kind(
                    1,
                    RecurrenceUnit::Months,
                    LocalDate::parse("2026-03-31").unwrap(),
                    RecurrenceAnchorKind::MonthEnd,
                )
                .unwrap(),
            ),
            renewal_rule: Some(
                RecurrenceRule::new_with_anchor_kind(
                    1,
                    RecurrenceUnit::Months,
                    LocalDate::parse("2026-02-28").unwrap(),
                    RecurrenceAnchorKind::MonthEnd,
                )
                .unwrap(),
            ),
            cancellation_deadline: Some(CancellationDeadline::Absolute(
                LocalDateTime::parse("2026-03-10T09:00:00").unwrap(),
            )),
            cancellation_scheduled_at: None,
            service_end_at: None,
            version: 3,
            updated_at: UtcDateTime::parse("2026-03-02T00:00:00Z").unwrap(),
        }
    }

    fn expected_notification_preferences() -> NotificationPreferences {
        NotificationPreferences {
            owner_id: "33333333-3333-3333-3333-333333333333".parse().unwrap(),
            ordinary_event_enabled: true,
            contract_enabled: false,
            updated_at: UtcDateTime::parse("2026-03-02T00:00:00Z").unwrap(),
        }
    }

    fn expected_push_subscription() -> PushSubscription {
        PushSubscription {
            id: "44444444-4444-4444-4444-444444444444".parse().unwrap(),
            owner_id: "33333333-3333-3333-3333-333333333333".parse().unwrap(),
            endpoint: "https://example.com/push/1".to_owned(),
            p256dh: "test-p256dh".to_owned(),
            auth: "test-auth".to_owned(),
            created_at: UtcDateTime::parse("2026-03-01T00:00:00Z").unwrap(),
            updated_at: UtcDateTime::parse("2026-03-02T00:00:00Z").unwrap(),
        }
    }

    fn monthly_month_end_schedule() -> cylenclar_domain::ContractAutoSchedule {
        cylenclar_domain::ContractAutoSchedule {
            cadence: ContractBillingCadence::Monthly,
            anchor_kind: ContractBillingAnchorKind::MonthEnd,
        }
    }
}
