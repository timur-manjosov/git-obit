use crate::chronicle::Chronicle;
use crate::history::Horizon;
use crate::obituary::{Cause, Moment, Seed};

use super::Window;

/// How many graves are drawn unless the user asks for more.
pub const DEFAULT_PLOTS: usize = 24;

/// One grave: what its headstone needs to know.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plot {
    /// The function's qualified name.
    pub name: String,
    /// Year of birth.
    pub born_year: i16,
    /// Year of death.
    pub died_year: i16,
    /// Date of death, `YYYY-MM-DD`.
    pub died: String,
    /// Whole days it lived.
    pub age_days: i64,
    /// How often it was edited (decides how many flowers lie on the grave).
    pub modifications: u32,
    /// How often it came back from the dead (decides whether the earth is disturbed).
    pub resurrections: u32,
    /// The most lines it ever spanned.
    pub peak_lines: u32,
    /// Why it died.
    pub cause: Cause,
    /// Decides the headstone's shape and decoration, so the same grave always looks the same.
    pub seed: u64,
}

/// A cemetery: the most recent graves, oldest first, plus the census of those not shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Graveyard {
    /// The repository the cemetery belongs to.
    pub repository: String,
    /// The graves drawn, oldest death first (they go in the back rows).
    pub plots: Vec<Plot>,
    /// All graves in the window, including those not drawn.
    pub total_graves: usize,
    /// Functions still alive.
    pub living: usize,
    /// Whether the records begin in the middle of history.
    pub history_is_partial: bool,
}

/// Lays out the cemetery: the `limit` most recent deaths inside `window`.
#[must_use]
pub fn graveyard(chronicle: &Chronicle, window: &Window, limit: usize) -> Graveyard {
    let in_window: Vec<_> = chronicle
        .dead()
        .into_iter()
        .filter(|life| {
            life.death().is_some_and(|(commit, _)| {
                window.contains(Moment::from_commit_time(chronicle.commit(commit).time))
            })
        })
        .collect();
    let skipped = in_window.len().saturating_sub(limit);
    let plots = in_window
        .iter()
        .skip(skipped)
        .filter_map(|life| {
            let (commit, death) = life.death()?;
            let death_commit = chronicle.commit(commit);
            let died = Moment::from_commit_time(death_commit.time);
            let seed = Seed::from_parts([
                life.last_seen.qualified_name.as_str(),
                &life.last_seen.body_hash.to_string(),
                &death_commit.id.to_hex(),
            ]);
            Some(Plot {
                name: life.last_seen.qualified_name.clone(),
                born_year: Moment::from_commit_time(chronicle.commit(life.born_at()).time).year(),
                died_year: died.year(),
                died: died.iso_date(),
                age_days: chronicle.days_alive(life),
                modifications: life.modifications(),
                resurrections: life.resurrections(),
                peak_lines: life.peak_lines,
                cause: Cause::classify_death(
                    death_commit.headline(),
                    death.companions,
                    death.file_deleted,
                ),
                seed: seed.value(),
            })
        })
        .collect();
    Graveyard {
        repository: chronicle.repository_name().to_owned(),
        plots,
        total_graves: in_window.len(),
        living: chronicle.living().count(),
        history_is_partial: chronicle.horizon() != Horizon::Root,
    }
}
