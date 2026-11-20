//! When did it happen? Weekday, time of day and the occasional holiday, from a commit's
//! timestamp and the author's own UTC offset (a death at "3 a.m." is about the author's
//! night, not Greenwich's).

use jiff::Timestamp;
use jiff::civil::{Date, Weekday};
use jiff::tz::{Offset, TimeZone};

use crate::history::CommitTime;

use super::text::{count, numeric_count};

/// Beyond this many days an age is told in years and months.
const DAYS_BEFORE_YEARS: i64 = 1100;
const DAYS_PER_YEAR: i64 = 365;
const DAYS_PER_MONTH: i64 = 30;

/// Roughly how the author would describe the time of day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PartOfDay {
    /// 00:00–04:59
    SmallHours,
    /// 05:00–07:59
    EarlyMorning,
    /// 08:00–10:59
    Morning,
    /// 11:00–13:59
    Lunchtime,
    /// 14:00–15:59
    Afternoon,
    /// 16:00–17:59
    LateAfternoon,
    /// 18:00–20:59
    Evening,
    /// 21:00–23:59
    LateNight,
}

impl PartOfDay {
    fn of_hour(hour: i8) -> Self {
        match hour {
            5..=7 => Self::EarlyMorning,
            8..=10 => Self::Morning,
            11..=13 => Self::Lunchtime,
            14..=15 => Self::Afternoon,
            16..=17 => Self::LateAfternoon,
            18..=20 => Self::Evening,
            21..=23 => Self::LateNight,
            _ => Self::SmallHours,
        }
    }
}

/// Days that deserve a remark.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SpecialDay {
    /// 29 February.
    LeapDay,
    /// A Friday that is the 13th.
    FridayThe13th,
    /// 1 January.
    NewYearsDay,
    /// 14 February.
    ValentinesDay,
    /// 14 March.
    PiDay,
    /// 1 April.
    AprilFools,
    /// 4 May.
    StarWarsDay,
    /// 25 May.
    TowelDay,
    /// 13 September (the 256th day of the year, in a normal year).
    ProgrammersDay,
    /// 31 October.
    Halloween,
    /// 24 December.
    ChristmasEve,
    /// 25 December.
    ChristmasDay,
    /// 31 December.
    NewYearsEve,
}

/// A point in time as the author experienced it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moment {
    date: Date,
    weekday: Weekday,
    hour: i8,
    part_of_day: PartOfDay,
    special: Option<SpecialDay>,
}

impl Moment {
    /// Interprets a commit time in the author's own offset. Timestamps outside the
    /// representable range fall back to the epoch instead of failing: a wrong date in a
    /// joke beats an aborted run.
    #[must_use]
    pub fn from_commit_time(time: CommitTime) -> Self {
        let timestamp = Timestamp::from_second(time.seconds).unwrap_or(Timestamp::UNIX_EPOCH);
        let zone = Offset::from_seconds(time.offset_seconds).map_or(TimeZone::UTC, TimeZone::fixed);
        let local = zone.to_datetime(timestamp);
        let date = local.date();
        let weekday = date.weekday();
        Self {
            date,
            weekday,
            hour: local.hour(),
            part_of_day: PartOfDay::of_hour(local.hour()),
            special: special_day(date, weekday),
        }
    }

    /// The calendar year.
    #[must_use]
    pub fn year(&self) -> i16 {
        self.date.year()
    }

    /// `2021-03-14`.
    #[must_use]
    pub fn iso_date(&self) -> String {
        format!(
            "{:04}-{:02}-{:02}",
            self.date.year(),
            self.date.month(),
            self.date.day()
        )
    }

    /// `2021-03`, for grouping by month.
    #[must_use]
    pub fn iso_month(&self) -> String {
        format!("{:04}-{:02}", self.date.year(), self.date.month())
    }

    /// The civil date.
    #[must_use]
    pub fn date(&self) -> Date {
        self.date
    }

