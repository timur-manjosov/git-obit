use std::error::Error;
use std::path::PathBuf;

/// Everything that can go wrong while reading a repository.
#[derive(Debug, thiserror::Error)]
pub enum HistoryError {
    /// The given path is not inside a git repository.
    #[error("not a git repository: {}", path.display())]
    NotARepository {
        /// The path the search started from.
        path: PathBuf,
    },

    /// `HEAD` points at a branch that has no commits yet.
    #[error("this repository has no commits yet")]
    EmptyRepository,

    /// A `--path` pattern could not be compiled.
    #[error("invalid path pattern `{pattern}`")]
    InvalidPattern {
        /// The pattern as the user wrote it.
        pattern: String,
        /// Why the glob compiler rejected it.
        #[source]
        source: globset::Error,
    },

    /// A `--path` pattern points outside the repository (`../x` at the top, or an
    /// absolute path elsewhere).
    #[error("`{pattern}` is outside the repository")]
    PathOutsideRepository {
        /// The pattern as the user wrote it.
        pattern: String,
    },

    /// A revision or range that does not name a commit of this repository.
    #[error("`{spec}` is not a revision or range of this repository")]
    InvalidRevision {
        /// The revision as the user wrote it.
        spec: String,
        /// Why the backend could not resolve it.
        #[source]
        source: Box<dyn Error + Send + Sync>,
    },

    /// A revision expression that names something other than one commit or an `A..B`
    /// range (`A...B`, `A^@`, …).
    #[error("`{spec}` is not supported: {reason}")]
    UnsupportedRevision {
        /// The revision as the user wrote it.
        spec: String,
        /// What is supported instead.
        reason: &'static str,
    },

    /// Any failure reported by the git backend, with what we were doing at the time.
    #[error("git failed while {context}")]
    Git {
        /// What the program was trying to do ("reading HEAD", "diffing a commit", …).
        context: &'static str,
        /// The backend's own error.
        #[source]
        source: Box<dyn Error + Send + Sync>,
    },
}

/// Attaches a human-readable context to errors coming out of the git backend.
///
/// Keeps every `gix` call site to one line and keeps `gix` error types out of the
/// public API: callers only ever see [`HistoryError`].
pub(super) trait GitResultExt<T> {
    fn git_context(self, context: &'static str) -> Result<T, HistoryError>;
}

impl<T, E> GitResultExt<T> for Result<T, E>
where
    E: Error + Send + Sync + 'static,
{
    fn git_context(self, context: &'static str) -> Result<T, HistoryError> {
        self.map_err(|source| HistoryError::Git {
            context,
            source: Box::new(source),
        })
    }
}
