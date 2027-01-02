mod contracts;
mod notices_store;
use async_trait::async_trait;
use cylenclar_application::{
    notices::{Lease, Notice, NoticeStore},
    wire, *,
};
use cylenclar_domain::{
    billing::Mode,
    subscription::{ContractRecord, State, Stored},
    *,
};
use serde::{de::DeserializeOwned, Serialize};
use serde_json::{json, Value};
use worker::{d1::serde_wasm_bindgen, wasm_bindgen::JsValue, D1Database};
pub struct D1Repository {
    database: D1Database,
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

// Both the scheduler and the queue consumer must respect live leases and retry delays.
const DUE_EVENT: &str = "source_type='ordinary_event' AND scheduled_utc_at <= ?1
 AND (status='pending' OR (status='retry_waiting' AND unixepoch(updated_at)+60<=unixepoch(?1))
 OR (status='claimed' AND julianday(claim_until_utc_at)<=julianday(?1)))";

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
        reminders: &[NotificationTarget],
    ) -> Result<(), RepositoryError> {
        let settings = self.prepare_statement(
            "INSERT INTO notification_preferences (owner_id, ordinary_event_enabled, contract_enabled, updated_at)
             VALUES (?, ?, ?, ?)
             ON CONFLICT(owner_id) DO UPDATE SET
                ordinary_event_enabled = excluded.ordinary_event_enabled,
                contract_enabled_since = CASE WHEN notification_preferences.contract_enabled=0 AND excluded.contract_enabled=1 THEN unixepoch(excluded.updated_at) ELSE notification_preferences.contract_enabled_since END,
                contract_enabled = excluded.contract_enabled,
                updated_at = excluded.updated_at",
            &[
                to_js(&preferences.owner_id)?,
                to_js(&preferences.ordinary_event_enabled)?,
                to_js(&preferences.contract_enabled)?,
                to_js(&preferences.updated_at)?,
            ],
        )?;
        let mut batch = vec![settings];
        if preferences.ordinary_event_enabled {
            for reminder in reminders {
                batch.push(self.insert_event_reminder(reminder)?);
            }
        } else {
            batch.push(self.prepare_statement(
                "DELETE FROM notification_targets WHERE owner_id = ? AND source_type = 'ordinary_event'
                 AND status NOT IN ('sent', 'failed')",
                &[to_js(&preferences.owner_id)?],
            )?);
        }
        self.database.batch(batch).await.map_err(repository_error)?;
        Ok(())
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
        for target in &targets {
            stmts.push(self.insert_event_reminder(target)?);
        }
        self.database.batch(stmts).await.map_err(repository_error)?;
        Ok(())
    }

    fn insert_event_reminder(
        &self,
        target: &NotificationTarget,
    ) -> Result<worker::d1::D1PreparedStatement, RepositoryError> {
        self.prepare_statement(
            "INSERT INTO notification_targets
                (id, owner_id, source_type, source_id, notification_kind, scheduled_local_at,
                 timezone_id, scheduled_utc_at, status, attempt_count, dedupe_key, created_at, updated_at)
             SELECT ?1, ?2, 'ordinary_event', ?3, ?4, ?5, ?6, ?7, 'pending', 0, ?8, ?9, ?9
             FROM ordinary_events e
             LEFT JOIN notification_preferences p ON p.owner_id=e.owner_id
             WHERE e.id=?3 AND e.owner_id=?2 AND e.action_state='pending'
               AND e.notification_minutes_before IS NOT NULL AND COALESCE(p.ordinary_event_enabled,1)=1
             ON CONFLICT(dedupe_key) DO NOTHING",
            &[
                to_js(&target.id)?,
                to_js(&target.owner_id)?,
                to_js(&target.source.to_string())?,
                to_js(&target.notification_kind)?,
                to_js(&target.scheduled_local_at)?,
                to_js(&target.timezone_id)?,
                to_js(&target.scheduled_utc_at)?,
                to_js(&target.dedupe_key)?,
                to_js(&target.created_at)?,
            ],
        )
    }

    async fn list_due_event_jobs(
        &self,
        due_before: UtcDateTime,
        limit: usize,
    ) -> Result<Vec<NotificationJob>, RepositoryError> {
        self.query_many(
            &format!(
                "SELECT id AS target_id FROM notification_targets
                      WHERE {DUE_EVENT} ORDER BY scheduled_utc_at, id LIMIT ?2"
            ),
            &[to_js(&due_before)?, to_js(&(limit as u32))?],
        )
        .await
    }

    async fn claim_event_target(
        &self,
        id: NotificationTargetId,
        token: &ClaimToken,
        now: UtcDateTime,
        until: UtcDateTime,
    ) -> Result<Option<NotificationTarget>, RepositoryError> {
        let row = self
            .query_first::<NotificationTargetRow>(
                &format!(
                    "UPDATE notification_targets
                      SET status='claimed', claim_token=?2, claim_until_utc_at=?3, updated_at=?1
                      WHERE id=?4 AND {DUE_EVENT} RETURNING *"
                ),
                &[to_js(&now)?, to_js(token)?, to_js(&until)?, to_js(&id)?],
            )
            .await?;
        row.map(decode_notification_target_row).transpose()
    }

    async fn finish_event_target(
        &self,
        target: &NotificationTarget,
        token: &ClaimToken,
    ) -> Result<(), RepositoryError> {
        self.run_statement(
            "UPDATE notification_targets
             SET status=?, attempt_count=?, last_error=?, updated_at=?,
                 claim_token=NULL, claim_until_utc_at=NULL
             WHERE id=? AND source_type='ordinary_event' AND status='claimed' AND claim_token=?",
            &[
                to_js(&target.status)?,
                to_js(&target.attempt_count)?,
                to_js(&target.last_error)?,
                to_js(&target.updated_at)?,
                to_js(&target.id)?,
                to_js(token)?,
            ],
        )
        .await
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

    async fn events_missing_reminders(
        &self,
        owner_id: UserId,
    ) -> Result<Vec<OrdinaryEvent>, RepositoryError> {
        self.query_many(
            "SELECT e.* FROM ordinary_events e
             WHERE e.owner_id=? AND e.action_state='pending' AND e.notification_minutes_before IS NOT NULL
               AND NOT EXISTS (
                   SELECT 1 FROM notification_targets n
                   WHERE n.owner_id=e.owner_id AND n.source_type='ordinary_event' AND n.source_id=e.id
               )",
            &[to_js(&owner_id)?],
        )
        .await
    }

    async fn list_all_events(
        &self,
        owner_id: UserId,
    ) -> Result<Vec<OrdinaryEvent>, RepositoryError> {
        D1Repository::list_all_events(self, owner_id).await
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
        reminders: &[NotificationTarget],
    ) -> Result<(), RepositoryError> {
        D1Repository::save_notification_preferences(self, preferences, reminders).await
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
    async fn list_due_event_jobs(
        &self,
        due_before: UtcDateTime,
        limit: usize,
    ) -> Result<Vec<NotificationJob>, RepositoryError> {
        D1Repository::list_due_event_jobs(self, due_before, limit).await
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

    async fn claim_event_target(
        &self,
        id: NotificationTargetId,
        token: &ClaimToken,
        now: UtcDateTime,
        until: UtcDateTime,
    ) -> Result<Option<NotificationTarget>, RepositoryError> {
        D1Repository::claim_event_target(self, id, token, now, until).await
    }
    async fn finish_event_target(
        &self,
        target: &NotificationTarget,
        token: &ClaimToken,
    ) -> Result<(), RepositoryError> {
        D1Repository::finish_event_target(self, target, token).await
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
    use super::*;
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
}
