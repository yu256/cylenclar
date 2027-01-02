use crate::{
    calendar::Window,
    notices::{Lease, Notice, NoticeStore},
    *,
};
use async_trait::async_trait;
use cylenclar_domain::{subscription::ContractRecord, *};
use serde_json::json;
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
};

#[derive(Clone, Copy)]
struct FixedClock {
    now: UtcDateTime,
}

impl Clock for FixedClock {
    fn now(&self) -> UtcDateTime {
        self.now
    }
}

#[derive(Default)]
#[expect(
    clippy::disallowed_types,
    reason = "Single-threaded test doubles record writes through shared port references"
)]
struct MemoryRepository {
    notice: RefCell<Option<Lease>>,
    allowed: RefCell<std::collections::VecDeque<bool>>,
    notice_status: RefCell<Option<NotificationStatus>>,
    events: RefCell<HashMap<EventId, OrdinaryEvent>>,
    contracts: RefCell<HashMap<ContractId, ContractRecord>>,
    preferences: RefCell<HashMap<UserId, NotificationPreferences>>,
    subscriptions: RefCell<HashMap<PushSubscriptionId, PushSubscription>>,
    targets: RefCell<HashMap<NotificationTargetId, NotificationTarget>>,
    dispatches: RefCell<HashMap<NotificationDispatchId, NotificationDispatch>>,
}

impl MemoryRepository {
    fn notification_target_count(&self) -> usize {
        self.targets.borrow().len()
    }

    fn notification_target_count_for_source(&self, source: NotificationSourceId) -> usize {
        self.targets
            .borrow()
            .values()
            .filter(|target| target.source == source)
            .count()
    }

    fn notification_target(&self, target_id: NotificationTargetId) -> Option<NotificationTarget> {
        self.targets.borrow().get(&target_id).cloned()
    }

    fn push_subscription(&self, subscription_id: PushSubscriptionId) -> Option<PushSubscription> {
        self.subscriptions.borrow().get(&subscription_id).cloned()
    }
}

#[async_trait(?Send)]
impl EventWriter for MemoryRepository {
    async fn save_event(&self, event: &OrdinaryEvent) -> Result<(), RepositoryError> {
        self.events.borrow_mut().insert(event.id, event.clone());
        Ok(())
    }

    async fn delete_event(
        &self,
        owner_id: UserId,
        event_id: EventId,
    ) -> Result<(), RepositoryError> {
        let should_remove = self
            .events
            .borrow()
            .get(&event_id)
            .map(|event| event.owner_id == owner_id)
            .unwrap_or(false);
        if should_remove {
            self.events.borrow_mut().remove(&event_id);
        }
        Ok(())
    }
}

#[async_trait(?Send)]
impl EventReader for MemoryRepository {
    async fn get_event(
        &self,
        owner_id: UserId,
        event_id: EventId,
    ) -> Result<Option<OrdinaryEvent>, RepositoryError> {
        Ok(self
            .events
            .borrow()
            .get(&event_id)
            .filter(|event| event.owner_id == owner_id)
            .cloned())
    }

    async fn list_events_in_range(
        &self,
        owner_id: UserId,
        from: LocalDateTime,
        to: LocalDateTime,
    ) -> Result<Vec<OrdinaryEvent>, RepositoryError> {
        let mut events = self
            .events
            .borrow()
            .values()
            .filter(|event| {
                event.owner_id == owner_id && event.local_at >= from && event.local_at <= to
            })
            .cloned()
            .collect::<Vec<_>>();
        events.sort_by_key(|event| event.local_at);
        Ok(events)
    }

    async fn events_missing_reminders(
        &self,
        owner_id: UserId,
    ) -> Result<Vec<OrdinaryEvent>, RepositoryError> {
        let mut events = self.list_all_events(owner_id).await?;
        events.retain(|event| {
            self.notification_target_count_for_source(NotificationSourceId::OrdinaryEvent(event.id))
                == 0
        });
        Ok(events)
    }

    async fn list_all_events(
        &self,
        owner_id: UserId,
    ) -> Result<Vec<OrdinaryEvent>, RepositoryError> {
        Ok(self
            .events
            .borrow()
            .values()
            .filter(|event| event.owner_id == owner_id)
            .cloned()
            .collect())
    }
}

#[async_trait(?Send)]
impl NotificationPreferencesReader for MemoryRepository {
    async fn get_notification_preferences(
        &self,
        owner_id: UserId,
    ) -> Result<Option<NotificationPreferences>, RepositoryError> {
        Ok(self.preferences.borrow().get(&owner_id).cloned())
    }
}

#[async_trait(?Send)]
impl NotificationPreferencesWriter for MemoryRepository {
    async fn save_notification_preferences(
        &self,
        preferences: &NotificationPreferences,
        reminders: &[NotificationTarget],
    ) -> Result<(), RepositoryError> {
        let mut targets = self.targets.borrow_mut();
        if preferences.ordinary_event_enabled {
            targets.extend(reminders.iter().map(|t| (t.id, t.clone())));
        } else {
            targets.retain(|_, t| {
                t.owner_id != preferences.owner_id
                    || !matches!(t.source, NotificationSourceId::OrdinaryEvent(_))
                    || matches!(
                        t.status,
                        NotificationStatus::Sent | NotificationStatus::Failed
                    )
            });
        }
        self.preferences
            .borrow_mut()
            .insert(preferences.owner_id, preferences.clone());
        Ok(())
    }
}

#[async_trait(?Send)]
impl PushSubscriptionReader for MemoryRepository {
    async fn list_push_subscriptions(
        &self,
        owner_id: UserId,
    ) -> Result<Vec<PushSubscription>, RepositoryError> {
        Ok(self
            .subscriptions
            .borrow()
            .values()
            .filter(|subscription| subscription.owner_id == owner_id)
            .cloned()
            .collect())
    }
}

#[async_trait(?Send)]
impl PushSubscriptionWriter for MemoryRepository {
    async fn save_push_subscription(
        &self,
        subscription: &PushSubscription,
    ) -> Result<(), RepositoryError> {
        self.subscriptions
            .borrow_mut()
            .insert(subscription.id, subscription.clone());
        Ok(())
    }

    async fn delete_push_subscription(
        &self,
        owner_id: UserId,
        subscription_id: PushSubscriptionId,
    ) -> Result<bool, RepositoryError> {
        let mut subs = self.subscriptions.borrow_mut();
        if let Some(subscription) = subs.get(&subscription_id) {
            if subscription.owner_id == owner_id {
                subs.remove(&subscription_id);
                return Ok(true);
            }
        }
        Ok(false)
    }
}

fn event_due(t: &NotificationTarget, now: UtcDateTime) -> bool {
    t.scheduled_utc_at <= now
        && match t.status {
            NotificationStatus::Pending => true,
            NotificationStatus::RetryWaiting => {
                t.updated_at.as_utc() + chrono::Duration::minutes(1) <= now.as_utc()
            }
            NotificationStatus::Claimed => t.claim_until_utc_at.is_some_and(|end| end <= now),
            _ => false,
        }
}

#[async_trait(?Send)]
impl NotificationTargetReader for MemoryRepository {
    async fn list_due_event_jobs(
        &self,
        due_before: UtcDateTime,
        limit: usize,
    ) -> Result<Vec<NotificationJob>, RepositoryError> {
        let mut targets = self
            .targets
            .borrow()
            .values()
            .filter(|target| event_due(target, due_before))
            .cloned()
            .collect::<Vec<_>>();
        targets.sort_by_key(|target| target.scheduled_utc_at);
        targets.truncate(limit);
        Ok(targets
            .into_iter()
            .map(|t| NotificationJob { target_id: t.id })
            .collect())
    }
}

#[async_trait(?Send)]
impl NotificationTargetWriter for MemoryRepository {
    async fn replace_notification_targets(
        &self,
        owner_id: UserId,
        source: NotificationSourceId,
        targets: Vec<NotificationTarget>,
    ) -> Result<(), RepositoryError> {
        self.targets
            .borrow_mut()
            .retain(|_, target| !(target.owner_id == owner_id && target.source == source));
        for target in targets {
            self.targets.borrow_mut().insert(target.id, target);
        }
        Ok(())
    }

    async fn claim_event_target(
        &self,
        id: NotificationTargetId,
        token: &ClaimToken,
        now: UtcDateTime,
        until: UtcDateTime,
    ) -> Result<Option<NotificationTarget>, RepositoryError> {
        let mut targets = self.targets.borrow_mut();
        let Some(target) = targets.get_mut(&id).filter(|t| event_due(t, now)) else {
            return Ok(None);
        };
        target.claim(token.clone(), until, now).unwrap();
        Ok(Some(target.clone()))
    }
    async fn finish_event_target(
        &self,
        target: &NotificationTarget,
        token: &ClaimToken,
    ) -> Result<(), RepositoryError> {
        if let Some(current) = self
            .targets
            .borrow_mut()
            .get_mut(&target.id)
            .filter(|t| t.claim_token.as_ref() == Some(token))
        {
            *current = target.clone();
        }
        Ok(())
    }
}

#[async_trait(?Send)]
impl NotificationDispatchWriter for MemoryRepository {
    async fn save_notification_dispatch(
        &self,
        dispatch: &NotificationDispatch,
    ) -> Result<(), RepositoryError> {
        self.dispatches
            .borrow_mut()
            .insert(dispatch.id, dispatch.clone());
        Ok(())
    }
}

#[async_trait(?Send)]
impl AutoCompleteReader for MemoryRepository {
    async fn list_owners_with_pending_expired_events(
        &self,
        cutoff: LocalDateTime,
    ) -> Result<Vec<UserId>, RepositoryError> {
        let owners: Vec<UserId> = self
            .events
            .borrow()
            .values()
            .filter(|e| e.action_state == EventActionState::Pending && e.local_at < cutoff)
            .map(|e| e.owner_id)
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        Ok(owners)
    }
}

struct SuccessfulSender;

