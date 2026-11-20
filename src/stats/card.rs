use serde::Serialize;

use crate::chronicle::Chronicle;
use crate::extract::Language;
use crate::lifecycle::{Life, Origin};
use crate::obituary::{Moment, describe_duration};

/// The essentials of one function's life, in a form every report can print.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LifeCard {
    /// Qualified name.
    pub name: String,
    /// Path of the file it lives (or lived) in.
    pub path: String,
    /// Source language.
    pub language: Language,
    /// Date of birth, `YYYY-MM-DD`.
    pub born: String,
    /// Whether the birth is merely the start of the records.
    pub born_inherited: bool,
    /// Date of death, if dead.
    pub died: Option<String>,
    /// Whole days alive, summed over all incarnations.
    pub age_days: i64,
    /// The age in words ("963 days", "seven years and four months").
    pub age: String,
    /// How often it was edited.
    pub modifications: u32,
    /// How often it came back from the dead.
    pub resurrections: u32,
    /// How often it was renamed.
    pub renames: u32,
    /// How often it moved to another file.
    pub moves: u32,
}

impl LifeCard {
    /// Summarizes `life`.
    #[must_use]
    pub fn of(chronicle: &Chronicle, life: &Life) -> Self {
        let seconds = chronicle.seconds_alive(life);
        Self {
            name: life.last_seen.qualified_name.clone(),
            path: life.last_seen.path.clone(),
            language: life.language,
            born: moment_of(chronicle, life.born_at()).iso_date(),
            born_inherited: life.origin() == Origin::Inherited,
            died: life
                .death()
                .map(|(commit, _)| moment_of(chronicle, commit).iso_date()),
            age_days: chronicle.days_alive(life),
            age: describe_duration(seconds),
            modifications: life.modifications(),
            resurrections: life.resurrections(),
            renames: life.renames(),
            moves: life.moves(),
        }
    }
}

fn moment_of(chronicle: &Chronicle, commit: crate::lifecycle::CommitIdx) -> Moment {
    Moment::from_commit_time(chronicle.commit(commit).time)
}
