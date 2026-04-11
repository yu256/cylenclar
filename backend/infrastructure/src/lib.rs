mod d1;
mod memory;

use async_trait::async_trait;
use cylenclar_application::{
    AutoCompleteReader, ContractOccurrenceReader, ContractOccurrenceWriter, ContractRecordReader,
    ContractRecordWriter, EventReader, EventWriter, NotificationDispatchWriter,
    NotificationPreferencesReader, NotificationPreferencesWriter, NotificationTargetReader,
    NotificationTargetWriter, PushSubscriptionReader, PushSubscriptionWriter, RepositoryError,
};
use cylenclar_domain::{
    ContractId, ContractOccurrence, ContractOccurrenceId, ContractRecord, EventId, LocalDateTime,
    NaturalKey, NotificationDispatch, NotificationPreferences, NotificationSourceId,
    NotificationTarget, NotificationTargetId, OrdinaryEvent, PushSubscription, PushSubscriptionId,
    Title, UserId, UtcDateTime,
};
pub use d1::D1Repository;
pub use memory::{shared_memory_repository, SharedMemoryRepository};
use worker::Env;

pub enum RepositoryKind {
    D1(D1Repository),
    Memory(SharedMemoryRepository),
}

impl RepositoryKind {
    pub fn from_env(env: &Env) -> Self {
        match env.d1("DB") {
            Ok(database) => Self::D1(D1Repository::new(database)),
            Err(_) => Self::Memory(shared_memory_repository()),
        }
    }
}

impl RepositoryKind {
    async fn save_event(&self, event: &OrdinaryEvent) -> Result<(), RepositoryError> {
        match self {
            Self::D1(repository) => repository.save_event(event).await,
            Self::Memory(repository) => repository.save_event(event).await,
        }
    }

    async fn delete_event(
        &self,
        owner_id: UserId,
        event_id: EventId,
    ) -> Result<(), RepositoryError> {
        match self {
            Self::D1(repository) => repository.delete_event(owner_id, event_id).await,
            Self::Memory(repository) => repository.delete_event(owner_id, event_id).await,
        }
    }

    async fn get_event(
        &self,
        owner_id: UserId,
        event_id: EventId,
    ) -> Result<Option<OrdinaryEvent>, RepositoryError> {
        match self {
            Self::D1(repository) => repository.get_event(owner_id, event_id).await,
            Self::Memory(repository) => repository.get_event(owner_id, event_id).await,
        }
    }

    async fn list_events_in_range(
        &self,
        owner_id: UserId,
        from: LocalDateTime,
        to: LocalDateTime,
    ) -> Result<Vec<OrdinaryEvent>, RepositoryError> {
        match self {
            Self::D1(repository) => repository.list_events_in_range(owner_id, from, to).await,
            Self::Memory(repository) => repository.list_events_in_range(owner_id, from, to).await,
        }
    }

    async fn list_all_events(
        &self,
        owner_id: UserId,
    ) -> Result<Vec<OrdinaryEvent>, RepositoryError> {
        match self {
            Self::D1(repository) => repository.list_all_events(owner_id).await,
            Self::Memory(repository) => repository.list_all_events(owner_id).await,
        }
    }

    async fn save_contract_record(&self, record: &ContractRecord) -> Result<(), RepositoryError> {
        match self {
            Self::D1(repository) => repository.save_contract_record(record).await,
            Self::Memory(repository) => repository.save_contract_record(record).await,
        }
    }

    async fn delete_contract(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
    ) -> Result<(), RepositoryError> {
        match self {
            Self::D1(repository) => repository.delete_contract(owner_id, contract_id).await,
            Self::Memory(repository) => repository.delete_contract(owner_id, contract_id).await,
        }
    }

    async fn get_contract_record(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
    ) -> Result<Option<ContractRecord>, RepositoryError> {
        match self {
            Self::D1(repository) => repository.get_contract_record(owner_id, contract_id).await,
            Self::Memory(repository) => repository.get_contract_record(owner_id, contract_id).await,
        }
    }

    async fn list_contract_records(
        &self,
        owner_id: UserId,
    ) -> Result<Vec<ContractRecord>, RepositoryError> {
        match self {
            Self::D1(repository) => repository.list_contract_records(owner_id).await,
            Self::Memory(repository) => repository.list_contract_records(owner_id).await,
        }
    }

    async fn save_occurrences(
        &self,
        occurrences: &[ContractOccurrence],
    ) -> Result<(), RepositoryError> {
        match self {
            Self::D1(repository) => repository.save_occurrences(occurrences).await,
            Self::Memory(repository) => repository.save_occurrences(occurrences).await,
        }
    }

