use crate::{
    dto::parse_pricing_schedule,
    support::{
        load_notification_preferences, refresh_occurrence_notification_targets,
        reproject_contract_occurrences,
    },
    ApplicationError, Clock, ContractInput, ContractOccurrenceDetailView, ContractOccurrenceReader,
    ContractOccurrenceWriter, ContractOverviewView, ContractRecordReader, ContractRecordWriter,
    NotificationPreferencesReader, NotificationTargetWriter,
};
use cylenclar_domain::{
    ContractId, ContractOccurrence, ContractOccurrenceId, ContractRecord, LocalDateTime,
    OccurrenceActionState, ProjectionState, UserId,
};
use std::collections::HashMap;

fn is_visible_in_overview(occurrence: &ContractOccurrence, horizon_start: LocalDateTime) -> bool {
    matches!(occurrence.projection_state, ProjectionState::Active)
        && (occurrence.action_state.is_pending() || occurrence.occurs_local_at >= horizon_start)
}

pub async fn create<R, C>(
    repository: &R,
    clock: &C,
    owner_id: UserId,
    input: ContractInput,
) -> Result<ContractOverviewView, ApplicationError>
where
    R: ContractRecordWriter
        + ContractOccurrenceReader
        + ContractOccurrenceWriter
        + NotificationPreferencesReader
        + NotificationTargetWriter,
    C: Clock,
{
    let now = clock.now();
    let ContractInput {
        title,
        notes,
        state,
        pricing_schedule,
        terms,
    } = input;
    let terms = terms.into_domain()?;
    let pricing_schedule = parse_pricing_schedule(pricing_schedule)?;
    let record = ContractRecord::new(owner_id, title, notes, state, pricing_schedule, terms, now)?;
    repository.save_contract_record(&record).await?;
    let preferences = load_notification_preferences(repository, clock, owner_id).await?;
    let occurrences = reproject_contract_occurrences(
        repository,
        &preferences,
        now,
        &record.contract,
        &record.terms,
    )
    .await?;
    Ok(ContractOverviewView {
        contract: record.contract,
        terms: record.terms.into(),
        occurrences,
    })
}

pub async fn list<R, C>(
    repository: &R,
    clock: &C,
    owner_id: UserId,
) -> Result<Vec<ContractOverviewView>, ApplicationError>
where
    R: ContractRecordReader + ContractOccurrenceReader,
    C: Clock,
{
    let (records, occurrences) = futures::join!(
        repository.list_contract_records(owner_id),
        repository.list_all_occurrences(owner_id),
    );
    let (records, occurrences) = (records?, occurrences?);
    let now = clock.now();
    let mut occurrences_by_contract: HashMap<ContractId, Vec<ContractOccurrence>> = HashMap::new();

    for occurrence in occurrences {
        occurrences_by_contract
            .entry(occurrence.contract_id)
            .or_default()
            .push(occurrence);
    }

    for occurrences in occurrences_by_contract.values_mut() {
        occurrences.sort_by_key(|occurrence| occurrence.occurs_local_at);
    }

    let overviews = records
        .into_iter()
        .map(|record| {
            let horizon_start =
                crate::support::occurrence_horizon_start(now, &record.terms.timezone_id);
            let mut upcoming = occurrences_by_contract
                .remove(&record.contract.id)
                .unwrap_or_default();
            upcoming.retain(|o| is_visible_in_overview(o, horizon_start));
            ContractOverviewView {
                occurrences: upcoming,
                contract: record.contract,
                terms: record.terms.into(),
            }
        })
        .collect::<Vec<_>>();
    Ok(overviews)
}

pub async fn get<R, C>(
    repository: &R,
    clock: &C,
    owner_id: UserId,
    contract_id: ContractId,
) -> Result<ContractOverviewView, ApplicationError>
where
    R: ContractRecordReader + ContractOccurrenceReader,
    C: Clock,
{
    let (record, occurrences) = futures::join!(
        repository.get_contract_record(owner_id, contract_id),
        repository.list_occurrences_for_contract(owner_id, contract_id),
    );
    let record = record?.ok_or_else(|| ApplicationError::not_found("contract"))?;
    let now = clock.now();
    let horizon_start = crate::support::occurrence_horizon_start(now, &record.terms.timezone_id);
    let mut occurrences = occurrences?;
    occurrences.retain(|o| is_visible_in_overview(o, horizon_start));

    Ok(ContractOverviewView {
        contract: record.contract,
        terms: record.terms.into(),
        occurrences,
    })
}