#[async_trait(?Send)]
impl PushSender for SuccessfulSender {
    async fn send(
        &self,
        _subscription: &PushSubscription,
        _message: &crate::NotificationMessage,
    ) -> Result<Option<u16>, String> {
        Ok(Some(201))
    }
}

#[expect(
    clippy::disallowed_types,
    reason = "Single-threaded test doubles record writes through shared port references"
)]
struct CapturingSender {
    messages: RefCell<Vec<crate::NotificationMessage>>,
}

impl CapturingSender {
    fn new() -> Self {
        Self {
            messages: Default::default(),
        }
    }

    fn captured_messages(&self) -> Vec<crate::NotificationMessage> {
        self.messages.borrow().clone()
    }
}

#[async_trait(?Send)]
impl PushSender for CapturingSender {
    async fn send(
        &self,
        _subscription: &PushSubscription,
        message: &crate::NotificationMessage,
    ) -> Result<Option<u16>, String> {
        self.messages.borrow_mut().push(message.clone());
        Ok(Some(201))
    }
}

struct FailingSender;

#[async_trait(?Send)]
impl PushSender for FailingSender {
    async fn send(
        &self,
        _subscription: &PushSubscription,
        _message: &crate::NotificationMessage,
    ) -> Result<Option<u16>, String> {
        Err("push delivery failed".to_owned())
    }
}

fn fixed_clock(now: &str) -> FixedClock {
    FixedClock {
        now: UtcDateTime::parse(now).unwrap(),
    }
}

const NOTIFY_1_DAY: Option<u32> = Some(1440);
const NOTIFY_3_DAYS: Option<u32> = Some(3 * 1440);
const NOTIFY_OFF: Option<u32> = None;

fn event_input(
    title: &str,
    local_at: &str,
    event_kind: EventKind,
    notification_minutes_before: Option<u32>,
) -> EventInput {
    EventInput {
        title: title.to_owned(),
        description: None,
        event_kind,
        local_at: LocalDateTime::parse(local_at).unwrap(),
        timezone_id: TimezoneId::parse("Asia/Tokyo").unwrap(),
        notification_minutes_before,
    }
}

#[tokio::test]
async fn calendar_items_contain_utc_at_and_are_sorted_by_utc() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-01T00:00:00Z");

    events::create(
        &repository,
        &clock,
        owner_id,
        EventInput {
            title: "NY Morning".to_owned(),
            description: None,
            event_kind: EventKind::General,
            local_at: LocalDateTime::parse("2026-03-10T09:00:00").unwrap(),
            timezone_id: TimezoneId::parse("America/New_York").unwrap(),
            notification_minutes_before: NOTIFY_OFF,
        },
    )
    .await
    .unwrap();
    events::create(
        &repository,
        &clock,
        owner_id,
        EventInput {
            title: "Tokyo Morning".to_owned(),
            description: None,
            event_kind: EventKind::General,
            local_at: LocalDateTime::parse("2026-03-10T09:00:00").unwrap(),
            timezone_id: TimezoneId::parse("Asia/Tokyo").unwrap(),
            notification_minutes_before: NOTIFY_OFF,
        },
    )
    .await
    .unwrap();

    let data = calendar::list(
        &repository,
        owner_id,
        clock.now(),
        Window::Calendar {
            from: LocalDate::parse("2026-03-09").unwrap(),
            until: LocalDate::parse("2026-03-12").unwrap(),
            zone: TimezoneId::parse("Asia/Tokyo").unwrap(),
        },
    )
    .await
    .unwrap();
    let calendar = &data["items"];

    // Tokyo 09:00 JST = 2026-03-10T00:00:00Z
    // NY    09:00 EDT = 2026-03-10T13:00:00Z (DST active in March)
    assert_eq!(calendar[0]["title"], "Tokyo Morning");
    assert_eq!(calendar[0]["time"]["utc_at"], "2026-03-10T00:00:00Z");
    assert_eq!(calendar[1]["title"], "NY Morning");
    assert_eq!(calendar[1]["time"]["utc_at"], "2026-03-10T13:00:00Z");
}

#[tokio::test]
async fn upcoming_items_contain_utc_at() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-01T00:00:00Z");

    events::create(
        &repository,
        &clock,
        owner_id,
        event_input(
            "Soon",
            "2026-03-05T09:00:00",
            EventKind::General,
            NOTIFY_1_DAY,
        ),
    )
    .await
    .unwrap();

    let data = calendar::list(&repository, owner_id, clock.now(), Window::Upcoming(10))
        .await
        .unwrap();
    let items = data["items"].as_array().unwrap();

    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["contract_id"], serde_json::Value::Null);
    // Asia/Tokyo 09:00 JST = 00:00 UTC
    assert_eq!(items[0]["time"]["utc_at"], "2026-03-05T00:00:00Z");
}

#[tokio::test]
async fn dispatch_notification_marks_target_sent_when_subscription_exists() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-07T00:00:00Z");

    let event = events::create(
        &repository,
        &clock,
        owner_id,
        event_input(
            "Doctor",
            "2026-03-08T09:00:00",
            EventKind::Appointment,
            NOTIFY_3_DAYS,
        ),
    )
    .await
    .unwrap();

    notifications::add_push_subscription(
        &repository,
        &clock,
        owner_id,
        PushSubscriptionInput {
            endpoint: "https://example.com".to_owned(),
            p256dh: "key".to_owned(),
            auth: "auth".to_owned(),
        },
    )
    .await
    .unwrap();

    let jobs = repository
        .list_due_event_jobs(clock.now(), 10)
        .await
        .unwrap();
    let report = notifications::dispatch(&repository, &clock, jobs[0].target_id, &SuccessfulSender)
        .await
        .unwrap();

    assert_eq!(report.sent, 1);
    assert_eq!(report.failed, 0);
    assert_eq!(event.title.as_str(), "Doctor");
}

#[tokio::test]
async fn event_delete_removes_event_and_notification_targets() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-01T00:00:00Z");

    let event = events::create(
        &repository,
        &clock,
        owner_id,
        event_input(
            "Rent",
            "2026-03-05T09:00:00",
            EventKind::Deadline,
            NOTIFY_1_DAY,
        ),
    )
    .await
    .unwrap();

    assert_eq!(
        repository
            .notification_target_count_for_source(NotificationSourceId::OrdinaryEvent(event.id,)),
        1
    );

    events::delete(&repository, owner_id, event.id)
        .await
        .unwrap();

    assert_eq!(
        events::get(&repository, owner_id, event.id).await,
        Err(crate::ApplicationError::not_found("event"))
    );
    assert_eq!(
        repository
            .notification_target_count_for_source(NotificationSourceId::OrdinaryEvent(event.id,)),
        0
    );
}

#[tokio::test]
async fn event_update_with_notification_none_clears_notification_targets() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-01T00:00:00Z");

    let event = events::create(
        &repository,
        &clock,
        owner_id,
        event_input(
            "Rent",
            "2026-03-05T09:00:00",
            EventKind::Deadline,
            NOTIFY_1_DAY,
        ),
    )
    .await
    .unwrap();

    assert_eq!(
        repository
            .notification_target_count_for_source(NotificationSourceId::OrdinaryEvent(event.id,)),
        1
    );

    let updated = events::update(
        &repository,
        &clock,
        owner_id,
        event.id,
        event_input(
            "Rent",
            "2026-03-05T09:00:00",
            EventKind::Deadline,
            NOTIFY_OFF,
        ),
    )
    .await
    .unwrap();

    assert_eq!(updated.notification_minutes_before, None);
    assert_eq!(
        repository
            .notification_target_count_for_source(NotificationSourceId::OrdinaryEvent(event.id,)),
        0
    );
}

#[tokio::test]
async fn event_update_action_state_persists_completed_state() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-01T00:00:00Z");

    let event = events::create(
        &repository,
        &clock,
        owner_id,
        event_input(
            "Rent",
            "2026-03-05T09:00:00",
            EventKind::Deadline,
            NOTIFY_1_DAY,
        ),
    )
    .await
    .unwrap();

    assert_eq!(
        repository
            .notification_target_count_for_source(NotificationSourceId::OrdinaryEvent(event.id,)),
        1
    );

    let updated = events::update_action_state(
        &repository,
        &clock,
        owner_id,
        event.id,
        cylenclar_domain::EventActionState::Completed,
    )
    .await
    .unwrap();

    assert_eq!(
        updated.action_state,
        cylenclar_domain::EventActionState::Completed
    );
    assert_eq!(
        events::get(&repository, owner_id, event.id)
            .await
            .unwrap()
            .action_state,
        cylenclar_domain::EventActionState::Completed
    );
    assert_eq!(
        repository
            .notification_target_count_for_source(NotificationSourceId::OrdinaryEvent(event.id,)),
        0
    );
}

#[tokio::test]
async fn event_update_action_state_restores_notification_target_when_reopened() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-01T00:00:00Z");

    let event = events::create(
        &repository,
        &clock,
        owner_id,
        event_input(
            "Rent",
            "2026-03-05T09:00:00",
            EventKind::Deadline,
            NOTIFY_1_DAY,
        ),
    )
    .await
    .unwrap();

    events::update_action_state(
        &repository,
        &clock,
        owner_id,
        event.id,
        cylenclar_domain::EventActionState::Completed,
    )
    .await
    .unwrap();

    let reopened = events::update_action_state(
        &repository,
        &clock,
        owner_id,
        event.id,
        cylenclar_domain::EventActionState::Pending,
    )
    .await
    .unwrap();

    assert_eq!(
        reopened.action_state,
        cylenclar_domain::EventActionState::Pending
    );
    assert_eq!(
        repository
            .notification_target_count_for_source(NotificationSourceId::OrdinaryEvent(event.id,)),
        1
    );
}

