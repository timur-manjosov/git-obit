//! Reports over a whole [`Chronicle`]: the hall of fame, the census and the list of recent
//! deaths. Everything here is a pure function of the chronicle.
//!
//! Two conventions hold throughout:
//!
//! * **Windows restrict deaths.** `--since` and `--until` select *which deaths count*;
//!   lives are always reconstructed from the full history, so ages stay right. Statistics
//!   about the living (the oldest function, the census of residents) describe the newest
//!   commit regardless of the window.
//! * **Ties break deterministically**, by age and then by identity, so two runs on the
//!   same history always crown the same record holder.

mod card;
mod census;
mod graveyard;
mod hall_of_fame;
mod window;

pub use card::LifeCard;
pub use census::{CauseCount, Census, FileCount, LanguageCount, MonthlyVitals, census};
pub use graveyard::{DEFAULT_PLOTS, Graveyard, Plot, graveyard};
pub use hall_of_fame::{HallOfFame, Holder, Honour, Title, hall_of_fame};
pub use window::{InvalidWindow, Window};

use crate::chronicle::Chronicle;
use crate::lifecycle::Life;
use crate::obituary::Moment;

/// The dead whose (final) death falls inside `window`, most recent first.
///
/// ```no_run
/// use git_obit::chronicle::{build, Options};
/// use git_obit::history::Repository;
/// use git_obit::stats::{recent_deaths, Window};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let chronicle = build(&Repository::open(".")?, &Options::default(), &mut |_| {})?;
/// let last_ten = recent_deaths(&chronicle, &Window::unbounded());
/// println!("{} functions have died", last_ten.len());
/// # Ok(())
/// # }
/// ```
#[must_use]
pub fn recent_deaths<'a>(chronicle: &'a Chronicle, window: &Window) -> Vec<&'a Life> {
    let mut dead: Vec<&Life> = chronicle
        .dead()
        .into_iter()
        .filter(|life| died_within(chronicle, life, window))
        .collect();
    dead.reverse();
    dead
}

/// Whether `life` is dead and its (final) death falls inside `window`.
#[must_use]
pub fn died_within(chronicle: &Chronicle, life: &Life, window: &Window) -> bool {
    life.death().is_some_and(|(commit, _)| {
        window.contains(Moment::from_commit_time(chronicle.commit(commit).time))
    })
}