    /// `Thursday`.
    #[must_use]
    pub fn weekday_name(&self) -> &'static str {
        match self.weekday {
            Weekday::Monday => "Monday",
            Weekday::Tuesday => "Tuesday",
            Weekday::Wednesday => "Wednesday",
            Weekday::Thursday => "Thursday",
            Weekday::Friday => "Friday",
            Weekday::Saturday => "Saturday",
            Weekday::Sunday => "Sunday",
        }
    }

    /// The weekday itself.
    #[must_use]
    pub fn weekday(&self) -> Weekday {
        self.weekday
    }

    /// Whether it is Saturday or Sunday.
    #[must_use]
    pub fn is_weekend(&self) -> bool {
        matches!(self.weekday, Weekday::Saturday | Weekday::Sunday)
    }

    /// The local hour, 0–23.
    #[must_use]
    pub fn hour(&self) -> i8 {
        self.hour
    }

    /// The time of day, as a human would say it.
    #[must_use]
    pub fn part_of_day(&self) -> PartOfDay {
        self.part_of_day
    }

    /// The holiday or curiosity this day is, if any.
    #[must_use]
    pub fn special(&self) -> Option<SpecialDay> {
        self.special
    }
}

fn special_day(date: Date, weekday: Weekday) -> Option<SpecialDay> {
    match (date.month(), date.day()) {
        (2, 29) => Some(SpecialDay::LeapDay),
        (_, 13) if weekday == Weekday::Friday => Some(SpecialDay::FridayThe13th),
        (1, 1) => Some(SpecialDay::NewYearsDay),
        (2, 14) => Some(SpecialDay::ValentinesDay),
        (3, 14) => Some(SpecialDay::PiDay),
        (4, 1) => Some(SpecialDay::AprilFools),
        (5, 4) => Some(SpecialDay::StarWarsDay),
        (5, 25) => Some(SpecialDay::TowelDay),
        (9, 13) => Some(SpecialDay::ProgrammersDay),
        (10, 31) => Some(SpecialDay::Halloween),
        (12, 24) => Some(SpecialDay::ChristmasEve),
        (12, 25) => Some(SpecialDay::ChristmasDay),
        (12, 31) => Some(SpecialDay::NewYearsEve),
        _ => None,
    }
}

/// The days between two moments (the later one first), never negative.
#[must_use]
pub fn whole_days(seconds: i64) -> i64 {
    seconds.max(0) / crate::chronicle::SECONDS_PER_DAY
}

/// A duration in the words an obituary would use: minutes and hours for mayflies, days up
/// to about three years, years and months beyond.
///
/// ```text
/// 20          → "less than a minute"
/// 5 * 3600    → "five hours"
/// 963 days    → "963 days"
/// 7 years     → "seven years and four months"
/// ```
#[must_use]
pub fn describe_duration(seconds: i64) -> String {
    let seconds = seconds.max(0);
    let days = whole_days(seconds);
    match seconds {
        0..=59 => "less than a minute".to_owned(),
        60..=3599 => count((seconds / 60) as u64, "minute", "minutes"),
        3600..=86_399 => count((seconds / 3600) as u64, "hour", "hours"),
        _ if days < DAYS_BEFORE_YEARS => count(days as u64, "day", "days"),
        _ => {
            let years = days / DAYS_PER_YEAR;
            let months = (days % DAYS_PER_YEAR) / DAYS_PER_MONTH;
            let years_text = count(years as u64, "year", "years");
            if months == 0 {
                years_text
            } else {
                format!(
                    "{years_text} and {}",
                    count(months as u64, "month", "months")
                )
            }
        }
    }
}

