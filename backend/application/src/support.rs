use crate::{
    labels::event_kind_label, ApplicationError, Clock, EventReader, NotificationActionData,
    NotificationMessage, NotificationPreferencesReader, NotificationTargetWriter,
};
use cylenclar_domain::{
    NotificationPreferences, NotificationSourceId, NotificationTarget, OrdinaryEvent, SourceType,
    UtcDateTime,
};
pub(crate) async fn load_notification_preferences<R, C>(
    repository: &R,
    clock: &C,
    owner_id: cylenclar_domain::UserId,
) -> Result<NotificationPreferences, ApplicationError>
where
    R: NotificationPreferencesReader,
    C: Clock,
{
    match repository.get_notification_preferences(owner_id).await? {
        Some(preferences) => Ok(preferences),
        None => Ok(NotificationPreferences {
            owner_id,
            ordinary_event_enabled: true,
            contract_enabled: true,
            updated_at: clock.now(),
        }),
    }
}

pub(crate) async fn refresh_event_notification_targets<R>(
    repository: &R,
    preferences: &NotificationPreferences,
    now: UtcDateTime,
    event: &OrdinaryEvent,
) -> Result<(), ApplicationError>
where
    R: NotificationTargetWriter,
{
    let targets = event
        .notification_target(preferences, now)?
        .into_iter()
        .collect::<Vec<_>>();
    repository
        .replace_notification_targets(
            event.owner_id,
            NotificationSourceId::OrdinaryEvent(event.id),
            targets,
        )
        .await?;
    Ok(())
}

pub(crate) async fn build_notification_message<R>(
    repository: &R,
    target: &NotificationTarget,
) -> Result<NotificationMessage, ApplicationError>
where
    R: EventReader,
{
    match target.source {
        NotificationSourceId::OrdinaryEvent(event_id) => {
            let event = repository
                .get_event(target.owner_id, event_id)
                .await?
                .ok_or_else(|| ApplicationError::not_found("event"))?;
            let completed_state = event.completed_state().into();
            Ok(NotificationMessage {
                title: event.title.into_string(),
                body: format!(
                    "{} at {}",
                    event_kind_label(event.event_kind),
                    event.local_at.iso_string()
                ),
                url: format!("/events/{}", event.id),
                action_data: Some(NotificationActionData {
                    source_type: SourceType::OrdinaryEvent,
                    source_id: event.id.to_string(),
                    contract_id: None,
                    completed_state,
                }),
            })
        }
        NotificationSourceId::ContractOccurrence(_) => Err(ApplicationError::Corrupt),
    }
}
