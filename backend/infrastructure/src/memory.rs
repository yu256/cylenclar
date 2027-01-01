use async_trait::async_trait;
use cylenclar_application::{
    AutoCompleteReader, ContractOccurrenceReader, ContractOccurrenceWriter, ContractRecordReader,
    ContractRecordWriter, EventReader, EventWriter, NotificationDispatchWriter,
    NotificationPreferencesReader, NotificationPreferencesWriter, NotificationTargetReader,
    NotificationTargetWriter, PushSubscriptionReader, PushSubscriptionWriter, RepositoryError,
};
use cylenclar_domain::{
    ContractId, ContractOccurrence, ContractOccurrenceId, ContractRecord, EventActionState,
    EventId, LocalDateTime, NaturalKey, NotificationDispatch, NotificationDispatchId,
    NotificationPreferences, NotificationSourceId, NotificationStatus, NotificationTarget,
    NotificationTargetId, OccurrenceActionState, OrdinaryEvent, ProjectionState, PushSubscription,
    PushSubscriptionId, UserId, UtcDateTime,
};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, OnceLock},
};

#[derive(Default)]
struct MemoryState {
    events: HashMap<EventId, OrdinaryEvent>,
    contracts: HashMap<ContractId, ContractRecord>,
    occurrences: HashMap<ContractOccurrenceId, ContractOccurrence>,
    preferences: HashMap<UserId, NotificationPreferences>,
    subscriptions: HashMap<PushSubscriptionId, PushSubscription>,
    targets: HashMap<NotificationTargetId, NotificationTarget>,
    dispatches: HashMap<NotificationDispatchId, NotificationDispatch>,
}

#[derive(Clone, Default)]
pub struct SharedMemoryRepository {
    state: Arc<Mutex<MemoryState>>,
}

static MEMORY_REPOSITORY: OnceLock<SharedMemoryRepository> = OnceLock::new();

pub fn shared_memory_repository() -> SharedMemoryRepository {
    MEMORY_REPOSITORY
        .get_or_init(SharedMemoryRepository::default)
        .clone()
}

impl SharedMemoryRepository {
    async fn save_event(&self, event: &OrdinaryEvent) -> Result<(), RepositoryError> {
        self.state
            .lock()
            .unwrap()
            .events
            .insert(event.id, event.clone());
        Ok(())
    }

    async fn delete_event(
        &self,
        owner_id: UserId,
        event_id: EventId,
    ) -> Result<(), RepositoryError> {
        let mut state = self.state.lock().unwrap();
        if state
            .events
            .get(&event_id)
            .map(|event| event.owner_id == owner_id)
            .unwrap_or(false)
        {
            state.events.remove(&event_id);
        }
        Ok(())
    }

    async fn get_event(
        &self,
        owner_id: UserId,
        event_id: EventId,
    ) -> Result<Option<OrdinaryEvent>, RepositoryError> {
        Ok(self
            .state
            .lock()
            .unwrap()
            .events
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
            .state
            .lock()
            .unwrap()
            .events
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
            .state
            .lock()
            .unwrap()
            .events
            .values()
            .filter(|event| event.owner_id == owner_id)
            .cloned()
            .collect())
    }

    async fn save_contract_record(&self, record: &ContractRecord) -> Result<(), RepositoryError> {
        self.state
            .lock()
            .unwrap()
            .contracts
            .insert(record.contract.id, record.clone());
        Ok(())
    }

    async fn delete_contract(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
    ) -> Result<(), RepositoryError> {
        let mut state = self.state.lock().unwrap();
        if state
            .contracts
            .get(&contract_id)
            .map(|record| record.contract.owner_id == owner_id)
            .unwrap_or(false)
        {
            state.contracts.remove(&contract_id);
        }
        Ok(())
    }

    async fn get_contract_record(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
    ) -> Result<Option<ContractRecord>, RepositoryError> {
        Ok(self
            .state
            .lock()
            .unwrap()
            .contracts
            .get(&contract_id)
            .filter(|record| record.contract.owner_id == owner_id)
            .cloned())
    }