    async fn update_occurrence(
        &self,
        occurrence: &ContractOccurrence,
    ) -> Result<(), RepositoryError> {
        match self {
            Self::D1(repository) => repository.update_occurrence(occurrence).await,
            Self::Memory(repository) => repository.update_occurrence(occurrence).await,
        }
    }

    async fn delete_occurrences_for_contract(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
    ) -> Result<(), RepositoryError> {
        match self {
            Self::D1(repository) => {
                repository
                    .delete_occurrences_for_contract(owner_id, contract_id)
                    .await
            }
            Self::Memory(repository) => {
                repository
                    .delete_occurrences_for_contract(owner_id, contract_id)
                    .await
            }
        }
    }

    async fn list_occurrences_for_contract(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
    ) -> Result<Vec<ContractOccurrence>, RepositoryError> {
        match self {
            Self::D1(repository) => {
                repository
                    .list_occurrences_for_contract(owner_id, contract_id)
                    .await
            }
            Self::Memory(repository) => {
                repository
                    .list_occurrences_for_contract(owner_id, contract_id)
                    .await
            }
        }
    }

    async fn list_occurrences_in_range(
        &self,
        owner_id: UserId,
        from: LocalDateTime,
        to: LocalDateTime,
    ) -> Result<Vec<ContractOccurrence>, RepositoryError> {
        match self {
            Self::D1(repository) => {
                repository
                    .list_occurrences_in_range(owner_id, from, to)
                    .await
            }
            Self::Memory(repository) => {
                repository
                    .list_occurrences_in_range(owner_id, from, to)
                    .await
            }
        }
    }

    async fn list_all_occurrences(
        &self,
        owner_id: UserId,
    ) -> Result<Vec<ContractOccurrence>, RepositoryError> {
        match self {
            Self::D1(repository) => repository.list_all_occurrences(owner_id).await,
            Self::Memory(repository) => repository.list_all_occurrences(owner_id).await,
        }
    }

    async fn get_occurrence(
        &self,
        owner_id: UserId,
        occurrence_id: ContractOccurrenceId,
    ) -> Result<Option<ContractOccurrence>, RepositoryError> {
        match self {
            Self::D1(repository) => repository.get_occurrence(owner_id, occurrence_id).await,
            Self::Memory(repository) => repository.get_occurrence(owner_id, occurrence_id).await,
        }
    }

    async fn invalidate_missing_occurrences(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
        retain_natural_keys: &[NaturalKey],
        cutoff_at: LocalDateTime,
        now: UtcDateTime,
    ) -> Result<(), RepositoryError> {
        match self {
            Self::D1(repository) => {
                repository
                    .invalidate_missing_occurrences(
                        owner_id,
                        contract_id,
                        retain_natural_keys,
                        cutoff_at,
                        now,
                    )
                    .await
            }
            Self::Memory(repository) => {
                repository
                    .invalidate_missing_occurrences(
                        owner_id,
                        contract_id,
                        retain_natural_keys,
                        cutoff_at,
                        now,
                    )
                    .await
            }
        }
    }

    async fn invalidate_stale_occurrences(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
        current_terms_version: u32,
        now: UtcDateTime,
    ) -> Result<(), RepositoryError> {
        match self {
            Self::D1(repository) => {
                repository
                    .invalidate_stale_occurrences(owner_id, contract_id, current_terms_version, now)
                    .await
            }
            Self::Memory(repository) => {
                repository
                    .invalidate_stale_occurrences(owner_id, contract_id, current_terms_version, now)
                    .await
            }
        }
    }

    async fn get_notification_preferences(
        &self,
        owner_id: UserId,
    ) -> Result<Option<NotificationPreferences>, RepositoryError> {
        match self {
            Self::D1(repository) => repository.get_notification_preferences(owner_id).await,
            Self::Memory(repository) => repository.get_notification_preferences(owner_id).await,
        }
    }

    async fn save_notification_preferences(
        &self,
        preferences: &NotificationPreferences,
    ) -> Result<(), RepositoryError> {
        match self {
            Self::D1(repository) => repository.save_notification_preferences(preferences).await,
            Self::Memory(repository) => repository.save_notification_preferences(preferences).await,
        }
    }

    async fn list_push_subscriptions(
        &self,
        owner_id: UserId,
    ) -> Result<Vec<PushSubscription>, RepositoryError> {
        match self {
            Self::D1(repository) => repository.list_push_subscriptions(owner_id).await,
            Self::Memory(repository) => repository.list_push_subscriptions(owner_id).await,
        }
    }

