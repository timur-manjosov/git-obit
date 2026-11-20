//! The rules a correct replay can never break, as executable checks.
//!
//! 1. **Alive xor dead.** At every commit a function is unborn, alive or dead, never two.
//! 2. **Alternation.** Vital events go `Birth, (Death, Resurrection)*`; edits, renames and
//!    moves happen only while alive.
//! 3. **One transition per commit.** A vital event is the only thing that happens to its
//!    function in that commit, and vital events are in strictly increasing commits.
//! 4. **Bijection.** Every function in a tracked file belongs to exactly one living
//!    life, and every living life owns exactly one function.
//! 5. **Monotonic time.** Event commits never decrease.
//!
//! The tests run these after every commit of scripted and randomized replays.

use std::collections::HashSet;

use super::{CommitIdx, EventKind, Life, LifeId, Tracker};

/// A broken invariant, described in words.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error("invariant violated: {0}")]
pub struct InvariantViolation(pub String);

fn violation(message: impl Into<String>) -> Result<(), InvariantViolation> {
    Err(InvariantViolation(message.into()))
}

/// The three phases a function passes through.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Vitality {
    Alive,
    Dead,
}

/// Checks invariants 1, 2, 3 and 5 on the event list of every life.
///
/// # Errors
///
/// [`InvariantViolation`] describing the first broken rule.
pub fn check_lives(lives: &[Life]) -> Result<(), InvariantViolation> {
    for (position, life) in lives.iter().enumerate() {
        if life.id.index() != position {
            return violation(format!("{:?} is stored at position {position}", life.id));
        }
        check_events(life)?;
    }
    Ok(())
}

fn check_events(life: &Life) -> Result<(), InvariantViolation> {
    let id = life.id;
    let mut events = life.events.iter();
    let first = events.next();
    if !matches!(first.map(|e| &e.kind), Some(EventKind::Birth { .. })) {
        return violation(format!("{id:?} does not start with a birth"));
    }

    let mut vitality = Vitality::Alive;
    let mut previous_commit = first.map_or(CommitIdx::new(0), |e| e.commit);
    let mut last_vital_commit = Some(previous_commit);
    // Commits in which a vital event happened, to forbid company for them.
    let mut vital_commits = HashSet::from([previous_commit]);
    let mut non_vital_commits = HashSet::new();

    for event in events {
        if event.commit < previous_commit {
            return violation(format!("{id:?} has events out of order"));
        }
        previous_commit = event.commit;

        match (&event.kind, vitality) {
            (EventKind::Birth { .. }, _) => {
                return violation(format!("{id:?} is born a second time"));
            }
            (EventKind::Death(_), Vitality::Alive) => vitality = Vitality::Dead,
            (EventKind::Death(_), Vitality::Dead) => {
                return violation(format!("{id:?} dies while already dead"));
            }
            (EventKind::Resurrection { .. }, Vitality::Dead) => vitality = Vitality::Alive,
            (EventKind::Resurrection { .. }, Vitality::Alive) => {
                return violation(format!("{id:?} is resurrected while alive"));
            }
            (_, Vitality::Dead) => {
                return violation(format!("{id:?} changes while dead"));
            }
            (_, Vitality::Alive) => {}
        }

        if event.kind.is_vital() {
            if last_vital_commit.is_some_and(|last| event.commit <= last) {
                return violation(format!("{id:?} has two vital events in one commit"));
            }
            last_vital_commit = Some(event.commit);
            vital_commits.insert(event.commit);
        } else {
            non_vital_commits.insert(event.commit);
        }
    }

    if let Some(shared) = vital_commits.intersection(&non_vital_commits).next() {
        return violation(format!(
            "{id:?} has a vital event and another event in commit {shared:?}"
        ));
    }
    Ok(())
}

impl Tracker {
    /// Checks all five invariants, including the bijection between tracked functions and
    /// living lives, which needs the tracker's file state.
    ///
    /// # Errors
    ///
    /// [`InvariantViolation`] describing the first broken rule.
    pub fn check_invariants(&self) -> Result<(), InvariantViolation> {
        check_lives(self.lives())?;

        let mut owned: HashSet<LifeId> = HashSet::new();
        for (path, tracked) in self.tracked_files() {
            for entry in tracked {
                if !entry.is_in_range() {
                    return violation(format!(
                        "{path}: a tracked function points outside its parse"
                    ));
                }
                if !owned.insert(entry.life) {
                    return violation(format!(
                        "{:?} is tracked twice (seen again in {path})",
                        entry.life
                    ));
                }
                let Some(life) = self.lives().get(entry.life.index()) else {
                    return violation(format!("{path}: unknown {:?}", entry.life));
                };
                if !life.is_alive() {
                    return violation(format!("{:?} is dead but still tracked in {path}", life.id));
                }
            }
        }
        for life in self.lives() {
            if life.is_alive() && !owned.contains(&life.id) {
                return violation(format!("{:?} is alive but not tracked anywhere", life.id));
            }
        }
        Ok(())
    }
}