pub async fn update<R, C>(
    repository: &R,
    clock: &C,
    owner_id: UserId,
    contract_id: ContractId,
    input: ContractInput,
) -> Result<ContractOverviewView, ApplicationError>
where
    R: ContractRecordReader
        + ContractRecordWriter
        + ContractOccurrenceReader
        + ContractOccurrenceWriter
        + NotificationPreferencesReader
        + NotificationTargetWriter,
    C: Clock,
{
    let now = clock.now();
    let ContractInput {
        title,
        notes,
        state,
        pricing_schedule,
        terms,
    } = input;
    let terms = terms.into_domain()?;
    let pricing_schedule = parse_pricing_schedule(pricing_schedule)?;
    let mut record = repository
        .get_contract_record(owner_id, contract_id)
        .await?
        .ok_or_else(|| ApplicationError::not_found("contract"))?;
    let update_result = record.update(title, notes, state, pricing_schedule, terms, now)?;

    repository.save_contract_record(&record).await?;
    let preferences = load_notification_preferences(repository, clock, owner_id).await?;
    let occurrences = reproject_contract_occurrences(
        repository,
        &preferences,
        now,
        &record.contract,
        &record.terms,
    )
    .await?;
    if update_result.projection_changed {
        repository
            .invalidate_stale_occurrences(owner_id, contract_id, record.terms.version, now)
            .await?;
    }
    Ok(ContractOverviewView {
        contract: record.contract,
        terms: record.terms.into(),
        occurrences,
    })
}

pub async fn delete<R>(
    repository: &R,
    owner_id: UserId,
    contract_id: ContractId,
) -> Result<(), ApplicationError>
where
    R: ContractRecordWriter
        + ContractOccurrenceReader
        + ContractOccurrenceWriter
        + NotificationTargetWriter,
{
    let existing_occurrences = repository
        .list_occurrences_for_contract(owner_id, contract_id)
        .await?;
    let replacements: Vec<_> = existing_occurrences
        .iter()
        .map(|occurrence| {
            (
                cylenclar_domain::NotificationSourceId::ContractOccurrence(occurrence.id),
                Vec::new(),
            )
        })
        .collect();
    let (r1, r2, r3) = futures::join!(
        repository.delete_occurrences_for_contract(owner_id, contract_id),
        repository.delete_contract(owner_id, contract_id),
        repository.replace_notification_targets_batch(owner_id, &replacements),
    );
    r1?;
    r2?;
    r3?;
    Ok(())
}

pub async fn list_occurrences<R>(
    repository: &R,
    owner_id: UserId,
    contract_id: ContractId,
) -> Result<Vec<ContractOccurrence>, ApplicationError>
where
    R: ContractOccurrenceReader,
{
    let mut occurrences = repository
        .list_occurrences_for_contract(owner_id, contract_id)
        .await?;
    occurrences.retain(|occurrence| matches!(occurrence.projection_state, ProjectionState::Active));
    Ok(occurrences)
}

pub async fn get_occurrence<R>(
    repository: &R,
    owner_id: UserId,
    contract_id: ContractId,
    occurrence_id: ContractOccurrenceId,
) -> Result<ContractOccurrenceDetailView, ApplicationError>
where
    R: ContractRecordReader + ContractOccurrenceReader,
{
    let (record, occurrence) = futures::join!(
        repository.get_contract_record(owner_id, contract_id),
        repository.get_occurrence(owner_id, occurrence_id),
    );
    let record = record?.ok_or_else(|| ApplicationError::not_found("contract"))?;
    let occurrence =
        occurrence?.ok_or_else(|| ApplicationError::not_found("contract_occurrence"))?;
    if occurrence.contract_id != contract_id {
        return Err(ApplicationError::not_found("contract_occurrence"));
    }
    Ok(ContractOccurrenceDetailView {
        contract: record.contract,
        occurrence,
    })
}

pub async fn update_occurrence_action_state<R, C>(
    repository: &R,
    clock: &C,
    owner_id: UserId,
    contract_id: ContractId,
    occurrence_id: ContractOccurrenceId,
    action_state: OccurrenceActionState,
) -> Result<ContractOccurrenceDetailView, ApplicationError>
where
    R: ContractRecordReader
        + ContractOccurrenceReader
        + ContractOccurrenceWriter
        + NotificationPreferencesReader
        + NotificationTargetWriter,
    C: Clock,
{
    let now = clock.now();
    let mut detail = get_occurrence(repository, owner_id, contract_id, occurrence_id).await?;
    detail.occurrence.set_action_state(action_state, now)?;
    repository.update_occurrence(&detail.occurrence).await?;
    let preferences = load_notification_preferences(repository, clock, owner_id).await?;
    refresh_occurrence_notification_targets(repository, &preferences, now, &detail.occurrence)
        .await?;
    Ok(detail)
}
