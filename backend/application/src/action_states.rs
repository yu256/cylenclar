use crate::{
    contracts,
    dto::{BatchActionStateInput, BatchActionStateResult},
    events, ApplicationError, Clock, ContractOccurrenceReader, ContractOccurrenceWriter,
    ContractRecordReader, EventReader, EventWriter, NotificationPreferencesReader,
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
    R: EventReader
        + EventWriter
        + ContractRecordReader
        + ContractOccurrenceReader
        + ContractOccurrenceWriter
        + NotificationPreferencesReader
        + NotificationTargetWriter,
    C: Clock,
{
    let total = input.events.len() + input.occurrences.len();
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
            Err(ApplicationError::Repository(msg)) => {
                return Err(ApplicationError::Repository(msg));
            }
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

    for item in input.occurrences {
        let source_id = item.occurrence_id.to_string();
        match contracts::update_occurrence_action_state(
            repository,
            clock,
            owner_id,
            item.contract_id,
            item.occurrence_id,
            item.action_state,
        )
        .await
        {
            Ok(_) => {
                results.push(BatchActionStateResult {
                    source_type: SourceType::ContractOccurrence,
                    source_id,
                    ok: true,
                    error: None,
                });
            }
            Err(ApplicationError::Repository(msg)) => {
                return Err(ApplicationError::Repository(msg));
            }
            Err(error) => {
                results.push(BatchActionStateResult {
                    source_type: SourceType::ContractOccurrence,
                    source_id,
                    ok: false,
                    error: Some(error.to_string()),
                });
            }
        }
    }

    Ok(results)
}
