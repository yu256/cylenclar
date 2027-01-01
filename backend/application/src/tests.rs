use crate::{
    action_states, auto_complete, calendar, contracts, events, notifications, pending_items,
    upcoming, ApplicationError, AutoCompleteReader, BatchActionStateInput, BatchEventActionItem,
    BatchOccurrenceActionItem, Clock, ContractInput, ContractOccurrenceReader,
    ContractOccurrenceWriter, ContractRecordReader, ContractRecordWriter, ContractTermsInput,
    EventInput, EventReader, EventWriter, NotificationDispatchWriter, NotificationPreferencesInput,
    NotificationPreferencesReader, NotificationPreferencesWriter, NotificationTargetReader,
    NotificationTargetWriter, PendingItemStatusFilter, PushSender, PushSubscriptionInput,
    PushSubscriptionReader, PushSubscriptionWriter, RepositoryError,
};
use async_trait::async_trait;
use cylenclar_domain::{
    ContractAutoSchedule, ContractBillingAnchorKind, ContractBillingCadence, ContractId,
    ContractOccurrence, ContractOccurrenceId, ContractScheduleConfig, ContractState,
    EventActionState, EventId, EventKind, LocalDate, LocalDateTime, NaturalKey,
    NotificationDispatch, NotificationDispatchId, NotificationPreferences, NotificationSourceId,
    NotificationStatus, NotificationTarget, NotificationTargetId, OccurrenceActionState,
    OccurrenceKind, OrdinaryEvent, ProjectionState, PushSubscription, PushSubscriptionId,
    RecurrenceRule, RecurrenceUnit, SourceType, TimezoneId, Title, UserId, UtcDateTime,
};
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
    events: RefCell<HashMap<EventId, OrdinaryEvent>>,
    contracts: RefCell<HashMap<ContractId, cylenclar_domain::ContractRecord>>,
    occurrences: RefCell<HashMap<ContractOccurrenceId, ContractOccurrence>>,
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

    fn occurrence_count_for_contract(&self, contract_id: ContractId) -> usize {
        self.occurrences
            .borrow()
            .values()
            .filter(|occurrence| occurrence.contract_id == contract_id)
            .count()
    }

    fn notification_target_count_for_occurrence_kind(
        &self,
        occurrence_kind: OccurrenceKind,
    ) -> usize {
        let targets = self.targets.borrow();
        let occurrences = self.occurrences.borrow();

        targets
            .values()
            .filter(|target| match target.source {
                NotificationSourceId::ContractOccurrence(occurrence_id) => occurrences
                    .get(&occurrence_id)
                    .map(|occurrence| occurrence.occurrence_kind == occurrence_kind)
                    .unwrap_or(false),
                NotificationSourceId::OrdinaryEvent(_) => false,
            })
            .count()
    }

    fn active_occurrence_count_for_kind(
        &self,
        contract_id: ContractId,
        occurrence_kind: OccurrenceKind,
    ) -> usize {
        self.occurrences
            .borrow()
            .values()
            .filter(|occurrence| {
                occurrence.contract_id == contract_id
                    && occurrence.occurrence_kind == occurrence_kind
                    && matches!(
                        occurrence.projection_state,
                        cylenclar_domain::ProjectionState::Active
                    )
            })
            .count()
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
impl ContractRecordWriter for MemoryRepository {
    async fn save_contract_record(
        &self,
        record: &cylenclar_domain::ContractRecord,
    ) -> Result<(), RepositoryError> {
        self.contracts
            .borrow_mut()
            .insert(record.contract.id, record.clone());
        Ok(())
    }

    async fn delete_contract(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
    ) -> Result<(), RepositoryError> {
        let should_remove = self
            .contracts
            .borrow()
            .get(&contract_id)
            .map(|record| record.contract.owner_id == owner_id)
            .unwrap_or(false);
        if should_remove {
            self.contracts.borrow_mut().remove(&contract_id);
        }
        Ok(())
    }
}

#[async_trait(?Send)]
impl ContractRecordReader for MemoryRepository {
    async fn get_contract_record(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
    ) -> Result<Option<cylenclar_domain::ContractRecord>, RepositoryError> {
        Ok(self
            .contracts
            .borrow()
            .get(&contract_id)
            .filter(|record| record.contract.owner_id == owner_id)
            .cloned())
    }

    async fn list_contract_records(
        &self,
        owner_id: UserId,
    ) -> Result<Vec<cylenclar_domain::ContractRecord>, RepositoryError> {
        Ok(self
            .contracts
            .borrow()
            .values()
            .filter(|record| record.contract.owner_id == owner_id)
            .cloned()
            .collect())
    }

    async fn list_contract_titles(
        &self,
        owner_id: UserId,
        contract_ids: &[ContractId],
    ) -> Result<Vec<(ContractId, Title)>, RepositoryError> {
        Ok(self
            .contracts
            .borrow()
            .values()
            .filter(|record| {
                record.contract.owner_id == owner_id && contract_ids.contains(&record.contract.id)
            })
            .map(|record| (record.contract.id, record.contract.title.clone()))
            .collect())
    }
}

#[async_trait(?Send)]
impl ContractOccurrenceWriter for MemoryRepository {
    async fn save_occurrences(
        &self,
        occurrences: &[ContractOccurrence],
    ) -> Result<(), RepositoryError> {
        let mut store = self.occurrences.borrow_mut();
        for occurrence in occurrences {
            store.insert(occurrence.id, occurrence.clone());
        }
        Ok(())
    }

    async fn update_occurrence(
        &self,
        occurrence: &ContractOccurrence,
    ) -> Result<(), RepositoryError> {
        self.occurrences
            .borrow_mut()
            .insert(occurrence.id, occurrence.clone());
        Ok(())
    }

    async fn delete_occurrences_for_contract(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
    ) -> Result<(), RepositoryError> {
        self.occurrences.borrow_mut().retain(|_, occurrence| {
            !(occurrence.owner_id == owner_id && occurrence.contract_id == contract_id)
        });
        Ok(())
    }

    async fn invalidate_missing_occurrences(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
        retain_natural_keys: &[NaturalKey],
        cutoff_at: LocalDateTime,
        now: UtcDateTime,
    ) -> Result<(), RepositoryError> {
        let mut store = self.occurrences.borrow_mut();
        for occurrence in store.values_mut() {
            if occurrence.owner_id == owner_id
                && occurrence.contract_id == contract_id
                && occurrence.occurs_local_at >= cutoff_at
                && !retain_natural_keys.contains(&occurrence.natural_key)
            {
                occurrence.invalidate(now);
            }
        }
        Ok(())
    }

    async fn invalidate_stale_occurrences(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
        current_terms_version: u32,
        now: UtcDateTime,
    ) -> Result<(), RepositoryError> {
        let mut store = self.occurrences.borrow_mut();
        for occurrence in store.values_mut() {
            if occurrence.owner_id == owner_id
                && occurrence.contract_id == contract_id
                && occurrence.terms_version < current_terms_version
                && matches!(occurrence.projection_state, ProjectionState::Active)
                && occurrence.action_state.is_pending()
            {
                occurrence.invalidate(now);
            }
        }
        Ok(())
    }
}

#[async_trait(?Send)]
impl ContractOccurrenceReader for MemoryRepository {
    async fn list_occurrences_for_contract(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
    ) -> Result<Vec<ContractOccurrence>, RepositoryError> {
        Ok(self
            .occurrences
            .borrow()
            .values()
            .filter(|occurrence| {
                occurrence.owner_id == owner_id && occurrence.contract_id == contract_id
            })
            .cloned()
            .collect())
    }

    async fn list_occurrences_in_range(
        &self,
        owner_id: UserId,
        from: LocalDateTime,
        to: LocalDateTime,
    ) -> Result<Vec<ContractOccurrence>, RepositoryError> {
        Ok(self
            .occurrences
            .borrow()
            .values()
            .filter(|occurrence| {
                occurrence.owner_id == owner_id
                    && occurrence.occurs_local_at >= from
                    && occurrence.occurs_local_at <= to
                    && matches!(occurrence.projection_state, ProjectionState::Active)
            })
            .cloned()
            .collect())
    }

    async fn list_all_occurrences(
        &self,
        owner_id: UserId,
    ) -> Result<Vec<ContractOccurrence>, RepositoryError> {
        Ok(self
            .occurrences
            .borrow()
            .values()
            .filter(|occurrence| {
                occurrence.owner_id == owner_id
                    && matches!(occurrence.projection_state, ProjectionState::Active)
            })
            .cloned()
            .collect())
    }

    async fn get_occurrence(
        &self,
        owner_id: UserId,
        occurrence_id: ContractOccurrenceId,
    ) -> Result<Option<ContractOccurrence>, RepositoryError> {
        Ok(self
            .occurrences
            .borrow()
            .get(&occurrence_id)
            .filter(|occurrence| occurrence.owner_id == owner_id)
            .cloned())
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
    ) -> Result<(), RepositoryError> {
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

#[async_trait(?Send)]
impl NotificationTargetReader for MemoryRepository {
    async fn list_due_notification_targets(
        &self,
        due_before: UtcDateTime,
        limit: usize,
    ) -> Result<Vec<NotificationTarget>, RepositoryError> {
        let mut targets = self
            .targets
            .borrow()
            .values()
            .filter(|target| {
                matches!(
                    target.status,
                    NotificationStatus::Pending | NotificationStatus::RetryWaiting
                ) && target.scheduled_utc_at <= due_before
            })
            .cloned()
            .collect::<Vec<_>>();
        targets.sort_by_key(|target| target.scheduled_utc_at);
        targets.truncate(limit);
        Ok(targets)
    }

    async fn get_notification_target(
        &self,
        target_id: NotificationTargetId,
    ) -> Result<Option<NotificationTarget>, RepositoryError> {
        Ok(self.targets.borrow().get(&target_id).cloned())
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

    async fn replace_notification_targets_batch(
        &self,
        owner_id: UserId,
        replacements: &[(NotificationSourceId, Vec<NotificationTarget>)],
    ) -> Result<(), RepositoryError> {
        let mut store = self.targets.borrow_mut();
        for (source, targets) in replacements {
            store.retain(|_, target| !(target.owner_id == owner_id && target.source == *source));
            for target in targets {
                store.insert(target.id, target.clone());
            }
        }
        Ok(())
    }

    async fn save_notification_target(
        &self,
        target: &NotificationTarget,
    ) -> Result<(), RepositoryError> {
        self.targets.borrow_mut().insert(target.id, target.clone());
        Ok(())
    }

    async fn save_notification_targets(
        &self,
        targets: &[NotificationTarget],
    ) -> Result<(), RepositoryError> {
        let mut store = self.targets.borrow_mut();
        for target in targets {
            store.insert(target.id, target.clone());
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

    async fn list_owners_with_pending_expired_occurrences(
        &self,
        cutoff: LocalDateTime,
    ) -> Result<Vec<UserId>, RepositoryError> {
        let owners: Vec<UserId> = self
            .occurrences
            .borrow()
            .values()
            .filter(|o| {
                matches!(o.projection_state, ProjectionState::Active)
                    && o.action_state == OccurrenceActionState::Pending
                    && o.occurs_local_at < cutoff
            })
            .map(|o| o.owner_id)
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

fn contract_input() -> ContractInput {
    ContractInput {
        title: "Streaming".to_owned(),
        notes: None,
        state: ContractState::Trial,
        pricing_schedule: Some(cylenclar_domain::PricingSchedule {
            limited: vec![],
            ongoing: cylenclar_domain::Money {
                amount: cylenclar_domain::Amount::parse(cylenclar_domain::Trimmed("9.99".into()))
                    .unwrap(),
                currency: cylenclar_domain::CurrencyCode::Usd,
            },
        }),
        terms: ContractTermsInput {
            timezone_id: TimezoneId::parse("Asia/Tokyo").unwrap(),
            service_start_at: LocalDate::parse("2026-03-01").unwrap(),
            free_trial_end_at: Some(LocalDate::parse("2026-03-14").unwrap()),
            first_charge_at: Some(LocalDate::parse("2026-03-15").unwrap()),
            auto_schedule: None,
            billing_rule: Some(
                RecurrenceRule::new(
                    1,
                    RecurrenceUnit::Months,
                    LocalDate::parse("2026-03-15").unwrap(),
                )
                .unwrap(),
            ),
            renewal_rule: None,
            cancellation_deadline_at: Some(LocalDateTime::parse("2026-03-12T09:00:00").unwrap()),
            cancellation_deadline_hours_before: None,
            cancellation_deadline_target_month: None,
            cancellation_deadline_anchor: None,
            cancellation_scheduled_at: None,
            service_end_at: None,
        },
    }
}

fn auto_contract_input(
    cadence: ContractBillingCadence,
    anchor_kind: ContractBillingAnchorKind,
) -> ContractInput {
    ContractInput {
        title: "Streaming".to_owned(),
        notes: None,
        state: ContractState::Active,
        pricing_schedule: Some(cylenclar_domain::PricingSchedule {
            limited: vec![],
            ongoing: cylenclar_domain::Money {
                amount: cylenclar_domain::Amount::parse(cylenclar_domain::Trimmed("9.99".into()))
                    .unwrap(),
                currency: cylenclar_domain::CurrencyCode::Usd,
            },
        }),
        terms: ContractTermsInput {
            timezone_id: TimezoneId::parse("Asia/Tokyo").unwrap(),
            service_start_at: LocalDate::parse("2026-01-10").unwrap(),
            free_trial_end_at: None,
            first_charge_at: None,
            auto_schedule: Some(ContractAutoSchedule {
                cadence,
                anchor_kind,
            }),
            billing_rule: None,
            renewal_rule: None,
            cancellation_deadline_at: None,
            cancellation_deadline_hours_before: None,
            cancellation_deadline_target_month: None,
            cancellation_deadline_anchor: None,
            cancellation_scheduled_at: None,
            service_end_at: None,
        },
    }
}

fn fixed_clock(now: &str) -> FixedClock {
    FixedClock {
        now: UtcDateTime::parse(now).unwrap(),
    }
}

fn mark_past_occurrences_as_paid(
    repository: &MemoryRepository,
    contract_id: ContractId,
    clock: &FixedClock,
) {
    let now_local = LocalDateTime::from_utc(clock.now(), &TimezoneId::parse("Asia/Tokyo").unwrap());
    let mut store = repository.occurrences.borrow_mut();
    for occurrence in store.values_mut() {
        if occurrence.contract_id == contract_id
            && occurrence.action_state.is_pending()
            && occurrence.occurs_local_at < now_local
        {
            occurrence
                .set_action_state(OccurrenceActionState::Paid, clock.now())
                .unwrap();
        }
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

fn contract_input_with_title(title: &str) -> ContractInput {
    let mut input = contract_input();
    input.title = title.to_owned();
    input
}

#[tokio::test]
async fn auto_schedule_month_end_projects_first_charge_and_month_end_recurrence() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-01-01T00:00:00Z");

    let created = contracts::create(
        &repository,
        &clock,
        owner_id,
        auto_contract_input(
            ContractBillingCadence::Monthly,
            ContractBillingAnchorKind::MonthEnd,
        ),
    )
    .await
    .unwrap();

    assert_eq!(
        created.terms.schedule_config,
        ContractScheduleConfig::Auto {
            auto_schedule: ContractAutoSchedule {
                cadence: ContractBillingCadence::Monthly,
                anchor_kind: ContractBillingAnchorKind::MonthEnd,
            },
        }
    );

    let actual = created
        .occurrences
        .iter()
        .take(5)
        .map(|occurrence| {
            format!(
                "{}:{:?}",
                occurrence.occurs_local_at.iso_string(),
                occurrence.occurrence_kind
            )
        })
        .collect::<Vec<_>>();
    let mut actual = actual;
    actual.sort();

    assert_eq!(
        actual,
        vec![
            "2026-01-10T00:00:00:FirstCharge".to_owned(),
            "2026-01-31T00:00:00:Billing".to_owned(),
            "2026-01-31T00:00:00:Renewal".to_owned(),
            "2026-02-28T00:00:00:Billing".to_owned(),
            "2026-02-28T00:00:00:Renewal".to_owned(),
        ]
    );
}

#[tokio::test]
async fn manual_schedule_response_preserves_manual_mode() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-01-01T00:00:00Z");

    let created = contracts::create(&repository, &clock, owner_id, contract_input())
        .await
        .unwrap();

    assert_eq!(
        created.terms.schedule_config,
        ContractScheduleConfig::Manual
    );
}

#[tokio::test]
async fn auto_schedule_charge_day_projects_same_day_monthly_recurrence() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-01-01T00:00:00Z");

    let created = contracts::create(
        &repository,
        &clock,
        owner_id,
        auto_contract_input(
            ContractBillingCadence::Monthly,
            ContractBillingAnchorKind::ChargeDay,
        ),
    )
    .await
    .unwrap();

    let actual = created
        .occurrences
        .iter()
        .take(5)
        .map(|occurrence| {
            format!(
                "{}:{:?}",
                occurrence.occurs_local_at.iso_string(),
                occurrence.occurrence_kind
            )
        })
        .collect::<Vec<_>>();
    let mut actual = actual;
    actual.sort();

    assert_eq!(
        actual,
        vec![
            "2026-01-10T00:00:00:FirstCharge".to_owned(),
            "2026-02-10T00:00:00:Billing".to_owned(),
            "2026-02-10T00:00:00:Renewal".to_owned(),
            "2026-03-10T00:00:00:Billing".to_owned(),
            "2026-03-10T00:00:00:Renewal".to_owned(),
        ]
    );
}

#[tokio::test]
async fn auto_schedule_month_start_projects_first_charge_and_month_boundaries() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-01-01T00:00:00Z");

    let created = contracts::create(
        &repository,
        &clock,
        owner_id,
        auto_contract_input(
            ContractBillingCadence::Monthly,
            ContractBillingAnchorKind::MonthStart,
        ),
    )
    .await
    .unwrap();

    let actual = created
        .occurrences
        .iter()
        .take(5)
        .map(|occurrence| {
            format!(
                "{}:{:?}",
                occurrence.occurs_local_at.iso_string(),
                occurrence.occurrence_kind
            )
        })
        .collect::<Vec<_>>();
    let mut actual = actual;
    actual.sort();

    assert_eq!(
        actual,
        vec![
            "2026-01-10T00:00:00:FirstCharge".to_owned(),
            "2026-02-01T00:00:00:Billing".to_owned(),
            "2026-02-01T00:00:00:Renewal".to_owned(),
            "2026-03-01T00:00:00:Billing".to_owned(),
            "2026-03-01T00:00:00:Renewal".to_owned(),
        ]
    );
}

#[tokio::test]
async fn auto_schedule_yearly_uses_free_trial_end_as_default_first_charge() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-01T00:00:00Z");
    let mut input = auto_contract_input(
        ContractBillingCadence::Yearly,
        ContractBillingAnchorKind::ChargeDay,
    );
    input.terms.service_start_at = LocalDate::parse("2026-03-01").unwrap();
    input.terms.free_trial_end_at = Some(LocalDate::parse("2026-03-15").unwrap());

    let created = contracts::create(&repository, &clock, owner_id, input)
        .await
        .unwrap();

    let actual = created
        .occurrences
        .iter()
        .take(4)
        .map(|occurrence| {
            format!(
                "{}:{:?}",
                occurrence.occurs_local_at.iso_string(),
                occurrence.occurrence_kind
            )
        })
        .collect::<Vec<_>>();
    let mut actual = actual;
    actual.sort();

    assert_eq!(
        actual,
        vec![
            "2026-03-15T00:00:00:FirstCharge".to_owned(),
            "2026-03-15T00:00:00:FreeTrialEnd".to_owned(),
            "2027-03-15T00:00:00:Billing".to_owned(),
            "2027-03-15T00:00:00:Renewal".to_owned(),
        ]
    );
}

#[tokio::test]
async fn calendar_merges_events_and_occurrences() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-01T00:00:00Z");

    events::create(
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
    let created = contracts::create(&repository, &clock, owner_id, contract_input())
        .await
        .unwrap();

    let calendar = calendar::list(
        &repository,
        owner_id,
        LocalDateTime::parse("2026-03-01T00:00:00").unwrap(),
        LocalDateTime::parse("2026-03-31T23:59:59").unwrap(),
    )
    .await
    .unwrap();

    let items = calendar
        .into_iter()
        .map(|item| (item.title, item.occurrence_kind, item.contract_id))
        .collect::<Vec<_>>();
    assert_eq!(
        items,
        vec![
            ("Rent".to_owned(), None, None),
            (
                "Streaming".to_owned(),
                Some(OccurrenceKind::CancellationDeadline),
                Some(created.contract.id),
            ),
            (
                "Streaming".to_owned(),
                Some(OccurrenceKind::FreeTrialEnd),
                Some(created.contract.id),
            ),
            (
                "Streaming".to_owned(),
                Some(OccurrenceKind::FirstCharge),
                Some(created.contract.id),
            ),
        ]
    );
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

    let calendar = calendar::list(
        &repository,
        owner_id,
        LocalDateTime::parse("2026-03-09T00:00:00").unwrap(),
        LocalDateTime::parse("2026-03-11T23:59:59").unwrap(),
    )
    .await
    .unwrap();

    // Tokyo 09:00 JST = 2026-03-10T00:00:00Z
    // NY    09:00 EDT = 2026-03-10T13:00:00Z (DST active in March)
    assert_eq!(calendar[0].title, "Tokyo Morning");
    assert_eq!(
        calendar[0].utc_at,
        UtcDateTime::parse("2026-03-10T00:00:00Z").unwrap()
    );
    assert_eq!(calendar[1].title, "NY Morning");
    assert_eq!(
        calendar[1].utc_at,
        UtcDateTime::parse("2026-03-10T13:00:00Z").unwrap()
    );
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

    let items = upcoming::list(&repository, &clock, owner_id, 10)
        .await
        .unwrap();

    assert_eq!(items.len(), 1);
    assert_eq!(items[0].contract_id, None);
    // Asia/Tokyo 09:00 JST = 00:00 UTC
    assert_eq!(
        items[0].utc_at,
        UtcDateTime::parse("2026-03-05T00:00:00Z").unwrap()
    );
}

#[tokio::test]
async fn upcoming_contract_items_contain_contract_id() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-01T00:00:00Z");

    let created = contracts::create(&repository, &clock, owner_id, contract_input())
        .await
        .unwrap();

    let items = upcoming::list(&repository, &clock, owner_id, 20)
        .await
        .unwrap();

    assert!(items
        .iter()
        .any(|item| item.contract_id == Some(created.contract.id)));
}

#[tokio::test]
async fn contract_update_preserves_occurrence_identity_when_natural_key_matches() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-01T00:00:00Z");

    let created = contracts::create(&repository, &clock, owner_id, contract_input())
        .await
        .unwrap();
    let first_occurrence_id = created.occurrences.first().unwrap().id;
    let contract_id = created.contract.id;

    let mut updated_input = contract_input();
    updated_input.notes = Some("Updated notes".to_owned());
    let updated = contracts::update(&repository, &clock, owner_id, contract_id, updated_input)
        .await
        .unwrap();

    assert_eq!(updated.occurrences.first().unwrap().id, first_occurrence_id);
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

    let jobs = notifications::claim_due(&repository, &clock, 10)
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
async fn contract_delete_removes_occurrences_and_notification_targets() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-01T00:00:00Z");

    let contract = contracts::create(&repository, &clock, owner_id, contract_input())
        .await
        .unwrap();

    assert!(repository.occurrence_count_for_contract(contract.contract.id) > 0);
    assert!(repository.notification_target_count() > 0);

    contracts::delete(&repository, owner_id, contract.contract.id)
        .await
        .unwrap();

    assert_eq!(
        contracts::get(&repository, &clock, owner_id, contract.contract.id).await,
        Err(crate::ApplicationError::not_found("contract"))
    );
    assert_eq!(
        repository.occurrence_count_for_contract(contract.contract.id),
        0
    );
    assert_eq!(repository.notification_target_count(), 0);
}

#[tokio::test]
async fn contract_occurrence_lookup_rejects_occurrence_from_different_contract() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-01T00:00:00Z");

    let first_contract = contracts::create(
        &repository,
        &clock,
        owner_id,
        contract_input_with_title("Streaming"),
    )
    .await
    .unwrap();
    let second_contract = contracts::create(
        &repository,
        &clock,
        owner_id,
        contract_input_with_title("Hosting"),
    )
    .await
    .unwrap();

    assert_eq!(
        contracts::get_occurrence(
            &repository,
            owner_id,
            second_contract.contract.id,
            first_contract.occurrences[0].id,
        )
        .await,
        Err(crate::ApplicationError::not_found("contract_occurrence"))
    );
}

#[tokio::test]
async fn contract_occurrence_action_state_persists_paid_state() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-01T00:00:00Z");

    let contract = contracts::create(&repository, &clock, owner_id, contract_input())
        .await
        .unwrap();
    let first_charge = contract
        .occurrences
        .iter()
        .find(|occurrence| occurrence.occurrence_kind == OccurrenceKind::FirstCharge)
        .unwrap();

    assert_eq!(
        repository.notification_target_count_for_source(NotificationSourceId::ContractOccurrence(
            first_charge.id,
        ),),
        1
    );

    let updated = contracts::update_occurrence_action_state(
        &repository,
        &clock,
        owner_id,
        contract.contract.id,
        first_charge.id,
        cylenclar_domain::OccurrenceActionState::Paid,
    )
    .await
    .unwrap();

    assert_eq!(
        updated.occurrence.action_state,
        cylenclar_domain::OccurrenceActionState::Paid
    );
    assert_eq!(
        contracts::get_occurrence(&repository, owner_id, contract.contract.id, first_charge.id)
            .await
            .unwrap()
            .occurrence
            .action_state,
        cylenclar_domain::OccurrenceActionState::Paid
    );
    assert_eq!(
        repository.notification_target_count_for_source(NotificationSourceId::ContractOccurrence(
            first_charge.id,
        ),),
        0
    );
}

#[tokio::test]
async fn contract_occurrence_action_state_restores_notification_target_when_reopened() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-01T00:00:00Z");

    let contract = contracts::create(&repository, &clock, owner_id, contract_input())
        .await
        .unwrap();
    let first_charge = contract
        .occurrences
        .iter()
        .find(|occurrence| occurrence.occurrence_kind == OccurrenceKind::FirstCharge)
        .unwrap();

    contracts::update_occurrence_action_state(
        &repository,
        &clock,
        owner_id,
        contract.contract.id,
        first_charge.id,
        cylenclar_domain::OccurrenceActionState::Paid,
    )
    .await
    .unwrap();

    let reopened = contracts::update_occurrence_action_state(
        &repository,
        &clock,
        owner_id,
        contract.contract.id,
        first_charge.id,
        cylenclar_domain::OccurrenceActionState::Pending,
    )
    .await
    .unwrap();

    assert_eq!(
        reopened.occurrence.action_state,
        cylenclar_domain::OccurrenceActionState::Pending
    );
    assert_eq!(
        repository.notification_target_count_for_source(NotificationSourceId::ContractOccurrence(
            first_charge.id,
        ),),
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
async fn notification_preferences_toggle_reprojects_contract_targets() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-01T00:00:00Z");

    contracts::create(&repository, &clock, owner_id, contract_input())
        .await
        .unwrap();

    assert_eq!(
        repository
            .notification_target_count_for_occurrence_kind(OccurrenceKind::CancellationDeadline),
        1
    );
    // FreeTrialEnd default is 0 (notify at time of event)
    assert_eq!(
        repository.notification_target_count_for_occurrence_kind(OccurrenceKind::FreeTrialEnd),
        1
    );
    assert_eq!(
        repository.notification_target_count_for_occurrence_kind(OccurrenceKind::FirstCharge),
        1
    );

    let disabled = notifications::update_preferences(
        &repository,
        &clock,
        owner_id,
        NotificationPreferencesInput {
            ordinary_event_enabled: true,
            contract_enabled: false,
        },
    )
    .await
    .unwrap();
    assert!(!disabled.contract_enabled);
    // All contract notifications disabled
    assert_eq!(
        repository
            .notification_target_count_for_occurrence_kind(OccurrenceKind::CancellationDeadline),
        0
    );
    assert_eq!(
        repository.notification_target_count_for_occurrence_kind(OccurrenceKind::FreeTrialEnd),
        0
    );
    assert_eq!(
        repository.notification_target_count_for_occurrence_kind(OccurrenceKind::FirstCharge),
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
    assert!(enabled.contract_enabled);
    assert_eq!(
        repository
            .notification_target_count_for_occurrence_kind(OccurrenceKind::CancellationDeadline),
        1
    );
    // FreeTrialEnd now has a notification target (0 minutes = at-time)
    assert_eq!(
        repository.notification_target_count_for_occurrence_kind(OccurrenceKind::FreeTrialEnd),
        1
    );
}

#[tokio::test]
async fn contract_update_removes_trial_end_occurrence_from_view_and_targets() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-01T00:00:00Z");

    let created = contracts::create(&repository, &clock, owner_id, contract_input())
        .await
        .unwrap();

    assert_eq!(
        repository
            .active_occurrence_count_for_kind(created.contract.id, OccurrenceKind::FreeTrialEnd),
        1
    );
    // FreeTrialEnd default is 0 (notify at time of event)
    assert_eq!(
        repository.notification_target_count_for_occurrence_kind(OccurrenceKind::FreeTrialEnd),
        1
    );

    let mut updated_input = contract_input();
    updated_input.terms.free_trial_end_at = None;
    let updated = contracts::update(
        &repository,
        &clock,
        owner_id,
        created.contract.id,
        updated_input,
    )
    .await
    .unwrap();

    assert!(!updated
        .occurrences
        .iter()
        .any(|occurrence| occurrence.occurrence_kind == OccurrenceKind::FreeTrialEnd));
    assert_eq!(
        repository
            .active_occurrence_count_for_kind(created.contract.id, OccurrenceKind::FreeTrialEnd),
        0
    );
    assert_eq!(
        repository.notification_target_count_for_occurrence_kind(OccurrenceKind::FreeTrialEnd),
        0
    );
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

    let jobs = notifications::claim_due(&repository, &clock, 10)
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

    let jobs = notifications::claim_due(&repository, &clock, 10)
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
async fn claim_due_notifications_ignores_future_targets_and_respects_limit() {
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

    let jobs = notifications::claim_due(&repository, &clock, 1)
        .await
        .unwrap();

    assert_eq!(jobs.len(), 1);
    assert_eq!(
        repository
            .notification_target(jobs[0].target_id)
            .unwrap()
            .status,
        NotificationStatus::Claimed
    );
}

#[tokio::test]
async fn claim_due_notifications_does_not_return_already_claimed_targets() {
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

    let first_jobs = notifications::claim_due(&repository, &clock, 10)
        .await
        .unwrap();
    let second_jobs = notifications::claim_due(&repository, &clock, 10)
        .await
        .unwrap();

    assert_eq!(first_jobs.len(), 1);
    assert!(second_jobs.is_empty());
    assert_eq!(
        repository
            .notification_target(first_jobs[0].target_id)
            .unwrap()
            .status,
        NotificationStatus::Claimed
    );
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
    contracts::create(&repository, &clock, owner_id, contract_input())
        .await
        .unwrap();

    let items = upcoming::list(&repository, &clock, owner_id, 10)
        .await
        .unwrap();
    let titles = items.into_iter().map(|item| item.title).collect::<Vec<_>>();

    assert_eq!(titles, vec!["Soon".to_owned()]);
}

// --- auto_complete tests ---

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
async fn auto_complete_marks_expired_billing_occurrence_as_paid() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let creation_clock = fixed_clock("2026-03-01T00:00:00Z");

    let mut input = contract_input();
    input.terms.cancellation_deadline_at = None;
    contracts::create(&repository, &creation_clock, owner_id, input)
        .await
        .unwrap();

    let occurrences = repository.list_all_occurrences(owner_id).await.unwrap();
    let billing_pending: Vec<_> = occurrences
        .iter()
        .filter(|o| {
            o.occurrence_kind == OccurrenceKind::Billing
                && o.action_state == OccurrenceActionState::Pending
        })
        .collect();
    assert!(
        !billing_pending.is_empty(),
        "should have pending billing occurrences"
    );

    let later_clock = fixed_clock("2026-06-01T00:00:00Z");
    let report = auto_complete::run(&repository, &later_clock).await.unwrap();
    assert!(report.completed_occurrences > 0);

    let occurrences_after = repository.list_all_occurrences(owner_id).await.unwrap();
    for occurrence in &occurrences_after {
        if occurrence.occurrence_kind == OccurrenceKind::Billing {
            let occurs_at = occurrence
                .occurs_local_at
                .to_utc(&occurrence.timezone_id)
                .unwrap();
            if occurs_at < later_clock.now() {
                assert_eq!(occurrence.action_state, OccurrenceActionState::Paid);
            }
        }
    }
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
    assert_eq!(report.completed_occurrences, 0);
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
async fn batch_update_completes_event_and_occurrence() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-10T00:00:00Z");

    let event = events::create(
        &repository,
        &clock,
        owner_id,
        event_input(
            "Meeting",
            "2026-03-15T10:00:00",
            EventKind::Meeting,
            NOTIFY_1_DAY,
        ),
    )
    .await
    .unwrap();

    let contract = contracts::create(&repository, &clock, owner_id, contract_input())
        .await
        .unwrap();
    let first_charge = contract
        .occurrences
        .iter()
        .find(|occurrence| occurrence.occurrence_kind == OccurrenceKind::FirstCharge)
        .unwrap();

    assert_eq!(
        repository
            .notification_target_count_for_source(NotificationSourceId::OrdinaryEvent(event.id,)),
        1
    );
    assert_eq!(
        repository.notification_target_count_for_source(NotificationSourceId::ContractOccurrence(
            first_charge.id,
        ),),
        1
    );

    let results = action_states::batch_update(
        &repository,
        &clock,
        owner_id,
        BatchActionStateInput {
            events: vec![BatchEventActionItem {
                event_id: event.id,
                action_state: EventActionState::Completed,
            }],
            occurrences: vec![BatchOccurrenceActionItem {
                contract_id: contract.contract.id,
                occurrence_id: first_charge.id,
                action_state: OccurrenceActionState::Paid,
            }],
        },
    )
    .await
    .unwrap();

    assert_eq!(results.len(), 2);
    assert!(results.iter().all(|r| r.ok));
    assert_eq!(results[0].source_type, SourceType::OrdinaryEvent);
    assert_eq!(results[1].source_type, SourceType::ContractOccurrence);
    assert_eq!(
        events::get(&repository, owner_id, event.id)
            .await
            .unwrap()
            .action_state,
        EventActionState::Completed
    );
    assert_eq!(
        contracts::get_occurrence(&repository, owner_id, contract.contract.id, first_charge.id)
            .await
            .unwrap()
            .occurrence
            .action_state,
        OccurrenceActionState::Paid
    );
    assert_eq!(
        repository
            .notification_target_count_for_source(NotificationSourceId::OrdinaryEvent(event.id,)),
        0
    );
    assert_eq!(
        repository.notification_target_count_for_source(NotificationSourceId::ContractOccurrence(
            first_charge.id,
        ),),
        0
    );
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
            occurrences: vec![],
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
            occurrences: vec![],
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
        BatchActionStateInput {
            events: vec![],
            occurrences: vec![],
        },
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
            occurrences: vec![],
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
        BatchActionStateInput {
            events,
            occurrences: vec![],
        },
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
async fn pending_items_includes_pending_event_and_occurrence() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-01T00:00:00Z");

    events::create(
        &repository,
        &clock,
        owner_id,
        event_input(
            "Pending Event",
            "2026-03-05T09:00:00",
            EventKind::General,
            NOTIFY_1_DAY,
        ),
    )
    .await
    .unwrap();
    contracts::create(&repository, &clock, owner_id, contract_input())
        .await
        .unwrap();

    let items = pending_items::list(
        &repository,
        &clock,
        owner_id,
        PendingItemStatusFilter::Pending,
        Some(7),
        Some(30),
    )
    .await
    .unwrap();

    assert!(items.iter().any(|i| i.title == "Pending Event"));
    assert!(items
        .iter()
        .any(|i| i.source_type == cylenclar_domain::SourceType::ContractOccurrence));
}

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

    let items = pending_items::list(
        &repository,
        &clock,
        owner_id,
        PendingItemStatusFilter::Pending,
        Some(7),
        Some(30),
    )
    .await
    .unwrap();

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

    let items = pending_items::list(
        &repository,
        &clock,
        owner_id,
        PendingItemStatusFilter::All,
        Some(7),
        Some(30),
    )
    .await
    .unwrap();

    assert_eq!(items.len(), 1);
    assert_eq!(items[0].title, "Done");
}

