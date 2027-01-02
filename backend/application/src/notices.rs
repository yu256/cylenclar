use crate::{
    schedule::{self, midnight, shift, Time},
    ApplicationError as App, Clock, ContractRecordReader, ContractRow, DispatchReport,
    NotificationDispatchWriter, NotificationJob, NotificationMessage, PushSender,
    PushSubscriptionReader, RepositoryError,
};
use async_trait::async_trait;
use chrono::Duration;
use cylenclar_domain::{billing::*, subscription::*, OccurrenceKind as K, *};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Notice {
    pub kind: String,
    pub on: LocalDate,
    pub key: String,
    pub start: UtcDateTime,
    pub expires: UtcDateTime,
    pub body: String,
}
#[derive(Debug, Clone)]
pub struct Lease {
    pub id: NotificationTargetId,
    pub owner: UserId,
    pub contract: ContractId,
    pub key: String,
    pub generation: u32,
    pub available: i64,
}

#[async_trait(?Send)]
pub trait NoticeStore {
    async fn refresh_due(&self, now: i64) -> Result<Vec<ContractRow>, RepositoryError>;
    async fn replenish(
        &self,
        record: &ContractRecord,
        notices: &[Notice],
        now: UtcDateTime,
    ) -> Result<(), RepositoryError>;
    async fn ready(&self, now: i64) -> Result<Vec<NotificationJob>, RepositoryError>;
    async fn claim(
        &self,
        id: NotificationTargetId,
        now: UtcDateTime,
    ) -> Result<Option<Lease>, RepositoryError>;
    async fn enabled(
        &self,
        lease: &Lease,
        version: u32,
        notice: &Notice,
        now: i64,
    ) -> Result<bool, RepositoryError>;
    async fn finish(
        &self,
        lease: &Lease,
        status: NotificationStatus,
        available: i64,
        now: UtcDateTime,
    ) -> Result<(), RepositoryError>;
}

fn money(price: Option<Money>) -> String {
    price.map_or_else(
        || "金額未定".into(),
        |p| format!("{} {}", p.amount, p.currency.as_str()),
    )
}
pub(crate) fn deadline_start(
    local: LocalDateTime,
    zone: TimezoneId,
) -> Result<UtcDateTime, Invalid> {
    let start = local
        .checked_sub(Duration::days(3))
        .map_err(|_| Error::Date)?;
    Ok(calculated_time(start, zone)?)
}

pub fn plan_notice(
    r: &ContractRecord,
    day: LocalDate,
) -> Result<(UtcDateTime, Option<Time>), Invalid> {
    let zone = r.terms().zone;
    let limit = schedule::deadlines(r, day, tomorrow(day)?, zone)?
        .into_iter()
        .map(|o| o.time)
        .min_by_key(|t| t.instant());
    let nine = day
        .to_datetime_at_midnight()
        .checked_add(Duration::hours(9))
        .map_err(|_| Error::Date)?;
    let start = calculated_time(nine, zone)?;
    let start = if limit.and_then(Time::instant).is_some_and(|at| at <= start) {
        calculated_time(
            nine.checked_sub(Duration::days(1))
                .map_err(|_| Error::Date)?,
            zone,
        )?
    } else {
        start
    };
    Ok((start, limit))
}

fn notice_key(r: &ContractRecord, purpose: &str, subject: String) -> String {
    format!("v1:{}:{}:{purpose}:{subject}", r.owner(), r.id())
}