    async fn list_contract_records(
        &self,
        owner_id: UserId,
    ) -> Result<Vec<ContractRecord>, RepositoryError> {
        Ok(self
            .state
            .lock()
            .unwrap()
            .contracts
            .values()
            .filter(|record| record.contract.owner_id == owner_id)
            .cloned()
            .collect())
    }

    async fn list_contract_titles(
        &self,
        owner_id: UserId,
        contract_ids: &[ContractId],
    ) -> Result<Vec<(ContractId, cylenclar_domain::Title)>, RepositoryError> {
        Ok(self
            .state
            .lock()
            .unwrap()
            .contracts
            .values()
            .filter(|record| {
                record.contract.owner_id == owner_id && contract_ids.contains(&record.contract.id)
            })
            .map(|record| (record.contract.id, record.contract.title.clone()))
            .collect())
    }

    async fn save_occurrences(
        &self,
        occurrences: &[ContractOccurrence],
    ) -> Result<(), RepositoryError> {
        let mut state = self.state.lock().unwrap();
        for occurrence in occurrences {
            state.occurrences.insert(occurrence.id, occurrence.clone());
        }
        Ok(())
    }

    async fn update_occurrence(
        &self,
        occurrence: &ContractOccurrence,
    ) -> Result<(), RepositoryError> {
        self.state
            .lock()
            .unwrap()
            .occurrences
            .insert(occurrence.id, occurrence.clone());
        Ok(())
    }

    async fn delete_occurrences_for_contract(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
    ) -> Result<(), RepositoryError> {
        self.state
            .lock()
            .unwrap()
            .occurrences
            .retain(|_, occurrence| {
                !(occurrence.owner_id == owner_id && occurrence.contract_id == contract_id)
            });
        Ok(())
    }

    async fn list_occurrences_for_contract(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
    ) -> Result<Vec<ContractOccurrence>, RepositoryError> {
        Ok(self
            .state
            .lock()
            .unwrap()
            .occurrences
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
            .state
            .lock()
            .unwrap()
            .occurrences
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
            .state
            .lock()
            .unwrap()
            .occurrences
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
            .state
            .lock()
            .unwrap()
            .occurrences
            .get(&occurrence_id)
            .filter(|occurrence| occurrence.owner_id == owner_id)
            .cloned())
    }

