use crate::{
    labels::*,
    schedule::{midnight, occurrences, shift, Occurrence, Time},
    ApplicationError as App, ContractRecordReader, EventReader, PendingItemStatusFilter,
    ViewActionState,
};
use chrono::Duration;
use cylenclar_domain::{subscription::*, OccurrenceKind as Kind, *};
use serde_json::{json, Value};
pub fn range(from: LocalDate, until: LocalDate) -> Result<(), App> {
    if !(1..=366).contains(&(until.as_naive() - from.as_naive()).num_days()) {
        return Err(App::invalid_input("range must be 1..366 days"));
    }
    Ok(())
}
fn item(record: &ContractRecord, row: Occurrence, today: LocalDate) -> Value {
    let zone = record.terms().zone;
    let rule = record
        .terms()
        .renewal_deadline()
        .filter(|_| row.kind == Kind::Renewal);
    let renewal_deadline = rule
        .and_then(|rule| rule.related(row.time.date(zone), zone).ok().flatten())
        .map(|d| d.at);
    let renewal_day_end = rule.is_some_and(|r| r.boundary == billing::Boundary::EndOfDay);
    let id = record.id();
    let key = format!(
        "contract:{id}:{:?}:{}:{:?}",
        row.kind,
        row.time.date(zone),
        row.time.instant()
    );
    json!({
        "calendar_item_id": key, "source_type": "contract_occurrence", "source_id": key,
        "contract_id": id, "title": record.title(), "subtitle": null,
        "occurrence_kind": row.kind, "visual_kind": visual_kind_for_occurrence(row.kind),
        "time": row.time, "timezone_id": zone, "deep_link": format!("/contracts/{id}"),
        "source": row.charge.map(|c| c.source), "price": row.charge.and_then(|c| c.price),
        "is_overdue": row.kind == Kind::CancellationScheduled && row.time.date(zone) < today,
        "basis": row.basis, "renewal_deadline": renewal_deadline, "renewal_day_end": renewal_day_end,
    })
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
    // A scheduled instant still belongs to the window at equality. The browser
    // can first observe its removal or overdue status one millisecond later.
    let after = |at: UtcDateTime| UtcDateTime::new(at.as_utc() + Duration::milliseconds(1));
    let mut next_window_at: Option<UtcDateTime> = None;
    let mut consider = |at: UtcDateTime| {
        if at > now && next_window_at.is_none_or(|next| at < next) {
            next_window_at = Some(at);
        }
    };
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
                let enters = UtcDateTime::new(at.as_utc() - Duration::days(days.into()));
                consider(enters);
                if at < now || enters > now {
                    continue;
                }
                LocalDate::new(at.as_utc().date_naive())
            }
            Window::Pending {
                status,
                behind,
                ahead,
            } => {
                if status == PendingItemStatusFilter::Pending && !event.action_state.is_pending() {
                    continue;
                }
                if let Some(days) = ahead {
                    let enters = UtcDateTime::new(at.as_utc() - Duration::days(days.into()));
                    consider(enters);
                    if enters > now {
                        continue;
                    }
                }
                if let Some(days) = behind {
                    let exits = UtcDateTime::new(at.as_utc() + Duration::days(days.into()));
                    consider(after(exits));
                    if exits < now {
                        continue;
                    }
                }
                LocalDate::new(at.as_utc().date_naive())
            }
        };
        if !matches!(window, Window::Calendar { .. }) {
            consider(after(at));
        }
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
        let next_day = || {
            shift(today, 1)
                .and_then(|day| midnight(day, zone))
                .map_err(|_| App::Corrupt)
        };
        let result = match window {
            Window::Calendar { from, until, .. } => occurrences(&r, from, until, zone),
            Window::Upcoming(days) => {
                consider(next_day()?);
                shift(today, days.into()).and_then(|end| occurrences(&r, today, end, zone))
            }
            Window::Pending { behind, ahead, .. } => {
                let Some(date) = r.state().planned() else {
                    continue;
                };
                consider(next_day()?);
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
            if let (Window::Upcoming(_), Some(at)) = (window, o.time.instant()) {
                if at < now {
                    continue;
                }
                consider(after(at));
            }
            items.push((
                match (window, o.time) {
                    (Window::Upcoming(_), Time::Instant { utc_at, .. }) => {
                        LocalDate::new(utc_at.as_utc().date_naive())
                    }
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
    let mut data =
        json!({"items":items.into_iter().map(|(_,_,_,_,v)|v).collect::<Vec<_>>(),"issues":issues});
    if !matches!(window, Window::Calendar { .. }) {
        data["next_window_at"] = json!(next_window_at);
    }
    Ok(data)
}
