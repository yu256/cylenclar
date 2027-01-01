use crate::ApplicationError as Err;
use cylenclar_domain::{billing::*, subscription::*, *};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};
use std::num::NonZeroU32;

type Result<T> = std::result::Result<T, Err>;
pub fn field(path: impl Into<String>, code: &'static str) -> Err {
    Err::Validation {
        path: path.into(),
        code,
    }
}
pub fn invalid(prefix: &str, e: Invalid) -> Err {
    match e {
        Invalid::Transition | Invalid::Conflict => Err::Conflict,
        Invalid::Field(name, code) => field(format!("{prefix}.{name}"), code),
    }
}
pub fn parse<T: DeserializeOwned>(value: &Value, base: &str) -> Result<T> {
    serde_path_to_error::deserialize(value).map_err(|e| {
        let mut path = base.to_owned();
        let suffix = e.path().to_string();
        if !suffix.is_empty() && suffix != "." {
            path.push('.');
            path.push_str(&suffix);
        }
        let message = e.inner().to_string();
        if let Some(missing) = message
            .strip_prefix("missing field `")
            .and_then(|s| s.split('`').next())
        {
            path.push('.');
            path.push_str(missing);
        }
        let code = if path.ends_with(".amount") {
            "invalid_amount"
        } else if path.ends_with(".cycles") || path.ends_with(".every") {
            "positive_integer"
        } else {
            "invalid_value"
        };
        field(path, code)
    })
}
#[derive(Serialize, Deserialize, Clone, Copy)]
#[serde(untagged)]
pub enum Day {
    Number(u8),
    End(End),
}
#[derive(Serialize, Deserialize, Clone, Copy)]
pub enum End {
    #[serde(rename = "end")]
    End,
}
#[derive(Serialize, Deserialize, Clone, Copy)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Period {
    Days {
        every: NonZeroU32,
    },
    Weeks {
        every: NonZeroU32,
    },
    Months {
        every: NonZeroU32,
        day: Day,
    },
    Years {
        every: NonZeroU32,
        month: Month,
        day: u8,
    },
}
impl From<Cadence> for Period {
    fn from(value: Cadence) -> Self {
        match value {
            Cadence::Days(every) => Self::Days { every },
            Cadence::Weeks(every) => Self::Weeks { every },
            Cadence::Months { every, day } => Self::Months {
                every,
                day: match day {
                    MonthlyDay::End => Day::End(End::End),
                    MonthlyDay::On(d) => Day::Number(d.number()),
                },
            },
            Cadence::Years { every, month, day } => Self::Years {
                every,
                month,
                day: day.number(),
            },
        }
    }
}
impl Period {
    pub fn schedule(self, on: LocalDate, path: &str) -> Result<Schedule> {
        let day_of_month =
            |n| DayOfMonth::new(n).map_err(|_| field(format!("{path}.day"), "invalid_day"));
        let cadence = match self {
            Self::Days { every } => Cadence::Days(every),
            Self::Weeks { every } => Cadence::Weeks(every),
            Self::Months { every, day } => Cadence::Months {
                every,
                day: match day {
                    Day::Number(n) => MonthlyDay::On(day_of_month(n)?),
                    Day::End(_) => MonthlyDay::End,
                },
            },
            Self::Years { every, month, day } => Cadence::Years {
                every,
                month,
                day: day_of_month(day)?,
            },
        };
        Schedule::new(on, cadence).map_err(|_| {
            let part = match cadence {
                Cadence::Years { month, .. } if Month::from(on) != month => "month",
                _ => "day",
            };
            field(format!("{path}.{part}"), "invalid_anchor")
        })
    }
}
#[derive(Serialize, Deserialize, Clone, Copy)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Origin {
    First { on: LocalDate },
    KnownCharge { on: LocalDate },
}
#[derive(Serialize, Deserialize, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub struct Following {
    #[serde(skip_serializing_if = "Option::is_none")]
    first: Option<LocalDate>,
    cadence: Period,
}
#[derive(Serialize, Deserialize, Clone, Copy)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum BillingInput {
    Unspecified,
    Once {
        on: LocalDate,
    },
    Recurring {
        origin: Origin,
        following: Following,
    },
}
impl From<Billing> for BillingInput {
    fn from(value: Billing) -> Self {
        match value {
            Billing::Once(on) => Self::Once { on },
            Billing::Unspecified => Self::Unspecified,
            Billing::Recurring { origin, following } => Self::Recurring {
                origin: match origin {
                    ChargeOrigin::First(on) => Origin::First { on },
                    ChargeOrigin::KnownCharge(on) => Origin::KnownCharge { on },
                },
                following: Following {
                    first: Some(following.first()),
                    cadence: following.cadence().into(),
                },
            },
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    New,
    Edit,
    Stored,
}
impl BillingInput {
    pub fn build(self, purpose: Purpose, path: &str) -> Result<Billing> {
        match self {
            Self::Once { on } => Ok(Billing::Once(on)),
            Self::Unspecified => Ok(Billing::Unspecified),
            Self::Recurring { origin, following } => {
                let origin = match origin {
                    Origin::First { on } => ChargeOrigin::First(on),
                    Origin::KnownCharge { on } => ChargeOrigin::KnownCharge(on),
                };
                let cadence = format!("{path}.following.cadence");
                let next = || {
                    following
                        .cadence
                        .schedule(origin.date(), &cadence)?
                        .next()
                        .map_err(|_| field(format!("{cadence}.every"), "date_out_of_range"))
                };
                let rule = match following.first {
                    None if purpose == Purpose::Stored => {
                        return Err(field(format!("{path}.following.first"), "missing"))
                    }
                    None => next()?,
                    Some(day) => {
                        if day <= origin.date()
                            || (purpose == Purpose::New
                                && matches!(origin, ChargeOrigin::KnownCharge(_))
                                && next()?.first() != day)
                        {
                            return Err(field(
                                format!("{path}.following.first"),
                                "invalid_following",
                            ));
                        }
                        following.cadence.schedule(day, &cadence)?
                    }
                };
                Ok(Billing::Recurring {
                    origin,
                    following: rule,
                })
            }
        }
    }
}
#[derive(Serialize, Deserialize, Clone, Copy)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum RenewalInput {
    None,
    WithBilling,
    Independent { first: LocalDate, cadence: Period },
}
impl RenewalInput {
    pub fn build(self, path: &str) -> Result<Renewal> {
        Ok(match self {
            Self::None => Renewal::None,
            Self::WithBilling => Renewal::WithBilling,
            Self::Independent { first, cadence } => {
                Renewal::Independent(cadence.schedule(first, &format!("{path}.cadence"))?)
            }
        })
    }
}
impl From<Renewal> for RenewalInput {
    fn from(value: Renewal) -> Self {
        match value {
            Renewal::None => Self::None,
            Renewal::WithBilling => Self::WithBilling,
            Renewal::Independent(s) => Self::Independent {
                first: s.first(),
                cadence: s.cadence().into(),
            },
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum DeadlineInput {
    Absolute {
        at: LocalDateTime,
    },
    BeforeRenewal {
        days: u32,
        time: Option<chrono::NaiveTime>,
        target_month: Option<Month>,
    },
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TermsInput {
    zone: TimezoneId,
    start: Option<LocalDate>,
    service_end: Option<LocalDate>,
    trial: Option<Trial>,
    billing: BillingInput,
    renewal: RenewalInput,
    pricing: Option<PricingSchedule>,
    deadline: Option<DeadlineInput>,
}
impl From<&Terms> for TermsInput {
    fn from(t: &Terms) -> Self {
        Self {
            zone: t.zone,
            start: t.start,
            service_end: t.service_end,
            trial: t.trial,
            billing: t.plan.billing().into(),
            renewal: t.plan.renewal().into(),
            pricing: t.plan.pricing().cloned(),
            deadline: t.deadline.map(|d| match d {
                DeadlineRule::Absolute(at) => DeadlineInput::Absolute { at },
                DeadlineRule::Renewal(rule) => DeadlineInput::BeforeRenewal {
                    days: rule.days_before,
                    time: match rule.boundary {
                        Boundary::At(time) => Some(time),
                        Boundary::EndOfDay => None,
                    },
                    target_month: rule.target_month,
                },
            }),
        }
    }
}
impl TermsInput {
    pub fn for_editor(t: &Terms) -> Self {
        let mut input = Self::from(t);
        // Storage always keeps the concrete date. Only a gap off the normal cadence
        // needs an explicit date when the user corrects the interval.
        if let Billing::Recurring { origin, following } = t.plan.billing() {
            if Schedule::new(origin.date(), following.cadence()).and_then(Schedule::next)
                == Ok(following)
            {
                if let BillingInput::Recurring { following, .. } = &mut input.billing {
                    following.first = None;
                }
            }
        }
        input
    }
}

pub fn terms(v: &Value, purpose: Purpose, path: &str) -> Result<Terms> {
    validate_cadences(v, path)?;
    build_terms(parse(v, path)?, purpose, path)
}

// Internally tagged enums lose the nested path when serde buffers their payload.
pub fn validate_cadences(v: &Value, path: &str) -> Result<()> {
    for section in ["billing.following.cadence", "renewal.cadence", "cadence"] {
        let cadence = v.pointer(&format!("/{}", section.replace('.', "/")));
        if let Some(c) = cadence {
            parse::<NonZeroU32>(&c["every"], &format!("{path}.{section}.every"))?;
        }
    }
    Ok(())
}
pub fn correct_terms(old: &Terms, changes: &serde_json::Map<String, Value>) -> Result<Terms> {
    let mut input = TermsInput::from(old);
    for (key, v) in changes {
        let path = format!("command.changes.{key}");
        match key.as_str() {
            "title" | "notes" | "regular" | "settlement" => {}
            "zone" => input.zone = parse(v, &path)?,
            "start" => input.start = parse(v, &path)?,
            "service_end" => input.service_end = parse(v, &path)?,
            "trial" => input.trial = parse(v, &path)?,
            "billing" => input.billing = parse(v, &path)?,
            "renewal" => input.renewal = parse(v, &path)?,
            "pricing" => input.pricing = parse(v, &path)?,
            "deadline" => input.deadline = parse(v, &path)?,
            _ => return Err(field(path, "unknown_field")),
        }
    }
    build_terms(input, Purpose::Edit, "command.changes")
}
fn build_terms(input: TermsInput, purpose: Purpose, path: &str) -> Result<Terms> {
    let billing = input.billing.build(purpose, &format!("{path}.billing"))?;
    let renewal = input.renewal.build(&format!("{path}.renewal"))?;
    let plan = Plan::new(billing, input.pricing, renewal).map_err(|e| invalid(path, e.into()))?;
    let deadline = input.deadline.map(|d| match d {
        DeadlineInput::Absolute { at } => DeadlineRule::Absolute(at),
        DeadlineInput::BeforeRenewal {
            days,
            time,
            target_month,
        } => DeadlineRule::Renewal(RenewalDeadline {
            days_before: days,
            boundary: time.map_or(Boundary::EndOfDay, Boundary::At),
            target_month,
        }),
    });
    Ok(Terms {
        zone: input.zone,
        start: input.start,
        service_end: input.service_end,
        trial: input.trial,
        plan,
        deadline,
    })
}
pub fn regular(v: &Value) -> Result<RegularEnd> {
    match v["kind"].as_str() {
        Some("unknown") => Ok(RegularEnd::Unknown),
        Some("none") => Ok(RegularEnd::None),
        Some("until_service_end") => Ok(RegularEnd::UntilServiceEnd),
        Some("through") => Ok(RegularEnd::Through(parse(&v["on"], "command.regular.on")?)),
        _ => Err(field("command.regular", "invalid_end")),
    }
}
pub fn cancellation(c: Cancellation) -> Value {
    let regular = match c.regular {
        RegularEnd::Unknown => json!({"kind":"unknown"}),
        RegularEnd::None => json!({"kind":"none"}),
        RegularEnd::UntilServiceEnd => json!({"kind":"until_service_end"}),
        RegularEnd::Through(on) => json!({"kind":"through","on":on}),
    };
    json!({"recorded_on":c.recorded_on,"last_service_day":c.last_service_day,"regular":regular,"settlement":c.settlement})
}
pub fn restore_cancellation(v: &Value) -> Result<Cancellation> {
    Ok(Cancellation {
        recorded_on: parse(&v["recorded_on"], "recorded_on")?,
        last_service_day: parse(&v["last_service_day"], "last_service_day")?,
        regular: regular(&v["regular"])?,
        settlement: parse(
            v.get("settlement")
                .ok_or_else(|| field("settlement", "missing"))?,
            "settlement",
        )?,
    })
}

pub fn schedule_json(t: &Terms) -> Value {
    let terms = json!(TermsInput::from(t));
    json!({"billing":terms["billing"],"renewal":terms["renewal"],"deadline":terms["deadline"],"trial_deadline":terms["trial"]["deadline"]})
}
