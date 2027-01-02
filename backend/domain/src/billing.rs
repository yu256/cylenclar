use crate::{
    BillingCycleCount, DomainError, LocalDate, Money, Month, PricingSchedule, RecurrenceAnchorKind,
    RecurrenceRule, RecurrenceUnit,
};
use chrono::Datelike;
use serde::Serialize;
use std::num::NonZeroU32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Date,
    InvalidDay,
    MisalignedDate,
    FollowingBeforeOrigin,
    LimitedWithoutRecurrence,
    MissingRecurringBilling,
    InvalidReplacement,
    RetainedPriceChanged,
    InvalidTargetMonth,
    InvalidFinalCharge,
    InvalidSettlement,
    AmountOverflow,
}

impl From<DomainError> for Error {
    fn from(_: DomainError) -> Self {
        Self::Date
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DayOfMonth(u8);

impl DayOfMonth {
    pub fn number(self) -> u8 {
        self.0
    }
    pub fn new(day: u8) -> Result<Self, Error> {
        if !(1..=31).contains(&day) {
            return Err(Error::InvalidDay);
        }
        Ok(Self(day))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MonthlyDay {
    On(DayOfMonth),
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cadence {
    Days(NonZeroU32),
    Weeks(NonZeroU32),
    Months {
        every: NonZeroU32,
        day: MonthlyDay,
    },
    Years {
        every: NonZeroU32,
        month: Month,
        day: DayOfMonth,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Schedule {
    first: LocalDate,
    cadence: Cadence,
}

impl Schedule {
    pub fn new(first: LocalDate, cadence: Cadence) -> Result<Self, Error> {
        let schedule = Self { first, cadence };
        if let Cadence::Years { month, day, .. } = cadence {
            if chrono::NaiveDate::from_ymd_opt(2000, month.number().into(), day.0.into()).is_none()
            {
                return Err(Error::InvalidDay);
            }
            if Month::from(first) != month {
                return Err(Error::MisalignedDate);
            }
        }
        if schedule.at(0)? != first {
            return Err(Error::MisalignedDate);
        }
        Ok(schedule)
    }

    pub fn first(self) -> LocalDate {
        self.first
    }
    pub fn cadence(self) -> Cadence {
        self.cadence
    }

    fn interval(self) -> (NonZeroU32, RecurrenceUnit) {
        match self.cadence {
            Cadence::Days(n) => (n, RecurrenceUnit::Days),
            Cadence::Weeks(n) => (n, RecurrenceUnit::Weeks),
            Cadence::Months { every, .. } => (every, RecurrenceUnit::Months),
            Cadence::Years { every, .. } => (every, RecurrenceUnit::Years),
        }
    }

    pub fn at(self, index: u32) -> Result<LocalDate, Error> {
        let (every, unit) = self.interval();
        let date = RecurrenceRule::new(every.get(), unit, self.first)?.occurrence_at(index)?;
        let day = match self.cadence {
            Cadence::Days(_) | Cadence::Weeks(_) => return Ok(date),
            Cadence::Months {
                day: MonthlyDay::End,
                ..
            } => 31,
            Cadence::Months {
                day: MonthlyDay::On(day),
                ..
            }
            | Cadence::Years { day, .. } => day.0,
        };
        // February may have shortened the first date. Restore the requested day in each month.
        let end = LocalDate::from_anchor(Some(date.as_naive()), RecurrenceAnchorKind::MonthEnd)?
            .as_naive();
        end.with_day(end.day().min(day.into()))
            .map(LocalDate::new)
            .ok_or(Error::Date)
    }

    fn index_from(self, from: LocalDate) -> Result<u32, Error> {
        if from <= self.first {
            return Ok(0);
        }
        let start = self.first.as_naive();
        let end = from.as_naive();
        let (every, unit) = self.interval();
        let years = (end.year() - start.year()) as u32;
        let elapsed = match unit {
            RecurrenceUnit::Days => (end - start).num_days() as u32,
            RecurrenceUnit::Weeks => (end - start).num_weeks() as u32,
            RecurrenceUnit::Months => years * 12 + end.month() - start.month(),
            RecurrenceUnit::Years => years,
        };
        let index = elapsed / every;
        Ok(index + u32::from(self.at(index)? < from))
    }

    pub fn next(self) -> Result<Self, Error> {
        Self::new(self.at(1)?, self.cadence)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChargeOrigin {
    First(LocalDate),
    KnownCharge(LocalDate),
}

impl ChargeOrigin {
    pub fn date(self) -> LocalDate {
        match self {
            Self::First(on) | Self::KnownCharge(on) => on,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Billing {
    Unspecified,
    Once(LocalDate),
    Recurring {
        origin: ChargeOrigin,
        following: Schedule,
    },
}

impl Billing {
    pub fn separate_origin(self) -> Option<LocalDate> {
        let Self::Recurring { origin, following } = self else {
            return None;
        };
        (Schedule::new(origin.date(), following.cadence()).and_then(Schedule::next)
            != Ok(following))
        .then_some(origin.date())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Renewal {
    None,
    WithBilling,
    Independent(Schedule),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    First,
    Recurring,
    Once,
    Settlement,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Charge {
    pub on: LocalDate,
    pub source: Source,
    pub price: Option<Money>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    billing: Billing,
    pricing: Option<PricingSchedule>,
    renewal: Renewal,
}

impl Plan {
    pub fn new(
        billing: Billing,
        pricing: Option<PricingSchedule>,
        renewal: Renewal,
    ) -> Result<Self, Error> {
        if let Billing::Recurring { origin, following } = billing {
            if origin.date() >= following.first {
                return Err(Error::FollowingBeforeOrigin);
            }
        } else {
            if renewal == Renewal::WithBilling {
                return Err(Error::MissingRecurringBilling);
            }
            if pricing.as_ref().is_some_and(|p| !p.limited.is_empty()) {
                return Err(Error::LimitedWithoutRecurrence);
            }
        }
        Ok(Self {
            billing,
            pricing,
            renewal,
        })
    }

    pub fn billing(&self) -> Billing {
        self.billing
    }
    pub fn pricing(&self) -> Option<&PricingSchedule> {
        self.pricing.as_ref()
    }
    pub fn renewal(&self) -> Renewal {
        self.renewal
    }

    pub(crate) fn cycle_from(&self, from: LocalDate) -> Result<u32, Error> {
        match self.billing {
            Billing::Unspecified => Ok(0),
            Billing::Once(on) => Ok(u32::from(on < from)),
            Billing::Recurring { origin, following } if origin.date() < from => {
                Ok(1 + following.index_from(from)?)
            }
            Billing::Recurring { .. } => Ok(0),
        }
    }

    pub(crate) fn charge(&self, cycle: u32) -> Result<Option<Charge>, Error> {
        let (on, source) = match (self.billing, cycle) {
            (Billing::Once(on), 0) => (on, Source::Once),
            (Billing::Once(_) | Billing::Unspecified, _) => return Ok(None),
            (
                Billing::Recurring {
                    origin: ChargeOrigin::First(on),
                    ..
                },
                0,
            ) => (on, Source::First),
            (
                Billing::Recurring {
                    origin: ChargeOrigin::KnownCharge(on),
                    ..
                },
                0,
            ) => (on, Source::Recurring),
            (Billing::Recurring { following, .. }, _) => {
                (following.at(cycle - 1)?, Source::Recurring)
            }
        };
        Ok(Some(Charge {
            on,
            source,
            price: self.pricing.as_ref().map(|p| p.price_at_cycle(cycle)),
        }))
    }

    pub(crate) fn remaining_pricing(
        &self,
        consumed: u32,
    ) -> Result<Option<PricingSchedule>, Error> {
        Ok(self
            .pricing
            .as_ref()
            .map(|p| p.remaining_after(consumed))
            .transpose()?)
    }

    pub fn change_schedule(
        &self,
        today: LocalDate,
        replaces_on: LocalDate,
        new: Schedule,
        confirmed: Option<PricingSchedule>,
    ) -> Result<Self, Error> {
        let Billing::Recurring { .. } = self.billing else {
            return Err(Error::MissingRecurringBilling);
        };
        let m = self.cycle_from(today)?;
        let current = self.charge(m)?.ok_or(Error::InvalidReplacement)?;
        let keep = current.on != replaces_on;
        let (on, following) = if keep {
            if self.charge(m + 1)?.map(|c| c.on) != Some(replaces_on) || new.first <= current.on {
                return Err(Error::InvalidReplacement);
            }
            (current.on, new)
        } else {
            if new.first < today {
                return Err(Error::InvalidReplacement);
            }
            (new.first, new.next()?)
        };
        let origin = if current.source == Source::First {
            ChargeOrigin::First(on)
        } else {
            ChargeOrigin::KnownCharge(on)
        };
        let pricing = match confirmed {
            Some(pricing) if keep && Some(pricing.price_at_cycle(0)) != current.price => {
                return Err(Error::RetainedPriceChanged)
            }
            Some(pricing) => Some(pricing),
            None => self.remaining_pricing(m)?,
        };
        Self::new(
            Billing::Recurring { origin, following },
            pricing,
            self.renewal,
        )
    }
}

impl PricingSchedule {
    pub fn remaining_after(&self, mut consumed: u32) -> Result<Self, DomainError> {
        let mut limited = Vec::new();
        for phase in &self.limited {
            let count = phase.cycles.get();
            if consumed < count {
                let mut retained = *phase;
                retained.cycles = BillingCycleCount::new(count - consumed)?;
                limited.push(retained);
            }
            consumed = consumed.saturating_sub(count);
        }
        Ok(Self {
            limited,
            ongoing: self.ongoing,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Active,
    Paused { since: LocalDate },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegularEnd {
    Unknown,
    None,
    UntilServiceEnd,
    Through(LocalDate),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settlement {
    pub on: LocalDate,
    pub amount: Option<Money>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cancellation {
    pub recorded_on: LocalDate,
    pub last_service_day: Option<LocalDate>,
    pub regular: RegularEnd,
    pub settlement: Option<Settlement>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NextCharge {
    Scheduled(Charge),
    Unconfirmed,
    Paused,
    Unspecified,
    Finished,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Charges {
    pub confirmed: Vec<Charge>,
    pub provisional: Vec<Charge>,
}

pub struct Forecast<'a> {
    plan: &'a Plan,
    service_end: Option<LocalDate>,
    mode: Mode,
    cancellation: Option<Cancellation>,
}

pub fn tomorrow(date: LocalDate) -> Result<LocalDate, Error> {
    date.as_naive()
        .succ_opt()
        .map(LocalDate::new)
        .ok_or(Error::Date)
}

impl Plan {
    pub fn last_charges(&self, from: LocalDate, end: LocalDate) -> Result<Vec<Charge>, Error> {
        let until = self.cycle_from(tomorrow(end)?)?;
        let first = self.cycle_from(from)?.max(until.saturating_sub(2));
        (first..until)
            .map(|i| self.charge(i)?.ok_or(Error::InvalidFinalCharge))
            .collect()
    }

    pub fn forecast(
        &self,
        service_end: Option<LocalDate>,
        mode: Mode,
        cancellation: Option<Cancellation>,
    ) -> Result<Forecast<'_>, Error> {
        if let Some(c) = cancellation {
            let last = match c.regular {
                RegularEnd::Through(day) => {
                    if day < c.recorded_on
                        || self.charge(self.cycle_from(day)?)?.map(|charge| charge.on) != Some(day)
                    {
                        return Err(Error::InvalidFinalCharge);
                    }
                    Some(day)
                }
                RegularEnd::UntilServiceEnd => {
                    let end = c
                        .last_service_day
                        .or(service_end)
                        .ok_or(Error::InvalidFinalCharge)?;
                    if self.billing == Billing::Unspecified {
                        return Err(Error::InvalidFinalCharge);
                    }
                    let count = self.cycle_from(tomorrow(end)?)?;
                    if count > self.cycle_from(c.recorded_on)? {
                        self.charge(count - 1)?.map(|charge| charge.on)
                    } else {
                        None
                    }
                }
                RegularEnd::Unknown | RegularEnd::None => None,
            };
            if c.settlement
                .is_some_and(|s| s.on < c.recorded_on || last.is_some_and(|day| day >= s.on))
            {
                return Err(Error::InvalidSettlement);
            }
        }
        Ok(Forecast {
            plan: self,
            service_end,
            mode,
            cancellation,
        })
    }
}

impl Forecast<'_> {
    fn active_on(&self, on: LocalDate) -> bool {
        self.service_end.is_none_or(|end| on <= end)
            && !matches!(self.mode, Mode::Paused { since } if on >= since)
    }

    fn regular_on(&self, on: LocalDate) -> bool {
        let Some(c) = self.cancellation.filter(|c| on >= c.recorded_on) else {
            return self.active_on(on);
        };
        match c.regular {
            RegularEnd::None => false,
            RegularEnd::Through(last) => on <= last,
            RegularEnd::UntilServiceEnd | RegularEnd::Unknown => c
                .last_service_day
                .or(self.service_end)
                .is_none_or(|end| on <= end),
        }
    }

    pub fn settlement(&self) -> Option<Charge> {
        self.cancellation?.settlement.map(|s| Charge {
            on: s.on,
            source: Source::Settlement,
            price: s.amount,
        })
    }

    pub fn charges(&self, from: LocalDate, until: LocalDate) -> Result<Charges, Error> {
        if until < from {
            return Err(Error::Date);
        }
        let mut result = Charges {
            confirmed: Vec::new(),
            provisional: Vec::new(),
        };
        for cycle in self.plan.cycle_from(from)?..self.plan.cycle_from(until)? {
            let Some(charge) = self.plan.charge(cycle)? else {
                break;
            };
            if !self.regular_on(charge.on) {
                continue;
            }
            if self
                .cancellation
                .is_some_and(|c| charge.on >= c.recorded_on && c.regular == RegularEnd::Unknown)
            {
                result.provisional.push(charge);
            } else {
                result.confirmed.push(charge);
            }
        }
        if let Some(s) = self.settlement().filter(|s| (from..until).contains(&s.on)) {
            result.confirmed.push(s);
        }
        Ok(result)
    }

    /// Detail is bounded by count, including when charges are several years apart.
    pub fn next_three(&self, today: LocalDate) -> Result<Charges, Error> {
        let mut result = Charges {
            confirmed: Vec::new(),
            provisional: Vec::new(),
        };
        for cycle in (self.plan.cycle_from(today)?..).take(3) {
            let Some(c) = self.plan.charge(cycle)?.filter(|c| self.regular_on(c.on)) else {
                break;
            };
            if self
                .cancellation
                .is_some_and(|cancel| cancel.regular == RegularEnd::Unknown)
            {
                result.provisional.push(c);
            } else {
                result.confirmed.push(c);
            }
        }
        if let Some(s) = self
            .settlement()
            .filter(|s| s.on >= today && result.confirmed.len() < 3)
        {
            result.confirmed.push(s);
        }
        Ok(result)
    }

    pub fn next_charge(&self, today: LocalDate) -> Result<NextCharge, Error> {
        if self
            .cancellation
            .is_some_and(|c| c.regular == RegularEnd::Unknown)
        {
            return Ok(NextCharge::Unconfirmed);
        }
        let regular = self
            .plan
            .charge(self.plan.cycle_from(today)?)?
            .filter(|c| self.regular_on(c.on));
        if let Some(charge) = regular.or_else(|| self.settlement().filter(|s| s.on >= today)) {
            return Ok(NextCharge::Scheduled(charge));
        }
        if self.cancellation.is_none() {
            if matches!(self.mode, Mode::Paused { .. }) {
                return Ok(NextCharge::Paused);
            }
            if self.plan.billing == Billing::Unspecified {
                return Ok(NextCharge::Unspecified);
            }
        }
        Ok(NextCharge::Finished)
    }

    pub fn next_price_change(&self, today: LocalDate) -> Result<Option<Charge>, Error> {
        let Some(prices) = self.plan.pricing() else {
            return Ok(None);
        };
        if self
            .cancellation
            .is_some_and(|c| c.regular == RegularEnd::Unknown)
        {
            return Ok(None);
        }
        let start = self.plan.cycle_from(today)?;
        let mut boundary = 0u32;
        for phase in &prices.limited {
            boundary = boundary
                .checked_add(phase.cycles.get())
                .ok_or(Error::Date)?;
            if boundary >= start && prices.price_at_cycle(boundary) != phase.price {
                return Ok(self
                    .plan
                    .charge(boundary)?
                    .filter(|charge| self.regular_on(charge.on)));
            }
        }
        Ok(None)
    }

    fn renewal_series(&self) -> Option<(Option<LocalDate>, Schedule)> {
        match (self.plan.renewal, self.plan.billing) {
            (Renewal::Independent(schedule), _) => Some((None, schedule)),
            (Renewal::WithBilling, Billing::Recurring { origin, following }) => {
                let known = match origin {
                    ChargeOrigin::First(_) => None,
                    ChargeOrigin::KnownCharge(day) => Some(day),
                };
                Some((known, following))
            }
            _ => None,
        }
    }

    pub fn next_renewal(&self, from: LocalDate) -> Result<Option<LocalDate>, Error> {
        let Some((origin, series)) = self.renewal_series() else {
            return Ok(None);
        };
        if self.cancellation.is_some() {
            return Ok(None);
        }
        let on = match origin.filter(|on| *on >= from) {
            Some(on) => on,
            None => series.at(series.index_from(from)?)?,
        };
        Ok(self.active_on(on).then_some(on))
    }

    pub fn renewals(&self, from: LocalDate, until: LocalDate) -> Result<Vec<LocalDate>, Error> {
        if until < from {
            return Err(Error::Date);
        }
        let mut dates = Vec::new();
        let Some((origin, schedule)) = self.renewal_series() else {
            return Ok(dates);
        };
        if let Some(on) = origin.filter(|on| (from..until).contains(on)) {
            dates.push(on);
        }
        for i in schedule.index_from(from)?..schedule.index_from(until)? {
            dates.push(schedule.at(i)?);
        }
        dates.retain(|&day| {
            self.active_on(day) && self.cancellation.is_none_or(|c| day < c.recorded_on)
        });
        Ok(dates)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Boundary {
    At(chrono::NaiveTime),
    EndOfDay,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RenewalDeadline {
    pub days_before: u32,
    pub boundary: Boundary,
    pub target_month: Option<Month>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Deadline {
    pub renewal: LocalDate,
    pub at: crate::UtcDateTime,
}

impl RenewalDeadline {
    fn offset(self) -> chrono::Duration {
        let time = match self.boundary {
            Boundary::At(at) => at - chrono::NaiveTime::MIN,
            Boundary::EndOfDay => chrono::Duration::days(1),
        };
        time - chrono::Duration::days(i64::from(self.days_before))
    }

    pub fn related(
        self,
        renewal: LocalDate,
        zone: crate::TimezoneId,
    ) -> Result<Option<Deadline>, Error> {
        if self
            .target_month
            .is_some_and(|month| month != Month::from(renewal))
        {
            return Ok(None);
        }
        let local = renewal
            .to_datetime_at_midnight()
            .checked_add(self.offset())?;
        Ok(Some(Deadline {
            renewal,
            at: calculated_time(local, zone)?,
        }))
    }
}

pub fn calculated_time(
    local: crate::LocalDateTime,
    zone: crate::TimezoneId,
) -> Result<crate::UtcDateTime, Error> {
    if let Ok(at) = zone.to_utc(local) {
        return Ok(at);
    }
    // Only derived times may cross a clock gap. Manual input uses TimezoneId::to_utc directly.
    let mut low = 0;
    let mut high = 86400;
    while high - low > 1 {
        let middle = (high + low) / 2;
        let candidate = local.checked_add(chrono::Duration::seconds(middle))?;
        if zone.to_utc(candidate).is_ok() {
            high = middle;
        } else {
            low = middle;
        }
    }
    Ok(zone.to_utc(local.checked_add(chrono::Duration::seconds(high))?)?)
}

impl Forecast<'_> {
    fn deadline_series(
        &self,
        rule: RenewalDeadline,
    ) -> Result<(Option<LocalDate>, Schedule), Error> {
        let (origin, series) = self
            .renewal_series()
            .ok_or(Error::MissingRecurringBilling)?;
        if rule.target_month.is_some()
            && matches!(series.cadence, Cadence::Days(_) | Cadence::Weeks(_))
        {
            return Err(Error::InvalidTargetMonth);
        }
        Ok((origin, series))
    }

    pub fn next_deadline(
        &self,
        rule: RenewalDeadline,
        zone: crate::TimezoneId,
        now: crate::UtcDateTime,
    ) -> Result<Option<Deadline>, Error> {
        let (origin, series) = self.deadline_series(rule)?;
        if self.cancellation.is_some() {
            return Ok(None);
        }
        let candidate = |day| Ok::<_, Error>(rule.related(day, zone)?.filter(|d| d.at > now));
        if let Some(day) = origin.filter(|&day| self.active_on(day)) {
            if let Some(deadline) = candidate(day)? {
                return Ok(Some(deadline));
            }
        }
        let local = crate::LocalDateTime::from_utc(now, &zone).checked_sub(rule.offset())?;
        let first = series.index_from(LocalDate::new(local.as_naive().date()))?;
        // The first day can already be past its deadline. After it, the sequence
        // of calendar months repeats within twelve steps, even for multi-year intervals.
        let steps = if rule.target_month.is_some() { 12 } else { 1 };
        for i in first..=first + steps {
            let day = series.at(i)?;
            if !self.active_on(day) {
                return Ok(None);
            }
            if let Some(deadline) = candidate(day)? {
                return Ok(Some(deadline));
            }
        }
        Ok(None)
    }

    pub fn deadlines(
        &self,
        rule: RenewalDeadline,
        zone: crate::TimezoneId,
        from: crate::UtcDateTime,
        until: crate::UtcDateTime,
    ) -> Result<Vec<Deadline>, Error> {
        if until < from {
            return Err(Error::Date);
        }
        self.deadline_series(rule)?;
        if self.cancellation.is_some() {
            return Ok(Vec::new());
        }
        // Include adjacent local days across offset changes, then filter the actual instants.
        let shifted = |instant| {
            crate::LocalDateTime::from_utc(instant, &zone)
                .checked_sub(rule.offset())
                .map(|local| local.as_naive().date())
        };
        let start = LocalDate::new(shifted(from)?.pred_opt().ok_or(Error::Date)?);
        let end = tomorrow(LocalDate::new(shifted(until)?))?;
        let mut deadlines = Vec::new();
        for renewal in self.renewals(start, end)? {
            if let Some(deadline) = rule.related(renewal, zone)? {
                if (from..until).contains(&deadline.at) {
                    deadlines.push(deadline);
                }
            }
        }
        Ok(deadlines)
    }
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct Remaining {
    pub last_regular: Option<Charge>,
    pub count: u32,
    pub subtotals: Vec<Money>,
    pub unpriced: u32,
    pub regular_unknown: bool,
}

impl Remaining {
    fn add(&mut self, price: Option<Money>, count: u32) -> Result<(), Error> {
        if count == 0 {
            return Ok(());
        }
        self.count += count;
        let Some(price) = price else {
            self.unpriced += count;
            return Ok(());
        };
        let amount = price
            .amount
            .checked_mul(count)
            .ok_or(Error::AmountOverflow)?;
        if let Some(total) = self
            .subtotals
            .iter_mut()
            .find(|t| t.currency == price.currency)
        {
            total.amount = total
                .amount
                .checked_add(amount)
                .ok_or(Error::AmountOverflow)?;
        } else {
            self.subtotals.push(Money {
                amount,
                currency: price.currency,
            });
        }
        Ok(())
    }
}

impl Forecast<'_> {
    pub fn remaining(&self, today: LocalDate) -> Result<Remaining, Error> {
        let mut result = Remaining::default();
        let end = match self.cancellation {
            Some(c) => match c.regular {
                RegularEnd::Through(last) => Some(last),
                RegularEnd::UntilServiceEnd => c.last_service_day.or(self.service_end),
                RegularEnd::None => None,
                RegularEnd::Unknown => {
                    result.regular_unknown = true;
                    None
                }
            },
            None if self.mode == Mode::Active
                && self.service_end.is_some()
                && self.plan.billing != Billing::Unspecified =>
            {
                self.service_end
            }
            None => {
                result.regular_unknown = true;
                None
            }
        };
        if let Some(end) = end.filter(|end| *end >= today) {
            let mut skip = self.plan.cycle_from(today)?;
            let until = self.plan.cycle_from(tomorrow(end)?)?;
            let mut left = until - skip;
            if left > 0 {
                result.last_regular = self.plan.charge(until - 1)?;
            }
            if let Some(pricing) = self.plan.pricing() {
                for phase in &pricing.limited {
                    if left == 0 {
                        break;
                    }
                    let n = phase.cycles.get();
                    let count = n.saturating_sub(skip).min(left);
                    result.add(Some(phase.price), count)?;
                    left -= count;
                    skip = skip.saturating_sub(n);
                }
                result.add(Some(pricing.ongoing), left)?;
            } else {
                result.add(None, left)?;
            }
        }
        if let Some(s) = self.settlement().filter(|s| s.on >= today) {
            result.add(s.price, 1)?;
        }
        Ok(result)
    }
}
