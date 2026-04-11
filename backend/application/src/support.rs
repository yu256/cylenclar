use crate::{
    labels::{event_kind_label, occurrence_kind_label},
    ports::{
        ContractOccurrenceReader, ContractOccurrenceWriter, ContractRecordReader, EventReader,
        NotificationPreferencesReader, NotificationTargetWriter,
    },
    ApplicationError, Clock, NotificationActionData, NotificationMessage,
};
use chrono::Duration;
use cylenclar_domain::{
    project_contract_occurrences, Contract, ContractOccurrence, ContractTerms, LocalDateTime,
    NaturalKey, NotificationPreferences, NotificationSourceId, NotificationTarget, OrdinaryEvent,
    SourceType, TimezoneId, UtcDateTime,
};
use serde::Serialize;
use std::collections::{HashMap, HashSet};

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

pub(crate) async fn refresh_occurrence_notification_targets<R>(
    repository: &R,
    preferences: &NotificationPreferences,
    now: UtcDateTime,
    occurrence: &ContractOccurrence,
) -> Result<(), ApplicationError>
where
    R: NotificationTargetWriter,
{
    let targets = occurrence
        .notification_target(preferences, now)?
        .into_iter()
        .collect::<Vec<_>>();
    repository
        .replace_notification_targets(
            occurrence.owner_id,
            NotificationSourceId::ContractOccurrence(occurrence.id),
            targets,
        )
        .await?;
    Ok(())
}

pub(crate) fn occurrence_horizon_start(
    now: UtcDateTime,
    timezone_id: &TimezoneId,
) -> LocalDateTime {
    LocalDateTime::from_utc(
        UtcDateTime::new(now.as_utc() - Duration::days(31)),
        timezone_id,
    )
}

pub(crate) async fn reproject_contract_occurrences<R>(
    repository: &R,
    preferences: &NotificationPreferences,
    now: UtcDateTime,
    contract: &Contract,
    terms: &ContractTerms,
) -> Result<Vec<ContractOccurrence>, ApplicationError>
where
    R: ContractOccurrenceReader + ContractOccurrenceWriter + NotificationTargetWriter,
{
    let horizon_start = occurrence_horizon_start(now, &terms.timezone_id);
    let horizon_end = LocalDateTime::from_utc(
        UtcDateTime::new(now.as_utc() + Duration::days(366 * 2)),
        &terms.timezone_id,
    );
    let existing = repository
        .list_occurrences_for_contract(contract.owner_id, contract.id)
        .await?;
    let existing_by_natural_key: HashMap<&NaturalKey, &ContractOccurrence> = existing
        .iter()
        .map(|occurrence| (&occurrence.natural_key, occurrence))
        .collect();
    let projected = project_contract_occurrences(contract, terms, horizon_start, horizon_end, now)?;
    let preserved = projected
        .into_iter()
        .map(|occurrence| {
            if let Some(existing) = existing_by_natural_key.get(&occurrence.natural_key) {
                occurrence.preserve_identity(existing)
            } else {
                occurrence
            }
        })
        .collect::<Vec<_>>();

    repository.save_occurrences(&preserved).await?;
    let preserved_natural_keys: Vec<_> = preserved.iter().map(|o| o.natural_key.clone()).collect();
    let preserved_keys: HashSet<&NaturalKey> = preserved.iter().map(|o| &o.natural_key).collect();
    repository
        .invalidate_missing_occurrences(
            contract.owner_id,
            contract.id,
            &preserved_natural_keys,
            horizon_start,
            now,
        )
        .await?;

    let mut replacements = Vec::with_capacity(preserved.len() + existing.len());
    for occurrence in &preserved {
        let targets = occurrence
            .notification_target(preferences, now)?
            .into_iter()
            .collect::<Vec<_>>();
        replacements.push((
            NotificationSourceId::ContractOccurrence(occurrence.id),
            targets,
        ));
    }
    for occurrence in &existing {
        if !preserved_keys.contains(&occurrence.natural_key) {
            replacements.push((
                NotificationSourceId::ContractOccurrence(occurrence.id),
                Vec::new(),
            ));
        }
    }
    repository
        .replace_notification_targets_batch(contract.owner_id, &replacements)
        .await?;

    Ok(preserved)
}

pub(crate) async fn build_notification_message<R>(
    repository: &R,
    target: &NotificationTarget,
) -> Result<NotificationMessage, ApplicationError>
where
    R: EventReader + ContractOccurrenceReader + ContractRecordReader,
{
    match target.source {
        NotificationSourceId::OrdinaryEvent(event_id) => {
            let event = repository
                .get_event(target.owner_id, event_id)
                .await?
                .ok_or_else(|| ApplicationError::not_found("event"))?;
            let completed_state = serialize_enum_as_string(&event.completed_state());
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
        NotificationSourceId::ContractOccurrence(occurrence_id) => {
            let occurrence = repository
                .get_occurrence(target.owner_id, occurrence_id)
                .await?
                .ok_or_else(|| ApplicationError::not_found("contract_occurrence"))?;
            let record = repository
                .get_contract_record(target.owner_id, occurrence.contract_id)
                .await?
                .ok_or_else(|| ApplicationError::not_found("contract"))?;
            Ok(NotificationMessage {
                title: format!(
                    "{}: {}",
                    record.contract.title,
                    occurrence_kind_label(occurrence.occurrence_kind)
                ),
                body: format!("Scheduled for {}", occurrence.occurs_local_at.iso_string()),
                url: format!(
                    "/contracts/{}/occurrences/{}",
                    occurrence.contract_id, occurrence.id
                ),
                action_data: Some(NotificationActionData {
                    source_type: SourceType::ContractOccurrence,
                    source_id: occurrence.id.to_string(),
                    contract_id: Some(occurrence.contract_id.to_string()),
                    completed_state: serialize_enum_as_string(&occurrence.completed_state()),
                }),
            })
        }
    }
}

fn serialize_enum_as_string<T: Serialize>(value: &T) -> String {
    let mut json = simd_json::to_string(value).expect("enum serialization should not fail");
    // SAFETY: simd_json::to_string produces valid JSON; from_str deserializes the quoted
    // string variant (e.g. `"paid"`) into an unquoted String (`paid`).
    unsafe { simd_json::from_str(&mut json) }.expect("round-trip deserialization should not fail")
}