#[tokio::test]
async fn notification_preferences_toggle_reprojects_ordinary_event_targets() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-01T00:00:00Z");

    let event = events::create(
        &repository,
        &clock,
        owner_id,
        event_input(
            "Doctor",
            "2026-03-08T09:00:00",
            EventKind::Appointment,
            NOTIFY_1_DAY,
        ),
    )
    .await
    .unwrap();

    assert_eq!(
        repository
            .notification_target_count_for_source(NotificationSourceId::OrdinaryEvent(event.id,)),
        1
    );

    let disabled = notifications::update_preferences(
        &repository,
        &clock,
        owner_id,
        NotificationPreferencesInput {
            ordinary_event_enabled: false,
            contract_enabled: true,
        },
    )
    .await
    .unwrap();
    assert!(!disabled.ordinary_event_enabled);
    assert_eq!(
        repository
            .notification_target_count_for_source(NotificationSourceId::OrdinaryEvent(event.id,)),
        0
    );

    let enabled = notifications::update_preferences(
        &repository,
        &clock,
        owner_id,
        NotificationPreferencesInput {
            ordinary_event_enabled: true,
            contract_enabled: true,
        },
    )
    .await
    .unwrap();
    assert!(enabled.ordinary_event_enabled);
    assert_eq!(
        repository
            .notification_target_count_for_source(NotificationSourceId::OrdinaryEvent(event.id,)),
        1
    );
}

#[tokio::test]
async fn resaving_preferences_repairs_only_missing_reminders() {
    let owner = UserId::new();
    let repo = MemoryRepository::default();
    let clock = fixed_clock("2026-03-01T00:00:00Z");
    let create = |title| {
        events::create(
            &repo,
            &clock,
            owner,
            event_input(
                title,
                "2026-03-08T09:00:00",
                EventKind::Appointment,
                NOTIFY_1_DAY,
            ),
        )
    };
    create("Existing").await.unwrap();
    let existing = repo.targets.borrow().values().next().unwrap().clone();
    let missing = create("Missing").await.unwrap();
    let source = NotificationSourceId::OrdinaryEvent(missing.id);
    repo.replace_notification_targets(owner, source, vec![])
        .await
        .unwrap();

    let save = || {
        notifications::update_preferences(
            &repo,
            &clock,
            owner,
            NotificationPreferencesInput {
                ordinary_event_enabled: true,
                contract_enabled: true,
            },
        )
    };
    save().await.unwrap();
    assert_eq!(repo.notification_target_count_for_source(source), 1);
    let restored = repo
        .targets
        .borrow()
        .values()
        .find(|t| t.source == source)
        .unwrap()
        .clone();
    assert_eq!(
        restored.scheduled_utc_at,
        fixed_clock("2026-03-07T00:00:00Z").now()
    );
    save().await.unwrap();
    assert_eq!(repo.notification_target_count(), 2);
    assert_eq!(repo.notification_target(existing.id), Some(existing));
    assert_eq!(repo.notification_target(restored.id), Some(restored));
}

#[tokio::test]
async fn get_notification_settings_returns_default_preferences_when_missing() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-01T00:00:00Z");

    let settings = notifications::get_settings(&repository, &clock, owner_id)
        .await
        .unwrap();

    assert!(settings.preferences.ordinary_event_enabled);
    assert!(settings.preferences.contract_enabled);
    assert!(settings.subscriptions.is_empty());
}

#[tokio::test]
async fn remove_push_subscription_returns_not_found_for_missing_subscription() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();

    assert_eq!(
        notifications::remove_push_subscription(&repository, owner_id, PushSubscriptionId::new(),)
            .await,
        Err(crate::ApplicationError::not_found("push_subscription"))
    );
}

#[tokio::test]
async fn remove_push_subscription_deletes_existing_subscription() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-01T00:00:00Z");

    let subscription = notifications::add_push_subscription(
        &repository,
        &clock,
        owner_id,
        PushSubscriptionInput {
            endpoint: "https://example.com".to_owned(),
            p256dh: "key".to_owned(),
            auth: "auth".to_owned(),
        },
    )
    .await
    .unwrap();

    notifications::remove_push_subscription(&repository, owner_id, subscription.id)
        .await
        .unwrap();

    assert!(repository.push_subscription(subscription.id).is_none());
}

#[tokio::test]
async fn dispatch_notification_marks_target_failed_when_no_active_subscription() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-07T00:00:00Z");

    events::create(
        &repository,
        &clock,
        owner_id,
        event_input(
            "Doctor",
            "2026-03-08T09:00:00",
            EventKind::Appointment,
            NOTIFY_3_DAYS,
        ),
    )
    .await
    .unwrap();

    let jobs = repository
        .list_due_event_jobs(clock.now(), 10)
        .await
        .unwrap();
    let report = notifications::dispatch(&repository, &clock, jobs[0].target_id, &SuccessfulSender)
        .await
        .unwrap();

    assert_eq!(report.sent, 0);
    assert_eq!(report.failed, 0);
    assert_eq!(
        repository
            .notification_target(jobs[0].target_id)
            .unwrap()
            .status,
        NotificationStatus::Failed
    );
    assert_eq!(
        repository
            .notification_target(jobs[0].target_id)
            .unwrap()
            .last_error,
        Some("no active push subscriptions".to_owned())
    );
}

#[tokio::test]
async fn dispatch_notification_marks_target_retry_waiting_when_sender_fails() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-07T00:00:00Z");

    notifications::add_push_subscription(
        &repository,
        &clock,
        owner_id,
        PushSubscriptionInput {
            endpoint: "https://example.com".to_owned(),
            p256dh: "key".to_owned(),
            auth: "auth".to_owned(),
        },
    )
    .await
    .unwrap();

    events::create(
        &repository,
        &clock,
        owner_id,
        event_input(
            "Doctor",
            "2026-03-08T09:00:00",
            EventKind::Appointment,
            NOTIFY_3_DAYS,
        ),
    )
    .await
    .unwrap();

    let jobs = repository
        .list_due_event_jobs(clock.now(), 10)
        .await
        .unwrap();
    let report = notifications::dispatch(&repository, &clock, jobs[0].target_id, &FailingSender)
        .await
        .unwrap();

    assert_eq!(report.sent, 0);
    assert_eq!(report.failed, 1);
    assert_eq!(
        repository
            .notification_target(jobs[0].target_id)
            .unwrap()
            .status,
        NotificationStatus::RetryWaiting
    );
    assert_eq!(
        repository
            .notification_target(jobs[0].target_id)
            .unwrap()
            .last_error,
        Some("push delivery failed".to_owned())
    );
}

#[tokio::test]
async fn event_job_listing_ignores_future_targets_and_respects_limit() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-07T00:00:00Z");

    events::create(
        &repository,
        &clock,
        owner_id,
        event_input(
            "Doctor",
            "2026-03-08T09:00:00",
            EventKind::Appointment,
            NOTIFY_1_DAY,
        ),
    )
    .await
    .unwrap();
    events::create(
        &repository,
        &clock,
        owner_id,
        event_input(
            "Flight",
            "2026-03-08T12:00:00",
            EventKind::Travel,
            NOTIFY_1_DAY,
        ),
    )
    .await
    .unwrap();
    events::create(
        &repository,
        &clock,
        owner_id,
        event_input(
            "Tax",
            "2026-03-20T09:00:00",
            EventKind::Deadline,
            NOTIFY_1_DAY,
        ),
    )
    .await
    .unwrap();

    let jobs = repository
        .list_due_event_jobs(clock.now(), 1)
        .await
        .unwrap();

    assert_eq!(jobs.len(), 1);
    assert_eq!(
        repository
            .notification_target(jobs[0].target_id)
            .unwrap()
            .status,
        NotificationStatus::Pending
    );
}

#[tokio::test]
async fn only_the_current_event_sender_can_finish_a_claim() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-07T00:00:00Z");

    events::create(
        &repository,
        &clock,
        owner_id,
        event_input(
            "Doctor",
            "2026-03-08T09:00:00",
            EventKind::Appointment,
            NOTIFY_1_DAY,
        ),
    )
    .await
    .unwrap();

    let first_jobs = repository
        .list_due_event_jobs(clock.now(), 10)
        .await
        .unwrap();
    let id = first_jobs[0].target_id;
    let now = clock.now();
    let until = fixed_clock("2026-03-07T00:05:00Z").now();
    let later = fixed_clock("2026-03-07T00:10:00Z").now();
    let first = ClaimToken::new(id, now);
    let mut stale = repository
        .claim_event_target(id, &first, now, until)
        .await
        .unwrap()
        .unwrap();
    assert!(repository
        .claim_event_target(id, &first, now, until)
        .await
        .unwrap()
        .is_none());
    assert!(repository
        .list_due_event_jobs(clock.now(), 10)
        .await
        .unwrap()
        .is_empty());
    let second = ClaimToken::new(id, until);
    let mut current = repository
        .claim_event_target(id, &second, until, later)
        .await
        .unwrap()
        .unwrap();
    stale.mark_sent(until).unwrap();
    repository
        .finish_event_target(&stale, &first)
        .await
        .unwrap();
    assert_eq!(
        repository.notification_target(id).unwrap().claim_token,
        Some(second.clone())
    );
    repository
        .replace_notification_targets(owner_id, current.source, vec![])
        .await
        .unwrap();
    current.mark_sent(until).unwrap();
    repository
        .finish_event_target(&current, &second)
        .await
        .unwrap();
    assert!(repository.notification_target(id).is_none());
}

#[tokio::test]
async fn upcoming_list_only_returns_items_inside_horizon() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-01T00:00:00Z");

    events::create(
        &repository,
        &clock,
        owner_id,
        event_input(
            "Soon",
            "2026-03-05T09:00:00",
            EventKind::General,
            NOTIFY_1_DAY,
        ),
    )
    .await
    .unwrap();
    events::create(
        &repository,
        &clock,
        owner_id,
        event_input(
            "Later",
            "2026-03-20T09:00:00",
            EventKind::General,
            NOTIFY_1_DAY,
        ),
    )
    .await
    .unwrap();
    contracts::execute(
        &repository,
        owner_id,
        None,
        monthly(ContractId::new()),
        clock.now(),
        false,
    )
    .await
    .unwrap();

    let data = calendar::list(&repository, owner_id, clock.now(), Window::Upcoming(10))
        .await
        .unwrap();
    let items = data["items"].as_array().unwrap();
    let titles = items
        .iter()
        .map(|item| item["title"].as_str().unwrap())
        .collect::<Vec<_>>();

    assert_eq!(titles, vec!["Soon".to_owned()]);
}

