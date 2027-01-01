#![allow(clippy::unwrap_used)]
use cylenclar_domain::{
    billing::*, Amount, BillingCycleCount, CurrencyCode, LimitedPrice, LocalDate, LocalDateTime,
    Money, Month, PricingSchedule, TimezoneId, Trimmed, UtcDateTime,
};
use rstest::rstest;
use std::num::NonZeroU32;

fn date(value: &str) -> LocalDate {
    LocalDate::parse(value).unwrap()
}
fn yen(n: u32) -> Money {
    Money {
        currency: CurrencyCode::Jpy,
        amount: Amount::parse(Trimmed(n.to_string())).unwrap(),
    }
}
fn monthly(first: &str, day: u8) -> Schedule {
    Schedule::new(
        date(first),
        Cadence::Months {
            every: NonZeroU32::MIN,
            day: MonthlyDay::On(DayOfMonth::new(day).unwrap()),
        },
    )
    .unwrap()
}
fn plan(origin: ChargeOrigin, following: Schedule, discount: u32) -> Plan {
    let pricing = PricingSchedule {
        limited: vec![LimitedPrice {
            price: yen(500),
            cycles: BillingCycleCount::new(discount).unwrap(),
        }],
        ongoing: yen(1200),
    };
    Plan::new(
        Billing::Recurring { origin, following },
        Some(pricing),
        Renewal::WithBilling,
    )
    .unwrap()
}

#[rstest]
#[case(28, "2027-03-28")]
#[case(29, "2027-03-29")]
#[case(30, "2027-03-30")]
#[case(31, "2027-03-31")]
fn short_month_keeps_requested_day(#[case] day: u8, #[case] march: &str) {
    assert_eq!(monthly("2027-02-28", day).at(1), Ok(date(march)));
}

#[test]
fn leap_day_recovers_after_three_short_years() {
    let schedule = Schedule::new(
        date("2025-02-28"),
        Cadence::Years {
            every: NonZeroU32::MIN,
            month: Month::new(2).unwrap(),
            day: DayOfMonth::new(29).unwrap(),
        },
    )
    .unwrap();
    assert_eq!(schedule.at(3), Ok(date("2028-02-29")));
}

#[rstest]
#[case("2027-01-31", 31)]
#[case("2027-02-01", 1)]
#[case("2027-02-10", 10)]
fn separate_first_charge_consumes_discount_even_outside_window(
    #[case] next: &str,
    #[case] day: u8,
) {
    let p = plan(
        ChargeOrigin::First(date("2027-01-10")),
        monthly(next, day),
        1,
    );
    let f = p.forecast(None, Mode::Active, None).unwrap();
    assert_eq!(
        f.charges(date(next), date("2027-02-11")).unwrap().confirmed,
        vec![Charge {
            on: date(next),
            price: Some(yen(1200)),
            source: Source::Recurring
        }]
    );
}

#[test]
fn daily_window_after_ten_years() {
    let p = plan(
        ChargeOrigin::First(date("2017-01-01")),
        Schedule::new(date("2017-01-02"), Cadence::Days(NonZeroU32::MIN)).unwrap(),
        1,
    );
    let f = p.forecast(None, Mode::Active, None).unwrap();
    let actual = f.charges(date("2027-02-01"), date("2027-03-01")).unwrap();
    assert_eq!(
        actual.confirmed.iter().map(|c| c.on).collect::<Vec<_>>(),
        (1..=28)
            .map(|d| date(&format!("2027-02-{d:02}")))
            .collect::<Vec<_>>()
    );
}

#[test]
fn repeated_changes_keep_today_and_discount_balance() {
    let today = date("2027-02-15");
    let p = plan(
        ChargeOrigin::First(date("2027-01-15")),
        monthly("2027-02-15", 15),
        3,
    );
    let p = p
        .change_schedule(today, date("2027-03-15"), monthly("2027-03-20", 20), None)
        .unwrap()
        .change_schedule(today, date("2027-03-20"), monthly("2027-03-22", 22), None)
        .unwrap();
    let f = p.forecast(None, Mode::Active, None).unwrap();
    let charges = f.charges(today, date("2027-05-01")).unwrap();
    assert_eq!(
        charges
            .confirmed
            .iter()
            .map(|c| (c.on, c.price))
            .collect::<Vec<_>>(),
        vec![
            (today, Some(yen(500))),
            (date("2027-03-22"), Some(yen(500))),
            (date("2027-04-22"), Some(yen(1200)))
        ]
    );
    assert_eq!(
        f.next_price_change(today).unwrap(),
        charges.confirmed.last().copied()
    );
}

#[test]
fn deadline_in_january_for_february_renewal_only_for_existing_contract() {
    let zone = TimezoneId::parse("Asia/Tokyo").unwrap();
    let on = date("2027-02-01");
    let deadlines = |origin| {
        let p = plan(origin, monthly("2027-03-01", 1), 1);
        p.forecast(None, Mode::Active, None)
            .unwrap()
            .deadlines(
                RenewalDeadline {
                    days_before: 1,
                    boundary: Boundary::At(chrono::NaiveTime::MIN),
                    target_month: Some(Month::new(2).unwrap()),
                },
                zone,
                UtcDateTime::parse("2026-12-31T15:00:00Z").unwrap(),
                UtcDateTime::parse("2027-01-31T15:00:00Z").unwrap(),
            )
            .unwrap()
    };
    assert_eq!(
        deadlines(ChargeOrigin::KnownCharge(on)),
        vec![Deadline {
            renewal: on,
            at: UtcDateTime::parse("2027-01-30T15:00:00Z").unwrap()
        }]
    );
    assert_eq!(deadlines(ChargeOrigin::First(on)), vec![]);
}

