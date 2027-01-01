use crate::{
    labels::*, ApplicationError as App, ContractRecordReader, EventReader, PendingItemStatusFilter,
    ViewActionState,
};
use chrono::Duration;
use cylenclar_domain::{billing::*, subscription::*, OccurrenceKind as Kind, *};
use serde::Serialize;
use serde_json::{json, Value};

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Time {
    Date {
        date: LocalDate,
    },
    Instant {
        utc_at: UtcDateTime,
        zone: TimezoneId,
    },
}
impl Time {
    pub fn date(self, zone: TimezoneId) -> LocalDate {
        match self {
            Self::Date { date } => date,
            Self::Instant { utc_at, .. } => local(utc_at, zone),
        }
    }
    fn instant(self) -> Option<UtcDateTime> {
        match self {
            Self::Instant { utc_at, .. } => Some(utc_at),
            _ => None,
        }
    }
}
pub fn local(at: UtcDateTime, zone: TimezoneId) -> LocalDate {
    LocalDate::new(LocalDateTime::from_utc(at, &zone).as_naive().date())
}
pub fn shift(day: LocalDate, days: i64) -> Result<LocalDate, Invalid> {
    Ok(LocalDate::new(
        day.as_naive()
            .checked_add_signed(Duration::try_days(days).ok_or(Error::Date)?)
            .ok_or(Error::Date)?,
    ))
}
pub fn midnight(day: LocalDate, zone: TimezoneId) -> Result<UtcDateTime, Invalid> {
    Ok(calculated_time(day.to_datetime_at_midnight(), zone)?)
}

#[derive(Clone, Copy, Debug)]
pub struct Occurrence {
    pub kind: Kind,
    pub time: Time,
    pub charge: Option<Charge>,
    pub basis: Option<LocalDate>,
}
pub fn occurrences(
    record: &ContractRecord,
    from: LocalDate,
    until: LocalDate,
    zone: TimezoneId,
) -> Result<Vec<Occurrence>, Invalid> {
    let t = record.terms();
    let f = record.forecast()?;
    let mut rows = Vec::new();
    let dates = from..until;
    let lower = midnight(from, zone)?;
    let upper = midnight(until, zone)?;
    for c in f.charges(from, until)?.confirmed {
        rows.push(Occurrence {
            kind: if c.source == Source::First {
                Kind::FirstCharge
            } else {
                Kind::Billing
            },
            time: Time::Date { date: c.on },
            charge: Some(c),
            basis: None,
        });
    }
    for date in f.renewals(from, until)? {
        rows.push(Occurrence {
            kind: Kind::Renewal,
            time: Time::Date { date },
            charge: None,
            basis: None,
        });
    }
    for (kind, date) in [
        (Kind::FreeTrialEnd, t.trial.map(|trial| trial.last_day)),
        (Kind::CancellationScheduled, record.state().planned()),
        (Kind::ServiceEnd, record.service_end()),
    ] {
        if let Some(date) = date.filter(|d| dates.contains(d)) {
            rows.push(Occurrence {
                kind,
                time: Time::Date { date },
                charge: None,
                basis: None,
            });
        }
    }
    if record.state().cancellation().is_none() {
        let mut deadline = |utc_at, basis| {
            rows.push(Occurrence {
                kind: Kind::CancellationDeadline,
                time: Time::Instant {
                    utc_at,
                    zone: t.zone,
                },
                charge: None,
                basis,
            })
        };
        for (at, basis) in [
            (t.absolute()?, None),
            (t.trial_deadline()?, t.trial.map(|trial| trial.last_day)),
        ] {
            if let Some(at) = at.filter(|at| (lower..upper).contains(at)) {
                deadline(at, basis);
            }
        }
        if let Some(rule) = t.renewal_deadline() {
            for d in f.deadlines(rule, t.zone, lower, upper)? {
                deadline(d.at, Some(d.renewal));
            }
        }
    }
    rows.sort_by_key(|row| (row.time.date(zone), row.time.instant(), row.kind as u8));
    rows.dedup_by_key(|row| (row.kind, row.time.date(zone), row.time.instant()));
    Ok(rows)
}
pub fn range(from: LocalDate, until: LocalDate) -> Result<(), App> {
    if !(1..=366).contains(&(until.as_naive() - from.as_naive()).num_days()) {
        return Err(App::invalid_input("range must be 1..366 days"));
    }
    Ok(())
}
fn item(record: &ContractRecord, row: Occurrence, today: LocalDate) -> Value {
    let renewal_deadline = if row.kind == Kind::Renewal {
        record
            .terms()
            .renewal_deadline()
            .and_then(|rule| {
                rule.related(row.time.date(record.terms().zone), record.terms().zone)
                    .ok()
                    .flatten()
            })
            .map(|d| d.at)
    } else {
        None
    };
    let id = record.id();
    let zone = record.terms().zone;
    let key = format!(
        "contract:{id}:{:?}:{}:{:?}",
        row.kind,
        row.time.date(zone),
        row.time.instant()
    );
    json!({"renewal_deadline":renewal_deadline,"calendar_item_id":key,"source_type":"contract_occurrence","source_id":key,"contract_id":id,"title":record.title(),"subtitle":null,"occurrence_kind":row.kind,"visual_kind":visual_kind_for_occurrence(row.kind),"time":row.time,"timezone_id":zone,"deep_link":format!("/contracts/{id}"),"source":row.charge.map(|c|c.source),"price":row.charge.and_then(|c|c.price),"is_overdue":row.kind==Kind::CancellationScheduled&&row.time.date(zone)<today,"basis":row.basis})
}