// --- auto_complete tests ---

#[tokio::test]
async fn upcoming_refresh_times_follow_the_inclusive_event_window() {
    let owner = UserId::new();
    let repo = MemoryRepository::default();
    let clock = fixed_clock("2027-02-01T00:59:59Z");
    events::create(
        &repo,
        &clock,
        owner,
        event_input("Meeting", "2027-02-08T10:00:00", EventKind::General, None),
    )
    .await
    .unwrap();

    let list = |now| calendar::list(&repo, owner, now, Window::Upcoming(7));
    let before = list(clock.now()).await.unwrap();
    assert_eq!(before["items"], json!([]));
    assert_eq!(before["next_window_at"], "2027-02-01T01:00:00Z");
    let enters = serde_json::from_value(before["next_window_at"].clone()).unwrap();
    let entered = list(enters).await.unwrap();
    assert_eq!(entered["items"][0]["title"], "Meeting");
    let at = list(fixed_clock("2027-02-08T01:00:00Z").now())
        .await
        .unwrap();
    assert_eq!(at["items"], entered["items"]);
    let exits = serde_json::from_value(at["next_window_at"].clone()).unwrap();
    let after = list(exits).await.unwrap();
    assert_eq!(after["items"], json!([]));
    assert!(after["next_window_at"].is_null());
}

#[tokio::test]
async fn auto_complete_marks_expired_event_as_completed() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-10T00:00:00Z");

    events::create(
        &repository,
        &clock,
        owner_id,
        event_input(
            "Past",
            "2026-03-01T09:00:00",
            EventKind::General,
            NOTIFY_OFF,
        ),
    )
    .await
    .unwrap();

    let report = auto_complete::run(&repository, &clock).await.unwrap();
    assert_eq!(report.completed_events, 1);

    let all = repository.list_all_events(owner_id).await.unwrap();
    assert_eq!(all[0].action_state, EventActionState::Completed);
}

#[tokio::test]
async fn auto_complete_deletes_notification_targets_for_completed_items() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-10T00:00:00Z");

    let event = events::create(
        &repository,
        &clock,
        owner_id,
        event_input(
            "Past",
            "2026-03-01T09:00:00",
            EventKind::General,
            NOTIFY_1_DAY,
        ),
    )
    .await
    .unwrap();

    let source = NotificationSourceId::OrdinaryEvent(event.id);
    let before = repository.notification_target_count_for_source(source);

    let report = auto_complete::run(&repository, &clock).await.unwrap();
    assert_eq!(report.completed_events, 1);

    let after = repository.notification_target_count_for_source(source);
    assert!(after <= before, "notification targets should not increase");
    assert_eq!(after, 0);
}

#[tokio::test]
async fn auto_complete_returns_zero_report_when_nothing_expired() {
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-10T00:00:00Z");

    let report = auto_complete::run(&repository, &clock).await.unwrap();
    assert_eq!(report.completed_events, 0);
}

#[tokio::test]
async fn auto_complete_processes_multiple_owners() {
    let owner_a = UserId::new();
    let owner_b = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-10T00:00:00Z");

    events::create(
        &repository,
        &clock,
        owner_a,
        event_input(
            "Past A",
            "2026-03-01T09:00:00",
            EventKind::General,
            NOTIFY_OFF,
        ),
    )
    .await
    .unwrap();

    events::create(
        &repository,
        &clock,
        owner_b,
        event_input(
            "Past B",
            "2026-03-02T09:00:00",
            EventKind::General,
            NOTIFY_OFF,
        ),
    )
    .await
    .unwrap();

    let report = auto_complete::run(&repository, &clock).await.unwrap();
    assert_eq!(report.completed_events, 2);
}

#[tokio::test]
async fn batch_update_reports_invalid_transition_without_aborting() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-10T00:00:00Z");

    let event1 = events::create(
        &repository,
        &clock,
        owner_id,
        event_input(
            "First",
            "2026-03-15T10:00:00",
            EventKind::General,
            NOTIFY_OFF,
        ),
    )
    .await
    .unwrap();

    // Complete event1 first so that completing again is invalid
    events::update_action_state(
        &repository,
        &clock,
        owner_id,
        event1.id,
        EventActionState::Completed,
    )
    .await
    .unwrap();

    let event2 = events::create(
        &repository,
        &clock,
        owner_id,
        event_input(
            "Second",
            "2026-03-16T10:00:00",
            EventKind::General,
            NOTIFY_OFF,
        ),
    )
    .await
    .unwrap();

    let results = action_states::batch_update(
        &repository,
        &clock,
        owner_id,
        BatchActionStateInput {
            events: vec![
                BatchEventActionItem {
                    event_id: event1.id,
                    action_state: EventActionState::Completed,
                },
                BatchEventActionItem {
                    event_id: event2.id,
                    action_state: EventActionState::Completed,
                },
            ],
        },
    )
    .await
    .unwrap();

    assert_eq!(results.len(), 2);
    assert!(!results[0].ok);
    assert!(results[0].error.is_some());
    assert!(results[1].ok);
}

#[tokio::test]
async fn batch_update_reports_not_found_for_missing_event() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-10T00:00:00Z");

    let results = action_states::batch_update(
        &repository,
        &clock,
        owner_id,
        BatchActionStateInput {
            events: vec![BatchEventActionItem {
                event_id: EventId::new(),
                action_state: EventActionState::Completed,
            }],
        },
    )
    .await
    .unwrap();

    assert_eq!(results.len(), 1);
    assert!(!results[0].ok);
    assert_eq!(results[0].error.as_deref(), Some("event was not found"));
}

#[tokio::test]
async fn batch_update_with_empty_input_returns_empty_results() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-10T00:00:00Z");

    let results = action_states::batch_update(
        &repository,
        &clock,
        owner_id,
        BatchActionStateInput { events: vec![] },
    )
    .await
    .unwrap();

    assert!(results.is_empty());
}

#[tokio::test]
async fn batch_update_rejects_wrong_owner() {
    let owner_a = UserId::new();
    let owner_b = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-10T00:00:00Z");

    let event = events::create(
        &repository,
        &clock,
        owner_a,
        event_input(
            "Private",
            "2026-03-15T10:00:00",
            EventKind::General,
            NOTIFY_OFF,
        ),
    )
    .await
    .unwrap();

    let results = action_states::batch_update(
        &repository,
        &clock,
        owner_b,
        BatchActionStateInput {
            events: vec![BatchEventActionItem {
                event_id: event.id,
                action_state: EventActionState::Completed,
            }],
        },
    )
    .await
    .unwrap();

    assert_eq!(results.len(), 1);
    assert!(!results[0].ok);
    assert_eq!(results[0].error.as_deref(), Some("event was not found"));
}

#[tokio::test]
async fn batch_update_rejects_oversized_input() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-10T00:00:00Z");

    let events: Vec<BatchEventActionItem> = (0..51)
        .map(|_| BatchEventActionItem {
            event_id: EventId::new(),
            action_state: EventActionState::Completed,
        })
        .collect();

    let result = action_states::batch_update(
        &repository,
        &clock,
        owner_id,
        BatchActionStateInput { events },
    )
    .await;

    assert!(matches!(
        result,
        Err(ApplicationError::InvalidInput {
            message: "batch size must not exceed 50 items"
        })
    ));
}

// ── pending_items tests ──

#[tokio::test]
async fn pending_items_excludes_completed_when_status_pending() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-01T00:00:00Z");

    let event = events::create(
        &repository,
        &clock,
        owner_id,
        event_input(
            "Done",
            "2026-03-05T09:00:00",
            EventKind::General,
            NOTIFY_1_DAY,
        ),
    )
    .await
    .unwrap();
    events::update_action_state(
        &repository,
        &clock,
        owner_id,
        event.id,
        cylenclar_domain::EventActionState::Completed,
    )
    .await
    .unwrap();

    let data = calendar::list(
        &repository,
        owner_id,
        clock.now(),
        Window::Pending {
            status: PendingItemStatusFilter::Pending,
            behind: Some(7),
            ahead: Some(30),
        },
    )
    .await
    .unwrap();
    let items = data["items"].as_array().unwrap();

    assert!(items.is_empty());
}

#[tokio::test]
async fn pending_items_includes_completed_when_status_all() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-01T00:00:00Z");

    let event = events::create(
        &repository,
        &clock,
        owner_id,
        event_input(
            "Done",
            "2026-03-05T09:00:00",
            EventKind::General,
            NOTIFY_1_DAY,
        ),
    )
    .await
    .unwrap();
    events::update_action_state(
        &repository,
        &clock,
        owner_id,
        event.id,
        cylenclar_domain::EventActionState::Completed,
    )
    .await
    .unwrap();

    let data = calendar::list(
        &repository,
        owner_id,
        clock.now(),
        Window::Pending {
            status: PendingItemStatusFilter::All,
            behind: Some(7),
            ahead: Some(30),
        },
    )
    .await
    .unwrap();
    let items = data["items"].as_array().unwrap();

    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["title"], "Done");
}

#[tokio::test]
async fn pending_refresh_marks_an_event_overdue_then_removes_it_after_the_last_day() {
    let owner = UserId::new();
    let repo = MemoryRepository::default();
    let clock = fixed_clock("2026-03-01T00:00:00Z");
    events::create(
        &repo,
        &clock,
        owner,
        event_input(
            "Deadline",
            "2026-03-04T09:00:00",
            EventKind::Deadline,
            NOTIFY_1_DAY,
        ),
    )
    .await
    .unwrap();

    let window = Window::Pending {
        status: PendingItemStatusFilter::Pending,
        behind: Some(7),
        ahead: Some(30),
    };
    let list = |now| calendar::list(&repo, owner, now, window);
    let at = list(fixed_clock("2026-03-04T00:00:00Z").now())
        .await
        .unwrap();
    assert_eq!(at["items"][0]["is_overdue"], false);
    let overdue = serde_json::from_value(at["next_window_at"].clone()).unwrap();
    let past = list(overdue).await.unwrap();
    assert_eq!(past["items"][0]["is_overdue"], true);
    let last = list(fixed_clock("2026-03-11T00:00:00Z").now())
        .await
        .unwrap();
    assert_eq!(last["items"], past["items"]);
    let exits = serde_json::from_value(last["next_window_at"].clone()).unwrap();
    assert_eq!(list(exits).await.unwrap()["items"], json!([]));
}

