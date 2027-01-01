use crate::{
    error::ActionState, ContractOccurrence, ContractOccurrenceId, DomainError, EventId,
    NotificationDispatchId, NotificationTargetId, OrdinaryEvent, PushSubscriptionId, RangeField,
    TimezoneId, UserId, UtcDateTime,
};
use chrono::{Datelike, Duration, Timelike};
use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

const MAX_NOTIFICATION_MINUTES: u32 = 43200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u32")]
pub struct NotificationLeadTime(u32);
impl TryFrom<u32> for NotificationLeadTime {
    type Error = DomainError;
    fn try_from(value: u32) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl NotificationLeadTime {
    pub(crate) const AT_EVENT: Self = Self(0);
    pub(crate) const SIX_HOURS: Self = Self(6 * 60);
    pub(crate) const ONE_DAY: Self = Self(1440);
    pub(crate) const TWO_DAYS: Self = Self(2 * 1440);
    pub(crate) const THREE_DAYS: Self = Self(3 * 1440);
    pub fn new(minutes: u32) -> Result<Self, DomainError> {
        if minutes > MAX_NOTIFICATION_MINUTES {
            return Err(DomainError::InvalidRange {
                field: RangeField::NotificationMinutesBefore,
            });
        }
        Ok(Self(minutes))
    }

    pub fn minutes(self) -> u32 {
        self.0
    }

    pub fn to_duration(self) -> Duration {
        Duration::minutes(i64::from(self.0))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceType {
    OrdinaryEvent,
    ContractOccurrence,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NotificationSourceId {
    OrdinaryEvent(EventId),
    ContractOccurrence(ContractOccurrenceId),
}

impl NotificationSourceId {
    pub fn source_type(&self) -> SourceType {
        match self {
            Self::OrdinaryEvent(_) => SourceType::OrdinaryEvent,
            Self::ContractOccurrence(_) => SourceType::ContractOccurrence,
        }
    }
}

impl fmt::Display for NotificationSourceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OrdinaryEvent(id) => write!(f, "{id}"),
            Self::ContractOccurrence(id) => write!(f, "{id}"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotificationKind {
    OrdinaryEventReminder,
    ContractReminder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotificationStatus {
    Pending,
    Claimed,
    Queued,
    Sent,
    RetryWaiting,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DispatchStatus {
    Pending,
    Sent,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationPreferences {
    pub owner_id: UserId,
    pub ordinary_event_enabled: bool,
    pub contract_enabled: bool,
    pub updated_at: UtcDateTime,
}

impl NotificationPreferences {
    pub fn default_for(owner_id: UserId) -> Self {
        let now = UtcDateTime::now();
        Self {
            owner_id,
            ordinary_event_enabled: true,
            contract_enabled: true,
            updated_at: now,
        }
    }

    pub fn update(
        &mut self,
        ordinary_event_enabled: bool,
        contract_enabled: bool,
        now: UtcDateTime,
    ) {
        self.ordinary_event_enabled = ordinary_event_enabled;
        self.contract_enabled = contract_enabled;
        self.updated_at = now;
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PushSubscription {
    pub id: PushSubscriptionId,
    pub owner_id: UserId,
    pub endpoint: String,
    pub p256dh: String,
    pub auth: String,
    pub created_at: UtcDateTime,
    pub updated_at: UtcDateTime,
}

impl PushSubscription {
    pub fn new(
        owner_id: UserId,
        endpoint: impl Into<String>,
        p256dh: impl Into<String>,
        auth: impl Into<String>,
        now: UtcDateTime,
    ) -> Self {
        Self {
            id: PushSubscriptionId::new(),
            owner_id,
            endpoint: endpoint.into(),
            p256dh: p256dh.into(),
            auth: auth.into(),
            created_at: now,
            updated_at: now,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DedupeKey(String);

impl DedupeKey {
    pub fn for_notification(source: NotificationSourceId, kind: NotificationKind) -> Self {
        let raw = match source {
            NotificationSourceId::OrdinaryEvent(id) => format!("ordinaryevent:{id}:{kind:?}"),
            NotificationSourceId::ContractOccurrence(id) => {
                format!("contractoccurrence:{id}:{kind:?}")
            }
        };
        Self(raw.to_lowercase())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaimToken {
    target_id: NotificationTargetId,
    issued_at: UtcDateTime,
}

impl ClaimToken {
    pub fn new(target_id: NotificationTargetId, issued_at: UtcDateTime) -> Self {
        Self {
            target_id,
            issued_at,
        }
    }

    fn parse_parts(target_id: &str, issued_at: &str) -> Result<Self, String> {
        Ok(Self {
            target_id: target_id
                .parse()
                .map_err(|_| "invalid target id in claim token".to_owned())?,
            issued_at: UtcDateTime::parse(issued_at)
                .map_err(|_| "invalid issued at in claim token".to_owned())?,
        })
    }
}

impl fmt::Display for ClaimToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let issued_at = self.issued_at.as_utc();
        let nanosecond = issued_at.nanosecond();

        write!(
            f,
            "{}@{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
            self.target_id,
            issued_at.year(),
            issued_at.month(),
            issued_at.day(),
            issued_at.hour(),
            issued_at.minute(),
            issued_at.second(),
        )?;

        if nanosecond != 0 {
            let mut width = 9usize;
            let mut value = nanosecond;
            while value.is_multiple_of(10) {
                value /= 10;
                width -= 1;
            }
            write!(f, ".{value:0width$}")?;
        }

        f.write_str("Z")
    }
}

impl FromStr for ClaimToken {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if let Some((target_id, issued_at)) = value.split_once('@') {
            return Self::parse_parts(target_id, issued_at);
        }

        Err("invalid claim token format".to_owned())
    }
}

impl Serialize for ClaimToken {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for ClaimToken {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        struct BorrowedCow<'a>(#[serde(borrow)] std::borrow::Cow<'a, str>);
        let value = BorrowedCow::deserialize(deserializer)?.0;
        Self::from_str(&value).map_err(serde::de::Error::custom)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationTarget {
    pub id: NotificationTargetId,
    pub owner_id: UserId,
    pub source: NotificationSourceId,
    pub notification_kind: NotificationKind,
    pub scheduled_local_at: crate::LocalDateTime,
    pub timezone_id: TimezoneId,
    pub scheduled_utc_at: UtcDateTime,
    pub status: NotificationStatus,
    pub claim_token: Option<ClaimToken>,
    pub claim_until_utc_at: Option<UtcDateTime>,
    pub attempt_count: u32,
    pub dedupe_key: DedupeKey,
    pub last_error: Option<String>,
    pub created_at: UtcDateTime,
    pub updated_at: UtcDateTime,
}

impl NotificationTarget {
    pub fn for_event(
        event: &OrdinaryEvent,
        scheduled_local_at: crate::LocalDateTime,
        now: UtcDateTime,
    ) -> Result<Self, DomainError> {
        let source = NotificationSourceId::OrdinaryEvent(event.id);
        let notification_kind = NotificationKind::OrdinaryEventReminder;
        Ok(Self {
            id: NotificationTargetId::new(),
            owner_id: event.owner_id,
            source,
            notification_kind,
            scheduled_local_at,
            timezone_id: event.timezone_id,
            scheduled_utc_at: scheduled_local_at.to_utc(&event.timezone_id)?,
            status: NotificationStatus::Pending,
            claim_token: None,
            claim_until_utc_at: None,
            attempt_count: 0,
            dedupe_key: DedupeKey::for_notification(source, notification_kind),
            last_error: None,
            created_at: now,
            updated_at: now,
        })
    }

    pub fn for_occurrence(
        occurrence: &ContractOccurrence,
        scheduled_local_at: crate::LocalDateTime,
        now: UtcDateTime,
    ) -> Result<Self, DomainError> {
        let source = NotificationSourceId::ContractOccurrence(occurrence.id);
        let notification_kind = NotificationKind::ContractReminder;
        Ok(Self {
            id: NotificationTargetId::new(),
            owner_id: occurrence.owner_id,
            source,
            notification_kind,
            scheduled_local_at,
            timezone_id: occurrence.timezone_id,
            scheduled_utc_at: scheduled_local_at.to_utc(&occurrence.timezone_id)?,
            status: NotificationStatus::Pending,
            claim_token: None,
            claim_until_utc_at: None,
            attempt_count: 0,
            dedupe_key: DedupeKey::for_notification(source, notification_kind),
            last_error: None,
            created_at: now,
            updated_at: now,
        })
    }

    pub fn claim(
        &mut self,
        claim_token: ClaimToken,
        claim_until_utc_at: UtcDateTime,
        now: UtcDateTime,
    ) -> Result<(), DomainError> {
        self.assert_transition(NotificationStatus::Claimed)?;
        self.status = NotificationStatus::Claimed;
        self.claim_token = Some(claim_token);
        self.claim_until_utc_at = Some(claim_until_utc_at);
        self.updated_at = now;
        Ok(())
    }

    pub fn mark_queued(&mut self, now: UtcDateTime) -> Result<(), DomainError> {
        self.assert_transition(NotificationStatus::Queued)?;
        self.status = NotificationStatus::Queued;
        self.updated_at = now;
        Ok(())
    }

    pub fn mark_sent(&mut self, now: UtcDateTime) -> Result<(), DomainError> {
        self.assert_transition(NotificationStatus::Sent)?;
        self.status = NotificationStatus::Sent;
        self.updated_at = now;
        self.claim_token = None;
        self.claim_until_utc_at = None;
        Ok(())
    }

    pub fn mark_retry_waiting(
        &mut self,
        last_error: impl Into<String>,
        now: UtcDateTime,
    ) -> Result<(), DomainError> {
        self.assert_transition(NotificationStatus::RetryWaiting)?;
        self.status = NotificationStatus::RetryWaiting;
        self.last_error = Some(last_error.into());
        self.attempt_count += 1;
        self.updated_at = now;
        self.claim_token = None;
        self.claim_until_utc_at = None;
        Ok(())
    }

    pub fn mark_failed(
        &mut self,
        last_error: impl Into<String>,
        now: UtcDateTime,
    ) -> Result<(), DomainError> {
        self.assert_transition(NotificationStatus::Failed)?;
        self.status = NotificationStatus::Failed;
        self.last_error = Some(last_error.into());
        self.attempt_count += 1;
        self.updated_at = now;
        self.claim_token = None;
        self.claim_until_utc_at = None;
        Ok(())
    }

    pub fn cancel(&mut self, now: UtcDateTime) -> Result<(), DomainError> {
        self.assert_transition(NotificationStatus::Cancelled)?;
        self.status = NotificationStatus::Cancelled;
        self.updated_at = now;
        self.claim_token = None;
        self.claim_until_utc_at = None;
        Ok(())
    }

    fn assert_transition(&self, next: NotificationStatus) -> Result<(), DomainError> {
        let allowed = match self.status {
            NotificationStatus::Pending => {
                matches!(
                    next,
                    NotificationStatus::Claimed | NotificationStatus::Cancelled
                )
            }
            NotificationStatus::Claimed => matches!(
                next,
                NotificationStatus::Queued
                    | NotificationStatus::Sent
                    | NotificationStatus::RetryWaiting
                    | NotificationStatus::Failed
                    | NotificationStatus::Cancelled
            ),
            NotificationStatus::Queued => matches!(
                next,
                NotificationStatus::Sent
                    | NotificationStatus::Failed
                    | NotificationStatus::Cancelled
            ),
            NotificationStatus::RetryWaiting => {
                matches!(
                    next,
                    NotificationStatus::Claimed | NotificationStatus::Cancelled
                )
            }
            NotificationStatus::Sent
            | NotificationStatus::Failed
            | NotificationStatus::Cancelled => false,
        };
        if allowed {
            Ok(())
        } else {
            Err(DomainError::InvalidActionTransition {
                from: ActionState::Notification(self.status),
                to: ActionState::Notification(next),
            })
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationDispatch {
    pub id: NotificationDispatchId,
    pub notification_target_id: NotificationTargetId,
    pub owner_id: UserId,
    pub push_subscription_id: PushSubscriptionId,
    pub attempt_number: u32,
    pub status: DispatchStatus,
    pub attempted_utc_at: UtcDateTime,
    pub response_code: Option<u16>,
    pub provider_error: Option<String>,
}

impl NotificationDispatch {
    pub fn pending(
        notification_target_id: NotificationTargetId,
        owner_id: UserId,
        push_subscription_id: PushSubscriptionId,
        attempt_number: u32,
        now: UtcDateTime,
    ) -> Self {
        Self {
            id: NotificationDispatchId::new(),
            notification_target_id,
            owner_id,
            push_subscription_id,
            attempt_number,
            status: DispatchStatus::Pending,
            attempted_utc_at: now,
            response_code: None,
            provider_error: None,
        }
    }

    pub fn mark_sent(&mut self, response_code: Option<u16>, now: UtcDateTime) {
        self.status = DispatchStatus::Sent;
        self.response_code = response_code;
        self.attempted_utc_at = now;
        self.provider_error = None;
    }

    pub fn mark_failed(
        &mut self,
        response_code: Option<u16>,
        provider_error: impl Into<String>,
        now: UtcDateTime,
    ) {
        self.status = DispatchStatus::Failed;
        self.response_code = response_code;
        self.attempted_utc_at = now;
        self.provider_error = Some(provider_error.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EventKind, LocalDateTime, TimezoneId};

    const NOTIFY_1_DAY: Option<u32> = Some(1440);

    #[test]
    fn stored_lead_time_cannot_exceed_thirty_days() {
        assert!(simd_json::from_slice::<NotificationLeadTime>(&mut b"43201".to_vec()).is_err());
    }

    #[test]
    fn notification_lead_time_accepts_30_day_maximum() {
        assert!(NotificationLeadTime::new(30 * 24 * 60).is_ok());
    }

    #[test]
    fn notification_lead_time_rejects_above_30_day_maximum() {
        assert_eq!(
            NotificationLeadTime::new(30 * 24 * 60 + 1),
            Err(DomainError::InvalidRange {
                field: RangeField::NotificationMinutesBefore,
            })
        );
    }

    #[test]
    fn notification_lead_time_zero_is_accepted() {
        let lt = NotificationLeadTime::new(0).unwrap();
        assert_eq!(lt.minutes(), 0);
    }

    #[test]
    fn notification_lead_time_to_duration_converts_correctly() {
        let two_days = NotificationLeadTime::new(2 * 24 * 60).unwrap();
        assert_eq!(two_days.to_duration(), Duration::hours(48));
    }

    #[test]
    fn notification_lead_time_to_duration_preserves_sub_hour_precision() {
        // 90 minutes is not a whole-hour multiple — catches integer-division bugs
        // like Duration::hours(self.0 / 60) which would give 60 min instead of 90
        let ninety_minutes = NotificationLeadTime::new(90).unwrap();
        assert_eq!(ninety_minutes.to_duration(), Duration::minutes(90));
    }

    #[test]
    fn event_notification_target_preserves_source_identity() {
        let now = UtcDateTime::parse("2026-03-07T00:00:00Z").unwrap();
        let event = OrdinaryEvent::new(
            UserId::new(),
            "Doctor",
            None,
            EventKind::Appointment,
            LocalDateTime::parse("2026-03-09T09:00:00").unwrap(),
            TimezoneId::parse("Asia/Tokyo").unwrap(),
            NOTIFY_1_DAY,
            now,
        )
        .unwrap();

        let target = NotificationTarget::for_event(
            &event,
            LocalDateTime::parse("2026-03-08T09:00:00").unwrap(),
            now,
        )
        .unwrap();

        assert_eq!(target.source, NotificationSourceId::OrdinaryEvent(event.id));
    }

    #[test]
    fn notification_source_id_display_delegates_to_inner_id() {
        let event_id = crate::EventId::new();
        let source = NotificationSourceId::OrdinaryEvent(event_id);
        assert_eq!(source.to_string(), event_id.to_string());

        let occurrence_id = crate::ContractOccurrenceId::new();
        let source = NotificationSourceId::ContractOccurrence(occurrence_id);
        assert_eq!(source.to_string(), occurrence_id.to_string());
    }

    #[test]
    fn notification_source_id_source_type_returns_correct_variant() {
        let event_source = NotificationSourceId::OrdinaryEvent(crate::EventId::new());
        assert_eq!(event_source.source_type(), SourceType::OrdinaryEvent);

        let occurrence_source =
            NotificationSourceId::ContractOccurrence(crate::ContractOccurrenceId::new());
        assert_eq!(
            occurrence_source.source_type(),
            SourceType::ContractOccurrence
        );
    }

    #[test]
    fn dedupe_key_format_encodes_source_type_and_kind() {
        let event_id = crate::EventId::new();
        let key = DedupeKey::for_notification(
            NotificationSourceId::OrdinaryEvent(event_id),
            NotificationKind::OrdinaryEventReminder,
        );
        assert_eq!(
            key.as_str(),
            format!("ordinaryevent:{event_id}:ordinaryeventreminder")
        );

        let occurrence_id = crate::ContractOccurrenceId::new();
        let key = DedupeKey::for_notification(
            NotificationSourceId::ContractOccurrence(occurrence_id),
            NotificationKind::ContractReminder,
        );
        assert_eq!(
            key.as_str(),
            format!("contractoccurrence:{occurrence_id}:contractreminder")
        );
    }

    fn sample_pending_target() -> NotificationTarget {
        let now = UtcDateTime::parse("2026-03-07T00:00:00Z").unwrap();
        let event = OrdinaryEvent::new(
            UserId::new(),
            "Test",
            None,
            EventKind::Appointment,
            LocalDateTime::parse("2026-03-09T09:00:00").unwrap(),
            TimezoneId::parse("Asia/Tokyo").unwrap(),
            NOTIFY_1_DAY,
            now,
        )
        .unwrap();
        NotificationTarget::for_event(
            &event,
            LocalDateTime::parse("2026-03-08T09:00:00").unwrap(),
            now,
        )
        .unwrap()
    }

    #[test]
    fn pending_target_can_be_claimed() {
        let now = UtcDateTime::parse("2026-03-07T01:00:00Z").unwrap();
        let claim_until = UtcDateTime::parse("2026-03-07T01:05:00Z").unwrap();
        let mut target = sample_pending_target();
        assert!(target
            .claim(ClaimToken::new(target.id, now), claim_until, now)
            .is_ok());
        assert_eq!(target.status, NotificationStatus::Claimed);
    }

    #[test]
    fn pending_target_cannot_be_sent() {
        let now = UtcDateTime::parse("2026-03-07T01:00:00Z").unwrap();
        let mut target = sample_pending_target();
        let result = target.mark_sent(now);
        assert!(result.is_err());
        assert_eq!(target.status, NotificationStatus::Pending);
    }

    #[test]
    fn claimed_target_can_be_sent_or_retried() {
        let now = UtcDateTime::parse("2026-03-07T01:00:00Z").unwrap();
        let claim_until = UtcDateTime::parse("2026-03-07T01:05:00Z").unwrap();

        let mut target = sample_pending_target();
        target
            .claim(ClaimToken::new(target.id, now), claim_until, now)
            .unwrap();
        assert!(target.mark_sent(now).is_ok());

        let mut target = sample_pending_target();
        target
            .claim(ClaimToken::new(target.id, now), claim_until, now)
            .unwrap();
        assert!(target.mark_retry_waiting("err", now).is_ok());

        let mut target = sample_pending_target();
        target
            .claim(ClaimToken::new(target.id, now), claim_until, now)
            .unwrap();
        assert!(target.mark_failed("err", now).is_ok());
    }

    #[test]
    fn terminal_states_reject_all_transitions() {
        let now = UtcDateTime::parse("2026-03-07T01:00:00Z").unwrap();
        let claim_until = UtcDateTime::parse("2026-03-07T01:05:00Z").unwrap();

        // Sent is terminal
        let mut target = sample_pending_target();
        target
            .claim(ClaimToken::new(target.id, now), claim_until, now)
            .unwrap();
        target.mark_sent(now).unwrap();
        assert!(target
            .claim(ClaimToken::new(target.id, now), claim_until, now)
            .is_err());
        assert!(target.cancel(now).is_err());

        // Failed is terminal
        let mut target = sample_pending_target();
        target
            .claim(ClaimToken::new(target.id, now), claim_until, now)
            .unwrap();
        target.mark_failed("err", now).unwrap();
        assert!(target
            .claim(ClaimToken::new(target.id, now), claim_until, now)
            .is_err());

        // Cancelled is terminal
        let mut target = sample_pending_target();
        target.cancel(now).unwrap();
        assert!(target
            .claim(ClaimToken::new(target.id, now), claim_until, now)
            .is_err());
    }

    #[test]
    fn retry_waiting_can_be_reclaimed() {
        let now = UtcDateTime::parse("2026-03-07T01:00:00Z").unwrap();
        let claim_until = UtcDateTime::parse("2026-03-07T01:05:00Z").unwrap();
        let mut target = sample_pending_target();
        target
            .claim(ClaimToken::new(target.id, now), claim_until, now)
            .unwrap();
        target.mark_retry_waiting("err", now).unwrap();
        assert!(target
            .claim(ClaimToken::new(target.id, now), claim_until, now)
            .is_ok());
        assert_eq!(target.status, NotificationStatus::Claimed);
    }

    #[test]
    fn dedupe_key_differs_across_source_types() {
        let event_id = crate::EventId::new();
        let key_event = DedupeKey::for_notification(
            NotificationSourceId::OrdinaryEvent(event_id),
            NotificationKind::OrdinaryEventReminder,
        );
        let key_occurrence = DedupeKey::for_notification(
            NotificationSourceId::ContractOccurrence(crate::ContractOccurrenceId::new()),
            NotificationKind::ContractReminder,
        );
        assert_ne!(key_event, key_occurrence);
    }

    #[test]
    fn claim_token_round_trips_through_string_format() {
        let now = UtcDateTime::parse("2026-03-07T01:00:00Z").unwrap();
        let token = ClaimToken::new(NotificationTargetId::new(), now);

        let actual = format!("{token}").parse::<ClaimToken>();

        assert_eq!(actual, Ok(token));
    }

    #[test]
    fn claim_token_round_trips_with_fractional_seconds_without_allocating_rfc3339_string() {
        let now = UtcDateTime::parse("2026-03-07T01:00:00.123400Z").unwrap();
        let token = ClaimToken::new(NotificationTargetId::new(), now);

        let actual = format!("{token}").parse::<ClaimToken>();

        assert_eq!(actual, Ok(token));
    }
}