pub fn candidates(r: &ContractRecord, now: UtcDateTime) -> Result<Vec<Notice>, Invalid> {
    let t = r.terms();
    let zone = t.zone;
    let today = t.local_date(now);
    let horizon = now
        .as_utc()
        .checked_add_signed(Duration::hours(48))
        .ok_or(Error::Date)?;
    let rows = schedule::occurrences(
        r,
        today,
        shift(t.local_date(UtcDateTime::new(horizon)), 4)?,
        zone,
    )?;
    let mut notices = Vec::new();
    let at = |day: LocalDate, hours: i64| -> Result<UtcDateTime, Invalid> {
        let time = day
            .to_datetime_at_midnight()
            .checked_add(Duration::hours(hours))
            .map_err(|_| Error::Date)?;
        Ok(calculated_time(time, zone)?)
    };
    let forecast = r.forecast()?;
    let trial_deadline = t.trial_deadline()?;
    let trial_charge = if let Some(trial) = t.trial {
        let first = tomorrow(trial.last_day)?;
        match forecast.next_charge(first)? {
            NextCharge::Scheduled(c) if c.source == Source::First && c.on == first => Some(c),
            _ => None,
        }
    } else {
        None
    };
    for row in &rows {
        let day = row.time.date(zone);
        let end = midnight(tomorrow(day)?, zone)?;
        let mut subject = day.to_string();
        let (kind, purpose, start, expires, body) = match row.kind {
            K::Billing | K::FirstCharge => {
                let charge = row.charge.ok_or(Invalid::Transition)?;
                let (kind, label) = match charge.source {
                    Source::First => ("first", "初回請求"),
                    Source::Recurring => ("recurring", "定期請求"),
                    Source::Once => ("once", "単発請求"),
                    Source::Settlement => ("settlement", "最終精算"),
                };
                let linked = t.plan.renewal() == Renewal::WithBilling
                    && rows
                        .iter()
                        .any(|other| other.kind == K::Renewal && other.time.date(zone) == day);
                let update = if linked { "・更新" } else { "" };
                let change = if charge.source == Source::Recurring
                    && forecast.next_price_change(day)? == Some(charge)
                {
                    "（今回から料金変更）"
                } else {
                    ""
                };
                let trial = if trial_charge == Some(charge) {
                    "無料期間終了後の"
                } else {
                    ""
                };
                let when = if day == today {
                    "本日".to_owned()
                } else {
                    day.to_string()
                };
                let first = charge.source == Source::First;
                (
                    kind,
                    if kind == "settlement" { kind } else { "charge" },
                    at(day, if first { -6 } else { -48 })?,
                    if first { midnight(day, zone)? } else { end },
                    format!(
                        "{when} {trial}{label}予定{update}{change}　{}",
                        money(charge.price)
                    ),
                )
            }
            K::Renewal if t.plan.renewal() == Renewal::WithBilling => continue,
            K::Renewal => (
                "renewal",
                "renewal",
                at(day, -72)?,
                end,
                format!("{day} 更新予定"),
            ),
            K::ServiceEnd => (
                "service_end",
                "service_end",
                at(day, -72)?,
                end,
                format!("{day} 利用終了"),
            ),
            K::FreeTrialEnd if trial_charge.is_some() || r.state().cancellation().is_some() => {
                continue
            }
            K::FreeTrialEnd => (
                "trial_end",
                "trial_end",
                at(day, 9)?,
                end,
                format!("{day} 無料期間の最終日"),
            ),
            K::CancellationScheduled => {
                let (start, local_limit) = plan_notice(r, day)?;
                let mut body = format!("{day} 解約手続きの予定");
                if let Some(limit) = local_limit.and_then(Time::instant) {
                    if limit <= now {
                        body = format!("{day} 期限を過ぎました。手続き状況を確認してください");
                    } else {
                        if matches!(local_limit, Some(Time::EndOfDay { .. })) {
                            body.push_str("　解約期限は本日まで");
                        } else {
                            body.push_str(&format!(
                                "　解約期限 {}",
                                LocalDateTime::from_utc(limit, &zone)
                                    .as_naive()
                                    .format("%H:%M")
                            ));
                        }
                        if let NextCharge::Scheduled(c) = forecast.next_charge(day)? {
                            body.push_str(&format!("　{}の請求予定 {}", c.on, money(c.price)));
                        }
                    }
                }
                ("plan", "plan", start, end, body)
            }
            K::CancellationDeadline => {
                let Some(utc_at) = row.time.instant() else {
                    continue;
                };
                if t.local_date(r.created()) >= day {
                    continue;
                }
                let local = LocalDateTime::from_utc(utc_at, &zone);
                subject = format!("{local}:{zone}");
                let start = deadline_start(local, zone)?;
                let mut body = if matches!(row.time, Time::EndOfDay { .. }) {
                    format!("解約期限 {day}まで")
                } else {
                    format!("解約期限 {}", local.as_naive().format("%Y-%m-%d %H:%M"))
                };
                if let Some(c) = trial_charge.filter(|_| trial_deadline == Some(utc_at)) {
                    body.push_str(&format!("　初回 {} {}", c.on, money(c.price)));
                }
                ("deadline", "deadline", start, utc_at, body)
            }
        };
        let key = notice_key(r, purpose, subject);
        if expires > now
            && start.as_utc() <= horizon
            && !notices.iter().any(|n: &Notice| n.key == key)
        {
            notices.push(Notice {
                kind: kind.into(),
                on: day,
                key,
                start,
                expires,
                body,
            });
        }
    }
    if let Some(n) = remaining_reminder(r, now)?.filter(|n| n.start.as_utc() <= horizon) {
        notices.push(n);
    }
    Ok(notices)
}

