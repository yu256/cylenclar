use crate::{
    support::{load_notification_preferences, refresh_event_notification_targets},
    ApplicationError, Clock, EventInput, EventReader, EventWriter, NotificationPreferencesReader,
    NotificationTargetWriter,
};
use cylenclar_domain::{EventActionState, EventId, LocalDateTime, OrdinaryEvent, UserId};

pub async fn create<R, C>(
    repository: &R,
    clock: &C,
    owner_id: UserId,
    input: EventInput,
) -> Result<OrdinaryEvent, ApplicationError>
where
    R: EventWriter + NotificationPreferencesReader + NotificationTargetWriter,
    C: Clock,
{
    let now = clock.now();
    let event = OrdinaryEvent::new(
        owner_id,
        input.title,
        input.description,
        input.event_kind,
        input.local_at,
        input.timezone_id,
        input.notification_minutes_before,
        now,
    )?;
    repository.save_event(&event).await?;
    let preferences = load_notification_preferences(repository, clock, owner_id).await?;
    refresh_event_notification_targets(repository, &preferences, now, &event).await?;
    Ok(event)
}

pub async fn list<R>(
    repository: &R,
    owner_id: UserId,
    from: LocalDateTime,
    to: LocalDateTime,
) -> Result<Vec<OrdinaryEvent>, ApplicationError>
where
    R: EventReader,
{
    repository
        .list_events_in_range(owner_id, from, to)
        .await
        .map_err(Into::into)
}

pub async fn get<R>(
    repository: &R,
    owner_id: UserId,
    event_id: EventId,
) -> Result<OrdinaryEvent, ApplicationError>
where
    R: EventReader,
{
    repository
        .get_event(owner_id, event_id)
        .await?
        .ok_or_else(|| ApplicationError::not_found("event"))
}

pub async fn update<R, C>(
    repository: &R,
    clock: &C,
    owner_id: UserId,
    event_id: EventId,
    input: EventInput,
) -> Result<OrdinaryEvent, ApplicationError>
where
    R: EventReader + EventWriter + NotificationPreferencesReader + NotificationTargetWriter,
    C: Clock,
{
    let now = clock.now();
    let mut event = get(repository, owner_id, event_id).await?;
    event.update(
        input.title,
        input.description,
        input.event_kind,
        input.local_at,
        input.timezone_id,
        input.notification_minutes_before,
        now,
    )?;
    repository.save_event(&event).await?;
    let preferences = load_notification_preferences(repository, clock, owner_id).await?;
    refresh_event_notification_targets(repository, &preferences, now, &event).await?;
    Ok(event)
}

pub async fn update_action_state<R, C>(
    repository: &R,
    clock: &C,
    owner_id: UserId,
    event_id: EventId,
    action_state: EventActionState,
) -> Result<OrdinaryEvent, ApplicationError>
where
    R: EventReader + EventWriter + NotificationPreferencesReader + NotificationTargetWriter,
    C: Clock,
{
    let now = clock.now();
    let mut event = get(repository, owner_id, event_id).await?;
    event.set_action_state(action_state, now)?;
    repository.save_event(&event).await?;
    let preferences = load_notification_preferences(repository, clock, owner_id).await?;
    refresh_event_notification_targets(repository, &preferences, now, &event).await?;
    Ok(event)
}

pub async fn delete<R>(
    repository: &R,
    owner_id: UserId,
    event_id: EventId,
) -> Result<(), ApplicationError>
where
    R: EventReader + EventWriter + NotificationTargetWriter,
{
    let event = get(repository, owner_id, event_id).await?;
    let (delete_result, targets_result) = futures::join!(
        repository.delete_event(owner_id, event_id),
        repository.replace_notification_targets(
            owner_id,
            cylenclar_domain::NotificationSourceId::OrdinaryEvent(event.id),
            Vec::new(),
        ),
    );
    delete_result?;
    targets_result?;
    Ok(())
}
