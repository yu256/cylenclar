use crate::{error::RangeField, DomainError};
use chrono::{DateTime, Datelike, Days, Duration, Months, NaiveDate, NaiveDateTime, TimeZone, Utc};
use chrono_tz::Tz;
use serde::{de::Error as _, Deserialize, Deserializer, Serialize, Serializer};
use std::{fmt, num::NonZeroU32, str::FromStr};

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
        LocalDateTime::new(self.0.and_time(chrono::NaiveTime::MIN))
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
#[serde(try_from = "u8")]
pub struct Month(u8);

impl TryFrom<u8> for Month {
    type Error = DomainError;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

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

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RecurrenceRule {
    every: NonZeroU32,
    unit: RecurrenceUnit,
    anchor_at: LocalDate,
    anchor_kind: RecurrenceAnchorKind,
}
impl<'de> Deserialize<'de> for RecurrenceRule {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Rule {
            every: u32,
            unit: RecurrenceUnit,
            anchor_at: LocalDate,
            #[serde(default)]
            anchor_kind: RecurrenceAnchorKind,
        }
        let rule = Rule::deserialize(deserializer)?;
        Self::new_with_anchor_kind(rule.every, rule.unit, rule.anchor_at, rule.anchor_kind)
            .map_err(D::Error::custom)
    }
}

impl RecurrenceRule {
    pub fn every(&self) -> NonZeroU32 {
        self.every
    }

    pub fn anchor_at(&self) -> LocalDate {
        self.anchor_at
    }

    pub fn anchor_kind(&self) -> RecurrenceAnchorKind {
        self.anchor_kind
    }

    pub fn unit(&self) -> RecurrenceUnit {
        self.unit
    }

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
        let every =
            NonZeroU32::new(every).ok_or(DomainError::InvalidRecurrenceInterval { every })?;
        validate_anchor_kind(unit, anchor_at, anchor_kind)?;

        Ok(Self {
            every,
            unit,
            anchor_at,
            anchor_kind,
        })
    }

    pub fn occurrence_at(&self, occurrence_index: u32) -> Result<LocalDate, DomainError> {
        let intervals = u64::from(self.every.get()) * u64::from(occurrence_index);
        let anchor = self.anchor_at.as_naive();
        let date = match self.unit {
            RecurrenceUnit::Days => anchor.checked_add_days(Days::new(intervals)),
            RecurrenceUnit::Weeks => intervals
                .checked_mul(7)
                .and_then(|days| anchor.checked_add_days(Days::new(days))),
            RecurrenceUnit::Months | RecurrenceUnit::Years => {
                let months = u32::try_from(intervals).ok().and_then(|n| {
                    if self.unit == RecurrenceUnit::Years {
                        n.checked_mul(12)
                    } else {
                        Some(n)
                    }
                });
                months.and_then(|n| anchor.checked_add_months(Months::new(n)))
            }
        };
        LocalDate::from_anchor(date, self.anchor_kind)
    }
}

impl LocalDate {
    pub(crate) fn from_anchor(
        date: Option<NaiveDate>,
        kind: RecurrenceAnchorKind,
    ) -> Result<Self, DomainError> {
        date.and_then(|date| match kind {
            RecurrenceAnchorKind::ExactDay => Some(date),
            RecurrenceAnchorKind::MonthStart => date.with_day(1),
            RecurrenceAnchorKind::MonthEnd => {
                let month = chrono::Month::try_from(date.month() as u8).ok()?;
                date.with_day(u32::from(month.num_days(date.year())?))
            }
        })
        .map(Self)
        .ok_or(DomainError::InvalidRange {
            field: RangeField::LocalAt,
        })
    }
}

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
            if anchor_at
                .as_naive()
                .succ_opt()
                .is_none_or(|date| date.day() == 1) =>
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
    #[case(r#"{"every":0,"unit":"months","anchor_at":"2026-02-15"}"#)]
    #[case(r#"{"every":1,"unit":"months","anchor_at":"2026-02-15","anchor_kind":"month_end"}"#)]
    fn invalid_persisted_recurrence_is_rejected(#[case] json: &str) {
        assert!(simd_json::from_slice::<RecurrenceRule>(&mut json.as_bytes().to_vec()).is_err());
    }

    #[rstest]
    #[case(RecurrenceUnit::Days)]
    #[case(RecurrenceUnit::Weeks)]
    #[case(RecurrenceUnit::Months)]
    #[case(RecurrenceUnit::Years)]
    fn out_of_range_occurrence_returns_a_date_error(#[case] unit: RecurrenceUnit) {
        let rule =
            RecurrenceRule::new(u32::MAX, unit, LocalDate::parse("2026-01-01").unwrap()).unwrap();
        assert_eq!(
            rule.occurrence_at(u32::MAX),
            Err(DomainError::InvalidRange {
                field: RangeField::LocalAt
            })
        );
    }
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
