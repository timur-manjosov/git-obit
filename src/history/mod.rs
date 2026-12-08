//! Read access to a git repository: the first-parent chain, per-commit file changes and
//! blob contents.
//!
//! This is the only module that talks to the git backend (`gix`); everything else sees the
//! small value types defined here. See `docs/DESIGN.md` for why `gix` and not `git2`.
//!
//! ```no_run
//! use git_obit::history::{DiffBase, PathFilter, Repository};
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let repo = Repository::open(".")?;
//! let chain = repo.first_parent_chain(None)?;
//! let filter = PathFilter::new(["rs"], &[])?;
//! let reader = repo.reader();
//! for &commit in &chain.commits {
//!     for change in reader.changes(commit, DiffBase::FirstParent, &filter)? {
//!         println!("{commit}: {} {:?}", change.path, change.kind);
//!     }
//! }
//! # Ok(())
//! # }
//! ```

mod change;
mod commit;
mod error;
mod filter;
mod repository;

pub use change::{ChangeKind, DiffBase, FileChange};
pub use commit::{Author, BlobId, CommitId, CommitInfo, CommitTime, SHORT_ID_LEN};
pub use error::HistoryError;
pub use filter::{PathFilter, Verdict, resolve_pathspec};
pub use repository::{Chain, ChangeSet, Horizon, Reader, Repository, Revisions};
