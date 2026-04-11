use crate::{dto::NotificationMessage, error::RepositoryError};
use async_trait::async_trait;
use cylenclar_domain::{
    ContractId, ContractOccurrence, ContractOccurrenceId, ContractRecord, EventId, LocalDateTime,
    NaturalKey, NotificationDispatch, NotificationPreferences, NotificationSourceId,
    NotificationTarget, NotificationTargetId, OrdinaryEvent, PushSubscription, PushSubscriptionId,
    Title, UserId, UtcDateTime,
};

#[async_trait(?Send)]
pub trait EventWriter {
    async fn save_event(&self, event: &OrdinaryEvent) -> Result<(), RepositoryError>;
    async fn delete_event(
        &self,
        owner_id: UserId,
        event_id: EventId,
    ) -> Result<(), RepositoryError>;
}

#[async_trait(?Send)]
pub trait EventReader {
    async fn get_event(
        &self,
        owner_id: UserId,
        event_id: EventId,
    ) -> Result<Option<OrdinaryEvent>, RepositoryError>;
    async fn list_events_in_range(
        &self,
        owner_id: UserId,
        from: LocalDateTime,
        to: LocalDateTime,
    ) -> Result<Vec<OrdinaryEvent>, RepositoryError>;
    async fn list_all_events(
        &self,
        owner_id: UserId,
    ) -> Result<Vec<OrdinaryEvent>, RepositoryError>;
}

#[async_trait(?Send)]
pub trait ContractRecordWriter {
    async fn save_contract_record(&self, record: &ContractRecord) -> Result<(), RepositoryError>;
    async fn delete_contract(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
    ) -> Result<(), RepositoryError>;
}

#[async_trait(?Send)]
pub trait ContractRecordReader {
    async fn get_contract_record(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
    ) -> Result<Option<ContractRecord>, RepositoryError>;
    async fn list_contract_records(
        &self,
        owner_id: UserId,
    ) -> Result<Vec<ContractRecord>, RepositoryError>;
    async fn list_contract_titles(
        &self,
        owner_id: UserId,
        contract_ids: &[ContractId],
    ) -> Result<Vec<(ContractId, Title)>, RepositoryError>;
}

#[async_trait(?Send)]
pub trait ContractOccurrenceWriter {
    async fn save_occurrences(
        &self,
        occurrences: &[ContractOccurrence],
    ) -> Result<(), RepositoryError>;
    async fn update_occurrence(
        &self,
        occurrence: &ContractOccurrence,
    ) -> Result<(), RepositoryError>;
    async fn delete_occurrences_for_contract(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
    ) -> Result<(), RepositoryError>;
    async fn invalidate_missing_occurrences(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
        retain_natural_keys: &[NaturalKey],
        cutoff_at: LocalDateTime,
        now: UtcDateTime,
    ) -> Result<(), RepositoryError>;
    async fn invalidate_stale_occurrences(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
        current_terms_version: u32,
        now: UtcDateTime,
    ) -> Result<(), RepositoryError>;
}

#[async_trait(?Send)]
pub trait ContractOccurrenceReader {
    async fn list_occurrences_for_contract(
        &self,
        owner_id: UserId,
        contract_id: ContractId,
    ) -> Result<Vec<ContractOccurrence>, RepositoryError>;
    async fn list_occurrences_in_range(
        &self,
        owner_id: UserId,
        from: LocalDateTime,
        to: LocalDateTime,
    ) -> Result<Vec<ContractOccurrence>, RepositoryError>;
    async fn list_all_occurrences(
        &self,
        owner_id: UserId,
    ) -> Result<Vec<ContractOccurrence>, RepositoryError>;
    async fn get_occurrence(
        &self,
        owner_id: UserId,
        occurrence_id: ContractOccurrenceId,
    ) -> Result<Option<ContractOccurrence>, RepositoryError>;
}

#[async_trait(?Send)]
pub trait NotificationPreferencesReader {
    async fn get_notification_preferences(
        &self,
        owner_id: UserId,
    ) -> Result<Option<NotificationPreferences>, RepositoryError>;
}

#[async_trait(?Send)]
pub trait NotificationPreferencesWriter {
    async fn save_notification_preferences(
        &self,
        preferences: &NotificationPreferences,
    ) -> Result<(), RepositoryError>;
}

#[async_trait(?Send)]
pub trait PushSubscriptionReader {
    async fn list_push_subscriptions(
        &self,
        owner_id: UserId,
    ) -> Result<Vec<PushSubscription>, RepositoryError>;
}

#[async_trait(?Send)]
pub trait PushSubscriptionWriter {
    async fn save_push_subscription(
        &self,
        subscription: &PushSubscription,
    ) -> Result<(), RepositoryError>;
    async fn delete_push_subscription(
        &self,
        owner_id: UserId,
        subscription_id: PushSubscriptionId,
    ) -> Result<bool, RepositoryError>;
}

#[async_trait(?Send)]
pub trait NotificationTargetReader {
    async fn list_due_notification_targets(
        &self,
        due_before: UtcDateTime,
        limit: usize,
    ) -> Result<Vec<NotificationTarget>, RepositoryError>;
    async fn get_notification_target(
        &self,
        target_id: NotificationTargetId,
    ) -> Result<Option<NotificationTarget>, RepositoryError>;
}

#[async_trait(?Send)]
pub trait NotificationTargetWriter {
    async fn replace_notification_targets(
        &self,
        owner_id: UserId,
        source: NotificationSourceId,
        targets: Vec<NotificationTarget>,
    ) -> Result<(), RepositoryError>;
    async fn replace_notification_targets_batch(
        &self,
        owner_id: UserId,
        replacements: &[(NotificationSourceId, Vec<NotificationTarget>)],
    ) -> Result<(), RepositoryError>;
    async fn save_notification_target(
        &self,
        target: &NotificationTarget,
    ) -> Result<(), RepositoryError>;
    async fn save_notification_targets(
        &self,
        targets: &[NotificationTarget],
    ) -> Result<(), RepositoryError>;
}

#[async_trait(?Send)]
pub trait AutoCompleteReader {
    async fn list_owners_with_pending_expired_events(
        &self,
        cutoff: LocalDateTime,
    ) -> Result<Vec<UserId>, RepositoryError>;

    async fn list_owners_with_pending_expired_occurrences(
        &self,
        cutoff: LocalDateTime,
    ) -> Result<Vec<UserId>, RepositoryError>;
}

#[async_trait(?Send)]
pub trait NotificationDispatchWriter {
    async fn save_notification_dispatch(
        &self,
        dispatch: &NotificationDispatch,
    ) -> Result<(), RepositoryError>;
}

#[async_trait(?Send)]
pub trait PushSender {
    async fn send(
        &self,
        subscription: &PushSubscription,
        message: &NotificationMessage,
    ) -> Result<Option<u16>, String>;
}