#[tokio::test]
async fn pending_items_excludes_out_of_range() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-10T00:00:00Z");

    // Far in the future (beyond days_ahead=5)
    events::create(
        &repository,
        &clock,
        owner_id,
        event_input(
            "Far",
            "2026-03-25T09:00:00",
            EventKind::General,
            NOTIFY_1_DAY,
        ),
    )
    .await
    .unwrap();

    let data = calendar::list(
        &repository,
        owner_id,
        clock.now(),
        Window::Pending {
            status: PendingItemStatusFilter::All,
            behind: Some(3),
            ahead: Some(5),
        },
    )
    .await
    .unwrap();
    let items = data["items"].as_array().unwrap();

    assert!(items.is_empty());
}

#[tokio::test]
async fn pending_items_sorted_by_utc_at_ascending() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-01T00:00:00Z");

    events::create(
        &repository,
        &clock,
        owner_id,
        event_input(
            "Later",
            "2026-03-08T09:00:00",
            EventKind::General,
            NOTIFY_1_DAY,
        ),
    )
    .await
    .unwrap();
    events::create(
        &repository,
        &clock,
        owner_id,
        event_input(
            "Sooner",
            "2026-03-03T09:00:00",
            EventKind::General,
            NOTIFY_1_DAY,
        ),
    )
    .await
    .unwrap();

    let data = calendar::list(
        &repository,
        owner_id,
        clock.now(),
        Window::Pending {
            status: PendingItemStatusFilter::All,
            behind: Some(7),
            ahead: Some(30),
        },
    )
    .await
    .unwrap();
    let items = data["items"].as_array().unwrap();

    let titles: Vec<&str> = items.iter().map(|i| i["title"].as_str().unwrap()).collect();
    assert_eq!(titles, vec!["Sooner", "Later"]);
}

#[tokio::test]
async fn pending_items_all_range_is_unbounded() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-10T00:00:00Z");

    events::create(
        &repository,
        &clock,
        owner_id,
        event_input(
            "Far",
            "2027-07-01T09:00:00",
            EventKind::General,
            NOTIFY_1_DAY,
        ),
    )
    .await
    .unwrap();

    let data = calendar::list(
        &repository,
        owner_id,
        clock.now(),
        Window::Pending {
            status: PendingItemStatusFilter::All,
            behind: None,
            ahead: None,
        },
    )
    .await
    .unwrap();
    let items = data["items"].as_array().unwrap();

    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["title"], "Far");
}

#[tokio::test]
async fn dispatch_sends_notification_with_event_action_data() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-07T00:00:00Z");

    let event = events::create(
        &repository,
        &clock,
        owner_id,
        event_input(
            "Doctor",
            "2026-03-08T09:00:00",
            EventKind::Appointment,
            NOTIFY_3_DAYS,
        ),
    )
    .await
    .unwrap();

    notifications::add_push_subscription(
        &repository,
        &clock,
        owner_id,
        PushSubscriptionInput {
            endpoint: "https://example.com".to_owned(),
            p256dh: "key".to_owned(),
            auth: "auth".to_owned(),
        },
    )
    .await
    .unwrap();

    let jobs = repository
        .list_due_event_jobs(clock.now(), 10)
        .await
        .unwrap();
    let sender = CapturingSender::new();
    notifications::dispatch(&repository, &clock, jobs[0].target_id, &sender)
        .await
        .unwrap();

    let messages = sender.captured_messages();
    assert_eq!(messages.len(), 1);
    let action_data = messages[0].action_data.as_ref().unwrap();
    assert_eq!(
        action_data.source_type,
        cylenclar_domain::SourceType::OrdinaryEvent
    );
    assert_eq!(action_data.source_id, event.id.to_string());
    assert_eq!(action_data.contract_id, None);
    assert_eq!(
        simd_json::to_string(&action_data.completed_state).unwrap(),
        r#""completed""#
    );
}

#[tokio::test]
async fn dispatch_sends_to_all_subscriptions_when_multiple_registered() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-07T00:00:00Z");

    events::create(
        &repository,
        &clock,
        owner_id,
        event_input(
            "Doctor",
            "2026-03-08T09:00:00",
            EventKind::Appointment,
            NOTIFY_3_DAYS,
        ),
    )
    .await
    .unwrap();

    for endpoint in [
        "https://device-a.example.com",
        "https://device-b.example.com",
    ] {
        notifications::add_push_subscription(
            &repository,
            &clock,
            owner_id,
            PushSubscriptionInput {
                endpoint: endpoint.to_owned(),
                p256dh: "key".to_owned(),
                auth: "auth".to_owned(),
            },
        )
        .await
        .unwrap();
    }

    let jobs = repository
        .list_due_event_jobs(clock.now(), 10)
        .await
        .unwrap();
    let report = notifications::dispatch(&repository, &clock, jobs[0].target_id, &SuccessfulSender)
        .await
        .unwrap();

    assert_eq!(report.sent, 2);
    assert_eq!(report.failed, 0);
    assert_eq!(
        repository
            .notification_target(jobs[0].target_id)
            .unwrap()
            .status,
        NotificationStatus::Sent
    );
}

#[tokio::test]
async fn failed_event_delivery_can_be_retried_after_one_minute() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-07T00:00:00Z");

    events::create(
        &repository,
        &clock,
        owner_id,
        event_input(
            "Doctor",
            "2026-03-08T09:00:00",
            EventKind::Appointment,
            NOTIFY_3_DAYS,
        ),
    )
    .await
    .unwrap();

    notifications::add_push_subscription(
        &repository,
        &clock,
        owner_id,
        PushSubscriptionInput {
            endpoint: "https://example.com".to_owned(),
            p256dh: "key".to_owned(),
            auth: "auth".to_owned(),
        },
    )
    .await
    .unwrap();

    // First attempt: sender fails → RetryWaiting
    let jobs = repository
        .list_due_event_jobs(clock.now(), 10)
        .await
        .unwrap();
    notifications::dispatch(&repository, &clock, jobs[0].target_id, &FailingSender)
        .await
        .unwrap();
    assert_eq!(
        repository
            .notification_target(jobs[0].target_id)
            .unwrap()
            .status,
        NotificationStatus::RetryWaiting
    );

    assert!(repository
        .list_due_event_jobs(clock.now(), 10)
        .await
        .unwrap()
        .is_empty());
    let clock = FixedClock {
        now: UtcDateTime::new(clock.now().as_utc() + chrono::Duration::minutes(1)),
    };
    let retry_jobs = repository
        .list_due_event_jobs(clock.now(), 10)
        .await
        .unwrap();
    assert_eq!(retry_jobs.len(), 1);
    assert_eq!(retry_jobs[0].target_id, jobs[0].target_id);

    // Second attempt: sender succeeds → Sent
    let report = notifications::dispatch(
        &repository,
        &clock,
        retry_jobs[0].target_id,
        &SuccessfulSender,
    )
    .await
    .unwrap();
    assert_eq!(report.sent, 1);
    assert_eq!(
        repository
            .notification_target(jobs[0].target_id)
            .unwrap()
            .status,
        NotificationStatus::Sent
    );
}

fn sample_event(owner_id: UserId, title: &str, local_at: &str, now: UtcDateTime) -> OrdinaryEvent {
    OrdinaryEvent::new(
        owner_id,
        title,
        None,
        EventKind::Deadline,
        LocalDateTime::parse(local_at).unwrap(),
        TimezoneId::parse("Asia/Tokyo").unwrap(),
        Some(24 * 60),
        now,
    )
    .unwrap()
}

#[tokio::test]
async fn collect_event_jobs_auto_completes_expired_events_before_listing_notifications() {
    let repository = MemoryRepository::default();
    let creation_clock = fixed_clock("2026-03-05T00:00:00Z");
    let run_clock = fixed_clock("2026-03-10T00:00:00Z");
    let owner_id = UserId::new();
    let event = sample_event(
        owner_id,
        "Expired",
        "2026-03-08T09:00:00",
        creation_clock.now(),
    );
    let target = event
        .notification_target(
            &NotificationPreferences::default_for(owner_id),
            creation_clock.now(),
        )
        .unwrap()
        .unwrap();
    EventWriter::save_event(&repository, &event).await.unwrap();
    NotificationTargetWriter::replace_notification_targets(
        &repository,
        owner_id,
        NotificationSourceId::OrdinaryEvent(event.id),
        vec![target],
    )
    .await
    .unwrap();

    let due_targets =
        NotificationTargetReader::list_due_event_jobs(&repository, run_clock.now(), 100)
            .await
            .unwrap();
    assert_eq!(due_targets.len(), 1);

    let (report, jobs) = notifications::collect_event_jobs(&repository, &run_clock)
        .await
        .unwrap();

    assert_eq!(report.completed_events, 1);
    assert!(jobs.is_empty());
    assert_eq!(
        EventReader::get_event(&repository, owner_id, event.id)
            .await
            .unwrap()
            .unwrap()
            .action_state,
        EventActionState::Completed
    );
}

