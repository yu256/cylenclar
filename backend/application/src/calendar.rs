use crate::{
    labels::{visual_kind_for_event, visual_kind_for_occurrence},
    ApplicationError, CalendarItemView, ContractOccurrenceReader, ContractRecordReader,
    EventReader, ViewActionState,
};
use cylenclar_domain::{ContractId, LocalDateTime, SourceType, Title, UserId};
use std::collections::{HashMap, HashSet};

pub async fn list<R>(
    repository: &R,
    owner_id: UserId,
    from: LocalDateTime,
    to: LocalDateTime,
) -> Result<Vec<CalendarItemView>, ApplicationError>
where
    R: EventReader + ContractOccurrenceReader + ContractRecordReader,
{
    let (events, occurrences) = futures::join!(
        repository.list_events_in_range(owner_id, from, to),
        repository.list_occurrences_in_range(owner_id, from, to),
    );
    let (events, occurrences) = (events?, occurrences?);
    let contract_ids: Vec<ContractId> = occurrences
        .iter()
        .map(|occurrence| occurrence.contract_id)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let contract_titles: HashMap<ContractId, Title> = repository
        .list_contract_titles(owner_id, &contract_ids)
        .await?
        .into_iter()
        .collect();

    let mut items = Vec::with_capacity(events.len() + occurrences.len());
    for event in events {
        let utc_at = event.local_at.to_utc(&event.timezone_id)?;
        items.push(CalendarItemView {
            calendar_item_id: format!("oe:{}", event.id),
            source_type: SourceType::OrdinaryEvent,
            source_id: event.id.to_string(),
            contract_id: None,
            title: event.title.into_string(),
            subtitle: event
                .description
                .map(|description| description.into_string()),
            occurrence_kind: None,
            visual_kind: visual_kind_for_event(event.event_kind),
            action_state: ViewActionState::from(event.action_state),
            timezone_id: event.timezone_id,
            utc_at,
            deep_link: format!("/events/{}", event.id),
        });
    }

    for occurrence in occurrences {
        let contract_title = contract_titles
            .get(&occurrence.contract_id)
            .map(Title::as_str)
            .unwrap_or("Contract");
        let utc_at = occurrence.occurs_local_at.to_utc(&occurrence.timezone_id)?;
        items.push(CalendarItemView {
            calendar_item_id: format!("co:{}", occurrence.id),
            source_type: SourceType::ContractOccurrence,
            source_id: occurrence.id.to_string(),
            contract_id: Some(occurrence.contract_id),
            title: contract_title.to_owned(),
            subtitle: None,
            occurrence_kind: Some(occurrence.occurrence_kind),
            visual_kind: visual_kind_for_occurrence(occurrence.occurrence_kind),
            action_state: ViewActionState::from(occurrence.action_state),
            timezone_id: occurrence.timezone_id,
            utc_at,
            deep_link: format!(
                "/contracts/{}/occurrences/{}",
                occurrence.contract_id, occurrence.id
            ),
        });
    }

    items.sort_by_key(|item| item.utc_at);
    Ok(items)
}
