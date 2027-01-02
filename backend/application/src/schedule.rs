use chrono::Duration;
use cylenclar_domain::{billing::*, subscription::*, OccurrenceKind as Kind, *};
use serde::Serialize;

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Time {
    Date {
        date: LocalDate,
    },
    #[serde(rename = "date")]
    EndOfDay {
        date: LocalDate,
        utc_at: UtcDateTime,
    },
    Instant {
        utc_at: UtcDateTime,
        zone: TimezoneId,
    },
}
impl Time {
    pub fn date(self, zone: TimezoneId) -> LocalDate {
        match self {
            Self::Date { date } | Self::EndOfDay { date, .. } => date,
            Self::Instant { utc_at, .. } => local(utc_at, zone),
        }
    }
    pub fn instant(self) -> Option<UtcDateTime> {
        match self {
            Self::Instant { utc_at, .. } | Self::EndOfDay { utc_at, .. } => Some(utc_at),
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
    rows.extend(deadlines(record, from, until, zone)?);
    rows.sort_by_key(|row| (row.time.date(zone), row.time.instant(), row.kind as u8));
    rows.dedup_by_key(|row| (row.kind, row.time.date(zone), row.time.instant()));
    Ok(rows)
}

pub fn deadlines(
    record: &ContractRecord,
    from: LocalDate,
    until: LocalDate,
    zone: TimezoneId,
) -> Result<Vec<Occurrence>, Invalid> {
    if record.state().cancellation().is_some() {
        return Ok(Vec::new());
    }
    let t = record.terms();
    let mut rows = Vec::new();
    let mut push = |utc_at, basis, end_on: Option<LocalDate>| {
        let time = match end_on {
            Some(date) => Time::EndOfDay { date, utc_at },
            None => Time::Instant {
                utc_at,
                zone: t.zone,
            },
        };
        if (from..until).contains(&time.date(zone)) {
            rows.push(Occurrence {
                kind: Kind::CancellationDeadline,
                time,
                charge: None,
                basis,
            });
        }
    };
    if let Some(at) = t.absolute()? {
        push(at, None, None);
    }
    if let Some(at) = t.trial_deadline()? {
        let last = t.trial.map(|trial| trial.last_day);
        push(at, last, last.filter(|_| t.trial_deadline_is_day_end()));
    }
    if let Some(rule) = t.renewal_deadline() {
        // An inclusive last day belongs to the preceding calendar page at a month boundary.
        let day_end = rule.boundary == Boundary::EndOfDay;
        let bound = |date| {
            if day_end {
                midnight(tomorrow(date)?, t.zone)
            } else {
                midnight(date, zone)
            }
        };
        for d in record
            .forecast()?
            .deadlines(rule, t.zone, bound(from)?, bound(until)?)?
        {
            let last = if day_end {
                Some(shift(d.renewal, -i64::from(rule.days_before))?)
            } else {
                None
            };
            push(d.at, Some(d.renewal), last);
        }
    }
    Ok(rows)
}