/// The age in days with digits, always: `963 days`, `1 day`, `0 days`.
#[must_use]
pub fn describe_days(seconds: i64) -> String {
    numeric_count(whole_days(seconds) as u64, "day", "days")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(seconds: i64, offset_hours: i32) -> Moment {
        Moment::from_commit_time(CommitTime {
            seconds,
            offset_seconds: offset_hours * 3600,
        })
    }

    // 2021-03-14T15:09:26Z, a Sunday and Pi Day.
    const PI_DAY: i64 = 1_615_734_566;

    #[test]
    fn a_moment_knows_its_date_weekday_and_hour() {
        let moment = at(PI_DAY, 0);
        assert_eq!(moment.iso_date(), "2021-03-14");
        assert_eq!(moment.iso_month(), "2021-03");
        assert_eq!(moment.weekday_name(), "Sunday");
        assert!(moment.is_weekend());
        assert_eq!(moment.hour(), 15);
        assert_eq!(moment.part_of_day(), PartOfDay::Afternoon);
        assert_eq!(moment.special(), Some(SpecialDay::PiDay));
    }

    #[test]
    fn the_authors_offset_decides_the_local_day() {
        // 2021-03-13T23:30:00Z is a Saturday night in Greenwich and already Sunday morning
        // (08:30) in Tokyo, UTC+9.
        let saturday_night_utc = 1_615_678_200;
        let greenwich = at(saturday_night_utc, 0);
        let tokyo = at(saturday_night_utc, 9);
        assert_eq!(greenwich.weekday_name(), "Saturday");
        assert_eq!(greenwich.part_of_day(), PartOfDay::LateNight);
        assert_eq!(tokyo.weekday_name(), "Sunday");
        assert_eq!(tokyo.part_of_day(), PartOfDay::Morning);
    }

    #[test]
    fn parts_of_the_day_cover_every_hour() {
        let expected = [
            (0, PartOfDay::SmallHours),
            (4, PartOfDay::SmallHours),
            (5, PartOfDay::EarlyMorning),
            (9, PartOfDay::Morning),
            (12, PartOfDay::Lunchtime),
            (15, PartOfDay::Afternoon),
            (17, PartOfDay::LateAfternoon),
            (19, PartOfDay::Evening),
            (23, PartOfDay::LateNight),
        ];
        for (hour, part) in expected {
            assert_eq!(PartOfDay::of_hour(hour), part, "hour {hour}");
        }
    }

    #[test]
    fn special_days_are_recognized() {
        let cases = [
            ("2020-02-29", SpecialDay::LeapDay),
            ("2021-08-13", SpecialDay::FridayThe13th),
            ("2022-01-01", SpecialDay::NewYearsDay),
            ("2022-10-31", SpecialDay::Halloween),
            ("2022-12-24", SpecialDay::ChristmasEve),
            ("2022-12-25", SpecialDay::ChristmasDay),
            ("2022-12-31", SpecialDay::NewYearsEve),
            ("2022-04-01", SpecialDay::AprilFools),
            ("2022-05-04", SpecialDay::StarWarsDay),
            ("2022-05-25", SpecialDay::TowelDay),
            ("2022-09-13", SpecialDay::ProgrammersDay),
            ("2022-02-14", SpecialDay::ValentinesDay),
        ];
        for (iso, expected) in cases {
            let date: Date = iso.parse().unwrap();
            assert_eq!(special_day(date, date.weekday()), Some(expected), "{iso}");
        }
        let ordinary: Date = "2022-06-07".parse().unwrap();
        assert_eq!(special_day(ordinary, ordinary.weekday()), None);
    }

    #[test]
    fn friday_the_13th_needs_a_friday() {
        let thursday_the_13th: Date = "2022-10-13".parse().unwrap();
        assert_eq!(
            special_day(thursday_the_13th, thursday_the_13th.weekday()),
            None
        );
    }

    #[test]
    fn nonsense_timestamps_degrade_gracefully() {
        let moment = Moment::from_commit_time(CommitTime {
            seconds: i64::MAX,
            offset_seconds: i32::MAX,
        });
        assert_eq!(moment.iso_date(), "1970-01-01");
    }

    #[test]
    fn durations_are_told_the_way_people_tell_them() {
        let day = 86_400;
        assert_eq!(describe_duration(0), "less than a minute");
        assert_eq!(describe_duration(59), "less than a minute");
        assert_eq!(describe_duration(60), "one minute");
        assert_eq!(describe_duration(25 * 60), "25 minutes");
        assert_eq!(describe_duration(5 * 3600), "five hours");
        assert_eq!(describe_duration(day), "one day");
        assert_eq!(describe_duration(963 * day), "963 days");
        assert_eq!(describe_duration(1099 * day), "1,099 days");
        assert_eq!(
            describe_duration(3 * 365 * day + 4 * 30 * day),
            "three years and four months"
        );
        assert_eq!(describe_duration(7 * 365 * day), "seven years");
        assert_eq!(
            describe_duration(-5),
            "less than a minute",
            "clock skew never goes negative"
        );
    }

    #[test]
    fn days_are_always_digits() {
        assert_eq!(describe_days(963 * 86_400), "963 days");
        assert_eq!(describe_days(86_400), "1 day");
        assert_eq!(describe_days(3600), "0 days");
    }
}