#[test]
fn only_calculated_time_moves_across_spring_gap() {
    let local = LocalDateTime::parse("2027-03-14T02:30:00").unwrap();
    let zone = TimezoneId::parse("America/New_York").unwrap();
    assert!(zone.to_utc(local).is_err());
    assert_eq!(
        calculated_time(local, zone),
        Ok(UtcDateTime::parse("2027-03-14T07:00:00Z").unwrap())
    );
}

#[test]
fn cancellation_stops_renewals_but_keeps_final_day() {
    let p = plan(
        ChargeOrigin::First(date("2027-01-15")),
        monthly("2027-02-15", 15),
        1,
    );
    let from = date("2027-06-20");
    let until = date("2028-02-01");
    let f = p
        .forecast(
            None,
            Mode::Active,
            Some(Cancellation {
                recorded_on: from,
                last_service_day: Some(date("2027-12-15")),
                regular: RegularEnd::UntilServiceEnd,
                settlement: None,
            }),
        )
        .unwrap();
    assert_eq!(f.renewals(from, until), Ok(vec![]));
    assert_eq!(
        f.charges(from, until)
            .unwrap()
            .confirmed
            .iter()
            .map(|c| c.on)
            .collect::<Vec<_>>(),
        (7..=12)
            .map(|m| date(&format!("2027-{m:02}-15")))
            .collect::<Vec<_>>()
    );
}

#[test]
fn unconfirmed_regular_charges_do_not_hide_settlement() {
    let p = plan(
        ChargeOrigin::First(date("2027-01-15")),
        monthly("2027-02-15", 15),
        1,
    );
    let from = date("2027-06-20");
    let on = date("2027-07-15");
    let f = p
        .forecast(
            None,
            Mode::Active,
            Some(Cancellation {
                recorded_on: from,
                last_service_day: None,
                regular: RegularEnd::Unknown,
                settlement: Some(Settlement { on, amount: None }),
            }),
        )
        .unwrap();
    assert_eq!(f.next_charge(from), Ok(NextCharge::Unconfirmed));
    assert_eq!(
        f.charges(from, date("2027-08-01")),
        Ok(Charges {
            confirmed: vec![Charge {
                on,
                price: None,
                source: Source::Settlement
            }],
            provisional: vec![Charge {
                on,
                price: Some(yen(1200)),
                source: Source::Recurring
            }]
        })
    );
}

#[test]
fn remaining_counts_only_overlapping_discount_cycles_and_future_settlement() {
    let p = plan(
        ChargeOrigin::First(date("2027-01-15")),
        monthly("2027-02-15", 15),
        3,
    );
    let f = p
        .forecast(
            None,
            Mode::Active,
            Some(Cancellation {
                recorded_on: date("2027-02-01"),
                last_service_day: None,
                regular: RegularEnd::Through(date("2027-05-15")),
                settlement: Some(Settlement {
                    on: date("2027-05-16"),
                    amount: None,
                }),
            }),
        )
        .unwrap();
    assert_eq!(
        f.remaining(date("2027-03-15")),
        Ok(Remaining {
            last_regular: Some(Charge {
                on: date("2027-05-15"),
                price: Some(yen(1200)),
                source: Source::Recurring
            }),
            count: 4,
            subtotals: vec![yen(2900)],
            unpriced: 1,
            regular_unknown: false
        })
    );
}

#[test]
fn settlement_cannot_replace_a_charge_without_shortening_the_regular_series() {
    let p = plan(
        ChargeOrigin::First(date("2027-01-15")),
        monthly("2027-02-15", 15),
        1,
    );
    let day = date("2027-02-15");
    let result = p.forecast(
        None,
        Mode::Active,
        Some(Cancellation {
            recorded_on: date("2027-02-01"),
            last_service_day: None,
            regular: RegularEnd::Through(day),
            settlement: Some(Settlement {
                on: day,
                amount: Some(yen(700)),
            }),
        }),
    );
    assert_eq!(result.err(), Some(Error::InvalidSettlement));
}

#[test]
fn expired_deadline_stays_related_while_next_deadline_moves_forward() {
    let zone = TimezoneId::parse("Asia/Tokyo").unwrap();
    let on = date("2027-02-01");
    let p = plan(ChargeOrigin::KnownCharge(on), monthly("2027-03-01", 1), 1);
    let f = p.forecast(None, Mode::Active, None).unwrap();
    let rule = RenewalDeadline {
        days_before: 1,
        boundary: Boundary::At(chrono::NaiveTime::from_hms_opt(18, 0, 0).unwrap()),
        target_month: Some(Month::new(2).unwrap()),
    };
    let now = UtcDateTime::parse("2027-01-31T09:00:00Z").unwrap();
    assert_eq!(
        rule.related(on, zone),
        Ok(Some(Deadline {
            renewal: on,
            at: now
        }))
    );
    assert_eq!(
        f.next_deadline(rule, zone, now),
        Ok(Some(Deadline {
            renewal: date("2028-02-01"),
            at: UtcDateTime::parse("2028-01-31T09:00:00Z").unwrap()
        }))
    );
}
