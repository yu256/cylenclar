use crate::{
    billing::*, ContractId, ContractTermsId, LocalDate, LocalDateTime, PricingSchedule,
    SanitizedText, TimezoneId, Title, TrialEndOffset, UserId, UtcDateTime,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum TrialDeadline {
    Absolute { at: LocalDateTime },
    BeforeEnd { hours: u32 },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trial {
    pub last_day: LocalDate,
    pub deadline: Option<TrialDeadline>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeadlineRule {
    Absolute(LocalDateTime),
    Renewal(RenewalDeadline),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Terms {
    pub zone: TimezoneId,
    pub start: Option<LocalDate>,
    pub service_end: Option<LocalDate>,
    pub trial: Option<Trial>,
    pub plan: Plan,
    pub deadline: Option<DeadlineRule>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Open {
        mode: Mode,
        cancel_on: Option<LocalDate>,
    },
    Cancelled {
        previous: Mode,
        record: Cancellation,
    },
}
impl State {
    pub fn mode(self) -> Mode {
        match self {
            Self::Open { mode, .. } => mode,
            Self::Cancelled { previous, .. } => previous,
        }
    }
    pub fn cancellation(self) -> Option<Cancellation> {
        match self {
            Self::Open { .. } => None,
            Self::Cancelled { record, .. } => Some(record),
        }
    }
    pub fn planned(self) -> Option<LocalDate> {
        match self {
            Self::Open { cancel_on, .. } => cancel_on,
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractRecord {
    id: ContractId,
    owner: UserId,
    terms_id: ContractTermsId,
    version: u32,
    write_id: Option<uuid::Uuid>,
    created: UtcDateTime,
    updated: UtcDateTime,
    title: Title,
    notes: Option<SanitizedText>,
    terms: Terms,
    state: State,
    recurring_notice_enabled: bool,
}
#[derive(Debug, Clone)]
pub struct Stored {
    pub id: ContractId,
    pub owner: UserId,
    pub terms_id: ContractTermsId,
    pub version: u32,
    pub write_id: Option<uuid::Uuid>,
    pub created: UtcDateTime,
    pub updated: UtcDateTime,
    pub title: Title,
    pub notes: Option<SanitizedText>,
    pub terms: Terms,
    pub state: State,
    pub recurring_notice_enabled: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Invalid {
    Transition,
    Conflict,
    Field(&'static str, &'static str),
}
impl From<Error> for Invalid {
    fn from(e: Error) -> Self {
        match e {
            Error::InvalidFinalCharge => Self::Field("regular", "invalid_final_charge"),
            Error::InvalidSettlement => Self::Field("settlement.on", "invalid_settlement"),
            Error::RetainedPriceChanged => {
                Self::Field("confirmed_pricing", "retained_price_changed")
            }
            Error::InvalidReplacement => Self::Field("replaces_on", "invalid_replacement"),
            Error::InvalidTargetMonth => Self::Field("deadline.target_month", "invalid_month"),
            Error::MissingRecurringBilling => Self::Field("renewal", "invalid_renewal"),
            Error::LimitedWithoutRecurrence => {
                Self::Field("pricing.limited", "requires_recurrence")
            }
            Error::AmountOverflow => Self::Field("pricing", "amount_overflow"),
            _ => Self::Field("billing", "date_out_of_range"),
        }
    }
}
pub enum Change {
    Edit {
        title: Title,
        notes: Option<SanitizedText>,
        terms: Terms,
        remaining: Option<(RegularEnd, Option<Settlement>)>,
    },
    Plan(Option<LocalDate>),
    Pause {
        keep_today: Option<bool>,
    },
    UndoPause,
    Resume {
        billing: Billing,
        pricing: Option<PricingSchedule>,
        renewal: Option<Renewal>,
    },
    Schedule {
        replaces_on: LocalDate,
        new: Schedule,
        pricing: Option<PricingSchedule>,
    },
    Cancel {
        last: Option<LocalDate>,
        regular: RegularEnd,
        settlement: Option<Settlement>,
    },
    Correct {
        last: Option<LocalDate>,
        regular: RegularEnd,
        settlement: Option<Settlement>,
    },
    Clear {
        remove_settlement: bool,
    },
}

impl Terms {
    pub fn local_date(&self, now: UtcDateTime) -> LocalDate {
        LocalDate::new(LocalDateTime::from_utc(now, &self.zone).as_naive().date())
    }
    pub fn trial_deadline_is_day_end(&self) -> bool {
        matches!(
            self.trial.and_then(|trial| trial.deadline),
            Some(TrialDeadline::BeforeEnd { hours: 0 })
        )
    }
    pub fn trial_deadline(&self) -> Result<Option<UtcDateTime>, Invalid> {
        let Some(Trial {
            last_day,
            deadline: Some(deadline),
        }) = self.trial
        else {
            return Ok(None);
        };
        let bad = Invalid::Field("trial.deadline", "invalid_time");
        let at = match deadline {
            TrialDeadline::Absolute { at } => at.to_utc(&self.zone).map_err(|_| bad)?,
            TrialDeadline::BeforeEnd { hours } => {
                let at = TrialEndOffset::new(hours)
                    .and_then(|offset| offset.deadline_for(last_day))
                    .map_err(|_| bad)?;
                calculated_time(at, self.zone)?
            }
        };
        Ok(Some(at))
    }
    pub fn absolute(&self) -> Result<Option<UtcDateTime>, Invalid> {
        match self.deadline {
            Some(DeadlineRule::Absolute(at)) => {
                Ok(Some(at.to_utc(&self.zone).map_err(|_| {
                    Invalid::Field("deadline.at", "invalid_time")
                })?))
            }
            _ => Ok(None),
        }
    }
    pub fn renewal_deadline(&self) -> Option<RenewalDeadline> {
        if let Some(DeadlineRule::Renewal(rule)) = self.deadline {
            Some(rule)
        } else {
            None
        }
    }
    fn validate(&self, state: State, now: UtcDateTime) -> Result<(), Invalid> {
        if let Some(start) = self.start {
            if self.service_end.is_some_and(|day| day < start) {
                return Err(Invalid::Field("service_end", "before_start"));
            }
            if self.trial.is_some_and(|t| t.last_day < start) {
                return Err(Invalid::Field("trial.last_day", "before_start"));
            }
        }
        if let Billing::Recurring { following, .. } = self.plan.billing() {
            following.next().map_err(|_| {
                Invalid::Field("billing.following.cadence.every", "date_out_of_range")
            })?;
        }
        if let Renewal::Independent(rule) = self.plan.renewal() {
            rule.next()
                .map_err(|_| Invalid::Field("renewal.cadence.every", "date_out_of_range"))?;
        }
        self.trial_deadline()?;
        self.absolute()?;
        let forecast = self
            .plan
            .forecast(self.service_end, state.mode(), state.cancellation())?;
        if let Some(rule) = self.renewal_deadline() {
            if self.plan.renewal() == Renewal::None {
                return Err(Invalid::Field("deadline", "requires_renewal"));
            }
            forecast.next_deadline(rule, self.zone, now)?;
        }
        let today = self.local_date(now);
        forecast.next_price_change(today)?;
        forecast.remaining(today)?;
        forecast.next_charge(today)?;
        forecast.next_renewal(today)?;
        Ok(())
    }
}

impl ContractRecord {
    pub fn restore(s: Stored) -> Result<Self, Invalid> {
        if s.version == 0 {
            return Err(Invalid::Field("version", "invalid_version"));
        }
        s.terms.validate(s.state, s.updated)?;
        Ok(Self {
            id: s.id,
            owner: s.owner,
            terms_id: s.terms_id,
            created: s.created,
            updated: s.updated,
            version: s.version,
            write_id: s.write_id,
            title: s.title,
            notes: s.notes,
            terms: s.terms,
            state: s.state,
            recurring_notice_enabled: s.recurring_notice_enabled,
        })
    }
    pub fn create(
        id: ContractId,
        owner: UserId,
        title: Title,
        notes: Option<SanitizedText>,
        terms: Terms,
        now: UtcDateTime,
    ) -> Result<Self, Invalid> {
        Self::restore(Stored {
            id,
            owner,
            terms_id: ContractTermsId::new(),
            version: 1,
            write_id: None,
            created: now,
            updated: now,
            title,
            notes,
            terms,
            state: State::Open {
                mode: Mode::Active,
                cancel_on: None,
            },
            recurring_notice_enabled: true,
        })
    }
    pub fn id(&self) -> ContractId {
        self.id
    }
    pub fn owner(&self) -> UserId {
        self.owner
    }
    pub fn terms_id(&self) -> ContractTermsId {
        self.terms_id
    }
    pub fn write_id(&self) -> Option<uuid::Uuid> {
        self.write_id
    }
    pub fn with_write_id(mut self, id: Option<uuid::Uuid>) -> Self {
        self.write_id = id;
        self
    }
    pub fn version(&self) -> u32 {
        self.version
    }
    pub fn created(&self) -> UtcDateTime {
        self.created
    }
    pub fn updated(&self) -> UtcDateTime {
        self.updated
    }
    pub fn title(&self) -> &Title {
        &self.title
    }
    pub fn notes(&self) -> Option<&SanitizedText> {
        self.notes.as_ref()
    }
    pub fn terms(&self) -> &Terms {
        &self.terms
    }
    pub fn state(&self) -> State {
        self.state
    }
    pub fn recurring_notice_enabled(&self) -> bool {
        self.recurring_notice_enabled
    }
    pub fn forecast(&self) -> Result<Forecast<'_>, Invalid> {
        Ok(self.terms.plan.forecast(
            self.terms.service_end,
            self.state.mode(),
            self.state.cancellation(),
        )?)
    }
    pub fn service_end(&self) -> Option<LocalDate> {
        self.state
            .cancellation()
            .and_then(|c| c.last_service_day)
            .or(self.terms.service_end)
    }
    // Paused cycles do not consume a discount. A retained charge today has
    // already consumed its cycle because the pause begins tomorrow.
    pub fn suggested_pricing(&self, today: LocalDate) -> Result<Option<PricingSchedule>, Invalid> {
        let from = match self.state.mode() {
            Mode::Paused { since } => since,
            Mode::Active => today,
        };
        let plan = &self.terms.plan;
        Ok(plan.remaining_pricing(plan.cycle_from(from)?)?)
    }

    pub fn restored_renewal(&self, today: LocalDate) -> Result<Option<LocalDate>, Invalid> {
        if !matches!(
            self.state,
            State::Cancelled {
                previous: Mode::Active,
                ..
            }
        ) || self.service_end().is_some_and(|end| end < today)
        {
            return Ok(None);
        }
        Ok(self
            .terms
            .plan
            .forecast(self.terms.service_end, Mode::Active, None)?
            .next_renewal(today)?)
    }

    pub fn before_settlement(
        &self,
        plan: &Plan,
        day: LocalDate,
        today: LocalDate,
    ) -> Result<RegularEnd, Invalid> {
        let first = self.state.cancellation().map_or(today, |c| c.recorded_on);
        let index = plan.cycle_from(day)?;
        if day < first || plan.charge(index)?.map(|c| c.on) != Some(day) {
            return Err(Error::InvalidFinalCharge.into());
        }
        if index == plan.cycle_from(first)? {
            return Ok(RegularEnd::None);
        }
        Ok(RegularEnd::Through(
            plan.charge(index - 1)?.ok_or(Error::InvalidFinalCharge)?.on,
        ))
    }

    pub fn change(&self, change: Change, now: UtcDateTime) -> Result<Self, Invalid> {
        use State::*;
        let today = self.terms.local_date(now);
        let mut candidate = self.clone();
        let plan = &self.terms.plan;
        candidate.state = match (change, self.state) {
            (
                Change::Edit {
                    title,
                    notes,
                    terms,
                    remaining,
                },
                mut state,
            ) => {
                candidate.title = title;
                candidate.notes = notes;
                candidate.terms = terms;
                if let Some((regular, settlement)) = remaining {
                    let Cancelled { ref mut record, .. } = state else {
                        return Err(Invalid::Transition);
                    };
                    record.regular = regular;
                    record.settlement = settlement;
                }
                state
            }
            (Change::Plan(cancel_on), Open { mode, .. }) => Open { mode, cancel_on },
            (
                Change::Pause { keep_today },
                Open {
                    mode: Mode::Active,
                    cancel_on,
                },
            ) => {
                let due = matches!(self.forecast()?.next_charge(today)?,NextCharge::Scheduled(c) if c.on==today);
                if due != keep_today.is_some() {
                    return Err(Invalid::Field("keep_today", "confirm_today"));
                }
                let since = if keep_today == Some(true) {
                    tomorrow(today)?
                } else {
                    today
                };
                Open {
                    mode: Mode::Paused { since },
                    cancel_on,
                }
            }
            (
                Change::UndoPause,
                Open {
                    mode: Mode::Paused { .. },
                    cancel_on,
                },
            ) => Open {
                mode: Mode::Active,
                cancel_on,
            },
            (
                Change::Resume {
                    billing,
                    pricing,
                    renewal,
                },
                Open {
                    mode: Mode::Paused { since },
                    cancel_on,
                },
            ) => {
                let keep = since > today
                    && matches!(self.forecast()?.next_charge(today)?,NextCharge::Scheduled(c) if c.on==today);
                // Confirmed prices start at resumption. The existing schedule still includes a retained charge today.
                let mut prices = pricing;
                let billing = match billing {
                    Billing::Recurring {
                        origin: ChargeOrigin::KnownCharge(on),
                        following,
                    } if on >= today => {
                        if keep {
                            let retained = plan
                                .charge(plan.cycle_from(today)?)?
                                .ok_or(Invalid::Transition)?;
                            if on <= today {
                                return Err(Invalid::Field("billing", "invalid_resume"));
                            }
                            if let Some(p) = &mut prices {
                                let price = retained.price.ok_or(Error::RetainedPriceChanged)?;
                                p.limited.insert(
                                    0,
                                    crate::LimitedPrice {
                                        price,
                                        cycles: crate::BillingCycleCount::new(1)
                                            .map_err(|_| Error::Date)?,
                                    },
                                );
                            }
                            let origin = if retained.source == Source::First {
                                ChargeOrigin::First(today)
                            } else {
                                ChargeOrigin::KnownCharge(today)
                            };
                            Billing::Recurring {
                                origin,
                                following: Schedule::new(on, following.cadence())?,
                            }
                        } else {
                            billing
                        }
                    }
                    Billing::Unspecified if !keep && plan.billing() == Billing::Unspecified => {
                        billing
                    }
                    Billing::Once(on) if !keep && on >= today => billing,
                    _ => return Err(Invalid::Field("billing", "invalid_resume")),
                };
                let prices = match prices {
                    Some(prices) => Some(prices),
                    None if keep => plan.remaining_pricing(plan.cycle_from(today)?)?,
                    None => self.suggested_pricing(today)?,
                };
                candidate.terms.plan =
                    Plan::new(billing, prices, renewal.unwrap_or(plan.renewal()))?;
                Open {
                    mode: Mode::Active,
                    cancel_on,
                }
            }
            (
                Change::Schedule {
                    replaces_on,
                    new,
                    pricing,
                },
                state @ Open {
                    mode: Mode::Active, ..
                },
            ) => {
                if self.terms.service_end.is_some_and(|end| replaces_on > end) {
                    return Err(Error::InvalidReplacement.into());
                }
                candidate.terms.plan = plan.change_schedule(today, replaces_on, new, pricing)?;
                state
            }
            (
                Change::Cancel {
                    last,
                    regular,
                    settlement,
                },
                Open { mode, .. },
            ) => Cancelled {
                previous: mode,
                record: Cancellation {
                    recorded_on: today,
                    last_service_day: last,
                    regular,
                    settlement,
                },
            },
            (
                Change::Correct {
                    last,
                    regular,
                    settlement,
                },
                Cancelled { previous, record },
            ) => Cancelled {
                previous,
                record: Cancellation {
                    recorded_on: record.recorded_on,
                    last_service_day: last,
                    regular,
                    settlement,
                },
            },
            (Change::Clear { remove_settlement }, Cancelled { previous, record }) => {
                if record.settlement.is_some() && !remove_settlement {
                    return Err(Invalid::Field("remove_settlement", "confirmation_required"));
                }
                Open {
                    mode: previous,
                    cancel_on: None,
                }
            }
            _ => return Err(Invalid::Transition),
        };
        candidate.terms.validate(candidate.state, now)?;
        candidate.write_id = None;
        candidate.updated = now;
        candidate.version = self.version.checked_add(1).ok_or(Invalid::Conflict)?;
        Ok(candidate)
    }
}
