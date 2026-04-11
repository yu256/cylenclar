use crate::{
    error::ActionState,
    notification::NotificationLeadTime,
    text::{SanitizedText, Title, Trimmed},
    DomainError, EventId, LocalDateTime, NotificationPreferences, NotificationTarget, TimezoneId,
    UserId, UtcDateTime,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    Meeting,
    Appointment,
    Reminder,
    Deadline,
    Anniversary,
    Travel,
    General,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventActionState {
    Pending,
    Completed,
}

impl EventActionState {
    pub fn is_pending(self) -> bool {
        matches!(self, Self::Pending)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrdinaryEvent {
    pub id: EventId,
    pub owner_id: UserId,
    pub title: Title,
    pub description: Option<SanitizedText>,
    pub event_kind: EventKind,
    pub local_at: LocalDateTime,
    pub timezone_id: TimezoneId,
    pub notification_minutes_before: Option<NotificationLeadTime>,
    pub action_state: EventActionState,
    pub created_at: UtcDateTime,
    pub updated_at: UtcDateTime,
}

impl OrdinaryEvent {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        owner_id: UserId,
        title: impl Into<String>,
        description: Option<String>,
        event_kind: EventKind,
        local_at: LocalDateTime,
        timezone_id: TimezoneId,
        notification_minutes_before: Option<u32>,
        now: UtcDateTime,
    ) -> Result<Self, DomainError> {
        let notification_minutes_before = notification_minutes_before
            .map(NotificationLeadTime::new)
            .transpose()?;
        Ok(Self {
            id: EventId::new(),
            owner_id,
            title: Title::parse(Trimmed(title.into()), crate::EntityKind::OrdinaryEvent)?,
            description: description.map(Trimmed).and_then(SanitizedText::parse),
            event_kind,
            local_at,
            timezone_id,
            notification_minutes_before,
            action_state: EventActionState::Pending,
            created_at: now,
            updated_at: now,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        title: impl Into<String>,
        description: Option<String>,
        event_kind: EventKind,
        local_at: LocalDateTime,
        timezone_id: TimezoneId,
        notification_minutes_before: Option<u32>,
        now: UtcDateTime,
    ) -> Result<(), DomainError> {
        let notification_minutes_before = notification_minutes_before
            .map(NotificationLeadTime::new)
            .transpose()?;
        self.title = Title::parse(Trimmed(title.into()), crate::EntityKind::OrdinaryEvent)?;
        self.description = description.map(Trimmed).and_then(SanitizedText::parse);
        self.event_kind = event_kind;
        self.local_at = local_at;
        self.timezone_id = timezone_id;
        self.notification_minutes_before = notification_minutes_before;
        self.updated_at = now;
        Ok(())
    }

    pub fn completed_state(&self) -> EventActionState {
        EventActionState::Completed
    }

    /// Marks a past pending event as completed.
    /// Returns `true` if the state was changed, `false` if skipped (not pending or not yet past).
    pub fn auto_complete(&mut self, now: UtcDateTime) -> Result<bool, DomainError> {
        if self.action_state != EventActionState::Pending {
            return Ok(false);
        }
        let event_utc = self.local_at.to_utc(&self.timezone_id)?;
        if event_utc >= now {
            return Ok(false);
        }
        self.set_action_state(self.completed_state(), now)?;
        Ok(true)
    }

    pub fn set_action_state(
        &mut self,
        action_state: EventActionState,
        now: UtcDateTime,
    ) -> Result<(), DomainError> {
        let is_valid = match self.action_state {
            EventActionState::Pending => true,
            EventActionState::Completed => {
                matches!(action_state, EventActionState::Pending)
            }
        };
        if !is_valid {
            return Err(DomainError::InvalidActionTransition {
                from: ActionState::Event(self.action_state),
                to: ActionState::Event(action_state),
            });
        }
        self.action_state = action_state;
        self.updated_at = now;
        Ok(())
    }

    pub fn notification_target(
        &self,
        preferences: &NotificationPreferences,
        now: UtcDateTime,
    ) -> Result<Option<NotificationTarget>, DomainError> {
        if !self.action_state.is_pending() {
            return Ok(None);
        }
        if !preferences.ordinary_event_enabled {
            return Ok(None);
        }
        let Some(lead_time) = self.notification_minutes_before else {
            return Ok(None);
        };

        let scheduled_local_at = self.local_at.checked_sub(lead_time.to_duration())?;
        NotificationTarget::for_event(self, scheduled_local_at, now).map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{NotificationPreferences, RangeField, TimezoneId};

    const NOTIFY_1_DAY: Option<u32> = Some(1440);
    const NOTIFY_3_DAYS: Option<u32> = Some(3 * 1440);
    const NOTIFY_OFF: Option<u32> = None;

    fn sample_event(now: UtcDateTime) -> OrdinaryEvent {
        OrdinaryEvent::new(
            UserId::new(),
            "Test",
            None,
            EventKind::General,
            LocalDateTime::parse("2026-03-10T09:00:00").unwrap(),
            TimezoneId::parse("Asia/Tokyo").unwrap(),
            NOTIFY_1_DAY,
            now,
        )
        .unwrap()
    }

    #[test]
    fn event_action_state_pending_is_pending() {
        assert!(EventActionState::Pending.is_pending());
    }

    #[test]
    fn event_action_state_completed_is_not_pending() {
        assert!(!EventActionState::Completed.is_pending());
    }

    #[test]
    fn pending_event_accepts_completed_state() {
        let now = UtcDateTime::parse("2026-03-07T00:00:00Z").unwrap();
        let mut event = sample_event(now);
        assert!(event
            .set_action_state(EventActionState::Completed, now)
            .is_ok());
        assert_eq!(event.action_state, EventActionState::Completed);
    }

    #[test]
    fn completed_event_can_revert_to_pending() {
        let now = UtcDateTime::parse("2026-03-07T00:00:00Z").unwrap();
        let mut event = sample_event(now);
        event
            .set_action_state(EventActionState::Completed, now)
            .unwrap();
        assert!(event
            .set_action_state(EventActionState::Pending, now)
            .is_ok());
        assert_eq!(event.action_state, EventActionState::Pending);
    }

    #[test]
    fn completed_event_rejects_completed_again() {
        let now = UtcDateTime::parse("2026-03-07T00:00:00Z").unwrap();
        let mut event = sample_event(now);
        event
            .set_action_state(EventActionState::Completed, now)
            .unwrap();
        let result = event.set_action_state(EventActionState::Completed, now);
        assert_eq!(
            result,
            Err(DomainError::InvalidActionTransition {
                from: ActionState::Event(EventActionState::Completed),
                to: ActionState::Event(EventActionState::Completed),
            })
        );
    }

    #[test]
    fn event_notification_target_uses_1_day_offset() {
        let now = UtcDateTime::parse("2026-03-07T00:00:00Z").unwrap();
        let event = OrdinaryEvent::new(
            UserId::new(),
            "Tax deadline",
            None,
            EventKind::Deadline,
            LocalDateTime::parse("2026-03-10T09:00:00").unwrap(),
            TimezoneId::parse("Asia/Tokyo").unwrap(),
            NOTIFY_1_DAY,
            now,
        )
        .unwrap();

        let target = event
            .notification_target(&NotificationPreferences::default_for(UserId::new()), now)
            .unwrap()
            .unwrap();

        assert_eq!(
            target.scheduled_local_at,
            LocalDateTime::parse("2026-03-09T09:00:00").unwrap()
        );
    }

    #[test]
    fn event_notification_target_uses_3_day_offset() {
        let now = UtcDateTime::parse("2026-03-07T00:00:00Z").unwrap();
        let event = OrdinaryEvent::new(
            UserId::new(),
            "Important",
            None,
            EventKind::Deadline,
            LocalDateTime::parse("2026-03-10T09:00:00").unwrap(),
            TimezoneId::parse("Asia/Tokyo").unwrap(),
            NOTIFY_3_DAYS,
            now,
        )
        .unwrap();

        let target = event
            .notification_target(&NotificationPreferences::default_for(event.owner_id), now)
            .unwrap()
            .unwrap();

        assert_eq!(
            target.scheduled_local_at,
            LocalDateTime::parse("2026-03-07T09:00:00").unwrap()
        );
    }

    #[test]
    fn event_notification_target_at_event_time_when_lead_time_is_zero() {
        let now = UtcDateTime::parse("2026-03-07T00:00:00Z").unwrap();
        let event = OrdinaryEvent::new(
            UserId::new(),
            "Standup",
            None,
            EventKind::Meeting,
            LocalDateTime::parse("2026-03-10T09:00:00").unwrap(),
            TimezoneId::parse("Asia/Tokyo").unwrap(),
            Some(0),
            now,
        )
        .unwrap();

        let target = event
            .notification_target(&NotificationPreferences::default_for(event.owner_id), now)
            .unwrap()
            .unwrap();

        assert_eq!(target.scheduled_local_at, event.local_at);
    }

    #[test]
    fn event_notification_target_returns_none_when_notification_is_off() {
        let now = UtcDateTime::parse("2026-03-07T00:00:00Z").unwrap();
        let event = OrdinaryEvent::new(
            UserId::new(),
            "Silent",
            None,
            EventKind::General,
            LocalDateTime::parse("2026-03-10T09:00:00").unwrap(),
            TimezoneId::parse("Asia/Tokyo").unwrap(),
            NOTIFY_OFF,
            now,
        )
        .unwrap();

        let result = event
            .notification_target(&NotificationPreferences::default_for(event.owner_id), now)
            .unwrap();
        assert!(result.is_none());
    }

    #[test]
    fn event_notification_target_returns_none_when_preference_disabled() {
        let now = UtcDateTime::parse("2026-03-07T00:00:00Z").unwrap();
        let event = sample_event(now);
        let mut prefs = NotificationPreferences::default_for(event.owner_id);
        prefs.ordinary_event_enabled = false;

        let result = event.notification_target(&prefs, now).unwrap();
        assert!(result.is_none());
    }

    #[test]
    fn event_notification_target_returns_none_when_completed() {
        let now = UtcDateTime::parse("2026-03-07T00:00:00Z").unwrap();
        let mut event = sample_event(now);
        event
            .set_action_state(EventActionState::Completed, now)
            .unwrap();

        let result = event
            .notification_target(&NotificationPreferences::default_for(event.owner_id), now)
            .unwrap();
        assert!(result.is_none());
    }

    #[test]
    fn event_completed_state_is_completed() {
        let now = UtcDateTime::parse("2026-03-07T00:00:00Z").unwrap();
        let event = sample_event(now);

        assert_eq!(event.completed_state(), EventActionState::Completed);
    }

    #[test]
    fn auto_complete_marks_past_pending_event_as_completed() {
        // Event at 2026-03-10T09:00 JST = 2026-03-10T00:00 UTC
        let created = UtcDateTime::parse("2026-03-07T00:00:00Z").unwrap();
        let mut event = sample_event(created);
        let now = UtcDateTime::parse("2026-03-11T00:00:00Z").unwrap();

        assert!(event.auto_complete(now).unwrap());
        assert_eq!(event.action_state, EventActionState::Completed);
    }

    #[test]
    fn auto_complete_skips_future_event() {
        let created = UtcDateTime::parse("2026-03-07T00:00:00Z").unwrap();
        let mut event = sample_event(created);
        // Before event time (2026-03-10T00:00 UTC)
        let now = UtcDateTime::parse("2026-03-09T00:00:00Z").unwrap();

        assert!(!event.auto_complete(now).unwrap());
        assert_eq!(event.action_state, EventActionState::Pending);
    }

    #[test]
    fn auto_complete_skips_already_completed_event() {
        let created = UtcDateTime::parse("2026-03-07T00:00:00Z").unwrap();
        let mut event = sample_event(created);
        event
            .set_action_state(EventActionState::Completed, created)
            .unwrap();
        let now = UtcDateTime::parse("2026-03-11T00:00:00Z").unwrap();

        assert!(!event.auto_complete(now).unwrap());
    }

    #[test]
    fn notification_exceeding_30_day_max_is_rejected() {
        let now = UtcDateTime::parse("2026-03-07T00:00:00Z").unwrap();
        let result = OrdinaryEvent::new(
            UserId::new(),
            "Test",
            None,
            EventKind::General,
            LocalDateTime::parse("2026-03-10T09:00:00").unwrap(),
            TimezoneId::parse("Asia/Tokyo").unwrap(),
            Some(30 * 24 * 60 + 1),
            now,
        );
        assert_eq!(
            result,
            Err(DomainError::InvalidRange {
                field: RangeField::NotificationMinutesBefore,
            })
        );
    }
}
