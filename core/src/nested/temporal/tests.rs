use super::{fold_target_years, folded_into_rules, FOLD_FIRST_YEAR, FOLD_LAST_YEAR};
use arrow::array::timezone::Tz;
use chrono::{Datelike, NaiveDate, Offset, TimeZone, Utc};

fn utc(date: NaiveDate) -> chrono::DateTime<Utc> {
    Utc.from_utc_datetime(&date.and_hms_opt(13, 7, 9).unwrap())
}

fn month_offsets(zone: &Tz, year: i32) -> Vec<i32> {
    (1..=12)
        .map(|month| {
            let noon = NaiveDate::from_ymd_opt(year, month, 15)
                .unwrap()
                .and_hms_opt(12, 0, 0)
                .unwrap();
            zone.offset_from_utc_datetime(&noon).fix().local_minus_utc()
        })
        .collect()
}

#[test]
fn every_weekday_of_both_anchors_has_a_target_inside_the_window() {
    for anchor in fold_target_years() {
        for target in anchor {
            let year = target.expect("a weekday without a target year");
            assert!((FOLD_FIRST_YEAR..=FOLD_LAST_YEAR).contains(&year), "{year}");
        }
    }
}

#[test]
fn a_fold_keeps_the_weekday_the_time_of_day_and_the_calendar_date_for_every_year() {
    for year in 2100..=9999 {
        for ordinal in 1..=366 {
            let Some(date) = NaiveDate::from_yo_opt(year, ordinal) else {
                continue;
            };
            let source = utc(date);
            let folded = folded_into_rules(source).unwrap();
            let target = folded.date_naive();
            assert!(
                (FOLD_FIRST_YEAR..=FOLD_LAST_YEAR).contains(&target.year()),
                "{date}"
            );
            assert_eq!(target.weekday(), date.weekday(), "{date}");
            assert_eq!(folded.timestamp() % 86_400, source.timestamp() % 86_400);
            if date.month() == 2 && date.day() == 29 {
                assert!(target.month() == 2 && target.day() >= 28, "{date}");
            } else {
                assert_eq!((target.month(), target.day()), (date.month(), date.day()));
            }
        }
    }
}

#[test]
fn the_window_holds_no_year_with_year_specific_rules() {
    for name in ["Asia/Gaza", "Asia/Hebron", "Africa/Casablanca"] {
        let zone: Tz = name.parse().unwrap();
        let yearly = month_offsets(&zone, FOLD_LAST_YEAR);
        for year in FOLD_FIRST_YEAR..=FOLD_LAST_YEAR {
            assert_eq!(month_offsets(&zone, year), yearly, "{name} {year}");
        }
    }
    let casablanca: Tz = "Africa/Casablanca".parse().unwrap();
    assert_ne!(
        month_offsets(&casablanca, FOLD_FIRST_YEAR - 1),
        month_offsets(&casablanca, FOLD_LAST_YEAR)
    );
}