#[tokio::test]
async fn collect_event_jobs_keeps_due_notifications_for_future_events() {
    let repository = MemoryRepository::default();
    let creation_clock = fixed_clock("2026-03-05T00:00:00Z");
    let run_clock = fixed_clock("2026-03-10T00:00:00Z");
    let owner_id = UserId::new();
    let event = sample_event(
        owner_id,
        "Upcoming",
        "2026-03-11T09:00:00",
        creation_clock.now(),
    );
    let target = event
        .notification_target(
            &NotificationPreferences::default_for(owner_id),
            creation_clock.now(),
        )
        .unwrap()
        .unwrap();
    EventWriter::save_event(&repository, &event).await.unwrap();
    NotificationTargetWriter::replace_notification_targets(
        &repository,
        owner_id,
        NotificationSourceId::OrdinaryEvent(event.id),
        vec![target],
    )
    .await
    .unwrap();

    let due_targets =
        NotificationTargetReader::list_due_event_jobs(&repository, run_clock.now(), 100)
            .await
            .unwrap();
    assert_eq!(due_targets.len(), 1);

    let (report, jobs) = notifications::collect_event_jobs(&repository, &run_clock)
        .await
        .unwrap();

    assert_eq!(report.completed_events, 0);
    assert_eq!(jobs.len(), 1);
    assert_eq!(
        EventReader::get_event(&repository, owner_id, event.id)
            .await
            .unwrap()
            .unwrap()
            .action_state,
        EventActionState::Pending
    );
}

#[async_trait(?Send)]
impl ContractRecordReader for MemoryRepository {
    async fn get_contract_record(
        &self,
        owner: UserId,
        id: ContractId,
    ) -> Result<Option<ContractRecord>, ApplicationError> {
        Ok(self
            .contracts
            .borrow()
            .get(&id)
            .filter(|r| r.owner() == owner)
            .cloned())
    }
    async fn list_contract_records(
        &self,
        owner: UserId,
    ) -> Result<Vec<ContractRow>, RepositoryError> {
        Ok(self
            .contracts
            .borrow()
            .values()
            .filter(|r| r.owner() == owner)
            .cloned()
            .map(Ok)
            .collect())
    }
}
#[async_trait(?Send)]
impl ContractRecordWriter for MemoryRepository {
    async fn save_contract_record(&self, r: &ContractRecord) -> Result<(), ApplicationError> {
        let mut records = self.contracts.borrow_mut();
        if records.get(&r.id()).map_or(0, ContractRecord::version) != r.version() - 1 {
            return Err(ApplicationError::Conflict);
        }
        records.insert(r.id(), r.clone());
        Ok(())
    }
    async fn delete_contract(
        &self,
        _: UserId,
        _: ContractId,
        _: u32,
    ) -> Result<(), ApplicationError> {
        panic!("unexpected delete")
    }
    async fn recurring_notice(
        &self,
        _: UserId,
        _: ContractId,
        _: bool,
        _: UtcDateTime,
    ) -> Result<bool, ApplicationError> {
        panic!("unexpected setting")
    }
}
#[async_trait(?Send)]
impl NoticeStore for MemoryRepository {
    async fn refresh_due(&self, _: i64) -> Result<Vec<ContractRow>, RepositoryError> {
        Ok(Vec::new())
    }
    async fn replenish(
        &self,
        _: &ContractRecord,
        _: &[Notice],
        _: UtcDateTime,
    ) -> Result<(), RepositoryError> {
        Err(RepositoryError::new("replenishment unavailable"))
    }
    async fn ready(&self, _: i64) -> Result<Vec<NotificationJob>, RepositoryError> {
        Ok(vec![])
    }
    async fn claim(
        &self,
        _: NotificationTargetId,
        _: UtcDateTime,
    ) -> Result<Option<Lease>, RepositoryError> {
        Ok(self.notice.borrow_mut().take())
    }
    async fn enabled(
        &self,
        _: &Lease,
        _: u32,
        _: &Notice,
        _: i64,
    ) -> Result<bool, RepositoryError> {
        Ok(self
            .allowed
            .borrow_mut()
            .pop_front()
            .expect("unexpected check"))
    }
    async fn finish(
        &self,
        _: &Lease,
        status: NotificationStatus,
        _: i64,
        _: UtcDateTime,
    ) -> Result<(), RepositoryError> {
        self.notice_status.replace(Some(status));
        Ok(())
    }
}

fn monthly(id: ContractId) -> serde_json::Value {
    json!({"id":id,"command":{"kind":"create","title":"動画","terms":{"zone":"Asia/Tokyo","billing":{"kind":"recurring","origin":{"kind":"known_charge","on":"2027-02-28"},"following":{"cadence":{"kind":"months","day":30,"every":1}}},"renewal":{"kind":"with_billing"},"pricing":{"limited":[{"cycles":2,"price":{"currency":"JPY","amount":"500"}}],"ongoing":{"currency":"JPY","amount":"980"}},"deadline":{"kind":"before_renewal","days":1,"time":"18:00:00"}}}})
}
#[tokio::test]
async fn empty_upcoming_window_advances_at_the_contract_midnight() {
    let repo = MemoryRepository::default();
    let owner = UserId::new();
    let before = fixed_clock("2027-02-20T14:59:59Z").now();
    contracts::execute(
        &repo,
        owner,
        None,
        monthly(ContractId::new()),
        before,
        false,
    )
    .await
    .unwrap();

    let empty = calendar::list(&repo, owner, before, Window::Upcoming(7))
        .await
        .unwrap();
    assert_eq!(empty["items"], json!([]));
    assert_eq!(empty["next_window_at"], "2027-02-20T15:00:00Z");
    let midnight = serde_json::from_value(empty["next_window_at"].clone()).unwrap();
    let updated = calendar::list(&repo, owner, midnight, Window::Upcoming(7))
        .await
        .unwrap();
    assert_eq!(
        updated["items"][0]["occurrence_kind"],
        "cancellation_deadline"
    );
    assert_eq!(updated["next_window_at"], "2027-02-21T15:00:00Z");
}

#[test]
fn deadline_display_and_notice_start_together_across_daylight_saving_time() {
    let id = ContractId::new();
    let now = fixed_clock("2027-03-11T22:59:59Z").now();
    let mut input = monthly(id);
    let terms = &mut input["command"]["terms"];
    terms["zone"] = json!("America/New_York");
    terms["billing"]["origin"]["on"] = json!("2027-03-15");
    terms["billing"]["following"]["cadence"]["day"] = json!(15);
    let record = contracts::candidate(UserId::new(), id, None, &input, now, false).unwrap();
    let summary = contracts::summary(&record, now).unwrap();
    let notices = notices::candidates(&record, now).unwrap();
    let notice = notices.iter().find(|n| n.kind == "deadline").unwrap();
    let deadline = &summary["next_charge"]["related_deadline"];
    assert_eq!(deadline["at"], "2027-03-14T22:00:00Z");
    assert_eq!(deadline["show_from"], "2027-03-11T23:00:00Z");
    assert_eq!(deadline["show_from"], json!(notice.start));
}

#[tokio::test]
async fn preview_and_save_share_dates_without_projecting_or_sending() {
    let repo = MemoryRepository::default();
    let owner = UserId::new();
    let id = ContractId::new();
    let now = fixed_clock("2027-02-28T03:00:00Z").now();
    let preview = contracts::execute(&repo, owner, None, monthly(id), now, true)
        .await
        .unwrap();
    assert!(repo.contracts.borrow().is_empty());
    let saved = contracts::execute(&repo, owner, None, monthly(id), now, false)
        .await
        .unwrap();
    assert_eq!(preview, saved);
    assert_eq!(saved["charges"][1]["on"], "2027-03-30");
    assert_eq!(
        saved["summary"]["next_charge"]["related_deadline"]["at"],
        "2027-02-27T09:00:00Z"
    );
    assert_eq!(saved["summary"]["next_deadline"], "2027-03-29T09:00:00Z");
    assert_eq!(repo.notification_target_count(), 0);
    let pending = calendar::list(
        &repo,
        owner,
        now,
        Window::Pending {
            behind: None,
            ahead: None,
            status: PendingItemStatusFilter::Pending,
        },
    )
    .await
    .unwrap();
    assert_eq!(pending["items"], json!([]));
}
#[tokio::test]
async fn invalid_price_or_cycle_cannot_write() {
    let repo = MemoryRepository::default();
    let owner = UserId::new();
    let id = ContractId::new();
    let now = fixed_clock("2027-02-01T03:00:00Z").now();
    for (path, value, expected) in [
        (
            "/pricing/limited/0/cycles",
            json!(0),
            "pricing.limited[0].cycles",
        ),
        (
            "/pricing/ongoing/amount",
            json!("1,200"),
            "pricing.ongoing.amount",
        ),
        (
            "/billing/following/cadence/every",
            json!(1.5),
            "billing.following.cadence.every",
        ),
        (
            "/billing/following/cadence/every",
            json!(10000000),
            "billing.following.cadence.every",
        ),
    ] {
        let mut v = monthly(id);
        *v["command"]["terms"].pointer_mut(path).unwrap() = value;
        let err = contracts::execute(&repo, owner, None, v, now, false)
            .await
            .unwrap_err();
        assert!(
            matches!(&err,ApplicationError::Validation{path,..} if *path==format!("command.terms.{expected}")),
            "{err:?}"
        );
    }
    assert!(repo.contracts.borrow().is_empty());
}

