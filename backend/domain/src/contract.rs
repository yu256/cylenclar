use crate::{
    error::ActionState,
    notification::NotificationLeadTime,
    text::{SanitizedText, Title, Trimmed},
    ContractId, ContractOccurrenceId, ContractTermsId, DomainError, LocalDate, LocalDateTime,
    Month, NotificationPreferences, NotificationTarget, RecurrenceAnchorKind, RecurrenceRule,
    RecurrenceUnit, TimezoneId, UserId, UtcDateTime,
};
use chrono::{Datelike, Duration, NaiveDate};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContractState {
    Trial,
    Active,
    CancellationScheduled,
    Cancelled,
    Paused,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OccurrenceKind {
    FreeTrialEnd,
    FirstCharge,
    Billing,
    Renewal,
    CancellationDeadline,
    CancellationScheduled,
    ServiceEnd,
}

impl OccurrenceKind {
    pub fn default_lead_time(self) -> NotificationLeadTime {
        let minutes = match self {
            Self::FreeTrialEnd => 0,                // at event time
            Self::FirstCharge => 6 * 60,            // 6 hours
            Self::CancellationDeadline => 3 * 1440, // 3 days
            Self::Billing => 2 * 1440,              // 2 days
            Self::Renewal => 3 * 1440,              // 3 days
            Self::CancellationScheduled => 1440,    // 1 day
            Self::ServiceEnd => 3 * 1440,           // 3 days
        };
        // Safety: all values are well within MAX_NOTIFICATION_MINUTES
        NotificationLeadTime::new(minutes).unwrap()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OccurrenceActionState {
    Pending,
    Completed,
    Paid,
    Renewed,
    CancellationDone,
}

impl OccurrenceActionState {
    pub fn is_pending(self) -> bool {
        matches!(self, Self::Pending)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectionState {
    Active,
    Invalidated,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContractBillingCadence {
    Monthly,
    Yearly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContractBillingAnchorKind {
    ChargeDay,
    MonthStart,
    MonthEnd,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractAutoSchedule {
    pub cadence: ContractBillingCadence,
    pub anchor_kind: ContractBillingAnchorKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum ContractScheduleConfig {
    None,
    Auto { auto_schedule: ContractAutoSchedule },
    Manual,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DerivedContractSchedule {
    pub first_charge_at: LocalDate,
    pub billing_rule: RecurrenceRule,
    pub renewal_rule: RecurrenceRule,
}

impl ContractScheduleConfig {
    pub fn infer(
        service_start_at: LocalDate,
        free_trial_end_at: Option<LocalDate>,
        first_charge_at: Option<LocalDate>,
        billing_rule: Option<&RecurrenceRule>,
        renewal_rule: Option<&RecurrenceRule>,
    ) -> Self {
        if billing_rule.is_none() && renewal_rule.is_none() {
            return Self::None;
        }

        let Some(billing_rule) = billing_rule else {
            return Self::Manual;
        };
        let Some(renewal_rule) = renewal_rule else {
            return Self::Manual;
        };
        for auto_schedule in [
            ContractAutoSchedule {
                cadence: ContractBillingCadence::Monthly,
                anchor_kind: ContractBillingAnchorKind::ChargeDay,
            },
            ContractAutoSchedule {
                cadence: ContractBillingCadence::Monthly,
                anchor_kind: ContractBillingAnchorKind::MonthStart,
            },
            ContractAutoSchedule {
                cadence: ContractBillingCadence::Monthly,
                anchor_kind: ContractBillingAnchorKind::MonthEnd,
            },
            ContractAutoSchedule {
                cadence: ContractBillingCadence::Yearly,
                anchor_kind: ContractBillingAnchorKind::ChargeDay,
            },
        ] {
            let Ok(derived) =
                auto_schedule
                    .clone()
                    .derive(service_start_at, free_trial_end_at, first_charge_at)
            else {
                continue;
            };
            if Some(derived.first_charge_at) == first_charge_at
                && derived.billing_rule == *billing_rule
                && derived.renewal_rule == *renewal_rule
            {
                return Self::Auto { auto_schedule };
            }
        }

        Self::Manual
    }
}

impl ContractAutoSchedule {
    pub fn derive(
        self,
        service_start_at: LocalDate,
        free_trial_end_at: Option<LocalDate>,
        first_charge_at: Option<LocalDate>,
    ) -> Result<DerivedContractSchedule, DomainError> {
        let first_charge_at = first_charge_at
            .or(free_trial_end_at)
            .unwrap_or(service_start_at);
        let (unit, anchor_kind, billing_anchor_at) = match (self.cadence, self.anchor_kind) {
            (ContractBillingCadence::Monthly, ContractBillingAnchorKind::ChargeDay) => (
                RecurrenceUnit::Months,
                RecurrenceAnchorKind::ExactDay,
                first_charge_at,
            ),
            (ContractBillingCadence::Monthly, ContractBillingAnchorKind::MonthStart) => (
                RecurrenceUnit::Months,
                RecurrenceAnchorKind::MonthStart,
                current_or_next_month_start(first_charge_at),
            ),
            (ContractBillingCadence::Monthly, ContractBillingAnchorKind::MonthEnd) => (
                RecurrenceUnit::Months,
                RecurrenceAnchorKind::MonthEnd,
                current_month_end(first_charge_at),
            ),
            (ContractBillingCadence::Yearly, ContractBillingAnchorKind::ChargeDay) => (
                RecurrenceUnit::Years,
                RecurrenceAnchorKind::ExactDay,
                first_charge_at,
            ),
            (ContractBillingCadence::Yearly, ContractBillingAnchorKind::MonthStart) => {
                return Err(DomainError::InvalidRecurrenceAnchor {
                    unit: RecurrenceUnit::Years,
                    anchor_kind: RecurrenceAnchorKind::MonthStart,
                    anchor_at: first_charge_at.iso_string().to_string(),
                });
            }
            (ContractBillingCadence::Yearly, ContractBillingAnchorKind::MonthEnd) => {
                return Err(DomainError::InvalidRecurrenceAnchor {
                    unit: RecurrenceUnit::Years,
                    anchor_kind: RecurrenceAnchorKind::MonthEnd,
                    anchor_at: first_charge_at.iso_string().to_string(),
                });
            }
        };
        let billing_rule =
            RecurrenceRule::new_with_anchor_kind(1, unit, billing_anchor_at, anchor_kind)?;
        let renewal_anchor_at = if first_charge_at == billing_anchor_at {
            billing_anchor_at
        } else {
            previous_schedule_anchor(billing_anchor_at, unit, anchor_kind)?
        };

        Ok(DerivedContractSchedule {
            first_charge_at,
            billing_rule,
            renewal_rule: RecurrenceRule::new_with_anchor_kind(
                1,
                unit,
                renewal_anchor_at,
                anchor_kind,
            )?,
        })
    }
}

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    strum::IntoStaticStr,
    strum::EnumString,
)]
#[serde(rename_all = "UPPERCASE")]
#[strum(serialize_all = "UPPERCASE")]
pub enum CurrencyCode {
    Jpy,
    Usd,
    Eur,
    Gbp,
    Krw,
    Cny,
    Twd,
    Hkd,
    Sgd,
    Aud,
    Cad,
    Chf,
    Thb,
    Inr,
    Nzd,
    Sek,
    Nok,
    Dkk,
    Mxn,
    Brl,
    Php,
    Idr,
    Myr,
    Vnd,
}

impl CurrencyCode {
    pub fn parse(value: Trimmed) -> Result<Option<Self>, DomainError> {
        if value.is_empty() {
            return Ok(None);
        }
        value
            .as_str()
            .parse::<Self>()
            .map(Some)
            .map_err(|_| DomainError::InvalidCurrency {
                value: value.into_original(),
            })
    }

    pub fn as_str(&self) -> &'static str {
        (*self).into()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Amount(Decimal);

impl Amount {
    pub fn parse(value: Trimmed) -> Result<Self, DomainError> {
        if value.is_empty() {
            return Err(DomainError::InvalidAmount {
                value: value.into_original(),
            });
        }
        match Decimal::from_str(value.as_str()) {
            Ok(decimal) => Ok(Self(decimal)),
            Err(_) => Err(DomainError::InvalidAmount {
                value: value.into_original(),
            }),
        }
    }
    pub fn value(&self) -> Decimal {
        self.0
    }
}

impl fmt::Display for Amount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct BillingCycleCount(std::num::NonZeroU32);

impl BillingCycleCount {
    pub fn new(value: u32) -> Result<Self, DomainError> {
        std::num::NonZeroU32::new(value)
            .map(Self)
            .ok_or(DomainError::InvalidRange {
                field: crate::RangeField::BillingCycleCount,
            })
    }

    pub fn get(self) -> u32 {
        self.0.get()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PhaseDuration {
    Limited { cycles: BillingCycleCount },
    Ongoing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PricingPhase {
    pub amount: Amount,
    pub currency: CurrencyCode,
    pub duration: PhaseDuration,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct PricingSchedule(Vec<PricingPhase>);

impl<'de> serde::Deserialize<'de> for PricingSchedule {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let phases = Vec::<PricingPhase>::deserialize(deserializer)?;
        PricingSchedule::new(phases).map_err(serde::de::Error::custom)
    }
}

impl PricingSchedule {
    pub fn new(phases: Vec<PricingPhase>) -> Result<Self, DomainError> {
        if phases.is_empty() {
            return Err(DomainError::EmptyPricingSchedule);
        }
        for (i, phase) in phases.iter().enumerate() {
            let is_last = i == phases.len() - 1;
            match (&phase.duration, is_last) {
                (PhaseDuration::Ongoing, false) => return Err(DomainError::OngoingPhaseMustBeLast),
                (PhaseDuration::Limited { .. }, true) => {
                    return Err(DomainError::LastPhaseMustBeOngoing)
                }
                _ => {}
            }
        }
        Ok(Self(phases))
    }

    pub fn amount_at_cycle(&self, cycle_index: u32) -> (Amount, CurrencyCode) {
        let mut remaining = cycle_index;
        for phase in &self.0 {
            match phase.duration {
                PhaseDuration::Limited { cycles } => {
                    if remaining < cycles.get() {
                        return (phase.amount, phase.currency);
                    }
                    remaining -= cycles.get();
                }
                PhaseDuration::Ongoing => return (phase.amount, phase.currency),
            }
        }
        unreachable!("PricingSchedule invariant guarantees last phase is Ongoing")
    }

    pub fn ongoing_snapshot(&self) -> (Amount, CurrencyCode) {
        let last = self.0.last().unwrap();
        (last.amount, last.currency)
    }

    pub fn phases(&self) -> &[PricingPhase] {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct NaturalKey(String);

impl NaturalKey {
    pub fn for_occurrence(
        contract_id: ContractId,
        kind: OccurrenceKind,
        occurs_at: LocalDateTime,
    ) -> Self {
        Self(format!("{contract_id}:{kind:?}:{}", occurs_at.iso_string()).to_lowercase())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Contract {
    pub id: ContractId,
    pub owner_id: UserId,
    pub title: Title,
    pub notes: Option<SanitizedText>,
    pub state: ContractState,
    pub pricing_schedule: Option<PricingSchedule>,
    pub created_at: UtcDateTime,
    pub updated_at: UtcDateTime,
}

impl Contract {
    pub fn new(
        owner_id: UserId,
        title: impl Into<String>,
        notes: Option<String>,
        state: ContractState,
        pricing_schedule: Option<PricingSchedule>,
        now: UtcDateTime,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            id: ContractId::new(),
            owner_id,
            title: Title::parse(Trimmed(title.into()), crate::EntityKind::Contract)?,
            notes: notes.map(Trimmed).and_then(SanitizedText::parse),
            state,
            pricing_schedule,
            created_at: now,
            updated_at: now,
        })
    }

    pub fn update(
        &mut self,
        title: impl Into<String>,
        notes: Option<String>,
        state: ContractState,
        pricing_schedule: Option<PricingSchedule>,
        now: UtcDateTime,
    ) -> Result<(), DomainError> {
        self.title = Title::parse(Trimmed(title.into()), crate::EntityKind::Contract)?;
        self.notes = notes.map(Trimmed).and_then(SanitizedText::parse);
        self.state = state;
        self.pricing_schedule = pricing_schedule;
        self.updated_at = now;
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CancellationDeadlineOffset {
    hours_before: u32,
    target_month: Option<Month>,
}

const MAX_CANCELLATION_DEADLINE_HOURS: u32 = 8760; // 1 year

/// Compute a deadline as `hours_before` hours prior to midnight ending the given date.
/// Shared by both `CancellationDeadlineOffset` (renewal-based) and `TrialEndOffset` (trial-based).
fn deadline_before_end_of(
    date: LocalDate,
    hours_before: u32,
) -> Result<LocalDateTime, DomainError> {
    let next_day = LocalDate::new(
        date.as_naive()
            .succ_opt()
            .ok_or(DomainError::InvalidRange {
                field: crate::RangeField::LocalAt,
            })?,
    );
    next_day
        .to_datetime_at_midnight()
        .checked_sub(Duration::hours(i64::from(hours_before)))
}

impl CancellationDeadlineOffset {
    pub fn new(hours_before: u32) -> Result<Self, DomainError> {
        Self::with_target_month(hours_before, None)
    }

    pub fn with_target_month(
        hours_before: u32,
        target_month: Option<Month>,
    ) -> Result<Self, DomainError> {
        if hours_before > MAX_CANCELLATION_DEADLINE_HOURS {
            return Err(DomainError::InvalidRange {
                field: crate::RangeField::CancellationDeadlineHoursBefore,
            });
        }
        Ok(Self {
            hours_before,
            target_month,
        })
    }

    pub fn hours(self) -> u32 {
        self.hours_before
    }

    pub fn target_month(self) -> Option<Month> {
        self.target_month
    }

    pub fn matches_renewal(self, renewal_date: LocalDate) -> bool {
        match self.target_month {
            None => true,
            Some(month) => Month::from(renewal_date) == month,
        }
    }

    pub fn deadline_for(self, renewal_date: LocalDate) -> Result<LocalDateTime, DomainError> {
        deadline_before_end_of(renewal_date, self.hours_before)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrialEndOffset {
    hours_before: u32,
}

impl TrialEndOffset {
    pub fn new(hours_before: u32) -> Result<Self, DomainError> {
        if hours_before > MAX_CANCELLATION_DEADLINE_HOURS {
            return Err(DomainError::InvalidRange {
                field: crate::RangeField::CancellationDeadlineHoursBefore,
            });
        }
        Ok(Self { hours_before })
    }

    pub fn hours(self) -> u32 {
        self.hours_before
    }

    pub fn deadline_for(self, free_trial_end_at: LocalDate) -> Result<LocalDateTime, DomainError> {
        deadline_before_end_of(free_trial_end_at, self.hours_before)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CancellationDeadline {
    Absolute(LocalDateTime),
    TrialEnd(TrialEndOffset),
    Renewal(CancellationDeadlineOffset),
}

impl CancellationDeadline {
    /// A deadline is "decisive" when it represents a single, concrete decision point
    /// beyond which the contract's future is uncertain. Absolute deadlines, trial-end
    /// deadlines (one-off by nature), and offset deadlines scoped to a specific target
    /// month are decisive; pure rolling offsets (every renewal) are not.
    pub fn is_decisive(&self) -> bool {
        match self {
            Self::Absolute(_) => true,
            Self::TrialEnd(_) => true,
            Self::Renewal(offset) => offset.target_month().is_some(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractRecordUpdateResult {
    pub projection_changed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractTerms {
    pub id: ContractTermsId,
    pub contract_id: ContractId,
    pub owner_id: UserId,
    pub timezone_id: TimezoneId,
    pub schedule_config: ContractScheduleConfig,
    pub service_start_at: LocalDate,
    pub free_trial_end_at: Option<LocalDate>,
    pub first_charge_at: Option<LocalDate>,
    pub billing_rule: Option<RecurrenceRule>,
    pub renewal_rule: Option<RecurrenceRule>,
    pub cancellation_deadline: Option<CancellationDeadline>,
    pub cancellation_scheduled_at: Option<LocalDate>,
    pub service_end_at: Option<LocalDate>,
    pub version: u32,
    pub updated_at: UtcDateTime,
}

#[derive(Debug, PartialEq, Eq)]
struct ProjectionRelevantSchedule<'a> {
    service_start_at: LocalDate,
    free_trial_end_at: Option<LocalDate>,
    first_charge_at: Option<LocalDate>,
    billing_rule: &'a Option<RecurrenceRule>,
    renewal_rule: &'a Option<RecurrenceRule>,
    cancellation_deadline: Option<CancellationDeadline>,
    cancellation_scheduled_at: Option<LocalDate>,
    service_end_at: Option<LocalDate>,
}

impl ContractTerms {
    fn projection_schedule(&self) -> ProjectionRelevantSchedule<'_> {
        ProjectionRelevantSchedule {
            service_start_at: self.service_start_at,
            free_trial_end_at: self.free_trial_end_at,
            first_charge_at: self.first_charge_at,
            billing_rule: &self.billing_rule,
            renewal_rule: &self.renewal_rule,
            cancellation_deadline: self.cancellation_deadline,
            cancellation_scheduled_at: self.cancellation_scheduled_at,
            service_end_at: self.service_end_at,
        }
    }
}

impl ContractTermsInput {
    fn projection_schedule(&self) -> ProjectionRelevantSchedule<'_> {
        ProjectionRelevantSchedule {
            service_start_at: self.service_start_at,
            free_trial_end_at: self.free_trial_end_at,
            first_charge_at: self.first_charge_at,
            billing_rule: &self.billing_rule,
            renewal_rule: &self.renewal_rule,
            cancellation_deadline: self.cancellation_deadline,
            cancellation_scheduled_at: self.cancellation_scheduled_at,
            service_end_at: self.service_end_at,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractTermsInput {
    pub timezone_id: TimezoneId,
    pub schedule_config: ContractScheduleConfig,
    pub service_start_at: LocalDate,
    pub free_trial_end_at: Option<LocalDate>,
    pub first_charge_at: Option<LocalDate>,
    pub billing_rule: Option<RecurrenceRule>,
    pub renewal_rule: Option<RecurrenceRule>,
    pub cancellation_deadline: Option<CancellationDeadline>,
    pub cancellation_scheduled_at: Option<LocalDate>,
    pub service_end_at: Option<LocalDate>,
}

impl ContractTerms {
    pub fn new(
        owner_id: UserId,
        contract_id: ContractId,
        input: ContractTermsInput,
        version: u32,
        now: UtcDateTime,
    ) -> Result<Self, DomainError> {
        if version == 0 {
            return Err(DomainError::InvalidRange {
                field: crate::RangeField::TermsVersion,
            });
        }

        validate_cancellation_deadline_invariants(
            input.cancellation_deadline,
            input.free_trial_end_at,
            input.renewal_rule.as_ref(),
        )?;

        Ok(Self {
            id: ContractTermsId::new(),
            contract_id,
            owner_id,
            timezone_id: input.timezone_id,
            schedule_config: input.schedule_config,
            service_start_at: input.service_start_at,
            free_trial_end_at: input.free_trial_end_at,
            first_charge_at: input.first_charge_at,
            billing_rule: input.billing_rule,
            renewal_rule: input.renewal_rule,
            cancellation_deadline: input.cancellation_deadline,
            cancellation_scheduled_at: input.cancellation_scheduled_at,
            service_end_at: input.service_end_at,
            version,
            updated_at: now,
        })
    }

    pub fn update(
        &mut self,
        input: ContractTermsInput,
        now: UtcDateTime,
    ) -> Result<(), DomainError> {
        validate_cancellation_deadline_invariants(
            input.cancellation_deadline,
            input.free_trial_end_at,
            input.renewal_rule.as_ref(),
        )?;

        self.timezone_id = input.timezone_id;
        self.schedule_config = input.schedule_config;
        self.service_start_at = input.service_start_at;
        self.free_trial_end_at = input.free_trial_end_at;
        self.first_charge_at = input.first_charge_at;
        self.billing_rule = input.billing_rule;
        self.renewal_rule = input.renewal_rule;
        self.cancellation_deadline = input.cancellation_deadline;
        self.cancellation_scheduled_at = input.cancellation_scheduled_at;
        self.service_end_at = input.service_end_at;
        self.version += 1;
        self.updated_at = now;
        Ok(())
    }
}

fn validate_cancellation_deadline_invariants(
    deadline: Option<CancellationDeadline>,
    free_trial_end_at: Option<LocalDate>,
    renewal_rule: Option<&RecurrenceRule>,
) -> Result<(), DomainError> {
    match deadline {
        Some(CancellationDeadline::TrialEnd(_)) if free_trial_end_at.is_none() => {
            Err(DomainError::MissingFreeTrialEndAtForTrialEnd)
        }
        Some(CancellationDeadline::Renewal(_)) if renewal_rule.is_none() => {
            Err(DomainError::MissingRenewalRuleForRenewal)
        }
        _ => Ok(()),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractOccurrence {
    pub id: ContractOccurrenceId,
    pub owner_id: UserId,
    pub contract_id: ContractId,
    pub occurrence_kind: OccurrenceKind,
    pub occurs_local_at: LocalDateTime,
    pub timezone_id: TimezoneId,
    pub projection_state: ProjectionState,
    pub action_state: OccurrenceActionState,
    pub notification_minutes_before: Option<NotificationLeadTime>,
    pub amount_snapshot: Option<Amount>,
    pub currency_snapshot: Option<CurrencyCode>,
    pub terms_version: u32,
    pub natural_key: NaturalKey,
    pub created_at: UtcDateTime,
    pub updated_at: UtcDateTime,
}

impl ContractOccurrence {
    #[allow(clippy::too_many_arguments)]
    pub fn projected(
        owner_id: UserId,
        contract_id: ContractId,
        occurrence_kind: OccurrenceKind,
        occurs_local_at: LocalDateTime,
        timezone_id: TimezoneId,
        amount_snapshot: Option<Amount>,
        currency_snapshot: Option<CurrencyCode>,
        terms_version: u32,
        now: UtcDateTime,
    ) -> Self {
        let notification_minutes_before = Some(occurrence_kind.default_lead_time());
        let now_local = LocalDateTime::from_utc(now, &timezone_id);
        let action_state = if occurs_local_at < now_local {
            completed_action_state(occurrence_kind)
        } else {
            default_action_state()
        };
        Self {
            id: ContractOccurrenceId::new(),
            owner_id,
            contract_id,
            occurrence_kind,
            occurs_local_at,
            timezone_id,
            projection_state: ProjectionState::Active,
            action_state,
            notification_minutes_before,
            amount_snapshot,
            currency_snapshot,
            terms_version,
            natural_key: NaturalKey::for_occurrence(contract_id, occurrence_kind, occurs_local_at),
            created_at: now,
            updated_at: now,
        }
    }

    pub fn preserve_identity(mut self, existing: &Self) -> Self {
        self.id = existing.id;
        self.action_state = existing.action_state;
        self.notification_minutes_before = existing.notification_minutes_before;
        self.created_at = existing.created_at;
        self.updated_at = existing.updated_at;
        self
    }

    pub fn completed_state(&self) -> OccurrenceActionState {
        completed_action_state(self.occurrence_kind)
    }

    /// Marks a past pending occurrence as completed (Paid/Renewed/CancellationDone/Completed).
    /// Returns `true` if the state was changed, `false` if skipped (not pending or not yet past).
    pub fn auto_complete(&mut self, now: UtcDateTime) -> Result<bool, DomainError> {
        if self.action_state != OccurrenceActionState::Pending {
            return Ok(false);
        }
        let occ_utc = self.occurs_local_at.to_utc(&self.timezone_id)?;
        if occ_utc >= now {
            return Ok(false);
        }
        let target = self.completed_state();
        self.set_action_state(target, now)?;
        Ok(true)
    }

    pub fn invalidate(&mut self, now: UtcDateTime) {
        self.projection_state = ProjectionState::Invalidated;
        self.updated_at = now;
    }

    pub fn set_action_state(
        &mut self,
        next_state: OccurrenceActionState,
        now: UtcDateTime,
    ) -> Result<(), DomainError> {
        let is_valid = allowed_action_states(self.occurrence_kind).contains(&next_state);
        if !is_valid {
            return Err(DomainError::InvalidActionTransition {
                from: ActionState::Occurrence(self.action_state),
                to: ActionState::Occurrence(next_state),
            });
        }
        self.action_state = next_state;
        self.updated_at = now;
        Ok(())
    }

    pub fn notification_target(
        &self,
        preferences: &NotificationPreferences,
        now: UtcDateTime,
    ) -> Result<Option<NotificationTarget>, DomainError> {
        if !self.action_state.is_pending() {
            return Ok(None);
        }
        if !matches!(self.projection_state, ProjectionState::Active) {
            return Ok(None);
        }
        if !preferences.contract_enabled {
            return Ok(None);
        }
        let Some(lead_time) = self.notification_minutes_before else {
            return Ok(None);
        };

        let scheduled_local_at = self.occurs_local_at.checked_sub(lead_time.to_duration())?;
        NotificationTarget::for_occurrence(self, scheduled_local_at, now).map(Some)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractRecord {
    pub contract: Contract,
    pub terms: ContractTerms,
}

impl ContractRecord {
    pub fn new(
        owner_id: UserId,
        title: impl Into<String>,
        notes: Option<String>,
        state: ContractState,
        pricing_schedule: Option<PricingSchedule>,
        terms_input: ContractTermsInput,
        now: UtcDateTime,
    ) -> Result<Self, DomainError> {
        let contract = Contract::new(owner_id, title, notes, state, pricing_schedule, now)?;
        let terms = ContractTerms::new(owner_id, contract.id, terms_input, 1, now)?;
        Ok(Self { contract, terms })
    }

    pub fn update(
        &mut self,
        title: impl Into<String>,
        notes: Option<String>,
        state: ContractState,
        pricing_schedule: Option<PricingSchedule>,
        terms_input: ContractTermsInput,
        now: UtcDateTime,
    ) -> Result<ContractRecordUpdateResult, DomainError> {
        let projection_changed = allows_recurring_occurrences(self.contract.state)
            != allows_recurring_occurrences(state)
            || self.terms.projection_schedule() != terms_input.projection_schedule();
        self.contract
            .update(title, notes, state, pricing_schedule, now)?;
        self.terms.update(terms_input, now)?;
        Ok(ContractRecordUpdateResult { projection_changed })
    }
}

fn current_or_next_month_start(value: LocalDate) -> LocalDate {
    let date = value.as_naive();
    let target = if date.day() == 1 {
        date
    } else {
        let (year, month) = if date.month() == 12 {
            (date.year() + 1, 1)
        } else {
            (date.year(), date.month() + 1)
        };
        NaiveDate::from_ymd_opt(year, month, 1).expect("valid month start")
    };
    LocalDate::new(target)
}

fn current_month_end(value: LocalDate) -> LocalDate {
    let date = value.as_naive();
    LocalDate::new(month_end(date.year(), date.month()))
}

fn previous_schedule_anchor(
    value: LocalDate,
    unit: RecurrenceUnit,
    anchor_kind: RecurrenceAnchorKind,
) -> Result<LocalDate, DomainError> {
    match unit {
        RecurrenceUnit::Months => Ok(LocalDate::new(shift_months(
            value.as_naive(),
            -1,
            value.as_naive().day(),
            anchor_kind,
        ))),
        RecurrenceUnit::Years => Ok(LocalDate::new(shift_months(
            value.as_naive(),
            -12,
            value.as_naive().day(),
            anchor_kind,
        ))),
        RecurrenceUnit::Days | RecurrenceUnit::Weeks => Err(DomainError::InvalidRecurrenceAnchor {
            unit,
            anchor_kind,
            anchor_at: value.iso_string().to_string(),
        }),
    }
}

fn shift_months(
    value: NaiveDate,
    months: i32,
    anchor_day: u32,
    anchor_kind: RecurrenceAnchorKind,
) -> NaiveDate {
    let current_year = value.year();
    let current_month_index = i32::try_from(value.month0()).unwrap_or_default();
    let total_months = current_year
        .saturating_mul(12)
        .saturating_add(current_month_index)
        .saturating_add(months);
    let target_year = total_months.div_euclid(12);
    let target_month = u32::try_from(total_months.rem_euclid(12)).unwrap_or_default() + 1;
    let target_day = match anchor_kind {
        RecurrenceAnchorKind::ExactDay => anchor_day.min(days_in_month(target_year, target_month)),
        RecurrenceAnchorKind::MonthStart => 1,
        RecurrenceAnchorKind::MonthEnd => days_in_month(target_year, target_month),
    };
    NaiveDate::from_ymd_opt(target_year, target_month, target_day).expect("valid target date")
}

fn days_in_month(year: i32, month: u32) -> u32 {
    month_end(year, month).day()
}

fn month_end(year: i32, month: u32) -> NaiveDate {
    let first_of_next_month = if month == 12 {
        NaiveDate::from_ymd_opt(year + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(year, month + 1, 1)
    }
    .expect("next month exists");
    first_of_next_month - Duration::days(1)
}

fn decisive_deadline_cap(
    cancellation_deadline: Option<CancellationDeadline>,
    renewal_rule: Option<&RecurrenceRule>,
    free_trial_end_at: Option<LocalDate>,
    timezone_id: TimezoneId,
    now: UtcDateTime,
) -> Result<Option<LocalDateTime>, DomainError> {
    let deadline = match cancellation_deadline {
        Some(d) if d.is_decisive() => d,
        _ => return Ok(None),
    };
    match deadline {
        CancellationDeadline::Absolute(at) => {
            if at.to_utc(&timezone_id)? > now {
                Ok(Some(at))
            } else {
                Ok(None)
            }
        }
        CancellationDeadline::TrialEnd(offset) => {
            if let Some(free_trial_end_at) = free_trial_end_at {
                let deadline_at = offset.deadline_for(free_trial_end_at)?;
                if deadline_at.to_utc(&timezone_id)? > now {
                    return Ok(Some(deadline_at));
                }
            }
            Ok(None)
        }
        CancellationDeadline::Renewal(offset) => {
            let rule = match renewal_rule {
                Some(r) => r,
                None => return Ok(None),
            };
            let mut idx: u32 = 1;
            while idx < 512 {
                let renewal_date = rule.occurrence_at(idx)?;
                if offset.matches_renewal(renewal_date) {
                    let deadline_at = offset.deadline_for(renewal_date)?;
                    if deadline_at.to_utc(&timezone_id)? > now {
                        return Ok(Some(deadline_at));
                    }
                }
                idx += 1;
            }
            Ok(None)
        }
    }
}

pub fn project_contract_occurrences(
    contract: &Contract,
    terms: &ContractTerms,
    horizon_start: LocalDateTime,
    horizon_end: LocalDateTime,
    now: UtcDateTime,
) -> Result<Vec<ContractOccurrence>, DomainError> {
    let effective_end = terms
        .service_end_at
        .map(|service_end_at| service_end_at.to_datetime_at_midnight().min(horizon_end))
        .unwrap_or(horizon_end);
    if effective_end < horizon_start {
        return Ok(Vec::new());
    }

    let decisive_cap = decisive_deadline_cap(
        terms.cancellation_deadline,
        terms.renewal_rule.as_ref(),
        terms.free_trial_end_at,
        terms.timezone_id,
        now,
    )?;
    let recurring_end = match decisive_cap {
        Some(cap) => effective_end.min(cap),
        None => effective_end,
    };

    let mut occurrences = Vec::new();
    let pricing = contract.pricing_schedule.as_ref();
    let (ongoing_amount, ongoing_currency) = pricing
        .map(|ps| {
            let (a, c) = ps.ongoing_snapshot();
            (Some(a), Some(c))
        })
        .unwrap_or((None, None));
    let (first_cycle_amount, first_cycle_currency) = pricing
        .map(|ps| {
            let (a, c) = ps.amount_at_cycle(0);
            (Some(a), Some(c))
        })
        .unwrap_or((None, None));

    push_one_off(
        &mut occurrences,
        contract,
        terms,
        OccurrenceKind::FreeTrialEnd,
        terms.free_trial_end_at.map(|d| d.to_datetime_at_midnight()),
        horizon_start,
        effective_end,
        ongoing_amount,
        ongoing_currency,
        now,
    );
    push_one_off(
        &mut occurrences,
        contract,
        terms,
        OccurrenceKind::FirstCharge,
        terms.first_charge_at.map(|d| d.to_datetime_at_midnight()),
        horizon_start,
        effective_end,
        first_cycle_amount,
        first_cycle_currency,
        now,
    );
    match terms.cancellation_deadline {
        Some(CancellationDeadline::TrialEnd(offset)) => {
            if let Some(free_trial_end_at) = terms.free_trial_end_at {
                let deadline_at = offset.deadline_for(free_trial_end_at)?;
                push_one_off(
                    &mut occurrences,
                    contract,
                    terms,
                    OccurrenceKind::CancellationDeadline,
                    Some(deadline_at),
                    horizon_start,
                    effective_end,
                    ongoing_amount,
                    ongoing_currency,
                    now,
                );
            }
        }
        Some(CancellationDeadline::Renewal(offset)) => {
            let rule = terms
                .renewal_rule
                .as_ref()
                .ok_or(DomainError::MissingRenewalRuleForRenewal)?;
            push_deadline_from_renewal(
                &mut occurrences,
                contract,
                terms,
                offset,
                rule,
                horizon_start,
                recurring_end,
                ongoing_amount,
                ongoing_currency,
                now,
            )?;
        }
        Some(CancellationDeadline::Absolute(at)) => {
            push_one_off(
                &mut occurrences,
                contract,
                terms,
                OccurrenceKind::CancellationDeadline,
                Some(at),
                horizon_start,
                effective_end,
                ongoing_amount,
                ongoing_currency,
                now,
            );
        }
        None => {}
    }
    push_one_off(
        &mut occurrences,
        contract,
        terms,
        OccurrenceKind::CancellationScheduled,
        terms
            .cancellation_scheduled_at
            .map(|d| d.to_datetime_at_midnight()),
        horizon_start,
        effective_end,
        ongoing_amount,
        ongoing_currency,
        now,
    );
    push_one_off(
        &mut occurrences,
        contract,
        terms,
        OccurrenceKind::ServiceEnd,
        terms.service_end_at.map(|d| d.to_datetime_at_midnight()),
        horizon_start,
        effective_end,
        ongoing_amount,
        ongoing_currency,
        now,
    );

    if allows_recurring_occurrences(contract.state) {
        if let Some(rule) = terms.billing_rule.as_ref() {
            push_recurring(
                &mut occurrences,
                contract,
                terms,
                OccurrenceKind::Billing,
                if terms.first_charge_at == Some(rule.anchor_at) {
                    1
                } else {
                    0
                },
                rule,
                horizon_start,
                recurring_end,
                ongoing_amount,
                ongoing_currency,
                pricing,
                now,
            )?;
        }
        if let Some(rule) = terms.renewal_rule.as_ref() {
            push_recurring(
                &mut occurrences,
                contract,
                terms,
                OccurrenceKind::Renewal,
                1,
                rule,
                horizon_start,
                recurring_end,
                ongoing_amount,
                ongoing_currency,
                None,
                now,
            )?;
        }
    }

    occurrences.sort_by_key(|occurrence| occurrence.occurs_local_at);
    Ok(occurrences)
}

#[allow(clippy::too_many_arguments)]
fn push_one_off(
    occurrences: &mut Vec<ContractOccurrence>,
    contract: &Contract,
    terms: &ContractTerms,
    occurrence_kind: OccurrenceKind,
    occurs_local_at: Option<LocalDateTime>,
    horizon_start: LocalDateTime,
    horizon_end: LocalDateTime,
    amount_snapshot: Option<Amount>,
    currency_snapshot: Option<CurrencyCode>,
    now: UtcDateTime,
) {
    if let Some(occurs_local_at) = occurs_local_at {
        if occurs_local_at >= horizon_start && occurs_local_at <= horizon_end {
            occurrences.push(ContractOccurrence::projected(
                contract.owner_id,
                contract.id,
                occurrence_kind,
                occurs_local_at,
                terms.timezone_id,
                amount_snapshot,
                currency_snapshot,
                terms.version,
                now,
            ));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn push_recurring(
    occurrences: &mut Vec<ContractOccurrence>,
    contract: &Contract,
    terms: &ContractTerms,
    occurrence_kind: OccurrenceKind,
    mut occurrence_index: u32,
    recurrence_rule: &RecurrenceRule,
    horizon_start: LocalDateTime,
    horizon_end: LocalDateTime,
    amount_snapshot: Option<Amount>,
    currency_snapshot: Option<CurrencyCode>,
    per_cycle_pricing: Option<&PricingSchedule>,
    now: UtcDateTime,
) -> Result<(), DomainError> {
    let mut emitted = 0usize;
    while emitted < 512 {
        let current_at = recurrence_rule
            .occurrence_at(occurrence_index)?
            .to_datetime_at_midnight();
        if current_at > horizon_end {
            break;
        }
        if current_at >= horizon_start {
            let (amt, cur) = match per_cycle_pricing {
                Some(ps) => {
                    let (a, c) = ps.amount_at_cycle(occurrence_index);
                    (Some(a), Some(c))
                }
                None => (amount_snapshot, currency_snapshot),
            };
            occurrences.push(ContractOccurrence::projected(
                contract.owner_id,
                contract.id,
                occurrence_kind,
                current_at,
                terms.timezone_id,
                amt,
                cur,
                terms.version,
                now,
            ));
        }
        occurrence_index = occurrence_index.saturating_add(1);
        emitted += 1;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn push_deadline_from_renewal(
    occurrences: &mut Vec<ContractOccurrence>,
    contract: &Contract,
    terms: &ContractTerms,
    offset: CancellationDeadlineOffset,
    renewal_rule: &RecurrenceRule,
    horizon_start: LocalDateTime,
    horizon_end: LocalDateTime,
    amount_snapshot: Option<Amount>,
    currency_snapshot: Option<CurrencyCode>,
    now: UtcDateTime,
) -> Result<(), DomainError> {
    let mut occurrence_index: u32 = 1;
    let mut emitted = 0usize;
    while emitted < 512 {
        let renewal_date = renewal_rule.occurrence_at(occurrence_index)?;
        let deadline_at = offset.deadline_for(renewal_date)?;

        if deadline_at > horizon_end {
            break;
        }
        if deadline_at >= horizon_start && offset.matches_renewal(renewal_date) {
            occurrences.push(ContractOccurrence::projected(
                contract.owner_id,
                contract.id,
                OccurrenceKind::CancellationDeadline,
                deadline_at,
                terms.timezone_id,
                amount_snapshot,
                currency_snapshot,
                terms.version,
                now,
            ));
        }
        occurrence_index = occurrence_index.saturating_add(1);
        emitted += 1;
    }
    Ok(())
}

fn allows_recurring_occurrences(state: ContractState) -> bool {
    matches!(
        state,
        ContractState::Trial | ContractState::Active | ContractState::CancellationScheduled
    )
}

fn default_action_state() -> OccurrenceActionState {
    OccurrenceActionState::Pending
}

fn completed_action_state(occurrence_kind: OccurrenceKind) -> OccurrenceActionState {
    let states = allowed_action_states(occurrence_kind);
    states[states.len() - 1]
}

fn allowed_action_states(occurrence_kind: OccurrenceKind) -> &'static [OccurrenceActionState] {
    match occurrence_kind {
        OccurrenceKind::Billing | OccurrenceKind::FirstCharge => {
            &[OccurrenceActionState::Pending, OccurrenceActionState::Paid]
        }
        OccurrenceKind::Renewal => &[
            OccurrenceActionState::Pending,
            OccurrenceActionState::Renewed,
        ],
        OccurrenceKind::CancellationDeadline
        | OccurrenceKind::CancellationScheduled
        | OccurrenceKind::ServiceEnd => &[
            OccurrenceActionState::Pending,
            OccurrenceActionState::CancellationDone,
        ],
        OccurrenceKind::FreeTrialEnd => &[
            OccurrenceActionState::Pending,
            OccurrenceActionState::Completed,
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{RecurrenceAnchorKind, RecurrenceUnit, UtcDateTime};
    use rstest::rstest;
    use std::str::FromStr;

    #[derive(Debug, Clone, PartialEq, Eq)]
    struct AutoScheduleSummary {
        first_charge_at: LocalDate,
        billing_anchor_at: LocalDate,
        billing_unit: RecurrenceUnit,
        billing_anchor_kind: RecurrenceAnchorKind,
        renewal_anchor_at: LocalDate,
        renewal_unit: RecurrenceUnit,
        renewal_anchor_kind: RecurrenceAnchorKind,
    }

    impl From<DerivedContractSchedule> for AutoScheduleSummary {
        fn from(value: DerivedContractSchedule) -> Self {
            Self {
                first_charge_at: value.first_charge_at,
                billing_anchor_at: value.billing_rule.anchor_at,
                billing_unit: value.billing_rule.unit,
                billing_anchor_kind: value.billing_rule.anchor_kind,
                renewal_anchor_at: value.renewal_rule.anchor_at,
                renewal_unit: value.renewal_rule.unit,
                renewal_anchor_kind: value.renewal_rule.anchor_kind,
            }
        }
    }

    fn sample_contract(now: UtcDateTime) -> Contract {
        Contract::new(
            UserId::new(),
            "Streaming",
            None,
            ContractState::Trial,
            Some(
                PricingSchedule::new(vec![PricingPhase {
                    amount: Amount::parse(Trimmed("9.99".into())).unwrap(),
                    currency: CurrencyCode::parse(Trimmed("USD".into())).unwrap().unwrap(),
                    duration: PhaseDuration::Ongoing,
                }])
                .unwrap(),
            ),
            now,
        )
        .unwrap()
    }

    #[rstest]
    #[case::monthly_charge_day_prefers_explicit_first_charge(
        ContractAutoSchedule {
            cadence: ContractBillingCadence::Monthly,
            anchor_kind: ContractBillingAnchorKind::ChargeDay,
        },
        LocalDate::parse("2026-01-10").unwrap(),
        Some(LocalDate::parse("2026-01-20").unwrap()),
        Some(LocalDate::parse("2026-01-31").unwrap()),
        Ok(AutoScheduleSummary {
            first_charge_at: LocalDate::parse("2026-01-31").unwrap(),
            billing_anchor_at: LocalDate::parse("2026-01-31").unwrap(),
            billing_unit: RecurrenceUnit::Months,
            billing_anchor_kind: RecurrenceAnchorKind::ExactDay,
            renewal_anchor_at: LocalDate::parse("2026-01-31").unwrap(),
            renewal_unit: RecurrenceUnit::Months,
            renewal_anchor_kind: RecurrenceAnchorKind::ExactDay,
        })
    )]
    #[case::monthly_month_start_aligns_to_next_month_boundary(
        ContractAutoSchedule {
            cadence: ContractBillingCadence::Monthly,
            anchor_kind: ContractBillingAnchorKind::MonthStart,
        },
        LocalDate::parse("2026-01-10").unwrap(),
        None,
        None,
        Ok(AutoScheduleSummary {
            first_charge_at: LocalDate::parse("2026-01-10").unwrap(),
            billing_anchor_at: LocalDate::parse("2026-02-01").unwrap(),
            billing_unit: RecurrenceUnit::Months,
            billing_anchor_kind: RecurrenceAnchorKind::MonthStart,
            renewal_anchor_at: LocalDate::parse("2026-01-01").unwrap(),
            renewal_unit: RecurrenceUnit::Months,
            renewal_anchor_kind: RecurrenceAnchorKind::MonthStart,
        })
    )]
    #[case::monthly_month_end_aligns_to_current_month_end(
        ContractAutoSchedule {
            cadence: ContractBillingCadence::Monthly,
            anchor_kind: ContractBillingAnchorKind::MonthEnd,
        },
        LocalDate::parse("2026-01-10").unwrap(),
        None,
        None,
        Ok(AutoScheduleSummary {
            first_charge_at: LocalDate::parse("2026-01-10").unwrap(),
            billing_anchor_at: LocalDate::parse("2026-01-31").unwrap(),
            billing_unit: RecurrenceUnit::Months,
            billing_anchor_kind: RecurrenceAnchorKind::MonthEnd,
            renewal_anchor_at: LocalDate::parse("2025-12-31").unwrap(),
            renewal_unit: RecurrenceUnit::Months,
            renewal_anchor_kind: RecurrenceAnchorKind::MonthEnd,
        })
    )]
    #[case::yearly_month_end_is_rejected(
        ContractAutoSchedule {
            cadence: ContractBillingCadence::Yearly,
            anchor_kind: ContractBillingAnchorKind::MonthEnd,
        },
        LocalDate::parse("2026-03-01").unwrap(),
        Some(LocalDate::parse("2026-03-15").unwrap()),
        None,
        Err(DomainError::InvalidRecurrenceAnchor {
            unit: RecurrenceUnit::Years,
            anchor_kind: RecurrenceAnchorKind::MonthEnd,
            anchor_at: "2026-03-15".to_owned(),
        })
    )]
    fn contract_auto_schedule_derives_expected_rules(
        #[case] schedule: ContractAutoSchedule,
        #[case] service_start_at: LocalDate,
        #[case] free_trial_end_at: Option<LocalDate>,
        #[case] first_charge_at: Option<LocalDate>,
        #[case] expected: Result<AutoScheduleSummary, DomainError>,
    ) {
        let actual = schedule
            .derive(service_start_at, free_trial_end_at, first_charge_at)
            .map(AutoScheduleSummary::from);

        assert_eq!(actual, expected);
    }

    #[rstest]
    #[case::none(
        LocalDate::parse("2026-01-10").unwrap(),
        None,
        None,
        None,
        None,
        ContractScheduleConfig::None,
    )]
    #[case::monthly_charge_day(
        LocalDate::parse("2026-01-10").unwrap(),
        None,
        Some(LocalDate::parse("2026-01-10").unwrap()),
        Some(
            RecurrenceRule::new_with_anchor_kind(
                1,
                RecurrenceUnit::Months,
                LocalDate::parse("2026-01-10").unwrap(),
                RecurrenceAnchorKind::ExactDay,
            )
            .unwrap(),
        ),
        Some(
            RecurrenceRule::new_with_anchor_kind(
                1,
                RecurrenceUnit::Months,
                LocalDate::parse("2026-01-10").unwrap(),
                RecurrenceAnchorKind::ExactDay,
            )
            .unwrap(),
        ),
        ContractScheduleConfig::Auto {
            auto_schedule: ContractAutoSchedule {
                cadence: ContractBillingCadence::Monthly,
                anchor_kind: ContractBillingAnchorKind::ChargeDay,
            },
        },
    )]
    #[case::monthly_month_start(
        LocalDate::parse("2026-01-10").unwrap(),
        None,
        Some(LocalDate::parse("2026-01-10").unwrap()),
        Some(
            RecurrenceRule::new_with_anchor_kind(
                1,
                RecurrenceUnit::Months,
                LocalDate::parse("2026-02-01").unwrap(),
                RecurrenceAnchorKind::MonthStart,
            )
            .unwrap(),
        ),
        Some(
            RecurrenceRule::new_with_anchor_kind(
                1,
                RecurrenceUnit::Months,
                LocalDate::parse("2026-01-01").unwrap(),
                RecurrenceAnchorKind::MonthStart,
            )
            .unwrap(),
        ),
        ContractScheduleConfig::Auto {
            auto_schedule: ContractAutoSchedule {
                cadence: ContractBillingCadence::Monthly,
                anchor_kind: ContractBillingAnchorKind::MonthStart,
            },
        },
    )]
    #[case::monthly_month_end_boundary(
        LocalDate::parse("2026-01-31").unwrap(),
        None,
        Some(LocalDate::parse("2026-01-31").unwrap()),
        Some(
            RecurrenceRule::new_with_anchor_kind(
                1,
                RecurrenceUnit::Months,
                LocalDate::parse("2026-01-31").unwrap(),
                RecurrenceAnchorKind::MonthEnd,
            )
            .unwrap(),
        ),
        Some(
            RecurrenceRule::new_with_anchor_kind(
                1,
                RecurrenceUnit::Months,
                LocalDate::parse("2026-01-31").unwrap(),
                RecurrenceAnchorKind::MonthEnd,
            )
            .unwrap(),
        ),
        ContractScheduleConfig::Auto {
            auto_schedule: ContractAutoSchedule {
                cadence: ContractBillingCadence::Monthly,
                anchor_kind: ContractBillingAnchorKind::MonthEnd,
            },
        },
    )]
    #[case::yearly_charge_day(
        LocalDate::parse("2026-01-10").unwrap(),
        None,
        Some(LocalDate::parse("2026-01-10").unwrap()),
        Some(
            RecurrenceRule::new_with_anchor_kind(
                1,
                RecurrenceUnit::Years,
                LocalDate::parse("2026-01-10").unwrap(),
                RecurrenceAnchorKind::ExactDay,
            )
            .unwrap(),
        ),
        Some(
            RecurrenceRule::new_with_anchor_kind(
                1,
                RecurrenceUnit::Years,
                LocalDate::parse("2026-01-10").unwrap(),
                RecurrenceAnchorKind::ExactDay,
            )
            .unwrap(),
        ),
        ContractScheduleConfig::Auto {
            auto_schedule: ContractAutoSchedule {
                cadence: ContractBillingCadence::Yearly,
                anchor_kind: ContractBillingAnchorKind::ChargeDay,
            },
        },
    )]
    #[case::manual(
        LocalDate::parse("2026-01-10").unwrap(),
        None,
        Some(LocalDate::parse("2026-01-15").unwrap()),
        Some(
            RecurrenceRule::new(
                2,
                RecurrenceUnit::Months,
                LocalDate::parse("2026-01-15").unwrap(),
            )
            .unwrap(),
        ),
        None,
        ContractScheduleConfig::Manual,
    )]
    fn contract_schedule_config_infers_expected_mode(
        #[case] service_start_at: LocalDate,
        #[case] free_trial_end_at: Option<LocalDate>,
        #[case] first_charge_at: Option<LocalDate>,
        #[case] billing_rule: Option<RecurrenceRule>,
        #[case] renewal_rule: Option<RecurrenceRule>,
        #[case] expected: ContractScheduleConfig,
    ) {
        let actual = ContractScheduleConfig::infer(
            service_start_at,
            free_trial_end_at,
            first_charge_at,
            billing_rule.as_ref(),
            renewal_rule.as_ref(),
        );

        assert_eq!(actual, expected);
    }

    #[test]
    fn projection_covers_trial_and_recurring_milestones() {
        let now = UtcDateTime::parse("2026-03-01T00:00:00Z").unwrap();
        let contract = sample_contract(now);
        let terms = ContractTerms::new(
            contract.owner_id,
            contract.id,
            ContractTermsInput {
                timezone_id: TimezoneId::parse("Asia/Tokyo").unwrap(),
                schedule_config: ContractScheduleConfig::Manual,
                service_start_at: LocalDate::parse("2026-03-01").unwrap(),
                free_trial_end_at: Some(LocalDate::parse("2026-03-14").unwrap()),
                first_charge_at: Some(LocalDate::parse("2026-03-15").unwrap()),
                billing_rule: Some(
                    RecurrenceRule::new(
                        1,
                        RecurrenceUnit::Months,
                        LocalDate::parse("2026-03-15").unwrap(),
                    )
                    .unwrap(),
                ),
                renewal_rule: Some(
                    RecurrenceRule::new(
                        1,
                        RecurrenceUnit::Years,
                        LocalDate::parse("2026-03-01").unwrap(),
                    )
                    .unwrap(),
                ),
                cancellation_deadline: Some(CancellationDeadline::Absolute(
                    LocalDateTime::parse("2026-03-12T09:00:00").unwrap(),
                )),
                cancellation_scheduled_at: None,
                service_end_at: None,
            },
            1,
            now,
        )
        .unwrap();

        let occurrences = project_contract_occurrences(
            &contract,
            &terms,
            LocalDateTime::parse("2026-03-01T00:00:00").unwrap(),
            LocalDateTime::parse("2026-04-30T23:59:59").unwrap(),
            now,
        )
        .unwrap();
        let actual: Vec<(OccurrenceKind, String)> = occurrences
            .iter()
            .map(|occurrence| {
                (
                    occurrence.occurrence_kind,
                    occurrence.occurs_local_at.iso_string().to_string(),
                )
            })
            .collect();

        assert_eq!(
            actual,
            vec![
                (
                    OccurrenceKind::CancellationDeadline,
                    "2026-03-12T09:00:00".to_owned()
                ),
                (
                    OccurrenceKind::FreeTrialEnd,
                    "2026-03-14T00:00:00".to_owned()
                ),
                (
                    OccurrenceKind::FirstCharge,
                    "2026-03-15T00:00:00".to_owned()
                ),
            ]
        );
    }

    #[test]
    fn occurrence_action_state_pending_is_pending() {
        assert!(OccurrenceActionState::Pending.is_pending());
    }

    #[test]
    fn occurrence_action_state_non_pending_is_not_pending() {
        assert!(!OccurrenceActionState::Completed.is_pending());
        assert!(!OccurrenceActionState::Paid.is_pending());
        assert!(!OccurrenceActionState::Renewed.is_pending());
        assert!(!OccurrenceActionState::CancellationDone.is_pending());
    }

    #[test]
    fn billing_occurrence_accepts_paid_state() {
        let now = UtcDateTime::parse("2026-03-01T00:00:00Z").unwrap();
        let mut occurrence = ContractOccurrence::projected(
            UserId::new(),
            ContractId::new(),
            OccurrenceKind::Billing,
            LocalDateTime::parse("2026-03-15T09:00:00").unwrap(),
            TimezoneId::parse("Asia/Tokyo").unwrap(),
            Some(Amount::parse(Trimmed("9.99".into())).unwrap()),
            CurrencyCode::parse(Trimmed("USD".into())).unwrap(),
            1,
            now,
        );

        occurrence
            .set_action_state(OccurrenceActionState::Paid, now)
            .unwrap();

        assert_eq!(occurrence.action_state, OccurrenceActionState::Paid);
    }

    #[test]
    fn past_billing_occurrence_defaults_to_paid() {
        let now = UtcDateTime::parse("2026-03-15T00:00:00Z").unwrap();
        let occurrence = ContractOccurrence::projected(
            UserId::new(),
            ContractId::new(),
            OccurrenceKind::Billing,
            LocalDateTime::parse("2026-03-01T00:00:00").unwrap(),
            TimezoneId::parse("Asia/Tokyo").unwrap(),
            Some(Amount::parse(Trimmed("9.99".into())).unwrap()),
            CurrencyCode::parse(Trimmed("USD".into())).unwrap(),
            1,
            now,
        );

        assert_eq!(occurrence.action_state, OccurrenceActionState::Paid);
    }

    #[test]
    fn future_billing_occurrence_defaults_to_pending() {
        let now = UtcDateTime::parse("2026-03-01T00:00:00Z").unwrap();
        let occurrence = ContractOccurrence::projected(
            UserId::new(),
            ContractId::new(),
            OccurrenceKind::Billing,
            LocalDateTime::parse("2026-03-15T00:00:00").unwrap(),
            TimezoneId::parse("Asia/Tokyo").unwrap(),
            Some(Amount::parse(Trimmed("9.99".into())).unwrap()),
            CurrencyCode::parse(Trimmed("USD".into())).unwrap(),
            1,
            now,
        );

        assert_eq!(occurrence.action_state, OccurrenceActionState::Pending);
    }

    #[test]
    fn past_renewal_occurrence_defaults_to_renewed() {
        let now = UtcDateTime::parse("2026-03-15T00:00:00Z").unwrap();
        let occurrence = ContractOccurrence::projected(
            UserId::new(),
            ContractId::new(),
            OccurrenceKind::Renewal,
            LocalDateTime::parse("2026-03-01T00:00:00").unwrap(),
            TimezoneId::parse("Asia/Tokyo").unwrap(),
            None,
            CurrencyCode::parse(Trimmed("USD".into())).unwrap(),
            1,
            now,
        );

        assert_eq!(occurrence.action_state, OccurrenceActionState::Renewed);
    }

    #[test]
    fn past_free_trial_end_occurrence_defaults_to_completed() {
        let now = UtcDateTime::parse("2026-03-15T00:00:00Z").unwrap();
        let occurrence = ContractOccurrence::projected(
            UserId::new(),
            ContractId::new(),
            OccurrenceKind::FreeTrialEnd,
            LocalDateTime::parse("2026-03-01T00:00:00").unwrap(),
            TimezoneId::parse("Asia/Tokyo").unwrap(),
            None,
            CurrencyCode::parse(Trimmed("USD".into())).unwrap(),
            1,
            now,
        );

        assert_eq!(occurrence.action_state, OccurrenceActionState::Completed);
    }

    #[test]
    fn past_cancellation_deadline_occurrence_defaults_to_cancellation_done() {
        let now = UtcDateTime::parse("2026-03-15T00:00:00Z").unwrap();
        let occurrence = ContractOccurrence::projected(
            UserId::new(),
            ContractId::new(),
            OccurrenceKind::CancellationDeadline,
            LocalDateTime::parse("2026-03-01T00:00:00").unwrap(),
            TimezoneId::parse("Asia/Tokyo").unwrap(),
            None,
            CurrencyCode::parse(Trimmed("USD".into())).unwrap(),
            1,
            now,
        );

        assert_eq!(
            occurrence.action_state,
            OccurrenceActionState::CancellationDone
        );
    }

    #[test]
    fn billing_occurrence_rejects_cancellation_done_state() {
        let now = UtcDateTime::parse("2026-03-01T00:00:00Z").unwrap();
        let mut occurrence = ContractOccurrence::projected(
            UserId::new(),
            ContractId::new(),
            OccurrenceKind::Billing,
            LocalDateTime::parse("2026-03-15T09:00:00").unwrap(),
            TimezoneId::parse("Asia/Tokyo").unwrap(),
            Some(Amount::parse(Trimmed("9.99".into())).unwrap()),
            CurrencyCode::parse(Trimmed("USD".into())).unwrap(),
            1,
            now,
        );

        let actual = occurrence.set_action_state(OccurrenceActionState::CancellationDone, now);

        assert_eq!(
            actual,
            Err(DomainError::InvalidActionTransition {
                from: ActionState::Occurrence(OccurrenceActionState::Pending),
                to: ActionState::Occurrence(OccurrenceActionState::CancellationDone),
            })
        );
    }

    fn sample_terms_input() -> ContractTermsInput {
        ContractTermsInput {
            timezone_id: TimezoneId::parse("Asia/Tokyo").unwrap(),
            schedule_config: ContractScheduleConfig::Manual,
            service_start_at: LocalDate::parse("2026-03-01").unwrap(),
            free_trial_end_at: Some(LocalDate::parse("2026-03-14").unwrap()),
            first_charge_at: Some(LocalDate::parse("2026-03-15").unwrap()),
            billing_rule: Some(
                RecurrenceRule::new(
                    1,
                    RecurrenceUnit::Months,
                    LocalDate::parse("2026-03-15").unwrap(),
                )
                .unwrap(),
            ),
            renewal_rule: None,
            cancellation_deadline: None,
            cancellation_scheduled_at: None,
            service_end_at: None,
        }
    }

    #[test]
    fn contract_terms_update_preserves_identity_and_increments_version() {
        let now = UtcDateTime::parse("2026-03-01T00:00:00Z").unwrap();
        let later = UtcDateTime::parse("2026-03-10T00:00:00Z").unwrap();
        let contract = sample_contract(now);
        let mut terms =
            ContractTerms::new(contract.owner_id, contract.id, sample_terms_input(), 1, now)
                .unwrap();
        let original_id = terms.id;

        let updated_input = ContractTermsInput {
            timezone_id: TimezoneId::parse("America/New_York").unwrap(),
            schedule_config: ContractScheduleConfig::None,
            service_start_at: LocalDate::parse("2026-04-01").unwrap(),
            free_trial_end_at: None,
            first_charge_at: Some(LocalDate::parse("2026-04-01").unwrap()),
            billing_rule: None,
            renewal_rule: None,
            cancellation_deadline: Some(CancellationDeadline::Absolute(
                LocalDateTime::parse("2026-06-01T09:00:00").unwrap(),
            )),
            cancellation_scheduled_at: None,
            service_end_at: Some(LocalDate::parse("2026-12-31").unwrap()),
        };
        terms.update(updated_input, later).unwrap();

        assert_eq!(terms.id, original_id, "id must be immutable");
        assert_eq!(
            terms.contract_id, contract.id,
            "contract_id must be immutable"
        );
        assert_eq!(terms.version, 2, "version must be incremented");
        assert_eq!(terms.updated_at, later, "updated_at must reflect now");
        assert_eq!(
            terms.timezone_id,
            TimezoneId::parse("America/New_York").unwrap()
        );
        assert!(terms.free_trial_end_at.is_none());
        assert!(terms.cancellation_deadline.is_some());
        assert!(terms.service_end_at.is_some());
    }

    #[test]
    fn contract_record_update_coordinates_contract_and_terms() {
        let now = UtcDateTime::parse("2026-03-01T00:00:00Z").unwrap();
        let later = UtcDateTime::parse("2026-03-10T00:00:00Z").unwrap();
        let mut record = ContractRecord::new(
            UserId::new(),
            "Original",
            None,
            ContractState::Trial,
            None,
            sample_terms_input(),
            now,
        )
        .unwrap();
        let original_contract_id = record.contract.id;
        let original_terms_id = record.terms.id;

        record
            .update(
                "Updated",
                Some("notes".to_owned()),
                ContractState::Active,
                Some(
                    PricingSchedule::new(vec![PricingPhase {
                        amount: Amount::parse(Trimmed("19.99".into())).unwrap(),
                        currency: CurrencyCode::parse(Trimmed("JPY".into())).unwrap().unwrap(),
                        duration: PhaseDuration::Ongoing,
                    }])
                    .unwrap(),
                ),
                ContractTermsInput {
                    timezone_id: TimezoneId::parse("UTC").unwrap(),
                    schedule_config: ContractScheduleConfig::None,
                    service_start_at: LocalDate::parse("2026-04-01").unwrap(),
                    free_trial_end_at: None,
                    first_charge_at: None,
                    billing_rule: None,
                    renewal_rule: None,
                    cancellation_deadline: None,
                    cancellation_scheduled_at: None,
                    service_end_at: None,
                },
                later,
            )
            .unwrap();

        assert_eq!(record.contract.id, original_contract_id);
        assert_eq!(record.terms.id, original_terms_id);
        assert_eq!(record.contract.title.as_str(), "Updated");
        assert_eq!(record.contract.state, ContractState::Active);
        assert_eq!(record.contract.updated_at, later);
        assert_eq!(record.terms.version, 2);
        assert_eq!(record.terms.timezone_id, TimezoneId::parse("UTC").unwrap());
        assert_eq!(record.terms.updated_at, later);
    }

    fn sample_occurrence(occurrence_kind: OccurrenceKind, now: UtcDateTime) -> ContractOccurrence {
        ContractOccurrence::projected(
            UserId::new(),
            ContractId::new(),
            occurrence_kind,
            LocalDateTime::parse("2026-03-15T09:00:00").unwrap(),
            TimezoneId::parse("Asia/Tokyo").unwrap(),
            None,
            None,
            1,
            now,
        )
    }

    #[test]
    fn occurrence_notification_target_returns_2_day_offset_for_billing() {
        let now = UtcDateTime::parse("2026-03-01T00:00:00Z").unwrap();
        let occurrence = sample_occurrence(OccurrenceKind::Billing, now);
        let prefs = crate::NotificationPreferences::default_for(occurrence.owner_id);

        let target = occurrence
            .notification_target(&prefs, now)
            .unwrap()
            .unwrap();

        // Billing default = 2 days before
        assert_eq!(
            target.scheduled_local_at,
            LocalDateTime::parse("2026-03-13T09:00:00").unwrap()
        );
    }

    #[test]
    fn occurrence_notification_target_returns_some_for_free_trial_end() {
        let now = UtcDateTime::parse("2026-03-01T00:00:00Z").unwrap();
        let occurrence = sample_occurrence(OccurrenceKind::FreeTrialEnd, now);
        let prefs = crate::NotificationPreferences::default_for(occurrence.owner_id);

        // FreeTrialEnd default = 0 (notify at time of event)
        let result = occurrence.notification_target(&prefs, now).unwrap();
        let target = result.unwrap();
        assert_eq!(target.scheduled_local_at, occurrence.occurs_local_at);
    }

    #[test]
    fn occurrence_notification_target_returns_none_when_invalidated() {
        let now = UtcDateTime::parse("2026-03-01T00:00:00Z").unwrap();
        let mut occurrence = sample_occurrence(OccurrenceKind::Billing, now);
        occurrence.invalidate(now);
        let prefs = crate::NotificationPreferences::default_for(occurrence.owner_id);

        let result = occurrence.notification_target(&prefs, now).unwrap();
        assert!(result.is_none());
    }

    #[test]
    fn occurrence_notification_target_returns_none_when_action_state_is_not_pending() {
        let now = UtcDateTime::parse("2026-03-01T00:00:00Z").unwrap();
        let mut occurrence = sample_occurrence(OccurrenceKind::Billing, now);
        occurrence
            .set_action_state(OccurrenceActionState::Paid, now)
            .unwrap();
        let prefs = crate::NotificationPreferences::default_for(occurrence.owner_id);

        let result = occurrence.notification_target(&prefs, now).unwrap();
        assert!(result.is_none());
    }

    #[test]
    fn amount_parse_validates_decimal() {
        assert!(Amount::parse(Trimmed("".into())).is_err());
        assert!(Amount::parse(Trimmed("abc".into())).is_err());
        assert_eq!(
            Amount::parse(Trimmed("9.99".into())).unwrap().value(),
            Decimal::from_str("9.99").unwrap()
        );
        assert_eq!(
            Amount::parse(Trimmed(" 42 ".into())).unwrap().value(),
            Decimal::from_str("42").unwrap()
        );
    }

    #[test]
    fn occurrence_notification_target_returns_none_when_contract_preference_disabled() {
        let now = UtcDateTime::parse("2026-03-01T00:00:00Z").unwrap();
        let occurrence = sample_occurrence(OccurrenceKind::Billing, now);
        let mut prefs = crate::NotificationPreferences::default_for(occurrence.owner_id);
        prefs.contract_enabled = false;

        let result = occurrence.notification_target(&prefs, now).unwrap();
        assert!(result.is_none());
    }

    // ── CancellationDeadlineOffset ──────────────────────────────────────
    //
    // Deadline is measured backwards from the *end* of the renewal day
    // (i.e. renewal_date + 1 day at 00:00:00).

    #[test]
    fn offset_subtracts_hours_from_end_of_renewal_day() {
        let offset = CancellationDeadlineOffset::new(48).unwrap();
        let renewal = LocalDate::parse("2026-06-01").unwrap();

        let actual = offset.deadline_for(renewal).unwrap();

        // end of day = 2026-06-02 00:00, minus 48h = 2026-05-31 00:00
        assert_eq!(actual, LocalDateTime::parse("2026-05-31T00:00:00").unwrap());
    }

    #[test]
    fn offset_0h_yields_end_of_renewal_day() {
        let offset = CancellationDeadlineOffset::new(0).unwrap();
        let renewal = LocalDate::parse("2026-06-01").unwrap();

        let actual = offset.deadline_for(renewal).unwrap();

        // end of day = 2026-06-02 00:00, minus 0h = 2026-06-02 00:00
        assert_eq!(actual, LocalDateTime::parse("2026-06-02T00:00:00").unwrap());
    }

    #[test]
    fn offset_24h_yields_start_of_renewal_day() {
        let offset = CancellationDeadlineOffset::new(24).unwrap();
        let renewal = LocalDate::parse("2026-06-01").unwrap();

        let actual = offset.deadline_for(renewal).unwrap();

        // end of day = 2026-06-02 00:00, minus 24h = 2026-06-01 00:00
        assert_eq!(actual, LocalDateTime::parse("2026-06-01T00:00:00").unwrap());
    }

    #[test]
    fn offset_crosses_month_boundary() {
        let offset = CancellationDeadlineOffset::new(72).unwrap();
        let renewal = LocalDate::parse("2026-07-01").unwrap();

        let actual = offset.deadline_for(renewal).unwrap();

        // end of day = 2026-07-02 00:00, minus 72h = 2026-06-29 00:00
        assert_eq!(actual, LocalDateTime::parse("2026-06-29T00:00:00").unwrap());
    }

    #[test]
    fn offset_rejects_more_than_one_year() {
        let result = CancellationDeadlineOffset::new(8761);

        assert_eq!(
            result,
            Err(DomainError::InvalidRange {
                field: crate::RangeField::CancellationDeadlineHoursBefore,
            })
        );
    }

    #[test]
    fn offset_accepts_max_one_year() {
        assert!(CancellationDeadlineOffset::new(8760).is_ok());
    }

    // ── Projection with renewal mode ────────────────────────────────────

    #[test]
    fn projection_generates_cancellation_deadline_from_renewal_offset() {
        let now = UtcDateTime::parse("2026-03-01T00:00:00Z").unwrap();
        let contract = sample_contract(now);
        let terms = ContractTerms::new(
            contract.owner_id,
            contract.id,
            ContractTermsInput {
                timezone_id: TimezoneId::parse("Asia/Tokyo").unwrap(),
                schedule_config: ContractScheduleConfig::Manual,
                service_start_at: LocalDate::parse("2026-01-01").unwrap(),
                free_trial_end_at: None,
                first_charge_at: None,
                billing_rule: None,
                renewal_rule: Some(
                    RecurrenceRule::new(
                        1,
                        RecurrenceUnit::Years,
                        LocalDate::parse("2026-01-01").unwrap(),
                    )
                    .unwrap(),
                ),
                cancellation_deadline: Some(CancellationDeadline::Renewal(
                    CancellationDeadlineOffset::new(48).unwrap(),
                )),
                cancellation_scheduled_at: None,
                service_end_at: None,
            },
            1,
            now,
        )
        .unwrap();

        let occurrences = project_contract_occurrences(
            &contract,
            &terms,
            LocalDateTime::parse("2026-01-01T00:00:00").unwrap(),
            LocalDateTime::parse("2028-12-31T23:59:59").unwrap(),
            now,
        )
        .unwrap();
        let deadlines: Vec<String> = occurrences
            .iter()
            .filter(|o| o.occurrence_kind == OccurrenceKind::CancellationDeadline)
            .map(|o| o.occurs_local_at.iso_string().to_string())
            .collect();

        // renewal dates: 2027-01-01, 2028-01-01, 2029-01-01
        // deadlines: (renewal+1day)midnight - 48h
        assert_eq!(
            deadlines,
            vec![
                "2026-12-31T00:00:00".to_owned(), // 2027-01-02 00:00 - 48h
                "2027-12-31T00:00:00".to_owned(), // 2028-01-02 00:00 - 48h
                "2028-12-31T00:00:00".to_owned(), // 2029-01-02 00:00 - 48h
            ]
        );
    }

    // ── matches_renewal ──────────────────────────────────────────────

    #[test]
    fn matches_renewal_returns_true_when_no_target_month() {
        let offset = CancellationDeadlineOffset::new(48).unwrap();
        let date = LocalDate::parse("2026-06-15").unwrap();

        assert!(offset.matches_renewal(date));
    }

    #[test]
    fn matches_renewal_returns_true_when_month_matches() {
        let offset =
            CancellationDeadlineOffset::with_target_month(48, Some(Month::new(12).unwrap()))
                .unwrap();
        let date = LocalDate::parse("2026-12-01").unwrap();

        assert!(offset.matches_renewal(date));
    }

    #[test]
    fn matches_renewal_returns_false_when_month_differs() {
        let offset =
            CancellationDeadlineOffset::with_target_month(48, Some(Month::new(12).unwrap()))
                .unwrap();
        let date = LocalDate::parse("2026-06-01").unwrap();

        assert!(!offset.matches_renewal(date));
    }

    // ── Projection with target_month ─────────────────────────────────

    #[test]
    fn projection_filters_deadlines_by_target_month() {
        let now = UtcDateTime::parse("2026-03-01T00:00:00Z").unwrap();
        let contract = sample_contract(now);
        // 月次更新、12月のみ deadline を生成
        let terms = ContractTerms::new(
            contract.owner_id,
            contract.id,
            ContractTermsInput {
                timezone_id: TimezoneId::parse("Asia/Tokyo").unwrap(),
                schedule_config: ContractScheduleConfig::Manual,
                service_start_at: LocalDate::parse("2026-01-01").unwrap(),
                free_trial_end_at: None,
                first_charge_at: None,
                billing_rule: None,
                renewal_rule: Some(
                    RecurrenceRule::new(
                        1,
                        RecurrenceUnit::Months,
                        LocalDate::parse("2026-01-01").unwrap(),
                    )
                    .unwrap(),
                ),
                cancellation_deadline: Some(CancellationDeadline::Renewal(
                    CancellationDeadlineOffset::with_target_month(
                        48,
                        Some(Month::new(12).unwrap()),
                    )
                    .unwrap(),
                )),
                cancellation_scheduled_at: None,
                service_end_at: None,
            },
            1,
            now,
        )
        .unwrap();

        let occurrences = project_contract_occurrences(
            &contract,
            &terms,
            LocalDateTime::parse("2026-01-01T00:00:00").unwrap(),
            LocalDateTime::parse("2028-12-31T23:59:59").unwrap(),
            now,
        )
        .unwrap();
        let deadlines: Vec<String> = occurrences
            .iter()
            .filter(|o| o.occurrence_kind == OccurrenceKind::CancellationDeadline)
            .map(|o| o.occurs_local_at.iso_string().to_string())
            .collect();

        // 月次更新だが、12月の更新のみ deadline 生成
        // Offset+target_month は decisive → 最初の未来 deadline(2026-11-30)で cap
        assert_eq!(
            deadlines,
            vec![
                "2026-11-30T00:00:00".to_owned(), // 2026-12-02 00:00 - 48h
            ]
        );
    }

    #[test]
    fn projection_generates_all_deadlines_when_no_target_month() {
        let now = UtcDateTime::parse("2026-03-01T00:00:00Z").unwrap();
        let contract = sample_contract(now);
        // 四半期更新、target_month なし → 全更新に deadline
        let terms = ContractTerms::new(
            contract.owner_id,
            contract.id,
            ContractTermsInput {
                timezone_id: TimezoneId::parse("Asia/Tokyo").unwrap(),
                schedule_config: ContractScheduleConfig::Manual,
                service_start_at: LocalDate::parse("2026-01-01").unwrap(),
                free_trial_end_at: None,
                first_charge_at: None,
                billing_rule: None,
                renewal_rule: Some(
                    RecurrenceRule::new(
                        3,
                        RecurrenceUnit::Months,
                        LocalDate::parse("2026-01-01").unwrap(),
                    )
                    .unwrap(),
                ),
                cancellation_deadline: Some(CancellationDeadline::Renewal(
                    CancellationDeadlineOffset::new(48).unwrap(),
                )),
                cancellation_scheduled_at: None,
                service_end_at: None,
            },
            1,
            now,
        )
        .unwrap();

        let occurrences = project_contract_occurrences(
            &contract,
            &terms,
            LocalDateTime::parse("2026-01-01T00:00:00").unwrap(),
            LocalDateTime::parse("2027-06-30T23:59:59").unwrap(),
            now,
        )
        .unwrap();
        let deadline_count = occurrences
            .iter()
            .filter(|o| o.occurrence_kind == OccurrenceKind::CancellationDeadline)
            .count();

        // 四半期更新: 2026-04-01, 2026-07-01, 2026-10-01, 2027-01-01, 2027-04-01, 2027-07-01
        // すべてに deadline が生成される
        assert_eq!(deadline_count, 6);
    }

    #[rstest]
    #[case(OccurrenceKind::Billing, OccurrenceActionState::Paid)]
    #[case(OccurrenceKind::FirstCharge, OccurrenceActionState::Paid)]
    #[case(OccurrenceKind::Renewal, OccurrenceActionState::Renewed)]
    #[case(
        OccurrenceKind::CancellationDeadline,
        OccurrenceActionState::CancellationDone
    )]
    #[case(
        OccurrenceKind::CancellationScheduled,
        OccurrenceActionState::CancellationDone
    )]
    #[case(OccurrenceKind::ServiceEnd, OccurrenceActionState::CancellationDone)]
    #[case(OccurrenceKind::FreeTrialEnd, OccurrenceActionState::Completed)]
    fn completed_state_returns_correct_state(
        #[case] kind: OccurrenceKind,
        #[case] expected: OccurrenceActionState,
    ) {
        let now = UtcDateTime::parse("2026-03-07T00:00:00Z").unwrap();
        let occurrence = ContractOccurrence::projected(
            UserId::new(),
            ContractId::new(),
            kind,
            LocalDateTime::parse("2026-04-01T00:00:00").unwrap(),
            TimezoneId::parse("Asia/Tokyo").unwrap(),
            None,
            None,
            1,
            now,
        );
        assert_eq!(occurrence.completed_state(), expected);
    }

    fn sample_pending_occurrence(kind: OccurrenceKind, now: UtcDateTime) -> ContractOccurrence {
        // occurs_local_at in the future relative to `now` so projected() creates Pending state
        ContractOccurrence::projected(
            UserId::new(),
            ContractId::new(),
            kind,
            LocalDateTime::parse("2026-04-01T00:00:00").unwrap(),
            TimezoneId::parse("Asia/Tokyo").unwrap(),
            None,
            None,
            1,
            now,
        )
    }

    #[test]
    fn auto_complete_marks_past_pending_billing_as_paid() {
        let created = UtcDateTime::parse("2026-03-07T00:00:00Z").unwrap();
        let mut occurrence = sample_pending_occurrence(OccurrenceKind::Billing, created);
        assert_eq!(occurrence.action_state, OccurrenceActionState::Pending);

        // After occurrence time (2026-04-01T00:00 JST = 2026-03-31T15:00 UTC)
        let now = UtcDateTime::parse("2026-04-02T00:00:00Z").unwrap();
        assert!(occurrence.auto_complete(now).unwrap());
        assert_eq!(occurrence.action_state, OccurrenceActionState::Paid);
    }

    #[test]
    fn auto_complete_marks_past_pending_renewal_as_renewed() {
        let created = UtcDateTime::parse("2026-03-07T00:00:00Z").unwrap();
        let mut occurrence = sample_pending_occurrence(OccurrenceKind::Renewal, created);

        let now = UtcDateTime::parse("2026-04-02T00:00:00Z").unwrap();
        assert!(occurrence.auto_complete(now).unwrap());
        assert_eq!(occurrence.action_state, OccurrenceActionState::Renewed);
    }

    #[test]
    fn auto_complete_skips_future_occurrence() {
        let created = UtcDateTime::parse("2026-03-07T00:00:00Z").unwrap();
        let mut occurrence = sample_pending_occurrence(OccurrenceKind::Billing, created);

        // Before occurrence time
        let now = UtcDateTime::parse("2026-03-20T00:00:00Z").unwrap();
        assert!(!occurrence.auto_complete(now).unwrap());
        assert_eq!(occurrence.action_state, OccurrenceActionState::Pending);
    }

    #[test]
    fn auto_complete_skips_already_completed_occurrence() {
        let created = UtcDateTime::parse("2026-03-07T00:00:00Z").unwrap();
        let mut occurrence = sample_pending_occurrence(OccurrenceKind::Billing, created);
        occurrence
            .set_action_state(OccurrenceActionState::Paid, created)
            .unwrap();

        let now = UtcDateTime::parse("2026-04-02T00:00:00Z").unwrap();
        assert!(!occurrence.auto_complete(now).unwrap());
        assert_eq!(occurrence.action_state, OccurrenceActionState::Paid);
    }

    // ── CancellationDeadline::is_decisive ─────────────────────────────

    #[test]
    fn absolute_deadline_is_decisive() {
        let deadline =
            CancellationDeadline::Absolute(LocalDateTime::parse("2026-06-01T09:00:00").unwrap());
        assert!(deadline.is_decisive());
    }

    #[test]
    fn offset_with_target_month_is_decisive() {
        let deadline = CancellationDeadline::Renewal(
            CancellationDeadlineOffset::with_target_month(48, Some(Month::new(12).unwrap()))
                .unwrap(),
        );
        assert!(deadline.is_decisive());
    }

    #[test]
    fn offset_without_target_month_is_not_decisive() {
        let deadline = CancellationDeadline::Renewal(CancellationDeadlineOffset::new(48).unwrap());
        assert!(!deadline.is_decisive());
    }

    // ── decisive_deadline_cap ─────────────────────────────────────────

    #[test]
    fn decisive_cap_returns_none_when_no_deadline() {
        let now = UtcDateTime::parse("2026-03-01T00:00:00Z").unwrap();
        let tz = TimezoneId::parse("Asia/Tokyo").unwrap();

        let result = decisive_deadline_cap(None, None, None, tz, now).unwrap();
        assert!(result.is_none());
    }

    #[test]
    fn decisive_cap_returns_none_for_non_decisive_offset() {
        let now = UtcDateTime::parse("2026-03-01T00:00:00Z").unwrap();
        let tz = TimezoneId::parse("Asia/Tokyo").unwrap();
        let rule = RecurrenceRule::new(
            1,
            RecurrenceUnit::Years,
            LocalDate::parse("2026-01-01").unwrap(),
        )
        .unwrap();

        let result = decisive_deadline_cap(
            Some(CancellationDeadline::Renewal(
                CancellationDeadlineOffset::new(48).unwrap(),
            )),
            Some(&rule),
            None,
            tz,
            now,
        )
        .unwrap();
        assert!(result.is_none());
    }

    #[test]
    fn decisive_cap_returns_future_absolute_deadline() {
        let now = UtcDateTime::parse("2026-03-01T00:00:00Z").unwrap();
        let tz = TimezoneId::parse("Asia/Tokyo").unwrap();
        let at = LocalDateTime::parse("2026-06-01T09:00:00").unwrap();

        let result = decisive_deadline_cap(
            Some(CancellationDeadline::Absolute(at)),
            None,
            None,
            tz,
            now,
        )
        .unwrap();
        assert_eq!(result, Some(at));
    }

    #[test]
    fn decisive_cap_returns_none_for_past_absolute_deadline() {
        let now = UtcDateTime::parse("2026-06-02T00:00:00Z").unwrap();
        let tz = TimezoneId::parse("Asia/Tokyo").unwrap();
        let at = LocalDateTime::parse("2026-06-01T09:00:00").unwrap();

        let result = decisive_deadline_cap(
            Some(CancellationDeadline::Absolute(at)),
            None,
            None,
            tz,
            now,
        )
        .unwrap();
        assert!(result.is_none());
    }

    #[test]
    fn decisive_cap_returns_first_future_offset_with_target_month() {
        let now = UtcDateTime::parse("2026-03-01T00:00:00Z").unwrap();
        let tz = TimezoneId::parse("Asia/Tokyo").unwrap();
        let rule = RecurrenceRule::new(
            1,
            RecurrenceUnit::Months,
            LocalDate::parse("2026-01-01").unwrap(),
        )
        .unwrap();
        let offset =
            CancellationDeadlineOffset::with_target_month(48, Some(Month::new(12).unwrap()))
                .unwrap();

        let result = decisive_deadline_cap(
            Some(CancellationDeadline::Renewal(offset)),
            Some(&rule),
            None,
            tz,
            now,
        )
        .unwrap();
        // First December renewal = 2026-12-01, deadline = 2026-12-02 00:00 - 48h = 2026-11-30 00:00
        assert_eq!(
            result,
            Some(LocalDateTime::parse("2026-11-30T00:00:00").unwrap())
        );
    }

    #[test]
    fn decisive_cap_skips_past_offset_deadlines() {
        // now is after the first December deadline but before the second
        let now = UtcDateTime::parse("2026-12-15T00:00:00Z").unwrap();
        let tz = TimezoneId::parse("Asia/Tokyo").unwrap();
        let rule = RecurrenceRule::new(
            1,
            RecurrenceUnit::Months,
            LocalDate::parse("2026-01-01").unwrap(),
        )
        .unwrap();
        let offset =
            CancellationDeadlineOffset::with_target_month(48, Some(Month::new(12).unwrap()))
                .unwrap();

        let result = decisive_deadline_cap(
            Some(CancellationDeadline::Renewal(offset)),
            Some(&rule),
            None,
            tz,
            now,
        )
        .unwrap();
        // Second December renewal = 2027-12-01, deadline = 2027-11-30 00:00
        assert_eq!(
            result,
            Some(LocalDateTime::parse("2027-11-30T00:00:00").unwrap())
        );
    }

    #[test]
    fn decisive_cap_returns_future_trial_end_deadline() {
        let now = UtcDateTime::parse("2026-03-01T00:00:00Z").unwrap();
        let tz = TimezoneId::parse("Asia/Tokyo").unwrap();
        let free_trial_end_at = LocalDate::parse("2026-04-01").unwrap();
        let offset = TrialEndOffset::new(6).unwrap();

        let result = decisive_deadline_cap(
            Some(CancellationDeadline::TrialEnd(offset)),
            None,
            Some(free_trial_end_at),
            tz,
            now,
        )
        .unwrap();
        // 2026-04-02 00:00 - 6h = 2026-04-01 18:00
        assert_eq!(
            result,
            Some(LocalDateTime::parse("2026-04-01T18:00:00").unwrap())
        );
    }

    #[test]
    fn decisive_cap_returns_none_for_past_trial_end_deadline() {
        let now = UtcDateTime::parse("2026-05-01T00:00:00Z").unwrap();
        let tz = TimezoneId::parse("Asia/Tokyo").unwrap();
        let free_trial_end_at = LocalDate::parse("2026-04-01").unwrap();
        let offset = TrialEndOffset::new(6).unwrap();

        let result = decisive_deadline_cap(
            Some(CancellationDeadline::TrialEnd(offset)),
            None,
            Some(free_trial_end_at),
            tz,
            now,
        )
        .unwrap();
        assert!(result.is_none());
    }

    #[test]
    fn decisive_cap_returns_none_for_trial_end_without_free_trial_end_at() {
        let now = UtcDateTime::parse("2026-03-01T00:00:00Z").unwrap();
        let tz = TimezoneId::parse("Asia/Tokyo").unwrap();
        let offset = TrialEndOffset::new(6).unwrap();

        let result = decisive_deadline_cap(
            Some(CancellationDeadline::TrialEnd(offset)),
            None,
            None,
            tz,
            now,
        )
        .unwrap();
        assert!(result.is_none());
    }

    // ── Projection integration with decisive cap ──────────────────────

    #[test]
    fn projection_caps_recurring_at_future_absolute_deadline() {
        let now = UtcDateTime::parse("2026-03-01T00:00:00Z").unwrap();
        let contract = Contract::new(
            UserId::new(),
            "Service",
            None,
            ContractState::Active,
            Some(
                PricingSchedule::new(vec![PricingPhase {
                    amount: Amount::parse(Trimmed("10.00".into())).unwrap(),
                    currency: CurrencyCode::parse(Trimmed("USD".into())).unwrap().unwrap(),
                    duration: PhaseDuration::Ongoing,
                }])
                .unwrap(),
            ),
            now,
        )
        .unwrap();
        let terms = ContractTerms::new(
            contract.owner_id,
            contract.id,
            ContractTermsInput {
                timezone_id: TimezoneId::parse("Asia/Tokyo").unwrap(),
                schedule_config: ContractScheduleConfig::Manual,
                service_start_at: LocalDate::parse("2026-01-01").unwrap(),
                free_trial_end_at: None,
                first_charge_at: Some(LocalDate::parse("2026-01-15").unwrap()),
                billing_rule: Some(
                    RecurrenceRule::new(
                        1,
                        RecurrenceUnit::Months,
                        LocalDate::parse("2026-01-15").unwrap(),
                    )
                    .unwrap(),
                ),
                renewal_rule: Some(
                    RecurrenceRule::new(
                        1,
                        RecurrenceUnit::Months,
                        LocalDate::parse("2026-01-01").unwrap(),
                    )
                    .unwrap(),
                ),
                cancellation_deadline: Some(CancellationDeadline::Absolute(
                    LocalDateTime::parse("2026-06-01T09:00:00").unwrap(),
                )),
                cancellation_scheduled_at: None,
                service_end_at: None,
            },
            1,
            now,
        )
        .unwrap();

        let occurrences = project_contract_occurrences(
            &contract,
            &terms,
            LocalDateTime::parse("2026-03-01T00:00:00").unwrap(),
            LocalDateTime::parse("2026-12-31T23:59:59").unwrap(),
            now,
        )
        .unwrap();
        let kinds: Vec<(OccurrenceKind, String)> = occurrences
            .iter()
            .map(|o| {
                (
                    o.occurrence_kind,
                    o.occurs_local_at.iso_string().to_string(),
                )
            })
            .collect();

        // cap = 2026-06-01T09:00, horizon = 2026-12-31T23:59:59
        // Billing: Mar-15, Apr-15, May-15 before cap; Jun-15 AFTER cap → excluded
        // Renewal (monthly): Mar-01, Apr-01, May-01, Jun-01 before cap; Jul-01 AFTER → excluded
        //   (Jun-01 00:00 < cap 06-01 09:00 → included)
        // CancellationDeadline(Absolute): one-off, uses effective_end → included
        assert_eq!(
            kinds,
            vec![
                (OccurrenceKind::Renewal, "2026-03-01T00:00:00".to_owned()),
                (OccurrenceKind::Billing, "2026-03-15T00:00:00".to_owned()),
                (OccurrenceKind::Renewal, "2026-04-01T00:00:00".to_owned()),
                (OccurrenceKind::Billing, "2026-04-15T00:00:00".to_owned()),
                (OccurrenceKind::Renewal, "2026-05-01T00:00:00".to_owned()),
                (OccurrenceKind::Billing, "2026-05-15T00:00:00".to_owned()),
                (OccurrenceKind::Renewal, "2026-06-01T00:00:00".to_owned()),
                (
                    OccurrenceKind::CancellationDeadline,
                    "2026-06-01T09:00:00".to_owned()
                ),
            ]
        );
    }

    #[test]
    fn projection_does_not_cap_when_absolute_deadline_is_past() {
        let now = UtcDateTime::parse("2026-07-01T00:00:00Z").unwrap();
        let contract = Contract::new(
            UserId::new(),
            "Service",
            None,
            ContractState::Active,
            Some(
                PricingSchedule::new(vec![PricingPhase {
                    amount: Amount::parse(Trimmed("10.00".into())).unwrap(),
                    currency: CurrencyCode::parse(Trimmed("USD".into())).unwrap().unwrap(),
                    duration: PhaseDuration::Ongoing,
                }])
                .unwrap(),
            ),
            now,
        )
        .unwrap();
        let terms = ContractTerms::new(
            contract.owner_id,
            contract.id,
            ContractTermsInput {
                timezone_id: TimezoneId::parse("Asia/Tokyo").unwrap(),
                schedule_config: ContractScheduleConfig::Manual,
                service_start_at: LocalDate::parse("2026-01-01").unwrap(),
                free_trial_end_at: None,
                first_charge_at: Some(LocalDate::parse("2026-01-15").unwrap()),
                billing_rule: Some(
                    RecurrenceRule::new(
                        1,
                        RecurrenceUnit::Months,
                        LocalDate::parse("2026-01-15").unwrap(),
                    )
                    .unwrap(),
                ),
                renewal_rule: None,
                cancellation_deadline: Some(CancellationDeadline::Absolute(
                    LocalDateTime::parse("2026-06-01T09:00:00").unwrap(),
                )),
                cancellation_scheduled_at: None,
                service_end_at: None,
            },
            1,
            now,
        )
        .unwrap();

        let occurrences = project_contract_occurrences(
            &contract,
            &terms,
            LocalDateTime::parse("2026-07-01T00:00:00").unwrap(),
            LocalDateTime::parse("2026-09-30T23:59:59").unwrap(),
            now,
        )
        .unwrap();
        let billing_count = occurrences
            .iter()
            .filter(|o| o.occurrence_kind == OccurrenceKind::Billing)
            .count();

        // Past deadline → no cap → billing continues: Jul, Aug, Sep
        assert_eq!(billing_count, 3);
    }

    #[test]
    fn projection_does_not_cap_for_rolling_offset() {
        let now = UtcDateTime::parse("2026-03-01T00:00:00Z").unwrap();
        let contract = Contract::new(
            UserId::new(),
            "Service",
            None,
            ContractState::Active,
            Some(
                PricingSchedule::new(vec![PricingPhase {
                    amount: Amount::parse(Trimmed("10.00".into())).unwrap(),
                    currency: CurrencyCode::parse(Trimmed("USD".into())).unwrap().unwrap(),
                    duration: PhaseDuration::Ongoing,
                }])
                .unwrap(),
            ),
            now,
        )
        .unwrap();
        let terms = ContractTerms::new(
            contract.owner_id,
            contract.id,
            ContractTermsInput {
                timezone_id: TimezoneId::parse("Asia/Tokyo").unwrap(),
                schedule_config: ContractScheduleConfig::Manual,
                service_start_at: LocalDate::parse("2026-01-01").unwrap(),
                free_trial_end_at: None,
                first_charge_at: Some(LocalDate::parse("2026-01-15").unwrap()),
                billing_rule: Some(
                    RecurrenceRule::new(
                        1,
                        RecurrenceUnit::Months,
                        LocalDate::parse("2026-01-15").unwrap(),
                    )
                    .unwrap(),
                ),
                renewal_rule: Some(
                    RecurrenceRule::new(
                        1,
                        RecurrenceUnit::Years,
                        LocalDate::parse("2026-01-01").unwrap(),
                    )
                    .unwrap(),
                ),
                cancellation_deadline: Some(CancellationDeadline::Renewal(
                    CancellationDeadlineOffset::new(48).unwrap(),
                )),
                cancellation_scheduled_at: None,
                service_end_at: None,
            },
            1,
            now,
        )
        .unwrap();

        let occurrences = project_contract_occurrences(
            &contract,
            &terms,
            LocalDateTime::parse("2026-03-01T00:00:00").unwrap(),
            LocalDateTime::parse("2026-06-30T23:59:59").unwrap(),
            now,
        )
        .unwrap();
        let billing_count = occurrences
            .iter()
            .filter(|o| o.occurrence_kind == OccurrenceKind::Billing)
            .count();

        // Rolling offset is NOT decisive → no cap → billing: Mar, Apr, May, Jun
        assert_eq!(billing_count, 4);
    }

    #[test]
    fn projection_caps_offset_with_target_month_deadlines() {
        let now = UtcDateTime::parse("2026-03-01T00:00:00Z").unwrap();
        let contract = Contract::new(
            UserId::new(),
            "Service",
            None,
            ContractState::Active,
            Some(
                PricingSchedule::new(vec![PricingPhase {
                    amount: Amount::parse(Trimmed("10.00".into())).unwrap(),
                    currency: CurrencyCode::parse(Trimmed("USD".into())).unwrap().unwrap(),
                    duration: PhaseDuration::Ongoing,
                }])
                .unwrap(),
            ),
            now,
        )
        .unwrap();
        // Monthly renewal + billing, offset+target_month(December) → decisive
        let terms = ContractTerms::new(
            contract.owner_id,
            contract.id,
            ContractTermsInput {
                timezone_id: TimezoneId::parse("Asia/Tokyo").unwrap(),
                schedule_config: ContractScheduleConfig::Manual,
                service_start_at: LocalDate::parse("2026-01-01").unwrap(),
                free_trial_end_at: None,
                first_charge_at: Some(LocalDate::parse("2026-01-15").unwrap()),
                billing_rule: Some(
                    RecurrenceRule::new(
                        1,
                        RecurrenceUnit::Months,
                        LocalDate::parse("2026-01-15").unwrap(),
                    )
                    .unwrap(),
                ),
                renewal_rule: Some(
                    RecurrenceRule::new(
                        1,
                        RecurrenceUnit::Months,
                        LocalDate::parse("2026-01-01").unwrap(),
                    )
                    .unwrap(),
                ),
                cancellation_deadline: Some(CancellationDeadline::Renewal(
                    CancellationDeadlineOffset::with_target_month(
                        48,
                        Some(Month::new(12).unwrap()),
                    )
                    .unwrap(),
                )),
                cancellation_scheduled_at: None,
                service_end_at: None,
            },
            1,
            now,
        )
        .unwrap();

        let occurrences = project_contract_occurrences(
            &contract,
            &terms,
            LocalDateTime::parse("2026-03-01T00:00:00").unwrap(),
            LocalDateTime::parse("2027-12-31T23:59:59").unwrap(),
            now,
        )
        .unwrap();

        // Cap = first future deadline for December renewal
        // Monthly renewal from 2026-01-01: occurrence_at(11) = 2026-12-01
        // deadline = 2026-12-02 00:00 - 48h = 2026-11-30 00:00
        // recurring_end = min(2027-12-31T23:59:59, 2026-11-30T00:00:00) = 2026-11-30T00:00:00
        let billing_dates: Vec<String> = occurrences
            .iter()
            .filter(|o| o.occurrence_kind == OccurrenceKind::Billing)
            .map(|o| o.occurs_local_at.iso_string().to_string())
            .collect();
        let deadline_count = occurrences
            .iter()
            .filter(|o| o.occurrence_kind == OccurrenceKind::CancellationDeadline)
            .count();

        // Billing capped at 2026-11-30: Mar-15 through Nov-15 = 9 months
        assert_eq!(billing_dates.len(), 9);
        assert_eq!(billing_dates.last().unwrap(), "2026-11-15T00:00:00");

        // Renewal also capped: Mar-01 through Nov-01 = 9 months
        // Without cap, renewals would continue to 2027-12-31 (horizon) = 22 months
        let renewal_dates: Vec<String> = occurrences
            .iter()
            .filter(|o| o.occurrence_kind == OccurrenceKind::Renewal)
            .map(|o| o.occurs_local_at.iso_string().to_string())
            .collect();
        assert_eq!(renewal_dates.len(), 9);
        assert_eq!(renewal_dates.last().unwrap(), "2026-11-01T00:00:00");

        // One deadline emitted (2026-11-30 == recurring_end, within range)
        assert_eq!(deadline_count, 1);
    }

    #[test]
    fn trial_end_offset_deadline_calculation() {
        let offset = TrialEndOffset::new(6).unwrap();
        let free_trial_end = LocalDate::parse("2026-03-14").unwrap();
        let deadline = offset.deadline_for(free_trial_end).unwrap();
        // next_day = 2026-03-15 midnight, minus 6 hours = 2026-03-14T18:00:00
        assert_eq!(
            deadline,
            LocalDateTime::parse("2026-03-14T18:00:00").unwrap()
        );
    }

    #[test]
    fn trial_end_offset_accepts_zero() {
        let offset = TrialEndOffset::new(0).unwrap();
        assert_eq!(offset.hours(), 0);
    }

    #[test]
    fn trial_end_offset_accepts_max() {
        let offset = TrialEndOffset::new(8760).unwrap();
        assert_eq!(offset.hours(), 8760);
    }

    #[test]
    fn trial_end_offset_rejects_over_max() {
        assert_eq!(
            TrialEndOffset::new(8761),
            Err(DomainError::InvalidRange {
                field: crate::RangeField::CancellationDeadlineHoursBefore,
            })
        );
    }

    #[test]
    fn trial_end_is_always_decisive() {
        let deadline = CancellationDeadline::TrialEnd(TrialEndOffset::new(6).unwrap());
        assert!(deadline.is_decisive());
    }

    #[test]
    fn projection_generates_cancellation_deadline_from_trial_end() {
        let now = UtcDateTime::parse("2026-03-01T00:00:00Z").unwrap();
        let contract = sample_contract(now);
        let terms = ContractTerms::new(
            contract.owner_id,
            contract.id,
            ContractTermsInput {
                timezone_id: TimezoneId::parse("Asia/Tokyo").unwrap(),
                schedule_config: ContractScheduleConfig::None,
                service_start_at: LocalDate::parse("2026-03-01").unwrap(),
                free_trial_end_at: Some(LocalDate::parse("2026-03-14").unwrap()),
                first_charge_at: None,
                billing_rule: None,
                renewal_rule: None,
                cancellation_deadline: Some(CancellationDeadline::TrialEnd(
                    TrialEndOffset::new(6).unwrap(),
                )),
                cancellation_scheduled_at: None,
                service_end_at: None,
            },
            1,
            now,
        )
        .unwrap();

        let occurrences = project_contract_occurrences(
            &contract,
            &terms,
            LocalDateTime::parse("2026-03-01T00:00:00").unwrap(),
            LocalDateTime::parse("2026-04-30T23:59:59").unwrap(),
            now,
        )
        .unwrap();
        let deadline_dates: Vec<String> = occurrences
            .iter()
            .filter(|o| o.occurrence_kind == OccurrenceKind::CancellationDeadline)
            .map(|o| o.occurs_local_at.iso_string().to_string())
            .collect();

        assert_eq!(deadline_dates, vec!["2026-03-14T18:00:00"]);
    }

    #[test]
    fn contract_terms_rejects_trial_end_without_free_trial_end_at() {
        let now = UtcDateTime::parse("2026-03-01T00:00:00Z").unwrap();
        let contract = sample_contract(now);
        let result = ContractTerms::new(
            contract.owner_id,
            contract.id,
            ContractTermsInput {
                timezone_id: TimezoneId::parse("Asia/Tokyo").unwrap(),
                schedule_config: ContractScheduleConfig::None,
                service_start_at: LocalDate::parse("2026-03-01").unwrap(),
                free_trial_end_at: None,
                first_charge_at: None,
                billing_rule: None,
                renewal_rule: None,
                cancellation_deadline: Some(CancellationDeadline::TrialEnd(
                    TrialEndOffset::new(6).unwrap(),
                )),
                cancellation_scheduled_at: None,
                service_end_at: None,
            },
            1,
            now,
        );

        assert_eq!(
            result.unwrap_err(),
            DomainError::MissingFreeTrialEndAtForTrialEnd
        );
    }

    #[test]
    fn contract_terms_rejects_renewal_without_renewal_rule() {
        let now = UtcDateTime::parse("2026-03-01T00:00:00Z").unwrap();
        let contract = sample_contract(now);
        let result = ContractTerms::new(
            contract.owner_id,
            contract.id,
            ContractTermsInput {
                timezone_id: TimezoneId::parse("Asia/Tokyo").unwrap(),
                schedule_config: ContractScheduleConfig::None,
                service_start_at: LocalDate::parse("2026-03-01").unwrap(),
                free_trial_end_at: None,
                first_charge_at: None,
                billing_rule: None,
                renewal_rule: None,
                cancellation_deadline: Some(CancellationDeadline::Renewal(
                    CancellationDeadlineOffset::new(48).unwrap(),
                )),
                cancellation_scheduled_at: None,
                service_end_at: None,
            },
            1,
            now,
        );

        assert_eq!(
            result.unwrap_err(),
            DomainError::MissingRenewalRuleForRenewal
        );
    }

    #[test]
    fn decisive_deadline_cap_for_trial_end() {
        let now = UtcDateTime::parse("2026-03-01T00:00:00Z").unwrap();
        let contract = sample_contract(now);
        let terms = ContractTerms::new(
            contract.owner_id,
            contract.id,
            ContractTermsInput {
                timezone_id: TimezoneId::parse("Asia/Tokyo").unwrap(),
                schedule_config: ContractScheduleConfig::Manual,
                service_start_at: LocalDate::parse("2026-03-01").unwrap(),
                free_trial_end_at: Some(LocalDate::parse("2026-03-14").unwrap()),
                first_charge_at: Some(LocalDate::parse("2026-03-15").unwrap()),
                billing_rule: Some(
                    RecurrenceRule::new(
                        1,
                        RecurrenceUnit::Months,
                        LocalDate::parse("2026-03-15").unwrap(),
                    )
                    .unwrap(),
                ),
                renewal_rule: Some(
                    RecurrenceRule::new(
                        1,
                        RecurrenceUnit::Years,
                        LocalDate::parse("2026-03-01").unwrap(),
                    )
                    .unwrap(),
                ),
                cancellation_deadline: Some(CancellationDeadline::TrialEnd(
                    TrialEndOffset::new(6).unwrap(),
                )),
                cancellation_scheduled_at: None,
                service_end_at: None,
            },
            1,
            now,
        )
        .unwrap();

        let occurrences = project_contract_occurrences(
            &contract,
            &terms,
            LocalDateTime::parse("2026-03-01T00:00:00").unwrap(),
            LocalDateTime::parse("2027-12-31T23:59:59").unwrap(),
            now,
        )
        .unwrap();

        // Trial end deadline = 2026-03-14T18:00:00 (6h before midnight of 2026-03-15)
        // This is decisive, so recurring occurrences should be capped at 2026-03-14T18:00:00
        // Billing at 2026-03-15T00:00:00 > cap, so no billing occurrences appear
        let billing_dates: Vec<String> = occurrences
            .iter()
            .filter(|o| o.occurrence_kind == OccurrenceKind::Billing)
            .map(|o| o.occurs_local_at.iso_string().to_string())
            .collect();
        assert!(billing_dates.is_empty());

        // The cancellation deadline itself should be present
        let deadline_dates: Vec<String> = occurrences
            .iter()
            .filter(|o| o.occurrence_kind == OccurrenceKind::CancellationDeadline)
            .map(|o| o.occurs_local_at.iso_string().to_string())
            .collect();
        assert_eq!(deadline_dates, vec!["2026-03-14T18:00:00"]);
    }

    // ── PricingSchedule invariant tests ──────────────────────────────

    #[test]
    fn pricing_schedule_rejects_empty_phases() {
        let result = PricingSchedule::new(vec![]);
        assert_eq!(result, Err(DomainError::EmptyPricingSchedule));
    }

    #[test]
    fn pricing_schedule_rejects_last_phase_limited() {
        let result = PricingSchedule::new(vec![PricingPhase {
            amount: Amount::parse(Trimmed("100".into())).unwrap(),
            currency: CurrencyCode::parse(Trimmed("JPY".into())).unwrap().unwrap(),
            duration: PhaseDuration::Limited {
                cycles: BillingCycleCount::new(3).unwrap(),
            },
        }]);
        assert_eq!(result, Err(DomainError::LastPhaseMustBeOngoing));
    }

    #[test]
    fn pricing_schedule_rejects_ongoing_in_middle() {
        let result = PricingSchedule::new(vec![
            PricingPhase {
                amount: Amount::parse(Trimmed("100".into())).unwrap(),
                currency: CurrencyCode::parse(Trimmed("JPY".into())).unwrap().unwrap(),
                duration: PhaseDuration::Ongoing,
            },
            PricingPhase {
                amount: Amount::parse(Trimmed("200".into())).unwrap(),
                currency: CurrencyCode::parse(Trimmed("JPY".into())).unwrap().unwrap(),
                duration: PhaseDuration::Ongoing,
            },
        ]);
        assert_eq!(result, Err(DomainError::OngoingPhaseMustBeLast));
    }

    #[test]
    fn pricing_schedule_accepts_single_ongoing() {
        let result = PricingSchedule::new(vec![PricingPhase {
            amount: Amount::parse(Trimmed("500".into())).unwrap(),
            currency: CurrencyCode::parse(Trimmed("JPY".into())).unwrap().unwrap(),
            duration: PhaseDuration::Ongoing,
        }]);
        assert!(result.is_ok());
    }

    #[test]
    fn pricing_schedule_accepts_limited_then_ongoing() {
        let result = PricingSchedule::new(vec![
            PricingPhase {
                amount: Amount::parse(Trimmed("500".into())).unwrap(),
                currency: CurrencyCode::parse(Trimmed("JPY".into())).unwrap().unwrap(),
                duration: PhaseDuration::Limited {
                    cycles: BillingCycleCount::new(3).unwrap(),
                },
            },
            PricingPhase {
                amount: Amount::parse(Trimmed("1000".into())).unwrap(),
                currency: CurrencyCode::parse(Trimmed("JPY".into())).unwrap().unwrap(),
                duration: PhaseDuration::Ongoing,
            },
        ]);
        assert!(result.is_ok());
    }

    #[test]
    fn pricing_schedule_deserialization_validates_invariants() {
        // Empty array should fail deserialization
        let mut bytes = b"[]".to_vec();
        let result: Result<PricingSchedule, _> = simd_json::serde::from_slice(&mut bytes);
        assert!(result.is_err());

        // Last phase limited should fail deserialization
        let mut bytes =
            br#"[{"amount":"100","currency":"JPY","duration":{"type":"limited","cycles":3}}]"#
                .to_vec();
        let result: Result<PricingSchedule, _> = simd_json::serde::from_slice(&mut bytes);
        assert!(result.is_err());

        // Valid single ongoing should succeed
        let mut bytes =
            br#"[{"amount":"500","currency":"JPY","duration":{"type":"ongoing"}}]"#.to_vec();
        let result: Result<PricingSchedule, _> = simd_json::serde::from_slice(&mut bytes);
        assert!(result.is_ok());
    }

    // ── amount_at_cycle tests ────────────────────────────────────────

    #[test]
    fn amount_at_cycle_single_ongoing_returns_same_amount() {
        let ps = PricingSchedule::new(vec![PricingPhase {
            amount: Amount::parse(Trimmed("1000".into())).unwrap(),
            currency: CurrencyCode::parse(Trimmed("JPY".into())).unwrap().unwrap(),
            duration: PhaseDuration::Ongoing,
        }])
        .unwrap();

        for i in 0..5 {
            let (amt, _) = ps.amount_at_cycle(i);
            assert_eq!(amt, Amount::parse(Trimmed("1000".into())).unwrap());
        }
    }

    #[test]
    fn amount_at_cycle_multi_phase_returns_correct_amounts() {
        let ps = PricingSchedule::new(vec![
            PricingPhase {
                amount: Amount::parse(Trimmed("500".into())).unwrap(),
                currency: CurrencyCode::parse(Trimmed("JPY".into())).unwrap().unwrap(),
                duration: PhaseDuration::Limited {
                    cycles: BillingCycleCount::new(3).unwrap(),
                },
            },
            PricingPhase {
                amount: Amount::parse(Trimmed("1000".into())).unwrap(),
                currency: CurrencyCode::parse(Trimmed("JPY".into())).unwrap().unwrap(),
                duration: PhaseDuration::Ongoing,
            },
        ])
        .unwrap();

        // Cycles 0, 1, 2 → phase 0 (Limited 3)
        for i in 0..3 {
            let (amt, _) = ps.amount_at_cycle(i);
            assert_eq!(
                amt,
                Amount::parse(Trimmed("500".into())).unwrap(),
                "cycle {i}"
            );
        }
        // Cycles 3+ → phase 1 (Ongoing)
        for i in 3..6 {
            let (amt, _) = ps.amount_at_cycle(i);
            assert_eq!(
                amt,
                Amount::parse(Trimmed("1000".into())).unwrap(),
                "cycle {i}"
            );
        }
    }

    #[test]
    fn amount_at_cycle_at_boundary() {
        let ps = PricingSchedule::new(vec![
            PricingPhase {
                amount: Amount::parse(Trimmed("100".into())).unwrap(),
                currency: CurrencyCode::parse(Trimmed("JPY".into())).unwrap().unwrap(),
                duration: PhaseDuration::Limited {
                    cycles: BillingCycleCount::new(1).unwrap(),
                },
            },
            PricingPhase {
                amount: Amount::parse(Trimmed("200".into())).unwrap(),
                currency: CurrencyCode::parse(Trimmed("JPY".into())).unwrap().unwrap(),
                duration: PhaseDuration::Ongoing,
            },
        ])
        .unwrap();

        let (amt0, _) = ps.amount_at_cycle(0);
        assert_eq!(amt0, Amount::parse(Trimmed("100".into())).unwrap());
        let (amt1, _) = ps.amount_at_cycle(1);
        assert_eq!(amt1, Amount::parse(Trimmed("200".into())).unwrap());
    }

    // ── Projection with multi-phase billing ──────────────────────────

    #[test]
    fn projection_multi_phase_billing_gets_correct_snapshots() {
        let now = UtcDateTime::parse("2026-03-01T00:00:00Z").unwrap();
        let ps = PricingSchedule::new(vec![
            PricingPhase {
                amount: Amount::parse(Trimmed("500".into())).unwrap(),
                currency: CurrencyCode::parse(Trimmed("JPY".into())).unwrap().unwrap(),
                duration: PhaseDuration::Limited {
                    cycles: BillingCycleCount::new(2).unwrap(),
                },
            },
            PricingPhase {
                amount: Amount::parse(Trimmed("1000".into())).unwrap(),
                currency: CurrencyCode::parse(Trimmed("JPY".into())).unwrap().unwrap(),
                duration: PhaseDuration::Ongoing,
            },
        ])
        .unwrap();
        let contract = Contract::new(
            UserId::new(),
            "Service",
            None,
            ContractState::Active,
            Some(ps),
            now,
        )
        .unwrap();
        let terms = ContractTerms::new(
            contract.owner_id,
            contract.id,
            ContractTermsInput {
                timezone_id: TimezoneId::parse("Asia/Tokyo").unwrap(),
                schedule_config: ContractScheduleConfig::Manual,
                service_start_at: LocalDate::parse("2026-03-01").unwrap(),
                free_trial_end_at: None,
                first_charge_at: Some(LocalDate::parse("2026-03-15").unwrap()),
                billing_rule: Some(
                    RecurrenceRule::new(
                        1,
                        RecurrenceUnit::Months,
                        LocalDate::parse("2026-03-15").unwrap(),
                    )
                    .unwrap(),
                ),
                renewal_rule: None,
                cancellation_deadline: None,
                cancellation_scheduled_at: None,
                service_end_at: None,
            },
            1,
            now,
        )
        .unwrap();

        let occurrences = project_contract_occurrences(
            &contract,
            &terms,
            LocalDateTime::parse("2026-03-01T00:00:00").unwrap(),
            LocalDateTime::parse("2026-07-31T23:59:59").unwrap(),
            now,
        )
        .unwrap();

        let billing: Vec<(String, String)> = occurrences
            .iter()
            .filter(|o| o.occurrence_kind == OccurrenceKind::Billing)
            .map(|o| {
                (
                    o.occurs_local_at.iso_string().to_string(),
                    o.amount_snapshot.unwrap().to_string(),
                )
            })
            .collect();

        // first_charge_at = billing_rule.anchor_at → start_index = 1
        // index 1 → cycle 1: still in phase 0 (cycles < 2) → 500
        // index 2 → cycle 2: phase 1 (ongoing) → 1000
        // index 3 → cycle 3: phase 1 → 1000
        // index 4 → cycle 4: phase 1 → 1000
        assert_eq!(
            billing,
            vec![
                ("2026-04-15T00:00:00".to_owned(), "500".to_owned()),
                ("2026-05-15T00:00:00".to_owned(), "1000".to_owned()),
                ("2026-06-15T00:00:00".to_owned(), "1000".to_owned()),
                ("2026-07-15T00:00:00".to_owned(), "1000".to_owned()),
            ]
        );

        // FirstCharge occurrence should use amount_at_cycle(0) → 500
        let first_charge = occurrences
            .iter()
            .find(|o| o.occurrence_kind == OccurrenceKind::FirstCharge)
            .unwrap();
        assert_eq!(first_charge.amount_snapshot.unwrap().to_string(), "500");
    }

    #[test]
    fn billing_cycle_count_rejects_zero() {
        assert_eq!(
            BillingCycleCount::new(0),
            Err(DomainError::InvalidRange {
                field: crate::RangeField::BillingCycleCount,
            })
        );
    }

    #[test]
    fn billing_cycle_count_accepts_positive() {
        let count = BillingCycleCount::new(5).unwrap();
        assert_eq!(count.get(), 5);
    }

    #[test]
    fn all_default_lead_times_are_within_max() {
        let all_kinds = [
            OccurrenceKind::FreeTrialEnd,
            OccurrenceKind::FirstCharge,
            OccurrenceKind::CancellationDeadline,
            OccurrenceKind::Billing,
            OccurrenceKind::Renewal,
            OccurrenceKind::CancellationScheduled,
            OccurrenceKind::ServiceEnd,
        ];
        for kind in all_kinds {
            // default_lead_time() calls NotificationLeadTime::new() which
            // validates against MAX_NOTIFICATION_MINUTES — this must not panic.
            let _ = kind.default_lead_time();
        }
    }

    #[test]
    fn each_occurrence_kind_has_the_correct_default_lead_time() {
        // Specification: each kind's default lead time in minutes.
        // These values drive when users are notified — changing them is a
        // user-visible behaviour change.
        assert_eq!(
            OccurrenceKind::FreeTrialEnd.default_lead_time().minutes(),
            0
        );
        assert_eq!(
            OccurrenceKind::FirstCharge.default_lead_time().minutes(),
            6 * 60
        );
        assert_eq!(
            OccurrenceKind::CancellationDeadline
                .default_lead_time()
                .minutes(),
            3 * 1440
        );
        assert_eq!(
            OccurrenceKind::Billing.default_lead_time().minutes(),
            2 * 1440
        );
        assert_eq!(
            OccurrenceKind::Renewal.default_lead_time().minutes(),
            3 * 1440
        );
        assert_eq!(
            OccurrenceKind::CancellationScheduled
                .default_lead_time()
                .minutes(),
            1440
        );
        assert_eq!(
            OccurrenceKind::ServiceEnd.default_lead_time().minutes(),
            3 * 1440
        );
    }
}
