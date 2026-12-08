use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::chronicle::{Chronicle, SECONDS_PER_DAY};
use crate::extract::Language;
use crate::history::Horizon;
use crate::lifecycle::{EventKind, Origin};
use crate::obituary::{Cause, Moment};

use super::Window;

/// Functions that died within this many days count as infant mortality.
const INFANT_DAYS: i64 = 7;

/// Living and dead functions of one language.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LanguageCount {
    /// The language.
    pub language: Language,
    /// Alive at the newest commit.
    pub living: u64,
    /// Dead.
    pub dead: u64,
}

/// Births and deaths in one calendar month.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MonthlyVitals {
    /// `YYYY-MM`.
    pub month: String,
    /// Functions born (resurrections and inherited records excluded).
    pub births: u32,
    /// Functions that died.
    pub deaths: u32,
}

/// How often a cause of death occurred.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CauseCount {
    /// The cause.
    pub cause: Cause,
    /// Its label, as printed in obituaries.
    pub label: &'static str,
    /// Number of deaths.
    pub deaths: u32,
}

/// A file and a number of functions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FileCount {
    /// Repository-relative path.
    pub path: String,
    /// How many functions.
    pub functions: u32,
}

/// The demographics of a codebase.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Census {
    /// The repository's name.
    pub repository: String,
    /// The date of the newest commit.
    pub as_of: Option<String>,
    /// Functions alive at the newest commit.
    pub living: u64,
    /// Functions that have died (within the window).
    pub dead: u64,
    /// How many files have at least one living function.
    pub files_inhabited: u64,
    /// Mean age of the living, in days.
    pub average_age_days: f64,
    /// Median age of the living, in whole days: for an even count the mean of the two
    /// middle ages, rounded down (the field is an integer in the JSON schema).
    pub median_age_days: i64,
    /// Mean lifetime of the dead, in days.
    pub life_expectancy_days: Option<f64>,
    /// Share of the dead that lived less than a week, in percent.
    pub infant_mortality_percent: Option<f64>,
    /// Living and dead by language.
    pub by_language: Vec<LanguageCount>,
    /// Births and deaths per month, without gaps.
    pub monthly: Vec<MonthlyVitals>,
    /// Causes of death, most common first.
    pub causes: Vec<CauseCount>,
    /// The file with the most living functions.
    pub busiest_file: Option<FileCount>,
    /// The file in which the most functions have died.
    pub deadliest_file: Option<FileCount>,
    /// Whether the records begin in the middle of history.
    pub history_is_partial: bool,
}

/// Counts everyone. See the module documentation for how `window` applies.
#[must_use]
pub fn census(chronicle: &Chronicle, window: &Window) -> Census {
    let living_ages: Vec<i64> = chronicle
        .living()
        .map(|life| chronicle.seconds_alive(life) / SECONDS_PER_DAY)
        .collect();
    let dead: Vec<_> = chronicle
        .dead()
        .into_iter()
        .filter(|life| {
            life.death().is_some_and(|(commit, _)| {
                window.contains(Moment::from_commit_time(chronicle.commit(commit).time))
            })
        })
        .collect();
    let lifetimes: Vec<i64> = dead
        .iter()
        .map(|life| chronicle.seconds_alive(life) / SECONDS_PER_DAY)
        .collect();

    Census {
        repository: chronicle.repository_name().to_owned(),
        as_of: chronicle
            .head()
            .map(|head| Moment::from_commit_time(chronicle.commit(head).time).iso_date()),
        living: living_ages.len() as u64,
        dead: dead.len() as u64,
        files_inhabited: chronicle
            .living()
            .map(|life| life.last_seen.path.as_str())
            .collect::<BTreeSet<_>>()
            .len() as u64,
        average_age_days: mean(&living_ages).unwrap_or(0.0),
        median_age_days: median(&living_ages),
        life_expectancy_days: mean(&lifetimes),
        infant_mortality_percent: (!lifetimes.is_empty()).then(|| {
            let infants = lifetimes.iter().filter(|&&days| days < INFANT_DAYS).count();
            100.0 * infants as f64 / lifetimes.len() as f64
        }),
        by_language: by_language(chronicle, &dead),
        monthly: monthly(chronicle, window),
        causes: causes(chronicle, &dead),
        busiest_file: busiest_file(chronicle),
        deadliest_file: deadliest_file(&dead),
        history_is_partial: chronicle.horizon() != Horizon::Root,
    }
}

fn mean(values: &[i64]) -> Option<f64> {
    (!values.is_empty()).then(|| values.iter().sum::<i64>() as f64 / values.len() as f64)
}

/// The median, rounded down to a whole number for an even count (0 for no values).
fn median(values: &[i64]) -> i64 {
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    let middle = sorted.len() / 2;
    match (sorted.len() % 2, sorted.get(middle)) {
        (_, None) => 0,
        (1, Some(&value)) => value,
        (_, Some(&upper)) => {
            let lower = sorted[middle - 1];
            // Overflow-free; rounds towards zero, which for ages (never negative) is down.
            lower.midpoint(upper)
        }
    }
}

fn by_language(chronicle: &Chronicle, dead: &[&crate::lifecycle::Life]) -> Vec<LanguageCount> {
    Language::ALL
        .into_iter()
        .map(|language| LanguageCount {
            language,
            living: chronicle
                .living()
                .filter(|life| life.language == language)
                .count() as u64,
            dead: dead.iter().filter(|life| life.language == language).count() as u64,
        })
        .filter(|count| count.living + count.dead > 0)
        .collect()
}

