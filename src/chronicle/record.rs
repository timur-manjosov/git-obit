use crate::history::{CommitInfo, Horizon};
use crate::lifecycle::{CommitIdx, Life, LifeId};

/// Counters describing the work behind a [`Chronicle`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReplayStats {
    /// Commits replayed.
    pub commits: usize,
    /// File versions that appeared in some commit's diff (added or modified files).
    pub file_versions: usize,
    /// Distinct blobs that were actually parsed. `file_versions - blobs_parsed` versions
    /// were served from the cache or deduplicated within a window.
    pub blobs_parsed: usize,
    /// Blobs (parsed now or read from the persistent cache) with syntax errors confined to
    /// function bodies.
    pub with_local_errors: usize,
    /// Blobs with syntax errors between functions (deaths are deferred for these).
    pub with_syntax_errors: usize,
    /// Blobs that were skipped (binary, too large, timed out).
    pub skipped: usize,
    /// Changed files in a supported language that the language and path filters left out
    /// (counted per commit, deletions included).
    pub excluded_file_versions: usize,
    /// Changed files in a supported language that were analysed (counted per commit,
    /// deletions included). Zero means there was nothing to analyse.
    pub analysed_file_changes: usize,
    /// Parses served by the persistent cache instead of being parsed.
    pub cache_hits: usize,
    /// Parses written to the persistent cache.
    pub cache_writes: usize,
    /// Cache entries that failed to decode (damaged or foreign) and were removed.
    pub cache_discarded: usize,
    /// Cache reads or writes that failed with an I/O error.
    pub cache_errors: usize,
}

/// The complete, replayed record: every commit on the first-parent chain and the whole
/// life of every function that ever existed in it.
///
/// A `Chronicle` is plain data. It is built by [`build`](super::build) from a repository,
/// or by [`Chronicle::new`] from parts, which is how tests and examples get one without git.
#[derive(Debug)]
pub struct Chronicle {
    repository_name: String,
    commits: Vec<CommitInfo>,
    lives: Vec<Life>,
    horizon: Horizon,
    stats: ReplayStats,
    warnings: Vec<String>,
}

impl Chronicle {
    /// Assembles a chronicle from its parts. `commits` are oldest first and
    /// [`CommitIdx`] values index into them; `lives` are indexed by [`LifeId`].
    #[must_use]
    pub fn new(
        repository_name: impl Into<String>,
        commits: Vec<CommitInfo>,
        lives: Vec<Life>,
        horizon: Horizon,
    ) -> Self {
        let stats = ReplayStats {
            commits: commits.len(),
            ..ReplayStats::default()
        };
        Self {
            repository_name: repository_name.into(),
            commits,
            lives,
            horizon,
            stats,
            warnings: Vec::new(),
        }
    }

    pub(super) fn with_stats(mut self, stats: ReplayStats) -> Self {
        self.stats = stats;
        self
    }

    pub(super) fn with_warnings(mut self, warnings: Vec<String>) -> Self {
        self.warnings = warnings;
        self
    }

    /// Problems that did not stop the replay but deserve a mention (an unusable cache
    /// directory, say). The library never prints them; the caller decides.
    #[must_use]
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    /// The repository's display name.
    #[must_use]
    pub fn repository_name(&self) -> &str {
        &self.repository_name
    }

    /// Whether the records reach back to the first commit.
    #[must_use]
    pub fn horizon(&self) -> Horizon {
        self.horizon
    }

    /// Counters about the replay.
    #[must_use]
    pub fn stats(&self) -> ReplayStats {
        self.stats
    }

    /// The newest commit, or `None` for an empty chronicle.
    #[must_use]
    pub fn head(&self) -> Option<CommitIdx> {
        self.commits.len().checked_sub(1).map(CommitIdx::new)
    }

    /// All commits, oldest first.
    #[must_use]
    pub fn commits(&self) -> &[CommitInfo] {
        &self.commits
    }

    /// The display names of everyone who authored a commit, sorted and without
    /// duplicates (used to take them out of text for `--anonymous`).
    #[must_use]
    pub fn author_names(&self) -> Vec<&str> {
        let mut names: Vec<&str> = self
            .commits
            .iter()
            .map(|commit| commit.author.name.as_str())
            .collect();
        names.sort_unstable();
        names.dedup();
        names
    }

    /// One commit.
    ///
    /// # Panics
    ///
    /// Never for indices obtained from this chronicle's own lives; panics on an index
    /// from elsewhere, like slice indexing does.
    #[must_use]
    pub fn commit(&self, index: CommitIdx) -> &CommitInfo {
        &self.commits[index.index()]
    }

    /// Every life, indexed by [`LifeId`].
    #[must_use]
    pub fn lives(&self) -> &[Life] {
        &self.lives
    }

    /// One life.
    ///
    /// # Panics
    ///
    /// Like [`commit`](Self::commit): only for ids that do not belong to this chronicle.
    #[must_use]
    pub fn life(&self, id: LifeId) -> &Life {
        &self.lives[id.index()]
    }

    /// The functions that are alive at the newest commit.
    pub fn living(&self) -> impl Iterator<Item = &Life> {
        self.lives.iter().filter(|life| life.is_alive())
    }

    /// The functions that are dead at the newest commit, ordered by when they died
    /// (oldest death first, then by identity).
    #[must_use]
    pub fn dead(&self) -> Vec<&Life> {
        let mut dead: Vec<&Life> = self.lives.iter().filter(|life| !life.is_alive()).collect();
        dead.sort_by_key(|life| (life.death().map(|(commit, _)| commit), life.id));
        dead
    }

    /// Seconds the function has been alive, summed over all incarnations. A living
    /// function counts up to the newest commit. Clock skew never yields a negative age.
    #[must_use]
    pub fn seconds_alive(&self, life: &Life) -> i64 {
        let Some(head) = self.head() else { return 0 };
        life.incarnations()
            .iter()
            .map(|incarnation| {
                let start = self.commit(incarnation.start).time.seconds;
                let end = self.commit(incarnation.end.unwrap_or(head)).time.seconds;
                end.saturating_sub(start).max(0)
            })
            .sum()
    }

    /// Whole days the function has been alive (see [`seconds_alive`](Self::seconds_alive)).
    #[must_use]
    pub fn days_alive(&self, life: &Life) -> i64 {
        self.seconds_alive(life) / SECONDS_PER_DAY
    }
}

/// Seconds in a day; calendar quirks (leap seconds, DST) are irrelevant at day resolution.
pub const SECONDS_PER_DAY: i64 = 86_400;