#[tokio::test]
async fn pending_items_marks_past_items_as_overdue() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    // Clock is after the event time (JST 09:00 = UTC 00:00)
    let clock = fixed_clock("2026-03-06T00:00:00Z");

    events::create(
        &repository,
        // Use an earlier clock for creation so domain validation passes
        &fixed_clock("2026-03-01T00:00:00Z"),
        owner_id,
        event_input(
            "Past",
            "2026-03-04T09:00:00",
            EventKind::Deadline,
            NOTIFY_1_DAY,
        ),
    )
    .await
    .unwrap();

    let items = pending_items::list(
        &repository,
        &clock,
        owner_id,
        PendingItemStatusFilter::Pending,
        Some(7),
        Some(30),
    )
    .await
    .unwrap();

    assert_eq!(items.len(), 1);
    assert!(items[0].is_overdue);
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

    let items = pending_items::list(
        &repository,
        &clock,
        owner_id,
        PendingItemStatusFilter::All,
        Some(3),
        Some(5),
    )
    .await
    .unwrap();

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

    let items = pending_items::list(
        &repository,
        &clock,
        owner_id,
        PendingItemStatusFilter::All,
        Some(7),
        Some(30),
    )
    .await
    .unwrap();

    let titles: Vec<&str> = items.iter().map(|i| i.title.as_str()).collect();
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

    let items = pending_items::list(
        &repository,
        &clock,
        owner_id,
        PendingItemStatusFilter::All,
        None,
        None,
    )
    .await
    .unwrap();

    assert_eq!(items.len(), 1);
    assert_eq!(items[0].title, "Far");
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

    let jobs = notifications::claim_due(&repository, &clock, 10)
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
async fn dispatch_sends_notification_with_occurrence_action_data() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let create_clock = fixed_clock("2026-03-01T00:00:00Z");

    let mut input = contract_input();
    input.terms.cancellation_deadline_at = None;
    let created = contracts::create(&repository, &create_clock, owner_id, input)
        .await
        .unwrap();
    let billing_occurrence = created
        .occurrences
        .iter()
        .find(|o| o.occurrence_kind == OccurrenceKind::Billing)
        .unwrap()
        .clone();
    let contract_id = created.contract.id;

    notifications::add_push_subscription(
        &repository,
        &create_clock,
        owner_id,
        PushSubscriptionInput {
            endpoint: "https://example.com".to_owned(),
            p256dh: "key".to_owned(),
            auth: "auth".to_owned(),
        },
    )
    .await
    .unwrap();

    // billing occurrence is 2026-04-15 JST; Standard policy = 24h before
    // → scheduled at 2026-04-14T00:00:00 JST = 2026-04-13T15:00:00Z
    let dispatch_clock = fixed_clock("2026-04-14T00:00:00Z");

    let jobs = notifications::claim_due(&repository, &dispatch_clock, 100)
        .await
        .unwrap();
    let billing_job = jobs
        .iter()
        .find(|j| {
            let target = repository.notification_target(j.target_id).unwrap();
            target.source == NotificationSourceId::ContractOccurrence(billing_occurrence.id)
        })
        .expect("billing occurrence should have a notification job");

    let sender = CapturingSender::new();
    notifications::dispatch(&repository, &dispatch_clock, billing_job.target_id, &sender)
        .await
        .unwrap();

    let messages = sender.captured_messages();
    assert_eq!(messages.len(), 1);
    let action_data = messages[0].action_data.as_ref().unwrap();
    assert_eq!(
        action_data.source_type,
        cylenclar_domain::SourceType::ContractOccurrence
    );
    assert_eq!(action_data.source_id, billing_occurrence.id.to_string());
    assert_eq!(action_data.contract_id, Some(contract_id.to_string()));
    assert_eq!(
        simd_json::to_string(&action_data.completed_state).unwrap(),
        r#""paid""#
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

    let jobs = notifications::claim_due(&repository, &clock, 10)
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
async fn claim_due_picks_up_retry_waiting_target_for_reattempt() {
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
    let jobs = notifications::claim_due(&repository, &clock, 10)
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

    // Second claim: RetryWaiting target should be picked up again
    let retry_jobs = notifications::claim_due(&repository, &clock, 10)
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

#[tokio::test]
async fn cadence_change_from_monthly_to_yearly_reduces_billing_occurrences() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-01T00:00:00Z");

    let monthly_input = auto_contract_input(
        ContractBillingCadence::Monthly,
        ContractBillingAnchorKind::ChargeDay,
    );
    let created = contracts::create(&repository, &clock, owner_id, monthly_input)
        .await
        .unwrap();

    let mut yearly_input = auto_contract_input(
        ContractBillingCadence::Yearly,
        ContractBillingAnchorKind::ChargeDay,
    );
    yearly_input.terms.service_start_at = LocalDate::parse("2026-01-10").unwrap();
    let updated = contracts::update(
        &repository,
        &clock,
        owner_id,
        created.contract.id,
        yearly_input,
    )
    .await
    .unwrap();

    let billing_count = updated
        .occurrences
        .iter()
        .filter(|o| matches!(o.occurrence_kind, OccurrenceKind::Billing))
        .count();
    assert_eq!(billing_count, 2);
}

#[tokio::test]
async fn cadence_change_removes_old_monthly_billing_from_overview() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-01T00:00:00Z");

    let monthly_input = auto_contract_input(
        ContractBillingCadence::Monthly,
        ContractBillingAnchorKind::ChargeDay,
    );
    let created = contracts::create(&repository, &clock, owner_id, monthly_input)
        .await
        .unwrap();
    let contract_id = created.contract.id;

    let mut yearly_input = auto_contract_input(
        ContractBillingCadence::Yearly,
        ContractBillingAnchorKind::ChargeDay,
    );
    yearly_input.terms.service_start_at = LocalDate::parse("2026-01-10").unwrap();
    contracts::update(&repository, &clock, owner_id, contract_id, yearly_input)
        .await
        .unwrap();

    let overview = contracts::get(&repository, &clock, owner_id, contract_id)
        .await
        .unwrap();
    let billing_count = overview
        .occurrences
        .iter()
        .filter(|o| matches!(o.occurrence_kind, OccurrenceKind::Billing))
        .count();
    assert_eq!(billing_count, 2);
}

