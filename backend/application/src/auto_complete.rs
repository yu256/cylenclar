use crate::{
    ports::AutoCompleteReader, ApplicationError, Clock, ContractOccurrenceReader,
    ContractOccurrenceWriter, EventReader, EventWriter, NotificationTargetWriter,
};
use cylenclar_domain::{LocalDateTime, NotificationSourceId};

pub struct AutoCompleteReport {
    pub completed_events: u32,
    pub completed_occurrences: u32,
}

/// UTC-14 to UTC+14 spans 28 hours; subtracting 24h from UTC guarantees that
/// any LocalDateTime before the cutoff is in the past for every timezone.
/// The domain's `auto_complete()` then applies an exact UTC check per item.
const SAFE_PAST_MARGIN: chrono::Duration = chrono::Duration::hours(24);

pub async fn run<R, C>(repository: &R, clock: &C) -> Result<AutoCompleteReport, ApplicationError>
where
    R: AutoCompleteReader
        + EventReader
        + EventWriter
        + ContractOccurrenceReader
        + ContractOccurrenceWriter
        + NotificationTargetWriter,
    C: Clock,
{
    let now = clock.now();
    let cutoff = LocalDateTime::new((now.as_utc() - SAFE_PAST_MARGIN).naive_utc());

    let mut completed_events = 0u32;
    let mut completed_occurrences = 0u32;

    let event_owners = repository
        .list_owners_with_pending_expired_events(cutoff)
        .await?;

    for owner_id in event_owners {
        let events = repository.list_all_events(owner_id).await?;
        for mut event in events {
            if !event.auto_complete(now)? {
                continue;
            }
            let (save_result, notify_result) = futures::join!(
                repository.save_event(&event),
                repository.replace_notification_targets(
                    event.owner_id,
                    NotificationSourceId::OrdinaryEvent(event.id),
                    Vec::new(),
                ),
            );
            save_result?;
            notify_result?;
            completed_events += 1;
        }
    }

    let occurrence_owners = repository
        .list_owners_with_pending_expired_occurrences(cutoff)
        .await?;

    for owner_id in occurrence_owners {
        let occurrences = repository.list_all_occurrences(owner_id).await?;
        for mut occurrence in occurrences {
            if !occurrence.auto_complete(now)? {
                continue;
            }
            let (save_result, notify_result) = futures::join!(
                repository.update_occurrence(&occurrence),
                repository.replace_notification_targets(
                    occurrence.owner_id,
                    NotificationSourceId::ContractOccurrence(occurrence.id),
                    Vec::new(),
                ),
            );
            save_result?;
            notify_result?;
            completed_occurrences += 1;
        }
    }

    Ok(AutoCompleteReport {
        completed_events,
        completed_occurrences,
    })
}