    async fn save_push_subscription(
        &self,
        subscription: &PushSubscription,
    ) -> Result<(), RepositoryError> {
        match self {
            Self::D1(repository) => repository.save_push_subscription(subscription).await,
            Self::Memory(repository) => repository.save_push_subscription(subscription).await,
        }
    }

    async fn delete_push_subscription(
        &self,
        owner_id: UserId,
        subscription_id: PushSubscriptionId,
    ) -> Result<bool, RepositoryError> {
        match self {
            Self::D1(repository) => {
                repository
                    .delete_push_subscription(owner_id, subscription_id)
                    .await
            }
            Self::Memory(repository) => {
                repository
                    .delete_push_subscription(owner_id, subscription_id)
                    .await
            }
        }
    }

    async fn list_contract_titles(
        &self,
        owner_id: UserId,
        contract_ids: &[ContractId],
    ) -> Result<Vec<(ContractId, Title)>, RepositoryError> {
        match self {
            Self::D1(repository) => {
                repository
                    .list_contract_titles(owner_id, contract_ids)
                    .await
            }
            Self::Memory(repository) => {
                repository
                    .list_contract_titles(owner_id, contract_ids)
                    .await
            }
        }
    }

    async fn replace_notification_targets(
        &self,
        owner_id: UserId,
        source: NotificationSourceId,
        targets: Vec<NotificationTarget>,
    ) -> Result<(), RepositoryError> {
        match self {
            Self::D1(repository) => {
                repository
                    .replace_notification_targets(owner_id, source, targets)
                    .await
            }
            Self::Memory(repository) => {
                repository
                    .replace_notification_targets(owner_id, source, targets)
                    .await
            }
        }
    }

    async fn replace_notification_targets_batch(
        &self,
        owner_id: UserId,
        replacements: &[(NotificationSourceId, Vec<NotificationTarget>)],
    ) -> Result<(), RepositoryError> {
        match self {
            Self::D1(repository) => {
                repository
                    .replace_notification_targets_batch(owner_id, replacements)
                    .await
            }
            Self::Memory(repository) => {
                repository
                    .replace_notification_targets_batch(owner_id, replacements)
                    .await
            }
        }
    }

    async fn list_due_notification_targets(
        &self,
        due_before: UtcDateTime,
        limit: usize,
    ) -> Result<Vec<NotificationTarget>, RepositoryError> {
        match self {
            Self::D1(repository) => {
                repository
                    .list_due_notification_targets(due_before, limit)
                    .await
            }
            Self::Memory(repository) => {
                repository
                    .list_due_notification_targets(due_before, limit)
                    .await
            }
        }
    }

    async fn get_notification_target(
        &self,
        target_id: NotificationTargetId,
    ) -> Result<Option<NotificationTarget>, RepositoryError> {
        match self {
            Self::D1(repository) => repository.get_notification_target(target_id).await,
            Self::Memory(repository) => repository.get_notification_target(target_id).await,
        }
    }

    async fn save_notification_target(
        &self,
        target: &NotificationTarget,
    ) -> Result<(), RepositoryError> {
        match self {
            Self::D1(repository) => repository.save_notification_target(target).await,
            Self::Memory(repository) => repository.save_notification_target(target).await,
        }
    }

    async fn save_notification_targets(
        &self,
        targets: &[NotificationTarget],
    ) -> Result<(), RepositoryError> {
        match self {
            Self::D1(repository) => repository.save_notification_targets(targets).await,
            Self::Memory(repository) => repository.save_notification_targets(targets).await,
        }
    }

    async fn save_notification_dispatch(
        &self,
        dispatch: &NotificationDispatch,
    ) -> Result<(), RepositoryError> {
        match self {
            Self::D1(repository) => repository.save_notification_dispatch(dispatch).await,
            Self::Memory(repository) => repository.save_notification_dispatch(dispatch).await,
        }
    }

    async fn list_owners_with_pending_expired_events(
        &self,
        cutoff: LocalDateTime,
    ) -> Result<Vec<UserId>, RepositoryError> {
        match self {
            Self::D1(repository) => {
                repository
                    .list_owners_with_pending_expired_events(cutoff)
                    .await
            }
            Self::Memory(repository) => {
                repository
                    .list_owners_with_pending_expired_events(cutoff)
                    .await
            }
        }
    }

