//! Replaying a repository's history into a [`Chronicle`]: every commit, and the whole life
//! of every function.
//!
//! This module is where the three independent layers meet: it walks the first-parent
//! chain with `history`, parses file versions with `extract` and feeds the results, in
//! commit order, to the `lifecycle` tracker.
//!
//! The chain is processed in windows of [`WINDOW_COMMITS`] commits. Within a window the
//! expensive work (tree diffs, reading blobs, parsing) runs on all cores; only the cheap
//! matching is sequential. The result is **deterministic**: parallel steps produce data
//! that is consumed in chain order, never in completion order.
//!
//! ```no_run
//! use git_obit::chronicle::{build, Options};
//! use git_obit::history::Repository;
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let repository = Repository::open(".")?;
//! let chronicle = build(&repository, &Options::default(), &mut |_progress| {})?;
//! println!("{} functions have died so far", chronicle.dead().len());
//! # Ok(())
//! # }
//! ```

mod builder;
mod cache;
mod record;
mod store;
mod window;

pub use builder::{Options, Progress, build};
pub use record::{Chronicle, ReplayStats, SECONDS_PER_DAY};
pub use store::{CacheSettings, DEFAULT_CACHE_BYTES, clear_cache, default_cache_dir};

use crate::extract::ExtractError;
use crate::history::HistoryError;

/// How many commits are diffed and parsed together before the sequential replay catches up.
/// Large enough to keep all cores busy, small enough to bound memory.
pub const WINDOW_COMMITS: usize = 512;

/// What can go wrong while building a chronicle.
#[derive(Debug, thiserror::Error)]
pub enum ChronicleError {
    /// The repository could not be read.
    #[error(transparent)]
    History(#[from] HistoryError),

    /// A tree-sitter grammar could not be loaded.
    #[error(transparent)]
    Extract(#[from] ExtractError),

    /// A parse result that must exist was not there: a bug, reported instead of panicking.
    #[error("internal error: the parse of `{path}` went missing")]
    MissingParse {
        /// The file whose parse was expected.
        path: String,
    },
}
