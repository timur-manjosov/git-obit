//! The life of every function: birth, edits, renames, moves, death, resurrection.
//!
//! This module is the heart of the program and deliberately knows nothing about git or
//! tree-sitter. It receives, per commit, the parsed state of the files that commit touched
//! and maintains an *identity* for every function across commits. Identity is established
//! by matching consecutive states (see the `matching` pass list), not by a global key.
//!
//! # State machine
//!
//! ```text
//!             Birth                      Death
//!   Unborn ──────────▶  Alive  ────────────────▶  Dead
//!                      ▲  │  ▲                      │
//!       Modification,  │  │  │      Resurrection    │
//!   Reincarnation (rename)│  └──────────────────────┘
//!   Emigration (move) ────┘
//! ```
//!
//! | Event | Meaning |
//! |---|---|
//! | `Birth` | first appearance (or `Inherited` at the horizon of the records) |
//! | `Modification` | body hash or signature changed |
//! | `Reincarnation` | same body, new qualified name: renamed, **not** dead |
//! | `Emigration` | moved to another file: **not** dead |
//! | `Death` | disappeared |
//! | `Resurrection` | a dead function returned with the same name and body |
//!
//! The invariants (alive xor dead, alternation, one transition per commit, a bijection
//! between functions and living identities) are written down in [`invariants`] and checked
//! by [`Tracker::check_invariants`].
//!
//! ```
//! use std::sync::Arc;
//! use git_obit::extract::{extract, Language};
//! use git_obit::lifecycle::{CommitIdx, FileState, FileUpdate, Origin, Tracker};
//!
//! let body = "fn parse() { let config = load(); validate(&config); apply(config); }";
//! let mut tracker = Tracker::new();
//! let parsed = |source: &str| Arc::new(extract(Language::Rust, source.as_bytes()).unwrap());
//! let update = |source: &str| FileUpdate {
//!     path: "src/lib.rs".into(),
//!     state: FileState::Present(parsed(source)),
//! };
//!
//! tracker.apply(CommitIdx::new(0), Origin::Born, vec![update(body)]);
//! // The function is renamed; the body stays: a reincarnation, not a death.
//! tracker.apply(CommitIdx::new(1), Origin::Born, vec![update(&body.replace("parse", "parse_config"))]);
//! // Then it is deleted: now it dies.
//! tracker.apply(CommitIdx::new(2), Origin::Born, vec![update("")]);
//!
//! let life = &tracker.lives()[0];
//! assert_eq!(life.renames(), 1);
//! assert!(!life.is_alive());
//! assert_eq!(life.death().map(|(commit, _)| commit), Some(CommitIdx::new(2)));
//! tracker.check_invariants().unwrap();
//! ```

mod event;
mod graveyard;
mod ids;
pub mod invariants;
mod kin;
mod life;
mod matching;
mod tracker;

pub use event::{Death, EventKind, Kin, LifeEvent, Origin};
pub use ids::{CommitIdx, LifeId};
pub use invariants::InvariantViolation;
pub use life::{Incarnation, Life, Snapshot};
pub use tracker::{FileState, FileUpdate, Tracker};

/// At most this many relatives are remembered per death (the nearest ones in the file);
/// the *count* of relatives is always exact.
pub const MAX_KIN_SAMPLE: usize = 256;

#[cfg(test)]
mod tests;