    async fn list_owners_with_pending_expired_occurrences(
        &self,
        cutoff: LocalDateTime,
    ) -> Result<Vec<UserId>, RepositoryError> {
        match self {
            Self::D1(repository) => {
                repository
                    .list_owners_with_pending_expired_occurrences(cutoff)
                    .await
            }
            Self::Memory(repository) => {
                repository
                    .list_owners_with_pending_expired_occurrences(cutoff)
                    .await
            }
        }
    }
}

#[async_trait(?Send)]
impl EventWriter for RepositoryKind {
    async fn save_event(&self, event: &OrdinaryEvent) -> Result<(), RepositoryError> {
        RepositoryKind::save_event(self, event).await
    }

    async fn delete_event(
        &self,
        owner_id: UserId,
        event_id: EventId,
    ) -> Result<(), RepositoryError> {
        RepositoryKind::delete_event(self, owner_id, event_id).await
    }
}

#[async_trait(?Send)]
impl EventReader for RepositoryKind {
    async fn get_event(
        &self,
        owner_id: UserId,
        event_id: EventId,
    ) -> Result<Option<OrdinaryEvent>, RepositoryError> {
        RepositoryKind::get_event(self, owner_id, event_id).await
    }

    async fn list_events_in_range(
        &self,
        owner_id: UserId,
        from: LocalDateTime,
        to: LocalDateTime,
    ) -> Result<Vec<OrdinaryEvent>, RepositoryError> {
        RepositoryKind::list_events_in_range(self, owner_id, from, to).await
    }

    async fn list_all_events(
        &self,
        owner_id: UserId,
    ) -> Result<Vec<OrdinaryEvent>, RepositoryError> {
        RepositoryKind::list_all_events(self, owner_id).await
    }
}

#[async_trait(?Send)]
impl ContractRecordWriter for RepositoryKind {
    async fn save_contract_record(&self, record: &ContractRecord) -> Result<(), RepositoryError> {
        RepositoryKind::save_contract_record(self, record).await
    }

    async fn delete_contract(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
    ) -> Result<(), RepositoryError> {
        RepositoryKind::delete_contract(self, owner_id, contract_id).await
    }
}

#[async_trait(?Send)]
impl ContractRecordReader for RepositoryKind {
    async fn get_contract_record(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
    ) -> Result<Option<ContractRecord>, RepositoryError> {
        RepositoryKind::get_contract_record(self, owner_id, contract_id).await
    }

    async fn list_contract_records(
        &self,
        owner_id: UserId,
    ) -> Result<Vec<ContractRecord>, RepositoryError> {
        RepositoryKind::list_contract_records(self, owner_id).await
    }

    async fn list_contract_titles(
        &self,
        owner_id: UserId,
        contract_ids: &[ContractId],
    ) -> Result<Vec<(ContractId, Title)>, RepositoryError> {
        RepositoryKind::list_contract_titles(self, owner_id, contract_ids).await
    }
}

#[async_trait(?Send)]
impl ContractOccurrenceWriter for RepositoryKind {
    async fn save_occurrences(
        &self,
        occurrences: &[ContractOccurrence],
    ) -> Result<(), RepositoryError> {
        RepositoryKind::save_occurrences(self, occurrences).await
    }

    async fn update_occurrence(
        &self,
        occurrence: &ContractOccurrence,
    ) -> Result<(), RepositoryError> {
        RepositoryKind::update_occurrence(self, occurrence).await
    }

    async fn delete_occurrences_for_contract(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
    ) -> Result<(), RepositoryError> {
        RepositoryKind::delete_occurrences_for_contract(self, owner_id, contract_id).await
    }

