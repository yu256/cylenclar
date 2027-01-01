use chrono::Duration;
use cylenclar_domain::{billing::*, subscription::*, OccurrenceKind as Kind, *};
use serde::Serialize;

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
    pub fn instant(self) -> Option<UtcDateTime> {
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
    rows.extend(deadlines(record, lower, upper)?);
    rows.sort_by_key(|row| (row.time.date(zone), row.time.instant(), row.kind as u8));
    rows.dedup_by_key(|row| (row.kind, row.time.date(zone), row.time.instant()));
    Ok(rows)
}

pub fn deadlines(
    record: &ContractRecord,
    lower: UtcDateTime,
    upper: UtcDateTime,
) -> Result<Vec<Occurrence>, Invalid> {
    let t = record.terms();
    let f = record.forecast()?;
    let mut rows = Vec::new();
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
    Ok(rows)
}