    async fn invalidate_missing_occurrences(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
        retain_natural_keys: &[NaturalKey],
        cutoff_at: LocalDateTime,
        now: UtcDateTime,
    ) -> Result<(), RepositoryError> {
        let mut state = self.state.lock().unwrap();
        for occurrence in state.occurrences.values_mut() {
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
        let mut state = self.state.lock().unwrap();
        for occurrence in state.occurrences.values_mut() {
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

    async fn get_notification_preferences(
        &self,
        owner_id: UserId,
    ) -> Result<Option<NotificationPreferences>, RepositoryError> {
        Ok(self
            .state
            .lock()
            .unwrap()
            .preferences
            .get(&owner_id)
            .cloned())
    }

    async fn save_notification_preferences(
        &self,
        preferences: &NotificationPreferences,
    ) -> Result<(), RepositoryError> {
        self.state
            .lock()
            .unwrap()
            .preferences
            .insert(preferences.owner_id, preferences.clone());
        Ok(())
    }

    async fn list_push_subscriptions(
        &self,
        owner_id: UserId,
    ) -> Result<Vec<PushSubscription>, RepositoryError> {
        Ok(self
            .state
            .lock()
            .unwrap()
            .subscriptions
            .values()
            .filter(|subscription| subscription.owner_id == owner_id)
            .cloned()
            .collect())
    }

    async fn save_push_subscription(
        &self,
        subscription: &PushSubscription,
    ) -> Result<(), RepositoryError> {
        self.state
            .lock()
            .unwrap()
            .subscriptions
            .insert(subscription.id, subscription.clone());
        Ok(())
    }

    async fn delete_push_subscription(
        &self,
        owner_id: UserId,
        subscription_id: PushSubscriptionId,
    ) -> Result<bool, RepositoryError> {
        let mut state = self.state.lock().unwrap();
        if let Some(subscription) = state.subscriptions.get(&subscription_id) {
            if subscription.owner_id == owner_id {
                state.subscriptions.remove(&subscription_id);
                return Ok(true);
            }
        }
        Ok(false)
    }

    async fn replace_notification_targets(
        &self,
        owner_id: UserId,
        source: NotificationSourceId,
        targets: Vec<NotificationTarget>,
    ) -> Result<(), RepositoryError> {
        let mut state = self.state.lock().unwrap();
        state
            .targets
            .retain(|_, target| !(target.owner_id == owner_id && target.source == source));
        for target in targets {
            state.targets.insert(target.id, target);
        }
        Ok(())
    }

    async fn list_due_notification_targets(
        &self,
        due_before: UtcDateTime,
        limit: usize,
    ) -> Result<Vec<NotificationTarget>, RepositoryError> {
        let mut targets = self
            .state
            .lock()
            .unwrap()
            .targets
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
        Ok(self.state.lock().unwrap().targets.get(&target_id).cloned())
    }

    async fn replace_notification_targets_batch(
        &self,
        owner_id: UserId,
        replacements: &[(NotificationSourceId, Vec<NotificationTarget>)],
    ) -> Result<(), RepositoryError> {
        let mut state = self.state.lock().unwrap();
        for (source, targets) in replacements {
            state
                .targets
                .retain(|_, target| !(target.owner_id == owner_id && target.source == *source));
            for target in targets {
                state.targets.insert(target.id, target.clone());
            }
        }
        Ok(())
    }

    async fn save_notification_target(
        &self,
        target: &NotificationTarget,
    ) -> Result<(), RepositoryError> {
        self.state
            .lock()
            .unwrap()
            .targets
            .insert(target.id, target.clone());
        Ok(())
    }

    async fn save_notification_targets(
        &self,
        targets: &[NotificationTarget],
    ) -> Result<(), RepositoryError> {
        let mut state = self.state.lock().unwrap();
        for target in targets {
            state.targets.insert(target.id, target.clone());
        }
        Ok(())
    }

    async fn save_notification_dispatch(
        &self,
        dispatch: &NotificationDispatch,
    ) -> Result<(), RepositoryError> {
        self.state
            .lock()
            .unwrap()
            .dispatches
            .insert(dispatch.id, dispatch.clone());
        Ok(())
    }

    async fn list_owners_with_pending_expired_events(
        &self,
        cutoff: LocalDateTime,
    ) -> Result<Vec<UserId>, RepositoryError> {
        let owners: Vec<UserId> = self
            .state
            .lock()
            .unwrap()
            .events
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
            .state
            .lock()
            .unwrap()
            .occurrences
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

#[async_trait(?Send)]
impl EventWriter for SharedMemoryRepository {
    async fn save_event(&self, event: &OrdinaryEvent) -> Result<(), RepositoryError> {
        SharedMemoryRepository::save_event(self, event).await
    }

    async fn delete_event(
        &self,
        owner_id: UserId,
        event_id: EventId,
    ) -> Result<(), RepositoryError> {
        SharedMemoryRepository::delete_event(self, owner_id, event_id).await
    }
}

#[async_trait(?Send)]
impl EventReader for SharedMemoryRepository {
    async fn get_event(
        &self,
        owner_id: UserId,
        event_id: EventId,
    ) -> Result<Option<OrdinaryEvent>, RepositoryError> {
        SharedMemoryRepository::get_event(self, owner_id, event_id).await
    }

    async fn list_events_in_range(
        &self,
        owner_id: UserId,
        from: LocalDateTime,
        to: LocalDateTime,
    ) -> Result<Vec<OrdinaryEvent>, RepositoryError> {
        SharedMemoryRepository::list_events_in_range(self, owner_id, from, to).await
    }

    async fn list_all_events(
        &self,
        owner_id: UserId,
    ) -> Result<Vec<OrdinaryEvent>, RepositoryError> {
        SharedMemoryRepository::list_all_events(self, owner_id).await
    }
}

#[async_trait(?Send)]
impl ContractRecordWriter for SharedMemoryRepository {
    async fn save_contract_record(&self, record: &ContractRecord) -> Result<(), RepositoryError> {
        SharedMemoryRepository::save_contract_record(self, record).await
    }

    async fn delete_contract(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
    ) -> Result<(), RepositoryError> {
        SharedMemoryRepository::delete_contract(self, owner_id, contract_id).await
    }
}

#[async_trait(?Send)]
impl ContractRecordReader for SharedMemoryRepository {
    async fn get_contract_record(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
    ) -> Result<Option<ContractRecord>, RepositoryError> {
        SharedMemoryRepository::get_contract_record(self, owner_id, contract_id).await
    }

    async fn list_contract_records(
        &self,
        owner_id: UserId,
    ) -> Result<Vec<ContractRecord>, RepositoryError> {
        SharedMemoryRepository::list_contract_records(self, owner_id).await
    }

    async fn list_contract_titles(
        &self,
        owner_id: UserId,
        contract_ids: &[ContractId],
    ) -> Result<Vec<(ContractId, cylenclar_domain::Title)>, RepositoryError> {
        SharedMemoryRepository::list_contract_titles(self, owner_id, contract_ids).await
    }
}

#[async_trait(?Send)]
impl ContractOccurrenceWriter for SharedMemoryRepository {
    async fn save_occurrences(
        &self,
        occurrences: &[ContractOccurrence],
    ) -> Result<(), RepositoryError> {
        SharedMemoryRepository::save_occurrences(self, occurrences).await
    }

    async fn update_occurrence(
        &self,
        occurrence: &ContractOccurrence,
    ) -> Result<(), RepositoryError> {
        SharedMemoryRepository::update_occurrence(self, occurrence).await
    }

    async fn delete_occurrences_for_contract(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
    ) -> Result<(), RepositoryError> {
        SharedMemoryRepository::delete_occurrences_for_contract(self, owner_id, contract_id).await
    }

    async fn invalidate_missing_occurrences(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
        retain_natural_keys: &[NaturalKey],
        cutoff_at: LocalDateTime,
        now: UtcDateTime,
    ) -> Result<(), RepositoryError> {
        SharedMemoryRepository::invalidate_missing_occurrences(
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
        SharedMemoryRepository::invalidate_stale_occurrences(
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
impl ContractOccurrenceReader for SharedMemoryRepository {
    async fn list_occurrences_for_contract(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
    ) -> Result<Vec<ContractOccurrence>, RepositoryError> {
        SharedMemoryRepository::list_occurrences_for_contract(self, owner_id, contract_id).await
    }

    async fn list_occurrences_in_range(
        &self,
        owner_id: UserId,
        from: LocalDateTime,
        to: LocalDateTime,
    ) -> Result<Vec<ContractOccurrence>, RepositoryError> {
        SharedMemoryRepository::list_occurrences_in_range(self, owner_id, from, to).await
    }

    async fn list_all_occurrences(
        &self,
        owner_id: UserId,
    ) -> Result<Vec<ContractOccurrence>, RepositoryError> {
        SharedMemoryRepository::list_all_occurrences(self, owner_id).await
    }

    async fn get_occurrence(
        &self,
        owner_id: UserId,
        occurrence_id: ContractOccurrenceId,
    ) -> Result<Option<ContractOccurrence>, RepositoryError> {
        SharedMemoryRepository::get_occurrence(self, owner_id, occurrence_id).await
    }
}

#[async_trait(?Send)]
impl NotificationPreferencesReader for SharedMemoryRepository {
    async fn get_notification_preferences(
        &self,
        owner_id: UserId,
    ) -> Result<Option<NotificationPreferences>, RepositoryError> {
        SharedMemoryRepository::get_notification_preferences(self, owner_id).await
    }
}

#[async_trait(?Send)]
impl NotificationPreferencesWriter for SharedMemoryRepository {
    async fn save_notification_preferences(
        &self,
        preferences: &NotificationPreferences,
    ) -> Result<(), RepositoryError> {
        SharedMemoryRepository::save_notification_preferences(self, preferences).await
    }
}

#[async_trait(?Send)]
impl PushSubscriptionReader for SharedMemoryRepository {
    async fn list_push_subscriptions(
        &self,
        owner_id: UserId,
    ) -> Result<Vec<PushSubscription>, RepositoryError> {
        SharedMemoryRepository::list_push_subscriptions(self, owner_id).await
    }
}

#[async_trait(?Send)]
impl PushSubscriptionWriter for SharedMemoryRepository {
    async fn save_push_subscription(
        &self,
        subscription: &PushSubscription,
    ) -> Result<(), RepositoryError> {
        SharedMemoryRepository::save_push_subscription(self, subscription).await
    }

    async fn delete_push_subscription(
        &self,
        owner_id: UserId,
        subscription_id: PushSubscriptionId,
    ) -> Result<bool, RepositoryError> {
        SharedMemoryRepository::delete_push_subscription(self, owner_id, subscription_id).await
    }
}

#[async_trait(?Send)]
impl NotificationTargetReader for SharedMemoryRepository {
    async fn list_due_notification_targets(
        &self,
        due_before: UtcDateTime,
        limit: usize,
    ) -> Result<Vec<NotificationTarget>, RepositoryError> {
        SharedMemoryRepository::list_due_notification_targets(self, due_before, limit).await
    }

    async fn get_notification_target(
        &self,
        target_id: NotificationTargetId,
    ) -> Result<Option<NotificationTarget>, RepositoryError> {
        SharedMemoryRepository::get_notification_target(self, target_id).await
    }
}

#[async_trait(?Send)]
impl NotificationTargetWriter for SharedMemoryRepository {
    async fn replace_notification_targets(
        &self,
        owner_id: UserId,
        source: NotificationSourceId,
        targets: Vec<NotificationTarget>,
    ) -> Result<(), RepositoryError> {
        SharedMemoryRepository::replace_notification_targets(self, owner_id, source, targets).await
    }

    async fn replace_notification_targets_batch(
        &self,
        owner_id: UserId,
        replacements: &[(NotificationSourceId, Vec<NotificationTarget>)],
    ) -> Result<(), RepositoryError> {
        SharedMemoryRepository::replace_notification_targets_batch(self, owner_id, replacements)
            .await
    }

    async fn save_notification_target(
        &self,
        target: &NotificationTarget,
    ) -> Result<(), RepositoryError> {
        SharedMemoryRepository::save_notification_target(self, target).await
    }

    async fn save_notification_targets(
        &self,
        targets: &[NotificationTarget],
    ) -> Result<(), RepositoryError> {
        SharedMemoryRepository::save_notification_targets(self, targets).await
    }
}

#[async_trait(?Send)]
impl NotificationDispatchWriter for SharedMemoryRepository {
    async fn save_notification_dispatch(
        &self,
        dispatch: &NotificationDispatch,
    ) -> Result<(), RepositoryError> {
        SharedMemoryRepository::save_notification_dispatch(self, dispatch).await
    }
}

#[async_trait(?Send)]
impl AutoCompleteReader for SharedMemoryRepository {
    async fn list_owners_with_pending_expired_events(
        &self,
        cutoff: LocalDateTime,
    ) -> Result<Vec<UserId>, RepositoryError> {
        SharedMemoryRepository::list_owners_with_pending_expired_events(self, cutoff).await
    }

    async fn list_owners_with_pending_expired_occurrences(
        &self,
        cutoff: LocalDateTime,
    ) -> Result<Vec<UserId>, RepositoryError> {
        SharedMemoryRepository::list_owners_with_pending_expired_occurrences(self, cutoff).await
    }
}