    async fn invalidate_missing_occurrences(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
        retain_natural_keys: &[NaturalKey],
        cutoff_at: LocalDateTime,
        now: UtcDateTime,
    ) -> Result<(), RepositoryError> {
        RepositoryKind::invalidate_missing_occurrences(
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
        RepositoryKind::invalidate_stale_occurrences(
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
impl ContractOccurrenceReader for RepositoryKind {
    async fn list_occurrences_for_contract(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
    ) -> Result<Vec<ContractOccurrence>, RepositoryError> {
        RepositoryKind::list_occurrences_for_contract(self, owner_id, contract_id).await
    }

    async fn list_occurrences_in_range(
        &self,
        owner_id: UserId,
        from: LocalDateTime,
        to: LocalDateTime,
    ) -> Result<Vec<ContractOccurrence>, RepositoryError> {
        RepositoryKind::list_occurrences_in_range(self, owner_id, from, to).await
    }

    async fn list_all_occurrences(
        &self,
        owner_id: UserId,
    ) -> Result<Vec<ContractOccurrence>, RepositoryError> {
        RepositoryKind::list_all_occurrences(self, owner_id).await
    }

    async fn get_occurrence(
        &self,
        owner_id: UserId,
        occurrence_id: ContractOccurrenceId,
    ) -> Result<Option<ContractOccurrence>, RepositoryError> {
        RepositoryKind::get_occurrence(self, owner_id, occurrence_id).await
    }
}

#[async_trait(?Send)]
impl NotificationPreferencesReader for RepositoryKind {
    async fn get_notification_preferences(
        &self,
        owner_id: UserId,
    ) -> Result<Option<NotificationPreferences>, RepositoryError> {
        RepositoryKind::get_notification_preferences(self, owner_id).await
    }
}

#[async_trait(?Send)]
impl NotificationPreferencesWriter for RepositoryKind {
    async fn save_notification_preferences(
        &self,
        preferences: &NotificationPreferences,
    ) -> Result<(), RepositoryError> {
        RepositoryKind::save_notification_preferences(self, preferences).await
    }
}

#[async_trait(?Send)]
impl PushSubscriptionReader for RepositoryKind {
    async fn list_push_subscriptions(
        &self,
        owner_id: UserId,
    ) -> Result<Vec<PushSubscription>, RepositoryError> {
        RepositoryKind::list_push_subscriptions(self, owner_id).await
    }
}

#[async_trait(?Send)]
impl PushSubscriptionWriter for RepositoryKind {
    async fn save_push_subscription(
        &self,
        subscription: &PushSubscription,
    ) -> Result<(), RepositoryError> {
        RepositoryKind::save_push_subscription(self, subscription).await
    }

    async fn delete_push_subscription(
        &self,
        owner_id: UserId,
        subscription_id: PushSubscriptionId,
    ) -> Result<bool, RepositoryError> {
        RepositoryKind::delete_push_subscription(self, owner_id, subscription_id).await
    }
}

#[async_trait(?Send)]
impl NotificationTargetReader for RepositoryKind {
    async fn list_due_notification_targets(
        &self,
        due_before: UtcDateTime,
        limit: usize,
    ) -> Result<Vec<NotificationTarget>, RepositoryError> {
        RepositoryKind::list_due_notification_targets(self, due_before, limit).await
    }

    async fn get_notification_target(
        &self,
        target_id: NotificationTargetId,
    ) -> Result<Option<NotificationTarget>, RepositoryError> {
        RepositoryKind::get_notification_target(self, target_id).await
    }
}

#[async_trait(?Send)]
impl NotificationTargetWriter for RepositoryKind {
    async fn replace_notification_targets(
        &self,
        owner_id: UserId,
        source: NotificationSourceId,
        targets: Vec<NotificationTarget>,
    ) -> Result<(), RepositoryError> {
        RepositoryKind::replace_notification_targets(self, owner_id, source, targets).await
    }

    async fn replace_notification_targets_batch(
        &self,
        owner_id: UserId,
        replacements: &[(NotificationSourceId, Vec<NotificationTarget>)],
    ) -> Result<(), RepositoryError> {
        RepositoryKind::replace_notification_targets_batch(self, owner_id, replacements).await
    }

    async fn save_notification_target(
        &self,
        target: &NotificationTarget,
    ) -> Result<(), RepositoryError> {
        RepositoryKind::save_notification_target(self, target).await
    }

    async fn save_notification_targets(
        &self,
        targets: &[NotificationTarget],
    ) -> Result<(), RepositoryError> {
        RepositoryKind::save_notification_targets(self, targets).await
    }
}

#[async_trait(?Send)]
impl NotificationDispatchWriter for RepositoryKind {
    async fn save_notification_dispatch(
        &self,
        dispatch: &NotificationDispatch,
    ) -> Result<(), RepositoryError> {
        RepositoryKind::save_notification_dispatch(self, dispatch).await
    }
}

#[async_trait(?Send)]
impl AutoCompleteReader for RepositoryKind {
    async fn list_owners_with_pending_expired_events(
        &self,
        cutoff: LocalDateTime,
    ) -> Result<Vec<UserId>, RepositoryError> {
        RepositoryKind::list_owners_with_pending_expired_events(self, cutoff).await
    }

    async fn list_owners_with_pending_expired_occurrences(
        &self,
        cutoff: LocalDateTime,
    ) -> Result<Vec<UserId>, RepositoryError> {
        RepositoryKind::list_owners_with_pending_expired_occurrences(self, cutoff).await
    }
}
