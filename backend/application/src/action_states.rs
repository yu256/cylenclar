use crate::{
    dto::{BatchActionStateInput, BatchActionStateResult},
    events, ApplicationError, Clock, EventReader, EventWriter, NotificationPreferencesReader,
    NotificationTargetWriter,
};
use cylenclar_domain::{SourceType, UserId};

pub async fn batch_update<R, C>(
    repository: &R,
    clock: &C,
    owner_id: UserId,
    input: BatchActionStateInput,
) -> Result<Vec<BatchActionStateResult>, ApplicationError>
where
    R: EventReader + EventWriter + NotificationPreferencesReader + NotificationTargetWriter,
    C: Clock,
{
    let total = input.events.len();
    if total > 50 {
        return Err(ApplicationError::invalid_input(
            "batch size must not exceed 50 items",
        ));
    }

    let mut results = Vec::with_capacity(total);

    for item in input.events {
        let source_id = item.event_id.to_string();
        match events::update_action_state(
            repository,
            clock,
            owner_id,
            item.event_id,
            item.action_state,
        )
        .await
        {
            Ok(_) => {
                results.push(BatchActionStateResult {
                    source_type: SourceType::OrdinaryEvent,
                    source_id,
                    ok: true,
                    error: None,
                });
            }
            Err(error @ ApplicationError::Repository(_)) => return Err(error),
            Err(error) => {
                results.push(BatchActionStateResult {
                    source_type: SourceType::OrdinaryEvent,
                    source_id,
                    ok: false,
                    error: Some(error.to_string()),
                });
            }
        }
    }

    Ok(results)
}
