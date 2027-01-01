//! Read one legacy contract per line from scripts/check_billing.py. No Worker or Queue bindings.
use chrono::{Datelike, Duration, NaiveTime};
use cylenclar_domain::{
    billing::*, ContractScheduleConfig, ContractState, LocalDate, LocalDateTime, Month,
    NotificationLeadTime, PricingSchedule, RecurrenceAnchorKind, RecurrenceRule, RecurrenceUnit,
    TimezoneId, TrialEndOffset, UtcDateTime,
};
use serde::{Deserialize, Serialize};
use std::io::{self, BufRead};

#[derive(Deserialize)]
struct Row {
    state: ContractState,
    timezone_id: TimezoneId,
    service_start_at: LocalDate,
    service_end_at: Option<LocalDate>,
    free_trial_end_at: Option<LocalDate>,
    first_charge_at: Option<LocalDate>,
    billing_rule: Option<RecurrenceRule>,
    renewal_rule: Option<RecurrenceRule>,
    schedule_config: ContractScheduleConfig,
    pricing_schedule: Option<PricingSchedule>,
    cancellation_scheduled_at: Option<LocalDate>,
    cancellation_deadline_anchor: Option<u8>,
    cancellation_deadline_at: Option<LocalDateTime>,
    cancellation_deadline_hours_before: Option<u32>,
    cancellation_deadline_target_month: Option<Month>,
}

#[derive(Serialize)]
struct Comparison {
    charges: Charges,
    remaining: Remaining,
    next_price_change: Option<Charge>,
    renewals: Vec<LocalDate>,
    deadlines: Vec<Deadline>,
    next_deadline: Option<Deadline>,
    fixed_deadline: Option<UtcDateTime>,
}

fn schedule(rule: RecurrenceRule) -> Result<Schedule, Error> {
    let every = rule.every();
    let first = rule.anchor_at();
    let day = DayOfMonth::new(first.as_naive().day() as u8)?;
    let cadence = match rule.unit() {
        RecurrenceUnit::Days => Cadence::Days(every),
        RecurrenceUnit::Weeks => Cadence::Weeks(every),
        RecurrenceUnit::Months => Cadence::Months {
            every,
            day: if rule.anchor_kind() == RecurrenceAnchorKind::MonthEnd {
                MonthlyDay::End
            } else {
                MonthlyDay::On(day)
            },
        },
        RecurrenceUnit::Years => Cadence::Years {
            every,
            month: first.into(),
            day,
        },
    };
    Schedule::new(first, cadence)
}

