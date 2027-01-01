use crate::{DomainError, LocalDate, LocalDateTime, Month, Trimmed};
use chrono::Duration;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::fmt;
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
#[serde(try_from = "String")]
pub struct Amount(Decimal);

impl TryFrom<String> for Amount {
    type Error = DomainError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(Trimmed(value))
    }
}

impl Amount {
    pub fn parse(value: Trimmed) -> Result<Self, DomainError> {
        if value.is_empty() {
            return Err(DomainError::InvalidAmount {
                value: value.into_original(),
            });
        }
        let raw = value.as_str();
        let digits = raw.strip_prefix('-').unwrap_or(raw);
        if digits
            .split('.')
            .any(|part| part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()))
        {
            return Err(DomainError::InvalidAmount {
                value: value.into_original(),
            });
        }
        match Decimal::from_str_exact(raw) {
            Ok(decimal) => Ok(Self(decimal)),
            Err(_) => Err(DomainError::InvalidAmount {
                value: value.into_original(),
            }),
        }
    }

    pub(crate) fn checked_mul(self, count: u32) -> Option<Self> {
        self.0.checked_mul(count.into()).map(Self)
    }

    pub(crate) fn checked_add(self, other: Self) -> Option<Self> {
        self.0.checked_add(other.0).map(Self)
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
#[serde(deny_unknown_fields)]
pub struct Money {
    pub amount: Amount,
    pub currency: CurrencyCode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LimitedPrice {
    pub price: Money,
    pub cycles: BillingCycleCount,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PricingSchedule {
    pub limited: Vec<LimitedPrice>,
    pub ongoing: Money,
}

impl PricingSchedule {
    pub fn price_at_cycle(&self, mut index: u32) -> Money {
        for phase in &self.limited {
            if index < phase.cycles.get() {
                return phase.price;
            }
            index -= phase.cycles.get();
        }
        self.ongoing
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

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    #[test]
    fn amount_parse_validates_decimal() {
        assert!(Amount::parse(Trimmed("".into())).is_err());
        assert!(Amount::parse(Trimmed("abc".into())).is_err());
        assert_eq!(
            Amount::parse(Trimmed("9.99".into())).unwrap().value(),
            Decimal::from_str_exact("9.99").unwrap()
        );
        assert_eq!(
            Amount::parse(Trimmed(" 42 ".into())).unwrap().value(),
            Decimal::from_str_exact("42").unwrap()
        );
    }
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
    fn price_changes_after_each_limited_period() {
        let price = |amount: &str, currency| Money {
            amount: Amount::parse(Trimmed(amount.to_owned())).unwrap(),
            currency,
        };
        let free = price("0", CurrencyCode::Jpy);
        let reduced = price("1.23", CurrencyCode::Usd);
        let regular = price("980", CurrencyCode::Jpy);
        let schedule = PricingSchedule {
            limited: vec![
                LimitedPrice {
                    price: free,
                    cycles: BillingCycleCount::new(1).unwrap(),
                },
                LimitedPrice {
                    price: reduced,
                    cycles: BillingCycleCount::new(3).unwrap(),
                },
            ],
            ongoing: regular,
        };
        assert_eq!(schedule.price_at_cycle(0), free);
        assert_eq!(schedule.price_at_cycle(1), reduced);
        assert_eq!(schedule.price_at_cycle(3), reduced);
        assert_eq!(schedule.price_at_cycle(4), regular);
        assert_eq!(schedule.price_at_cycle(u32::MAX), regular);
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
}