// The preview can show a reminder beyond the current delivery window.
pub(crate) fn remaining_reminder(
    r: &ContractRecord,
    now: UtcDateTime,
) -> Result<Option<Notice>, Invalid> {
    let Some(c) = r
        .state()
        .cancellation()
        .filter(|c| c.regular == RegularEnd::Unknown)
    else {
        return Ok(None);
    };
    let t = r.terms();
    let original = t.plan.forecast(r.service_end(), Mode::Active, None)?;
    let NextCharge::Scheduled(charge) = original.next_charge(c.recorded_on)? else {
        return Ok(None);
    };
    let expires = midnight(tomorrow(charge.on)?, t.zone)?;
    if expires <= now {
        return Ok(None);
    }
    Ok(Some(Notice {
        kind: "check_remaining".into(),
        on: charge.on,
        key: notice_key(r, "check_remaining", c.recorded_on.to_string()),
        start: midnight(shift(charge.on, -2)?, t.zone)?,
        expires,
        body: "解約後に残る請求を確認してください".into(),
    }))
}

pub async fn refresh<R: NoticeStore>(
    repo: &R,
    now: UtcDateTime,
) -> Result<Vec<NotificationJob>, App> {
    let epoch = now.as_utc().timestamp();
    for record in repo.refresh_due(epoch).await?.into_iter().flatten() {
        if let Ok(notices) = candidates(&record, now) {
            // A failed batch stays due. Other contracts and event jobs can still run.
            let _ = repo.replenish(&record, &notices, now).await;
        }
    }
    Ok(repo.ready(epoch).await?)
}

pub async fn dispatch<
    R: NoticeStore + ContractRecordReader + PushSubscriptionReader + NotificationDispatchWriter,
    C: Clock,
    S: PushSender,
>(
    repo: &R,
    clock: &C,
    id: NotificationTargetId,
    sender: &S,
) -> Result<Option<DispatchReport>, App> {
    let now = clock.now();
    let Some(lease) = repo.claim(id, now).await? else {
        return Ok(None);
    };
    let mut report = DispatchReport {
        target_id: id,
        sent: 0,
        failed: 0,
    };
    let mut available = lease.available;
    let subs = repo.list_push_subscriptions(lease.owner).await?;
    let record = repo
        .get_contract_record(lease.owner, lease.contract)
        .await?;
    let checked = clock.now();
    let epoch = checked.as_utc().timestamp();
    let mut status = NotificationStatus::Cancelled;
    if let Some(r) = record {
        let current = candidates(&r, checked)
            .map_err(|_| App::Corrupt)?
            .into_iter()
            .find(|n| n.key == lease.key);
        if let Some(n) = current {
            available = available.max(n.start.as_utc().timestamp());
            status = NotificationStatus::Pending;
            if checked >= n.start
                && checked < n.expires
                && repo.enabled(&lease, r.version(), &n, epoch).await?
            {
                let message = NotificationMessage {
                    title: r.title().to_string(),
                    url: format!("/contracts/{}", r.id()),
                    body: n.body.clone(),
                    action_data: None,
                };
                let no_subscriptions = subs.is_empty();
                for sub in subs {
                    let current = clock.now();
                    if current >= n.expires
                        || !repo
                            .enabled(&lease, r.version(), &n, current.as_utc().timestamp())
                            .await?
                    {
                        break;
                    }
                    let mut attempt = NotificationDispatch::pending(
                        id,
                        lease.owner,
                        sub.id,
                        lease.generation,
                        checked,
                    );
                    repo.save_notification_dispatch(&attempt).await?;
                    match sender.send(&sub, &message).await {
                        Ok(code) => {
                            attempt.mark_sent(code, clock.now());
                            report.sent += 1;
                        }
                        Err(e) => {
                            attempt.mark_failed(None, e, clock.now());
                            report.failed += 1;
                        }
                    }
                    repo.save_notification_dispatch(&attempt).await?;
                }
                status = if report.sent > 0 {
                    NotificationStatus::Sent
                } else if report.failed > 0 {
                    available = clock.now().as_utc().timestamp() + 60;
                    NotificationStatus::RetryWaiting
                } else if no_subscriptions {
                    NotificationStatus::Failed
                } else {
                    NotificationStatus::Pending
                };
            }
        }
    }
    repo.finish(&lease, status, available, clock.now()).await?;
    Ok(Some(report))
}
