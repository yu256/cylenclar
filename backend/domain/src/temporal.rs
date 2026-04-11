use crate::error::RangeField;
use crate::DomainError;
use chrono::{DateTime, Duration, NaiveDate, NaiveDateTime, TimeZone, Utc};
use chrono_tz::Tz;
use serde::{de::Error as _, Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;
use std::str::FromStr;

const LOCAL_DATE_TIME_FORMAT: &str = "%Y-%m-%dT%H:%M:%S";
const LOCAL_DATE_FORMAT: &str = "%Y-%m-%d";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LocalDate(NaiveDate);

impl LocalDate {
    pub fn parse(value: &str) -> Result<Self, DomainError> {
        NaiveDate::parse_from_str(value, LOCAL_DATE_FORMAT)
            .map(Self)
            .map_err(|_| DomainError::InvalidLocalDate {
                value: value.to_owned(),
            })
    }

    pub fn new(value: NaiveDate) -> Self {
        Self(value)
    }

    pub fn as_naive(self) -> NaiveDate {
        self.0
    }

    pub fn to_datetime_at_midnight(self) -> LocalDateTime {
        LocalDateTime::new(self.0.and_hms_opt(0, 0, 0).expect("valid midnight"))
    }

    pub fn iso_string(self) -> impl std::fmt::Display {
        self.0.format(LOCAL_DATE_FORMAT)
    }
}

impl fmt::Display for LocalDate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_fmt(format_args!("{}", self.iso_string()))
    }
}

impl Serialize for LocalDate {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.collect_str(&self.iso_string())
    }
}

impl<'de> Deserialize<'de> for LocalDate {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Self::parse(&value).map_err(D::Error::custom)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LocalDateTime(NaiveDateTime);

impl LocalDateTime {
    pub fn parse(value: &str) -> Result<Self, DomainError> {
        NaiveDateTime::parse_from_str(value, LOCAL_DATE_TIME_FORMAT)
            .map(Self)
            .map_err(|_| DomainError::InvalidLocalDateTime {
                value: value.to_owned(),
            })
    }

    pub fn new(value: NaiveDateTime) -> Self {
        Self(value)
    }

    pub fn as_naive(self) -> NaiveDateTime {
        self.0
    }

    pub fn to_utc(self, timezone_id: &TimezoneId) -> Result<UtcDateTime, DomainError> {
        timezone_id.to_utc(self)
    }

    pub fn from_utc(utc: UtcDateTime, timezone_id: &TimezoneId) -> Self {
        Self(utc.0.with_timezone(&timezone_id.0).naive_local())
    }

    pub fn checked_add(self, duration: Duration) -> Result<Self, DomainError> {
        self.0
            .checked_add_signed(duration)
            .map(Self)
            .ok_or(DomainError::InvalidRange {
                field: RangeField::LocalAt,
            })
    }

    pub fn checked_sub(self, duration: Duration) -> Result<Self, DomainError> {
        self.0
            .checked_sub_signed(duration)
            .map(Self)
            .ok_or(DomainError::InvalidRange {
                field: RangeField::ScheduledLocalAt,
            })
    }

    pub fn iso_string(self) -> impl std::fmt::Display {
        self.0.format(LOCAL_DATE_TIME_FORMAT)
    }
}

impl fmt::Display for LocalDateTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_fmt(format_args!("{}", self.iso_string()))
    }
}

impl Serialize for LocalDateTime {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.collect_str(&self.iso_string())
    }
}

impl<'de> Deserialize<'de> for LocalDateTime {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Self::parse(&value).map_err(D::Error::custom)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct UtcDateTime(DateTime<Utc>);

impl UtcDateTime {
    pub fn new(value: DateTime<Utc>) -> Self {
        Self(value)
    }

    pub fn now() -> Self {
        Self(Utc::now())
    }

    pub fn parse(value: &str) -> Result<Self, DomainError> {
        DateTime::parse_from_rfc3339(value)
            .map(|parsed| Self(parsed.with_timezone(&Utc)))
            .map_err(|_| DomainError::InvalidLocalDateTime {
                value: value.to_owned(),
            })
    }

    pub fn as_utc(self) -> DateTime<Utc> {
        self.0
    }
}

impl fmt::Display for UtcDateTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_fmt(format_args!("{}", self.0))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TimezoneId(Tz);

impl TimezoneId {
    pub fn parse(value: &str) -> Result<Self, DomainError> {
        Tz::from_str(value)
            .map(Self)
            .map_err(|_| DomainError::InvalidTimezone {
                value: value.to_owned(),
            })
    }

    pub fn as_tz(self) -> Tz {
        self.0
    }

    pub fn iso_name(self) -> &'static str {
        self.0.name()
    }