#[tokio::test]
async fn title_only_update_keeps_paid_billing_visible_in_overview() {
    let owner_id = UserId::new();
    let repository = MemoryRepository::default();
    let clock = fixed_clock("2026-03-01T00:00:00Z");

    let input = auto_contract_input(
        ContractBillingCadence::Monthly,
        ContractBillingAnchorKind::ChargeDay,
    );
    let created = contracts::create(&repository, &clock, owner_id, input)
        .await
        .unwrap();
    let contract_id = created.contract.id;
    mark_past_occurrences_as_paid(&repository, contract_id, &clock);
    let paid_count_before_update = contracts::get(&repository, &clock, owner_id, contract_id)
        .await
        .unwrap()
        .occurrences
        .iter()
        .filter(|o| !o.action_state.is_pending())
        .count();
    assert_eq!(paid_count_before_update, 2);

    let mut title_only_input = auto_contract_input(
        ContractBillingCadence::Monthly,
        ContractBillingAnchorKind::ChargeDay,
    );
    title_only_input.title = "Renamed".to_owned();
    contracts::update(&repository, &clock, owner_id, contract_id, title_only_input)
        .await
        .unwrap();

    let overview = contracts::get(&repository, &clock, owner_id, contract_id)
        .await
        .unwrap();
    let paid_count = overview
        .occurrences
        .iter()
        .filter(|o| !o.action_state.is_pending())
        .count();
    assert_eq!(paid_count, 2);
}

