use crate::{
    auto_complete,
    support::{
        build_notification_message, load_notification_preferences,
        refresh_event_notification_targets,
    },
    ApplicationError, AutoCompleteReader, Clock, ContractOccurrenceReader,
    ContractOccurrenceWriter, ContractRecordReader, DispatchReport, EventReader, EventWriter,
    NotificationDispatchWriter, NotificationJob, NotificationPreferencesInput,
    NotificationPreferencesReader, NotificationPreferencesWriter, NotificationSettingsView,
    NotificationTargetReader, NotificationTargetWriter, PushSender, PushSubscriptionInput,
    PushSubscriptionReader, PushSubscriptionWriter,
};
use chrono::Duration;
use cylenclar_domain::{
    ClaimToken, NotificationDispatch, NotificationTargetId, PushSubscription, PushSubscriptionId,
    UserId, UtcDateTime,
};

pub async fn get_settings<R, C>(
    repository: &R,
    clock: &C,
    owner_id: UserId,
) -> Result<NotificationSettingsView, ApplicationError>
where
    R: NotificationPreferencesReader + PushSubscriptionReader,
    C: Clock,
{
    let (preferences, subscriptions) = futures::join!(
        load_notification_preferences(repository, clock, owner_id),
        repository.list_push_subscriptions(owner_id),
    );
    let (preferences, subscriptions) = (preferences?, subscriptions?);
    Ok(NotificationSettingsView {
        preferences,
        subscriptions,
    })
}

pub async fn update_preferences<R, C>(
    repository: &R,
    clock: &C,
    owner_id: UserId,
    input: NotificationPreferencesInput,
) -> Result<cylenclar_domain::NotificationPreferences, ApplicationError>
where
    R: NotificationPreferencesReader
        + NotificationPreferencesWriter
        + EventReader
        + ContractRecordReader
        + ContractOccurrenceReader
        + ContractOccurrenceWriter
        + NotificationTargetWriter,
    C: Clock,
{
    let now = clock.now();
    let mut preferences = load_notification_preferences(repository, clock, owner_id).await?;
    preferences.update(input.ordinary_event_enabled, input.contract_enabled, now);
    repository
        .save_notification_preferences(&preferences)
        .await?;

    let (all_events, all_records) = futures::join!(
        repository.list_all_events(owner_id),
        repository.list_contract_records(owner_id),
    );

    for event in all_events? {
        refresh_event_notification_targets(repository, &preferences, now, &event).await?;
    }

    for record in all_records? {
        crate::support::reproject_contract_occurrences(
            repository,
            &preferences,
            now,
            &record.contract,
            &record.terms,
        )
        .await?;
    }

    Ok(preferences)
}

pub async fn add_push_subscription<R, C>(
    repository: &R,
    clock: &C,
    owner_id: UserId,
    input: PushSubscriptionInput,
) -> Result<PushSubscription, ApplicationError>
where
    R: PushSubscriptionWriter,
    C: Clock,
{
    let subscription = PushSubscription::new(
        owner_id,
        input.endpoint,
        input.p256dh,
        input.auth,
        clock.now(),
    );
    repository.save_push_subscription(&subscription).await?;
    Ok(subscription)
}

pub async fn list_push_subscriptions<R>(
    repository: &R,
    owner_id: UserId,
) -> Result<Vec<PushSubscription>, ApplicationError>
where
    R: PushSubscriptionReader,
{
    repository
        .list_push_subscriptions(owner_id)
        .await
        .map_err(Into::into)
}

pub async fn remove_push_subscription<R>(
    repository: &R,
    owner_id: UserId,
    subscription_id: PushSubscriptionId,
) -> Result<(), ApplicationError>
where
    R: PushSubscriptionWriter,
{
    let deleted = repository
        .delete_push_subscription(owner_id, subscription_id)
        .await?;
    if deleted {
        Ok(())
    } else {
        Err(ApplicationError::not_found("push_subscription"))
    }
}

pub async fn claim_due<R, C>(
    repository: &R,
    clock: &C,
    limit: usize,
) -> Result<Vec<NotificationJob>, ApplicationError>
where
    R: NotificationTargetReader + NotificationTargetWriter,
    C: Clock,
{
    let now = clock.now();
    let claim_until = UtcDateTime::new(now.as_utc() + Duration::minutes(5));
    let mut jobs = Vec::new();

    let mut claimed_targets = Vec::new();
    for mut target in repository.list_due_notification_targets(now, limit).await? {
        let claim_token = ClaimToken::new(target.id, now);
        target.claim(claim_token, claim_until, now)?;
        jobs.push(NotificationJob {
            target_id: target.id,
        });
        claimed_targets.push(target);
    }
    repository
        .save_notification_targets(&claimed_targets)
        .await?;

    Ok(jobs)
}

pub async fn dispatch<R, C, S>(
    repository: &R,
    clock: &C,
    target_id: NotificationTargetId,
    sender: &S,
) -> Result<DispatchReport, ApplicationError>
where
    R: NotificationTargetReader
        + NotificationTargetWriter
        + PushSubscriptionReader
        + NotificationDispatchWriter
        + EventReader
        + ContractOccurrenceReader
        + ContractRecordReader,
    C: Clock,
    S: PushSender,
{
    let now = clock.now();
    let mut target = repository
        .get_notification_target(target_id)
        .await?
        .ok_or_else(|| ApplicationError::not_found("notification_target"))?;
    let (message, subscriptions) = futures::join!(
        build_notification_message(repository, &target),
        repository.list_push_subscriptions(target.owner_id),
    );
    let message = message?;
    let subscriptions = subscriptions?;

    if subscriptions.is_empty() {
        target.mark_failed("no active push subscriptions", now)?;
        repository.save_notification_target(&target).await?;
        return Ok(DispatchReport {
            target_id,
            sent: 0,
            failed: 0,
        });
    }

    let attempt_number = target.attempt_count + 1;
    let mut sent = 0usize;
    let mut failed = 0usize;
    let mut last_error = None::<String>;

    for subscription in subscriptions {
        let mut dispatch = NotificationDispatch::pending(
            target.id,
            target.owner_id,
            subscription.id,
            attempt_number,
            now,
        );
        repository.save_notification_dispatch(&dispatch).await?;

        match sender.send(&subscription, &message).await {
            Ok(status_code) => {
                dispatch.mark_sent(status_code, now);
                sent += 1;
            }
            Err(error) => {
                dispatch.mark_failed(None, error.clone(), now);
                failed += 1;
                last_error = Some(error);
            }
        }

        repository.save_notification_dispatch(&dispatch).await?;
    }

    if sent > 0 {
        target.mark_sent(now)?;
    } else {
        target.mark_retry_waiting(
            last_error.unwrap_or_else(|| "delivery failed".to_owned()),
            now,
        )?;
    }
    repository.save_notification_target(&target).await?;

    Ok(DispatchReport {
        target_id,
        sent,
        failed,
    })
}

pub async fn claim_scheduled_jobs<R, C>(
    repository: &R,
    clock: &C,
) -> std::result::Result<(auto_complete::AutoCompleteReport, Vec<NotificationJob>), ApplicationError>
where
    R: AutoCompleteReader
        + EventReader
        + EventWriter
        + ContractOccurrenceReader
        + ContractOccurrenceWriter
        + NotificationTargetReader
        + NotificationTargetWriter,
    C: Clock,
{
    let auto_complete_report = auto_complete::run(repository, clock).await?;
    let jobs = claim_due(repository, clock, 100).await?;
    Ok((auto_complete_report, jobs))
}