#[test]
fn cancelling_paused_contract_requires_confirmation_to_discard_settlement() {
    let owner = UserId::new();
    let id = ContractId::new();
    let now = fixed_clock("2027-02-28T03:00:00Z").now();
    let initial = contracts::candidate(owner, id, None, &monthly(id), now, false).unwrap();
    let change = |r: &ContractRecord, mut c: serde_json::Value| {
        c["local_today"] = json!("2027-02-28");
        contracts::candidate(
            owner,
            id,
            Some(r),
            &json!({"command":c,"expected_version":r.version()}),
            now,
            false,
        )
    };
    let paused = change(&initial, json!({"kind":"pause","keep_today":true})).unwrap();
    let cancelled=change(&paused,json!({"kind":"cancel","regular":{"kind":"none"},"settlement":{"on":"2027-03-01","amount":null}})).unwrap();
    assert_eq!(
        change(&cancelled, json!({"kind":"clear_cancellation"})),
        Err(wire::field(
            "command.remove_settlement",
            "confirmation_required"
        ))
    );
    let restored = change(
        &cancelled,
        json!({"kind":"clear_cancellation","remove_settlement":true}),
    )
    .unwrap();
    assert_eq!(restored.state(), paused.state());
    assert_eq!(
        contracts::detail(&restored, now).unwrap()["charges"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn annual_plan_reminder_uses_the_original_deadline_even_after_it_passes() {
    let owner = UserId::new();
    let id = ContractId::new();
    let now = fixed_clock("2027-01-01T00:00:00Z").now();
    let mut request = monthly(id);
    let terms = &mut request["command"]["terms"];
    terms["billing"]["following"]["cadence"] = json!({"kind":"years","every":1,"month":2,"day":28});
    terms["deadline"] = json!({"kind":"before_renewal","days":0,"time":"09:00:00"});
    let initial = contracts::candidate(owner, id, None, &request, now, false).unwrap();
    let planned = contracts::candidate(
        owner,
        id,
        Some(&initial),
        &json!({"expected_version":1,"command":{"kind":"plan","on":"2027-02-28"}}),
        now,
        false,
    )
    .unwrap();
    let detail = contracts::detail(&planned, now).unwrap();
    assert_eq!(detail["charges"][2]["on"], "2029-02-28");
    assert_eq!(detail["summary"]["plan_notice"], "2027-02-27T00:00:00Z");
    let after = fixed_clock("2027-02-28T01:00:00Z").now();
    let summary = contracts::summary(&planned, after).unwrap();
    assert_eq!(summary["plan_deadline"], "2027-02-28T00:00:00Z");
    assert_eq!(summary["plan_notice"], detail["summary"]["plan_notice"]);
    let notices = notices::candidates(&planned, after).unwrap();
    let reminder = notices.iter().find(|n| n.kind == "plan").unwrap();
    assert_eq!(json!(reminder.start), detail["summary"]["plan_notice"]);
    assert!(reminder.body.contains("期限を過ぎました"));
    assert!(!notices.iter().any(|n| n.kind == "deadline"));
}

#[test]
fn only_the_first_charge_at_the_new_rate_announces_the_change() {
    let id = ContractId::new();
    let record = contracts::candidate(
        UserId::new(),
        id,
        None,
        &monthly(id),
        fixed_clock("2027-02-01T00:00:00Z").now(),
        false,
    )
    .unwrap();
    let bodies = [
        "2027-03-28T00:00:00Z",
        "2027-04-28T00:00:00Z",
        "2027-05-28T00:00:00Z",
    ]
    .map(|now| {
        notices::candidates(&record, fixed_clock(now).now())
            .unwrap()
            .into_iter()
            .filter(|n| n.kind == "recurring")
            .map(|n| n.body)
            .collect::<Vec<_>>()
    });
    assert_eq!(
        bodies,
        [
            vec!["2027-03-30 定期請求予定・更新　500 JPY"],
            vec!["2027-04-30 定期請求予定・更新（今回から料金変更）　980 JPY"],
            vec!["2027-05-30 定期請求予定・更新　980 JPY"],
        ]
    );
}

#[test]
fn a_charge_changed_to_a_same_day_settlement_gets_a_distinct_notice() {
    let owner = UserId::new();
    let id = ContractId::new();
    let now = fixed_clock("2027-02-28T03:00:00Z").now();
    let initial = contracts::candidate(owner, id, None, &monthly(id), now, false).unwrap();
    let reminders = notices::candidates(&initial, now).unwrap();
    assert_eq!(reminders.len(), 1);
    assert_eq!(reminders[0].kind, "recurring");
    let edit =
        json!({"expected_version":1,"command":{"kind":"edit","changes":{"notes":"カード変更"}}});
    let edited = contracts::candidate(owner, id, Some(&initial), &edit, now, false).unwrap();
    assert_eq!(
        notices::candidates(&edited, now).unwrap()[0].key,
        reminders[0].key
    );
    let cancel = json!({"expected_version":2,"command":{"kind":"cancel","local_today":"2027-02-28","regular":{"kind":"none"},"settlement":{"on":"2027-02-28","amount":{"amount":"5000","currency":"JPY"}}}});
    let cancelled = contracts::candidate(owner, id, Some(&edited), &cancel, now, false).unwrap();
    let notices = notices::candidates(&cancelled, now).unwrap();
    assert_eq!(notices.len(), 1);
    assert_ne!(notices[0].key, reminders[0].key);
    assert_eq!(notices[0].kind, "settlement");
    assert!(notices[0].body.contains("5000"));
    assert!(
        notices::candidates(&cancelled, fixed_clock("2027-02-28T15:00:00Z").now())
            .unwrap()
            .is_empty()
    );
}

#[test]
fn crossing_midnight_invalidates_an_instruction_to_move_todays_charge() {
    let owner = UserId::new();
    let id = ContractId::new();
    let now = fixed_clock("2027-02-28T14:59:59Z").now();
    let old = contracts::candidate(owner, id, None, &monthly(id), now, false).unwrap();
    let request = json!({"expected_version":1,"command":{"kind":"change_schedule","local_today":"2027-02-28","replaces_on":"2027-02-28","new_on":"2027-03-01","cadence":{"kind":"months","every":1,"day":1}}});
    let preview = contracts::candidate(owner, id, Some(&old), &request, now, true).unwrap();
    assert_eq!(
        contracts::detail(&preview, now).unwrap()["charges"][0]["on"],
        "2027-03-01"
    );
    let midnight = fixed_clock("2027-02-28T15:00:00Z").now();
    assert_eq!(
        contracts::candidate(owner, id, Some(&old), &request, midnight, false),
        Err(ApplicationError::Conflict)
    );
}

#[test]
fn resuming_with_today_kept_consumes_the_discount_once() {
    let owner = UserId::new();
    let id = ContractId::new();
    let now = fixed_clock("2027-02-28T03:00:00Z").now();
    let initial = contracts::candidate(owner, id, None, &monthly(id), now, false).unwrap();
    let paused=contracts::candidate(owner,id,Some(&initial),&json!({"expected_version":1,"command":{"kind":"pause","local_today":"2027-02-28","keep_today":true}}),now,false).unwrap();
    let suggestion = contracts::detail(&paused, now).unwrap()["suggested_pricing"].clone();
    assert_eq!(suggestion["limited"][0]["cycles"], 1);
    for prices in [serde_json::Value::Null, suggestion] {
        let resumed=contracts::candidate(owner,id,Some(&paused),&json!({"expected_version":2,"command":{"kind":"resume","local_today":"2027-02-28","billing":{"kind":"recurring","origin":{"kind":"known_charge","on":"2027-03-30"},"following":{"cadence":{"kind":"months","day":30,"every":1}}},"confirmed_pricing":prices}}),now,false).unwrap();
        let detail = contracts::detail(&resumed, now).unwrap();
        let charges = detail["charges"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| json!([c["on"], c["price"]["amount"]]))
            .collect::<Vec<_>>();
        assert_eq!(
            json!(charges),
            json!([
                ["2027-02-28", "500"],
                ["2027-03-30", "500"],
                ["2027-04-30", "980"]
            ])
        );
    }
}

#[test]
fn settlement_replaces_only_the_selected_ordinary_charge() {
    let owner = UserId::new();
    let id = ContractId::new();
    let now = fixed_clock("2027-02-28T03:00:00Z").now();
    let initial = contracts::candidate(owner, id, None, &monthly(id), now, false).unwrap();
    let cancelled=contracts::candidate(owner,id,Some(&initial),&json!({"expected_version":1,"command":{"kind":"cancel","local_today":"2027-02-28","regular":{"kind":"replace_on_settlement"},"settlement":{"on":"2027-03-30","amount":{"currency":"JPY","amount":"1500"}}}}),now,false).unwrap();
    let detail = contracts::detail(&cancelled, now).unwrap();
    let rows = detail["charges"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["on"], "2027-02-28");
    assert_eq!(rows[1]["on"], "2027-03-30");
    assert_eq!(rows[1]["price"]["amount"], "1500");
}

#[tokio::test]
async fn disabled_before_first_send_keeps_notice_available_for_reenable() {
    let repo = MemoryRepository::default();
    let owner = UserId::new();
    let id = ContractId::new();
    let clock = fixed_clock("2027-02-28T03:00:00Z");
    let now = clock.now();
    let initial = contracts::candidate(owner, id, None, &monthly(id), now, false).unwrap();
    let n = notices::candidates(&initial, now).unwrap().remove(0);
    repo.contracts.borrow_mut().insert(id, initial);
    notifications::add_push_subscription(
        &repo,
        &clock,
        owner,
        PushSubscriptionInput {
            endpoint: "https://example.com".to_owned(),
            p256dh: "key".to_owned(),
            auth: "auth".to_owned(),
        },
    )
    .await
    .unwrap();
    let target = NotificationTargetId::new();
    for (generation, enabled, status, sent) in [
        (1, false, NotificationStatus::Pending, 0),
        (2, true, NotificationStatus::Sent, 1),
    ] {
        repo.notice.replace(Some(Lease {
            id: target,
            owner,
            contract: id,
            key: n.key.clone(),
            generation,
            available: n.start.as_utc().timestamp(),
        }));
        repo.allowed.borrow_mut().extend([true, enabled]);
        let report = notices::dispatch(&repo, &clock, target, &SuccessfulSender)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(report.sent, sent);
        assert_eq!(repo.dispatches.borrow().len(), sent);
        assert_eq!(repo.notice_status.take(), Some(status));
    }
}

#[test]
fn clearing_cancellation_only_offers_renewal_when_a_future_cycle_exists() {
    let owner = UserId::new();
    let id = ContractId::new();
    let now = fixed_clock("2027-02-20T03:00:00Z").now();
    for (end, expected) in [
        ("2027-02-27", json!(null)),
        ("2027-02-28", json!("2027-02-28")),
    ] {
        let mut create = monthly(id);
        create["command"]["terms"]["service_end"] = json!(end);
        let initial = contracts::candidate(owner, id, None, &create, now, false).unwrap();
        let cancelled=contracts::candidate(owner,id,Some(&initial),&json!({"expected_version":1,"command":{"kind":"cancel","local_today":"2027-02-20","regular":{"kind":"none"},"settlement":null}}),now,false).unwrap();
        let restored=contracts::candidate(owner,id,Some(&cancelled),&json!({"expected_version":2,"command":{"kind":"clear_cancellation","local_today":"2027-02-20"}}),now,false).unwrap();
        assert_eq!(
            contracts::detail(&cancelled, now).unwrap()["restored_renewal"],
            expected
        );
        assert_eq!(
            contracts::summary(&restored, now).unwrap()["next_renewal"],
            expected
        );
    }
}

#[test]
fn invalid_changes_identify_the_input_inside_the_command() {
    let owner = UserId::new();
    let id = ContractId::new();
    let now = fixed_clock("2027-02-28T03:00:00Z").now();
    let initial = contracts::candidate(owner, id, None, &monthly(id), now, false).unwrap();
    let mut billing = monthly(id)["command"]["terms"]["billing"].clone();
    billing["following"]["cadence"]["every"] = json!(0);
    for (command, expected) in [
        (
            json!({"kind":"edit","changes":{"billing":billing}}),
            "command.changes.billing.following.cadence.every",
        ),
        (
            json!({"kind":"change_schedule","local_today":"2027-02-28","replaces_on":"2027-02-28","new_on":"2027-03-01","cadence":{"kind":"months","every":1,"day":1},"confirmed_pricing":{"ongoing":{"currency":"JPY","amount":"abc"},"limited":[]}}),
            "command.confirmed_pricing.ongoing.amount",
        ),
    ] {
        let result = contracts::candidate(
            owner,
            id,
            Some(&initial),
            &json!({"expected_version":1,"command":command}),
            now,
            false,
        );
        assert!(
            matches!(&result,Err(ApplicationError::Validation{path,..}) if path==expected),
            "{result:?}"
        );
    }
}

#[tokio::test]
async fn cancellation_preview_distinguishes_end_date_from_last_bill_and_preserves_the_write_identity(
) {
    let repo = MemoryRepository::default();
    let owner = UserId::new();
    let id = ContractId::new();
    let now = fixed_clock("2027-02-01T03:00:00Z").now();
    contracts::execute(&repo, owner, None, monthly(id), now, false)
        .await
        .unwrap();
    let mut body = json!({"id":id,"expected_version":1,"command":{"kind":"cancel","local_today":"2027-02-01","last_service_day":"2027-08-30","settlement":null,"regular":{"kind":"unknown"}}});
    let preview = contracts::execute(&repo, owner, None, body.clone(), now, true)
        .await
        .unwrap();
    assert_eq!(preview["check_remaining_at"], "2027-02-25T15:00:00Z");
    body["command"]["regular"] = json!({"kind":"until_service_end"});
    let preview = contracts::execute(&repo, owner, None, body.clone(), now, true)
        .await
        .unwrap();
    assert_eq!(preview["summary"]["remaining"]["count"], 7);
    assert_eq!(preview["last_charges"][1]["on"], "2027-08-30");
    body["command"]["regular"] = json!({"kind":"through","on":preview["last_charges"][0]["on"]});
    body["write_id"] = json!("52794454-c9f9-4559-950b-55a4599030ae");
    contracts::execute(&repo, owner, Some(id), body.clone(), now, false)
        .await
        .unwrap();
    let saved = contracts::detail(&contracts::load(&repo, owner, id).await.unwrap(), now).unwrap();
    assert_eq!(saved["summary"]["remaining"]["count"], 6);
    assert_eq!(
        saved["summary"]["remaining"]["last_regular"]["on"],
        "2027-07-30"
    );
    assert_eq!(saved["summary"]["service_end"], "2027-08-30");
    assert_eq!(saved["write_id"], body["write_id"]);
}

#[test]
fn a_correction_recomputes_only_the_ordinary_following_date() {
    let owner = UserId::new();
    let id = ContractId::new();
    let now = fixed_clock("2027-01-01T00:00:00Z").now();
    let mut body = monthly(id);
    let billing = &mut body["command"]["terms"]["billing"];
    billing["origin"]["on"] = json!("2027-02-15");
    billing["following"]["cadence"]["day"] = json!(15);
    let record = contracts::candidate(owner, id, None, &body, now, false).unwrap();
    let mut edited = contracts::detail(&record, now).unwrap()["terms"]["billing"].clone();
    edited["following"]["cadence"] = json!({"kind":"years","month":2,"day":15,"every":1});
    let corrected = contracts::candidate(
        owner,
        id,
        Some(&record),
        &json!({"expected_version":1,"command":{"kind":"edit","changes":{"billing":edited}}}),
        now,
        false,
    )
    .unwrap();
    assert_eq!(
        contracts::detail(&corrected, now).unwrap()["charges"][1]["on"],
        "2028-02-15"
    );

    let change = json!({
        "expected_version": 1,
        "command": {
            "kind": "change_schedule",
            "local_today": "2027-01-01",
            "replaces_on": "2027-03-15",
            "new_on": "2027-03-20",
            "cadence": {"kind":"months","every":1,"day":20}
        }
    });
    let moved = contracts::candidate(owner, id, Some(&record), &change, now, false).unwrap();
    let details = contracts::detail(&moved, now).unwrap();
    assert_eq!(
        details["terms"]["billing"]["following"]["first"],
        "2027-03-20"
    );
    assert_eq!(details["charges"][0]["on"], "2027-02-15");
    assert!(details["charges"][0].get("replaces_on").is_none());
    assert_eq!(details["charges"][1]["replaces_on"], "2027-03-20");
    let later = contracts::detail(&moved, fixed_clock("2027-02-16T00:00:00Z").now()).unwrap();
    assert_eq!(later["charges"][0]["replaces_on"], "2027-03-20");
}

#[test]
fn a_fixed_cutoff_is_still_visible_when_the_plan_is_recorded_that_night() {
    let owner = UserId::new();
    let id = ContractId::new();
    let now = fixed_clock("2027-02-27T12:00:00Z").now();
    let mut request = monthly(id);
    request["command"]["terms"]["deadline"] = json!({"kind":"absolute","at":"2027-02-27T08:00:00"});
    let initial = contracts::candidate(owner, id, None, &request, now, false).unwrap();
    let plan = json!({"expected_version":1,"command":{"kind":"plan","on":"2027-02-27"}});
    let planned = contracts::candidate(owner, id, Some(&initial), &plan, now, false).unwrap();
    let summary = contracts::summary(&planned, now).unwrap();
    assert_eq!(summary["elapsed_deadline"], "2027-02-26T23:00:00Z");
    assert_eq!(summary["plan_deadline"], summary["elapsed_deadline"]);
    assert_eq!(summary["next_charge"]["on"], "2027-02-28");
}

#[test]
fn trial_reminders_follow_the_confirmed_first_charge_through_pause() {
    let owner = UserId::new();
    let id = ContractId::new();
    let mut body = monthly(id);
    let terms = &mut body["command"]["terms"];
    terms["billing"]["origin"]["kind"] = json!("first");
    terms["trial"] = json!({"last_day":"2027-02-27","deadline":{"kind":"before_end","hours":6}});
    let created = fixed_clock("2027-02-20T01:00:00Z").now();
    let now = fixed_clock("2027-02-26T01:00:00Z").now();
    let record = contracts::candidate(owner, id, None, &body, created, false).unwrap();
    let active = notices::candidates(&record, now).unwrap();
    let deadline = active.iter().find(|n| n.kind == "deadline").unwrap();
    assert!(deadline.body.contains("初回 2027-02-28 500 JPY"));
    assert!(!active.iter().any(|n| n.kind == "trial_end"));

    let pause = json!({"expected_version":1,"command":{"kind":"pause","local_today":"2027-02-26"}});
    let paused = contracts::candidate(owner, id, Some(&record), &pause, now, false).unwrap();
    let reminders = notices::candidates(&paused, now).unwrap();
    let retained = reminders.iter().find(|n| n.key == deadline.key).unwrap();
    assert_eq!(retained.body, "解約期限 2027-02-27 18:00");
    assert!(reminders.iter().any(|n| n.kind == "trial_end"));
    assert!(!reminders.iter().any(|n| n.kind == "first"));
}

#[test]
fn month_end_cutoff_and_explicit_midnight_share_an_instant_but_not_a_calendar_day() {
    let now = fixed_clock("2027-02-26T01:00:00Z").now();
    let owner = UserId::new();
    let id = ContractId::new();
    let mut body = monthly(id);
    let terms = &mut body["command"]["terms"];
    terms["billing"]["origin"]["on"] = json!("2027-03-01");
    terms["billing"]["following"]["cadence"]["day"] = json!(1);
    for (days, time, expected) in [
        (
            1,
            None,
            json!({"kind":"date","date":"2027-02-28","utc_at":"2027-02-28T15:00:00Z"}),
        ),
        (
            0,
            Some("00:00:00"),
            json!({"kind":"instant","utc_at":"2027-02-28T15:00:00Z","zone":"Asia/Tokyo"}),
        ),
    ] {
        body["command"]["terms"]["deadline"] =
            json!({"kind":"before_renewal","days":days,"time":time});
        let r = contracts::candidate(owner, id, None, &body, now, false).unwrap();
        let page = |from, until| {
            let result = calendar::for_contract(
                &r,
                LocalDate::parse(from).unwrap(),
                LocalDate::parse(until).unwrap(),
                now,
            )
            .unwrap();
            result["items"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|row| row["occurrence_kind"] == "cancellation_deadline")
                .map(|row| row["time"].clone())
                .collect::<Vec<_>>()
        };
        let feb = page("2027-02-28", "2027-03-01");
        let mar = page("2027-03-01", "2027-03-02");
        assert_eq!(feb.len(), usize::from(time.is_none()));
        assert_eq!([feb, mar].concat(), vec![expected]);
        let reminders = notices::candidates(&r, now).unwrap();
        let notice = reminders.iter().find(|n| n.kind == "deadline").unwrap();
        assert_eq!(json!(notice.expires), "2027-02-28T15:00:00Z");
        assert_eq!(
            notice.body,
            if time.is_none() {
                "解約期限 2027-02-28まで"
            } else {
                "解約期限 2027-03-01 00:00"
            }
        );
    }
}
