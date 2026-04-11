use crate::{
    labels::{visual_kind_for_event, visual_kind_for_occurrence},
    ApplicationError, Clock, ContractOccurrenceReader, ContractRecordReader, EventReader,
    PendingItemStatusFilter, PendingItemView, ViewActionState,
};
use chrono::Duration;
use cylenclar_domain::{ContractId, Title, UserId, UtcDateTime};
use std::collections::{HashMap, HashSet};

pub async fn list<R, C>(
    repository: &R,
    clock: &C,
    owner_id: UserId,
    status: PendingItemStatusFilter,
    days_behind: Option<u32>,
    days_ahead: Option<u32>,
) -> Result<Vec<PendingItemView>, ApplicationError>
where
    R: EventReader + ContractOccurrenceReader + ContractRecordReader,
    C: Clock,
{
    let now = clock.now();
    let lower =
        days_behind.map(|days| UtcDateTime::new(now.as_utc() - Duration::days(i64::from(days))));
    let upper =
        days_ahead.map(|days| UtcDateTime::new(now.as_utc() + Duration::days(i64::from(days))));
    let pending_only = status == PendingItemStatusFilter::Pending;
    let mut items = Vec::new();

    let (all_events, all_occurrences) = futures::join!(
        repository.list_all_events(owner_id),
        repository.list_all_occurrences(owner_id),
    );

    for event in all_events? {
        let occurs_utc_at = event.local_at.to_utc(&event.timezone_id)?;
        if lower.is_some_and(|lower| occurs_utc_at < lower)
            || upper.is_some_and(|upper| occurs_utc_at > upper)
        {
            continue;
        }
        if pending_only && !event.action_state.is_pending() {
            continue;
        }
        items.push(PendingItemView {
            title: event.title.into_string(),
            source_type: cylenclar_domain::SourceType::OrdinaryEvent,
            source_id: event.id.to_string(),
            contract_id: None,
            occurrence_kind: None,
            visual_kind: visual_kind_for_event(event.event_kind),
            timezone_id: event.timezone_id,
            utc_at: occurs_utc_at,
            action_state: ViewActionState::from(event.action_state),
            deep_link: format!("/events/{}", event.id),
            is_overdue: occurs_utc_at < now,
        });
    }

    let mut matching_occurrences = Vec::new();
    for occurrence in all_occurrences? {
        let occurs_utc_at = occurrence.occurs_local_at.to_utc(&occurrence.timezone_id)?;
        if lower.is_some_and(|lower| occurs_utc_at < lower)
            || upper.is_some_and(|upper| occurs_utc_at > upper)
        {
            continue;
        }
        if pending_only && !occurrence.action_state.is_pending() {
            continue;
        }
        matching_occurrences.push((occurrence, occurs_utc_at));
    }

    let contract_ids: Vec<ContractId> = matching_occurrences
        .iter()
        .map(|(occurrence, _)| occurrence.contract_id)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let contract_titles: HashMap<ContractId, Title> = repository
        .list_contract_titles(owner_id, &contract_ids)
        .await?
        .into_iter()
        .collect();

    for (occurrence, utc_at) in matching_occurrences {
        let contract_title = contract_titles
            .get(&occurrence.contract_id)
            .map(Title::as_str)
            .unwrap_or("Contract");
        items.push(PendingItemView {
            title: contract_title.to_owned(),
            source_type: cylenclar_domain::SourceType::ContractOccurrence,
            source_id: occurrence.id.to_string(),
            contract_id: Some(occurrence.contract_id),
            occurrence_kind: Some(occurrence.occurrence_kind),
            visual_kind: visual_kind_for_occurrence(occurrence.occurrence_kind),
            timezone_id: occurrence.timezone_id,
            utc_at,
            action_state: ViewActionState::from(occurrence.action_state),
            deep_link: format!(
                "/contracts/{}/occurrences/{}",
                occurrence.contract_id, occurrence.id
            ),
            is_overdue: utc_at < now,
        });
    }

    items.sort_by_key(|item| item.utc_at);
    Ok(items)
}