fn monthly(chronicle: &Chronicle, window: &Window) -> Vec<MonthlyVitals> {
    let mut vitals: BTreeMap<String, (u32, u32)> = BTreeMap::new();
    for life in chronicle.lives() {
        for event in &life.events {
            let moment = Moment::from_commit_time(chronicle.commit(event.commit).time);
            if !window.contains(moment) {
                continue;
            }
            let entry = vitals.entry(moment.iso_month()).or_default();
            match &event.kind {
                EventKind::Birth {
                    origin: Origin::Born,
                } => entry.0 += 1,
                EventKind::Death(_) => entry.1 += 1,
                _ => {}
            }
        }
    }
    fill_gaps(&vitals)
}

/// Inserts the months in which nothing happened, so charts have no holes.
fn fill_gaps(vitals: &BTreeMap<String, (u32, u32)>) -> Vec<MonthlyVitals> {
    let (Some(first), Some(last)) = (
        vitals.keys().next().cloned(),
        vitals.keys().next_back().cloned(),
    ) else {
        return Vec::new();
    };
    let mut months = Vec::new();
    let (mut year, mut month) = parse_month(&first);
    let end = parse_month(&last);
    while (year, month) <= end {
        let key = format!("{year:04}-{month:02}");
        let (births, deaths) = vitals.get(&key).copied().unwrap_or_default();
        months.push(MonthlyVitals {
            month: key,
            births,
            deaths,
        });
        if month == 12 {
            year += 1;
            month = 1;
        } else {
            month += 1;
        }
    }
    months
}

fn parse_month(key: &str) -> (i32, u32) {
    let (year, month) = key.split_once('-').unwrap_or((key, "1"));
    (year.parse().unwrap_or(1970), month.parse().unwrap_or(1))
}

fn causes(chronicle: &Chronicle, dead: &[&crate::lifecycle::Life]) -> Vec<CauseCount> {
    let mut counts: BTreeMap<Cause, u32> = BTreeMap::new();
    for life in dead {
        let Some((commit, death)) = life.death() else {
            continue;
        };
        let cause = Cause::classify_death(
            chronicle.commit(commit).headline(),
            death.companions,
            death.file_deleted,
        );
        *counts.entry(cause).or_insert(0) += 1;
    }
    let mut causes: Vec<CauseCount> = counts
        .into_iter()
        .map(|(cause, deaths)| CauseCount {
            cause,
            label: cause.label(),
            deaths,
        })
        .collect();
    causes.sort_by(|a, b| b.deaths.cmp(&a.deaths).then(a.cause.cmp(&b.cause)));
    causes
}

fn busiest_file(chronicle: &Chronicle) -> Option<FileCount> {
    let mut residents: BTreeMap<&str, u32> = BTreeMap::new();
    for life in chronicle.living() {
        *residents.entry(life.last_seen.path.as_str()).or_insert(0) += 1;
    }
    top_file(residents)
}

fn deadliest_file(dead: &[&crate::lifecycle::Life]) -> Option<FileCount> {
    let mut casualties: BTreeMap<&str, u32> = BTreeMap::new();
    for life in dead {
        *casualties.entry(life.last_seen.path.as_str()).or_insert(0) += 1;
    }
    top_file(casualties)
}

/// The path with the highest count; alphabetical order breaks ties.
fn top_file(counts: BTreeMap<&str, u32>) -> Option<FileCount> {
    counts
        .into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(a.0)))
        .map(|(path, functions)| FileCount {
            path: path.to_owned(),
            functions,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn months_without_events_are_filled_in() {
        let vitals = BTreeMap::from([
            ("2021-11".to_owned(), (2, 0)),
            ("2022-02".to_owned(), (0, 3)),
        ]);
        let months = fill_gaps(&vitals);
        let keys: Vec<_> = months.iter().map(|m| m.month.as_str()).collect();
        assert_eq!(keys, ["2021-11", "2021-12", "2022-01", "2022-02"]);
        assert_eq!((months[1].births, months[1].deaths), (0, 0));
        assert_eq!(months[3].deaths, 3);
    }

    #[test]
    fn no_events_no_months() {
        assert!(fill_gaps(&BTreeMap::new()).is_empty());
    }

    #[test]
    fn statistics_of_nothing_are_zeros() {
        assert_eq!(mean(&[]), None);
        assert_eq!(median(&[]), 0);
        assert_eq!(median(&[5, 1, 9]), 5);
        assert_eq!(median(&[7]), 7);
    }

    #[test]
    fn the_median_of_an_even_count_is_the_mean_of_the_middle_two() {
        // 0.1.0 returned the upper middle value (4 and 10 here).
        assert_eq!(median(&[2, 4]), 3);
        assert_eq!(median(&[1, 4]), 2, "2.5 days, rounded down");
        assert_eq!(median(&[10, 1, 3, 100]), 6);
        assert_eq!(median(&[i64::MAX, i64::MAX]), i64::MAX);
        assert!((mean(&[2, 4]).unwrap() - 3.0).abs() < 1e-9);
    }

    #[test]
    fn the_busiest_path_wins_with_alphabetical_ties() {
        let counts = BTreeMap::from([("b.rs", 3), ("a.rs", 3), ("c.rs", 1)]);
        assert_eq!(top_file(counts).unwrap().path, "a.rs");
        assert_eq!(top_file(BTreeMap::new()), None);
    }
}