pub fn for_contract(
    r: &ContractRecord,
    from: LocalDate,
    until: LocalDate,
    now: UtcDateTime,
) -> Result<Value, App> {
    range(from, until)?;
    let rows = occurrences(r, from, until, r.terms().zone).map_err(|_| App::Corrupt)?;
    Ok(
        json!({"items":rows.into_iter().map(|o|item(r,o,r.terms().local_date(now))).collect::<Vec<_>>()}),
    )
}
#[derive(Clone, Copy)]
pub enum Window {
    Calendar {
        from: LocalDate,
        until: LocalDate,
        zone: TimezoneId,
    },
    Upcoming(u32),
    Pending {
        status: PendingItemStatusFilter,
        behind: Option<u32>,
        ahead: Option<u32>,
    },
}
pub async fn list<R: ContractRecordReader + EventReader>(
    repo: &R,
    owner: UserId,
    now: UtcDateTime,
    window: Window,
) -> Result<Value, App> {
    match window {
        Window::Calendar { from, until, .. } => range(from, until)?,
        Window::Upcoming(days) if !(1..=366).contains(&days) => {
            return Err(App::invalid_input("days must be 1..366"))
        }
        Window::Pending { behind, ahead, .. }
            if behind.into_iter().chain(ahead).any(|n| n > 366) =>
        {
            return Err(App::invalid_input("invalid day range"))
        }
        _ => {}
    }
    let mut items = Vec::new();
    let mut issues = Vec::new();
    let event_range = match window {
        Window::Calendar { from, until, .. } => Some((
            shift(from, -2)
                .map_err(|_| App::invalid_input("from"))?
                .to_datetime_at_midnight(),
            shift(until, 2)
                .map_err(|_| App::invalid_input("until"))?
                .to_datetime_at_midnight(),
        )),
        _ => None,
    };
    let (events, records) = futures::join!(
        async {
            match event_range {
                Some((start, end)) => repo.list_events_in_range(owner, start, end).await,
                None => repo.list_all_events(owner).await,
            }
        },
        repo.list_contract_records(owner)
    );
    for event in events? {
        let zone = event.timezone_id;
        let at = event.local_at.to_utc(&zone)?;
        let time = Time::Instant { utc_at: at, zone };
        let day = match window {
            Window::Calendar { from, until, zone } => {
                let date = time.date(zone);
                if !(from..until).contains(&date) {
                    continue;
                }
                date
            }
            Window::Upcoming(days) => {
                if at < now || at.as_utc() >= now.as_utc() + Duration::days(days.into()) {
                    continue;
                }
                LocalDate::new(at.as_utc().date_naive())
            }
            Window::Pending {
                status,
                behind,
                ahead,
            } => {
                if (status == PendingItemStatusFilter::Pending && !event.action_state.is_pending())
                    || behind.is_some_and(|d| at.as_utc() < now.as_utc() - Duration::days(d.into()))
                    || ahead.is_some_and(|d| at.as_utc() > now.as_utc() + Duration::days(d.into()))
                {
                    continue;
                }
                LocalDate::new(at.as_utc().date_naive())
            }
        };
        let id = event.id;
        let v = json!({"calendar_item_id":format!("oe:{id}"),"source_type":"ordinary_event","source_id":id,"contract_id":null,"title":event.title,"subtitle":event.description,"occurrence_kind":null,"visual_kind":visual_kind_for_event(event.event_kind),"time":time,"timezone_id":zone,"action_state":ViewActionState::from(event.action_state),"deep_link":format!("/events/{id}"),"is_overdue":at<now});
        items.push((day, Some(at), id.to_string(), 0, v));
    }
    for row in records? {
        let r = match row {
            Ok(r) => r,
            Err(id) => {
                issues.push(json!({"id":id,"code":"invalid_contract"}));
                continue;
            }
        };
        let today = r.terms().local_date(now);
        let zone = match window {
            Window::Calendar { zone, .. } => zone,
            _ => r.terms().zone,
        };
        let result = match window {
            Window::Calendar { from, until, .. } => occurrences(&r, from, until, zone),
            Window::Upcoming(days) => {
                shift(today, days.into()).and_then(|end| occurrences(&r, today, end, zone))
            }
            Window::Pending { behind, ahead, .. } => {
                let Some(date) = r.state().planned() else {
                    continue;
                };
                let diff = (date.as_naive() - today.as_naive()).num_days();
                if behind.is_some_and(|d| diff < -i64::from(d))
                    || ahead.is_some_and(|d| diff > i64::from(d))
                {
                    continue;
                }
                Ok(vec![Occurrence {
                    kind: Kind::CancellationScheduled,
                    time: Time::Date { date },
                    charge: None,
                    basis: None,
                }])
            }
        };
        let Ok(rows) = result else {
            issues.push(json!({"id":r.id(),"code":"invalid_contract"}));
            continue;
        };
        for o in rows {
            if matches!(window, Window::Upcoming(_)) && o.time.instant().is_some_and(|t| t < now) {
                continue;
            }
            items.push((
                match (window, o.time.instant()) {
                    (Window::Upcoming(_), Some(at)) => LocalDate::new(at.as_utc().date_naive()),
                    _ => o.time.date(zone),
                },
                o.time.instant(),
                r.id().to_string(),
                o.kind as u8,
                item(&r, o, today),
            ));
        }
    }
    items.sort_by(|a, b| (&a.0, &a.1, &a.2, a.3).cmp(&(&b.0, &b.1, &b.2, b.3)));
    Ok(json!({"items":items.into_iter().map(|(_,_,_,_,v)|v).collect::<Vec<_>>(),"issues":issues}))
}