    pub fn to_utc(self, local_date_time: LocalDateTime) -> Result<UtcDateTime, DomainError> {
        match self.0.from_local_datetime(&local_date_time.0) {
            chrono::LocalResult::Single(datetime) => {
                Ok(UtcDateTime::new(datetime.with_timezone(&Utc)))
            }
            chrono::LocalResult::Ambiguous(first, _) => {
                Ok(UtcDateTime::new(first.with_timezone(&Utc)))
            }
            chrono::LocalResult::None => Err(DomainError::InvalidLocalDateTime {
                value: local_date_time.iso_string().to_string(),
            }),
        }
    }
}

impl fmt::Display for TimezoneId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0.name())
    }
}

impl Serialize for TimezoneId {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(self.0.name())
    }
}

impl<'de> Deserialize<'de> for TimezoneId {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        #[derive(Deserialize)]
        struct CowStr<'a>(#[serde(borrow)] std::borrow::Cow<'a, str>);
        let value = <CowStr>::deserialize(deserializer)?.0;
        Self::parse(&value).map_err(D::Error::custom)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Month(u8);

impl Month {
    pub fn new(value: u8) -> Result<Self, DomainError> {
        if !(1..=12).contains(&value) {
            return Err(DomainError::InvalidMonth { value });
        }
        Ok(Self(value))
    }

    pub fn number(self) -> u8 {
        self.0
    }
}

