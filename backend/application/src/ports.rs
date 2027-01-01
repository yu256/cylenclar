use crate::{dto::NotificationMessage, error::RepositoryError};
use async_trait::async_trait;
use cylenclar_domain::{
    subscription::ContractRecord, ContractId, EventId, LocalDateTime, NotificationDispatch,
    NotificationPreferences, NotificationSourceId, NotificationTarget, NotificationTargetId,
    OrdinaryEvent, PushSubscription, PushSubscriptionId, UserId, UtcDateTime,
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
    async fn save_contract_record(
        &self,
        record: &ContractRecord,
    ) -> Result<(), crate::ApplicationError>;
    async fn delete_contract(
        &self,
        owner: UserId,
        id: ContractId,
        version: u32,
    ) -> Result<(), crate::ApplicationError>;
    async fn recurring_notice(
        &self,
        owner: UserId,
        id: ContractId,
        enabled: bool,
        now: UtcDateTime,
    ) -> Result<bool, crate::ApplicationError>;
}

pub type ContractRow = Result<ContractRecord, Option<ContractId>>;
#[async_trait(?Send)]
pub trait ContractRecordReader {
    async fn get_contract_record(
        &self,
        owner: UserId,
        id: ContractId,
    ) -> Result<Option<ContractRecord>, crate::ApplicationError>;
    async fn list_contract_records(
        &self,
        owner: UserId,
    ) -> Result<Vec<ContractRow>, RepositoryError>;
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