#[test]
fn contract_prices_distinguish_free_from_unset_and_reject_invalid_terms() {
    let body = |field: &str| {
        let json = format!(
            r#"{{
            "title":"Plan","state":"active",{field}
            "terms":{{"timezone_id":"UTC","service_start_at":"2026-01-01"}}
        }}"#
        );
        simd_json::from_slice::<ContractInput>(&mut json.into_bytes())
    };
    assert_eq!(
        body(r#""pricing_schedule":null,"#)
            .unwrap()
            .pricing_schedule,
        None
    );
    let input =
        body(r#""pricing_schedule":{"limited":[],"ongoing":{"amount":"0","currency":"JPY"}},"#)
            .unwrap();
    assert_eq!(
        input.pricing_schedule.unwrap().ongoing.amount.to_string(),
        "0"
    );
    for invalid in [
        r#""pricing_schedule":{"limited":[]},"#,
        r#""pricing_schedule":{"limited":[],"ongoing":{"amount":"x","currency":"JPY"}},"#,
        r#""pricing_schedule":{"limited":[],"ongoing":{"amount":"1","currency":"XXX"}},"#,
        r#""pricing_schedule":{"limited":[{"price":{"amount":"1","currency":"JPY"},"cycles":0}],"ongoing":{"amount":"10","currency":"JPY"}},"#,
    ] {
        assert!(body(invalid).is_err(), "{invalid}");
    }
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
async fn claim_scheduled_jobs_auto_completes_expired_events_before_claiming_notifications() {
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
        NotificationTargetReader::list_due_notification_targets(&repository, run_clock.now(), 100)
            .await
            .unwrap();
    assert_eq!(due_targets.len(), 1);

    let (report, jobs) = notifications::claim_scheduled_jobs(&repository, &run_clock)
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
async fn claim_scheduled_jobs_keeps_due_notifications_for_future_events() {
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
        NotificationTargetReader::list_due_notification_targets(&repository, run_clock.now(), 100)
            .await
            .unwrap();
    assert_eq!(due_targets.len(), 1);

    let (report, jobs) = notifications::claim_scheduled_jobs(&repository, &run_clock)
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