impl From<LocalDate> for Month {
    fn from(date: LocalDate) -> Self {
        Self(date.as_naive().month() as u8)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecurrenceUnit {
    Days,
    Weeks,
    Months,
    Years,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecurrenceAnchorKind {
    #[default]
    ExactDay,
    MonthStart,
    MonthEnd,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecurrenceRule {
    pub every: u32,
    pub unit: RecurrenceUnit,
    pub anchor_at: LocalDate,
    #[serde(default)]
    pub anchor_kind: RecurrenceAnchorKind,
}

impl RecurrenceRule {
    pub fn new(
        every: u32,
        unit: RecurrenceUnit,
        anchor_at: LocalDate,
    ) -> Result<Self, DomainError> {
        Self::new_with_anchor_kind(every, unit, anchor_at, RecurrenceAnchorKind::ExactDay)
    }

    pub fn new_with_anchor_kind(
        every: u32,
        unit: RecurrenceUnit,
        anchor_at: LocalDate,
        anchor_kind: RecurrenceAnchorKind,
    ) -> Result<Self, DomainError> {
        if every == 0 {
            return Err(DomainError::InvalidRecurrenceInterval { every });
        }

        validate_anchor_kind(unit, anchor_at, anchor_kind)?;

        Ok(Self {
            every,
            unit,
            anchor_at,
            anchor_kind,
        })
    }

    pub fn occurrence_at(&self, occurrence_index: u32) -> Result<LocalDate, DomainError> {
        match self.unit {
            RecurrenceUnit::Days => {
                let naive = self
                    .anchor_at
                    .as_naive()
                    .checked_add_signed(Duration::days(
                        i64::from(self.every).saturating_mul(i64::from(occurrence_index)),
                    ))
                    .ok_or(DomainError::InvalidRange {
                        field: RangeField::LocalAt,
                    })?;
                Ok(LocalDate::new(naive))
            }
            RecurrenceUnit::Weeks => {
                let naive = self
                    .anchor_at
                    .as_naive()
                    .checked_add_signed(Duration::weeks(
                        i64::from(self.every).saturating_mul(i64::from(occurrence_index)),
                    ))
                    .ok_or(DomainError::InvalidRange {
                        field: RangeField::LocalAt,
                    })?;
                Ok(LocalDate::new(naive))
            }
            RecurrenceUnit::Months => Ok(LocalDate::new(add_months_with_anchor(
                self.anchor_at.as_naive(),
                i32::try_from(self.every.saturating_mul(occurrence_index)).unwrap_or(i32::MAX),
                self.anchor_at.as_naive().day(),
                self.anchor_kind,
            ))),
            RecurrenceUnit::Years => Ok(LocalDate::new(add_months_with_anchor(
                self.anchor_at.as_naive(),
                i32::try_from(
                    self.every
                        .saturating_mul(occurrence_index)
                        .saturating_mul(12),
                )
                .unwrap_or(i32::MAX),
                self.anchor_at.as_naive().day(),
                self.anchor_kind,
            ))),
        }
    }
}

fn add_months_with_anchor(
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
    NaiveDate::from_ymd_opt(target_year, target_month, target_day).expect("valid clamped date")
}

fn days_in_month(year: i32, month: u32) -> u32 {
    let first_of_next_month = if month == 12 {
        NaiveDate::from_ymd_opt(year + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(year, month + 1, 1)
    }
    .expect("next month exists");

    (first_of_next_month - Duration::days(1)).day()
}

use chrono::Datelike;

fn validate_anchor_kind(
    unit: RecurrenceUnit,
    anchor_at: LocalDate,
    anchor_kind: RecurrenceAnchorKind,
) -> Result<(), DomainError> {
    match (unit, anchor_kind) {
        (RecurrenceUnit::Days | RecurrenceUnit::Weeks, RecurrenceAnchorKind::ExactDay) => Ok(()),
        (RecurrenceUnit::Days | RecurrenceUnit::Weeks, _) => {
            Err(DomainError::InvalidRecurrenceAnchor {
                unit,
                anchor_kind,
                anchor_at: anchor_at.iso_string().to_string(),
            })
        }
        (RecurrenceUnit::Months, RecurrenceAnchorKind::MonthStart)
            if anchor_at.as_naive().day() == 1 =>
        {
            Ok(())
        }
        (RecurrenceUnit::Months, RecurrenceAnchorKind::MonthEnd)
            if anchor_at.as_naive().day()
                == days_in_month(anchor_at.as_naive().year(), anchor_at.as_naive().month()) =>
        {
            Ok(())
        }
        (RecurrenceUnit::Months | RecurrenceUnit::Years, RecurrenceAnchorKind::ExactDay) => Ok(()),
        (RecurrenceUnit::Months, _) => Err(DomainError::InvalidRecurrenceAnchor {
            unit,
            anchor_kind,
            anchor_at: anchor_at.iso_string().to_string(),
        }),
        (
            RecurrenceUnit::Years,
            RecurrenceAnchorKind::MonthStart | RecurrenceAnchorKind::MonthEnd,
        ) => Err(DomainError::InvalidRecurrenceAnchor {
            unit,
            anchor_kind,
            anchor_at: anchor_at.iso_string().to_string(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DomainError;
    use rstest::rstest;

    #[rstest]
    #[case::valid("Asia/Tokyo", Ok(TimezoneId::parse("Asia/Tokyo").unwrap()))]
    #[case::invalid(
        "Mars/Olympus",
        Err(DomainError::InvalidTimezone {
            value: "Mars/Olympus".to_owned(),
        })
    )]
    fn timezone_parsing(#[case] input: &str, #[case] expected: Result<TimezoneId, DomainError>) {
        let actual = TimezoneId::parse(input);
        assert_eq!(actual, expected);
    }

    #[rstest]
    #[case::valid(
        "2026-03-10T09:30:00",
        Ok(LocalDateTime::parse("2026-03-10T09:30:00").unwrap())
    )]
    #[case::invalid(
        "2026-03-10 09:30:00",
        Err(DomainError::InvalidLocalDateTime {
            value: "2026-03-10 09:30:00".to_owned(),
        })
    )]
    fn local_datetime_parsing(
        #[case] input: &str,
        #[case] expected: Result<LocalDateTime, DomainError>,
    ) {
        let actual = LocalDateTime::parse(input);
        assert_eq!(actual, expected);
    }

    // ── Month ──────────────────────────────────────────────────────────

    #[test]
    fn month_accepts_january() {
        assert_eq!(Month::new(1).unwrap().number(), 1);
    }

    #[test]
    fn month_accepts_december() {
        assert_eq!(Month::new(12).unwrap().number(), 12);
    }

    #[test]
    fn month_rejects_zero() {
        assert_eq!(Month::new(0), Err(DomainError::InvalidMonth { value: 0 }));
    }

    #[test]
    fn month_rejects_thirteen() {
        assert_eq!(Month::new(13), Err(DomainError::InvalidMonth { value: 13 }));
    }

    #[test]
    fn month_number_returns_inner_value() {
        assert_eq!(Month::new(7).unwrap().number(), 7);
    }

    // ── RecurrenceRule ────────────────────────────────────────────────

    #[test]
    fn monthly_recurrence_clamps_to_month_end() {
        let anchor = LocalDate::parse("2026-01-31").unwrap();
        let rule = RecurrenceRule::new(1, RecurrenceUnit::Months, anchor).unwrap();

        let actual = rule.occurrence_at(1).unwrap();

        assert_eq!(actual, LocalDate::parse("2026-02-28").unwrap());
    }

    #[test]
    fn anchored_monthly_recurrence_keeps_thirty_first_after_short_month() {
        let anchor = LocalDate::parse("2026-01-31").unwrap();
        let rule = RecurrenceRule::new(1, RecurrenceUnit::Months, anchor).unwrap();

        let actual = rule.occurrence_at(2).unwrap();

        assert_eq!(actual, LocalDate::parse("2026-03-31").unwrap());
    }

    #[test]
    fn month_end_anchor_kind_tracks_each_calendar_month_end() {
        let anchor = LocalDate::parse("2026-02-28").unwrap();
        let rule = RecurrenceRule::new_with_anchor_kind(
            1,
            RecurrenceUnit::Months,
            anchor,
            RecurrenceAnchorKind::MonthEnd,
        )
        .unwrap();

        let actual = rule.occurrence_at(1).unwrap();

        assert_eq!(actual, LocalDate::parse("2026-03-31").unwrap());
    }
}