fn compare(row: Row, now: UtcDateTime, until: UtcDateTime) -> Result<Comparison, String> {
    let zone = row.timezone_id;
    let date = |time| LocalDate::new(LocalDateTime::from_utc(time, &zone).as_naive().date());
    let today = date(now);
    let end = date(until);
    if row.service_end_at.is_some_and(|d| d < row.service_start_at)
        || row
            .free_trial_end_at
            .is_some_and(|d| d < row.service_start_at)
    {
        return Err("service_start_at: inconsistent service or trial dates".into());
    }
    match row.state {
        ContractState::Trial if row.free_trial_end_at.is_none() => {
            return Err("trial: missing end".into())
        }
        ContractState::CancellationScheduled if row.cancellation_scheduled_at.is_none() => {
            return Err("missing cancellation_scheduled_at".into())
        }
        ContractState::Cancelled if row.cancellation_scheduled_at.is_some_and(|d| d >= today) => {
            return Err("cancelled with future cancellation_scheduled_at".into())
        }
        _ => {}
    }
    let invalid = |e: Error| format!("{e:?}");
    let billing = match (row.first_charge_at, row.billing_rule) {
        (None, None) => Billing::Unspecified,
        (Some(on), None) => Billing::Once(on),
        (first, Some(rule)) => {
            let rule = schedule(rule).map_err(invalid)?;
            let origin = first
                .map(ChargeOrigin::First)
                .unwrap_or(ChargeOrigin::KnownCharge(rule.first()));
            let following = if first.is_none_or(|day| day == rule.first()) {
                rule.next().map_err(invalid)?
            } else {
                rule
            };
            Billing::Recurring { origin, following }
        }
    };
    let renewal = row
        .renewal_rule
        .map(|r| schedule(r)?.next())
        .transpose()
        .map_err(invalid)?;
    let renewal = match (row.schedule_config, renewal, billing) {
        (
            ContractScheduleConfig::Auto { .. },
            Some(r),
            Billing::Recurring {
                origin: ChargeOrigin::First(_),
                following,
            },
        ) if r == following => Renewal::WithBilling,
        (_, Some(rule), _) => Renewal::Independent(rule),
        (_, None, _) => Renewal::None,
    };
    let plan = Plan::new(billing, row.pricing_schedule, renewal).map_err(invalid)?;
    let mode = if row.state == ContractState::Paused {
        Mode::Paused { since: today }
    } else {
        Mode::Active
    };
    let cancellation = (row.state == ContractState::Cancelled).then_some(Cancellation {
        recorded_on: today,
        last_service_day: None,
        regular: RegularEnd::Unknown,
        settlement: None,
    });
    let f = plan
        .forecast(row.service_end_at, mode, cancellation)
        .map_err(invalid)?;
    let mut deadlines = Vec::new();
    let mut next_deadline = None;
    let fixed_deadline = match (
        row.cancellation_deadline_at,
        row.cancellation_deadline_hours_before,
        row.cancellation_deadline_anchor,
        row.cancellation_deadline_target_month,
    ) {
        (None, None, None, None) => None,
        (Some(at), None, None, None) => Some(at.to_utc(&zone).map_err(|e| e.to_string())?),
        (None, Some(hours), Some(1), None) => {
            let last = row.free_trial_end_at.ok_or("missing free_trial_end_at")?;
            let local = TrialEndOffset::new(hours)
                .and_then(|offset| offset.deadline_for(last))
                .map_err(|e| e.to_string())?;
            Some(calculated_time(local, zone).map_err(invalid)?)
        }
        (None, Some(hours), None | Some(0), target_month) => {
            cylenclar_domain::CancellationDeadlineOffset::with_target_month(hours, target_month)
                .map_err(|e| e.to_string())?;
            let boundary = if hours == 0 {
                Boundary::EndOfDay
            } else {
                Boundary::At(NaiveTime::MIN - Duration::hours(hours.into()))
            };
            let rule = RenewalDeadline {
                days_before: hours.saturating_sub(1) / 24,
                boundary,
                target_month,
            };
            next_deadline = f.next_deadline(rule, zone, now).map_err(invalid)?;
            deadlines = f.deadlines(rule, zone, now, until).map_err(invalid)?;
            None
        }
        _ => return Err("inconsistent cancellation_deadline fields".into()),
    };
    Ok(Comparison {
        remaining: f.remaining(today).map_err(invalid)?,
        next_price_change: f.next_price_change(today).map_err(invalid)?,
        charges: f.charges(today, end).map_err(invalid)?,
        renewals: f.renewals(today, end).map_err(invalid)?,
        deadlines,
        next_deadline,
        fixed_deadline: fixed_deadline.filter(|_| cancellation.is_none()),
    })
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let now = UtcDateTime::parse(&args.next().ok_or("missing now")?)?;
    let until = UtcDateTime::parse(&args.next().ok_or("missing until")?)?;
    if until <= now {
        return Err("empty comparison window".into());
    }
    for line in io::stdin().lock().lines() {
        let mut bytes = line?.into_bytes();
        let result = if bytes.starts_with(b"{") {
            simd_json::from_slice(&mut bytes)
                .map_err(|e| e.to_string())
                .and_then(|r| compare(r, now, until))
                .and_then(|c| simd_json::to_string(&c).map_err(|e| e.to_string()))
        } else {
            simd_json::from_slice(&mut bytes)
                .map_err(|e| e.to_string())
                .and_then(|minutes| NotificationLeadTime::new(minutes).map_err(|e| e.to_string()))
                .map(|_| "null".to_owned())
        };
        match result {
            Ok(json) => println!("{json}"),
            Err(e) => println!("{}", simd_json::to_string(&e)?),
        }
    }
    Ok(())
}
