use crate::extract::Language;
use crate::history::{CommitId, Horizon, PathFilter, Repository};
use crate::lifecycle::{CommitIdx, Origin, Tracker};

use std::sync::atomic::Ordering;

use super::cache::ParseCache;
use super::store::{CacheSettings, Store};
use super::{Chronicle, ChronicleError, ReplayStats, WINDOW_COMMITS, window};

/// What to analyse.
#[derive(Clone, Debug)]
pub struct Options {
    /// Replay the first-parent history of this commit instead of `HEAD`'s.
    pub tip: Option<CommitId>,
    /// Only look at the newest this-many commits of the first-parent chain.
    ///
    /// Functions already alive at the start of the window are recorded as inherited: their
    /// birth is unknown.
    pub max_commits: Option<usize>,
    /// Only look at files matching one of these patterns (plain path prefixes or globs),
    /// relative to the top of the repository (see
    /// [`resolve_pathspec`](crate::history::resolve_pathspec) for patterns typed relative to
    /// a directory). Empty means every file.
    pub paths: Vec<String>,
    /// Only look at these languages. Empty means all supported languages.
    pub languages: Vec<Language>,
    /// Keep parse results on disk between runs. `None` (the default) parses everything
    /// afresh; the output is the same either way.
    pub cache: Option<CacheSettings>,
    /// Recognize functions renamed *and* edited in one commit by the similarity of their
    /// bodies (on by default). Off, only renames that keep the body exactly are seen, as
    /// in git-obit 0.1.0.
    pub fuzzy_renames: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            tip: None,
            max_commits: None,
            paths: Vec::new(),
            languages: Vec::new(),
            cache: None,
            fuzzy_renames: true,
        }
    }
}

impl Options {
    fn file_filter(&self) -> Result<PathFilter, ChronicleError> {
        let languages: &[Language] = if self.languages.is_empty() {
            &Language::ALL
        } else {
            &self.languages
        };
        let extensions = languages.iter().flat_map(|language| language.extensions());
        let known = Language::ALL
            .iter()
            .flat_map(|language| language.extensions());
        let build_output = Language::ALL
            .iter()
            .filter(|language| language.skips_dist_directories())
            .flat_map(|language| language.extensions());
        Ok(PathFilter::new(extensions.copied(), &self.paths)?
            .with_known_extensions(known.copied())
            .with_build_output_skipped(build_output.copied()))
    }
}

/// How far the replay has come; passed to the progress callback after every window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    /// Commits replayed so far.
    pub commits_done: usize,
    /// Commits to replay in total.
    pub commits_total: usize,
}

/// Replays the first-parent history of `HEAD` and records the life of every function.
///
/// `on_progress` is called on the calling thread after each window of commits.
///
/// # Errors
///
/// [`ChronicleError::History`] if the repository cannot be read (including
/// [`HistoryError::EmptyRepository`](crate::history::HistoryError::EmptyRepository)),
/// [`ChronicleError::Extract`] if a grammar cannot be loaded.
pub fn build(
    repository: &Repository,
    options: &Options,
    on_progress: &mut dyn FnMut(Progress),
) -> Result<Chronicle, ChronicleError> {
    let chain = repository.first_parent_chain_from(options.tip, options.max_commits)?;
    let filter = options.file_filter()?;
    let commits = repository.reader().commit_infos(&chain.commits)?;

    let mut warnings = Vec::new();
    let store = options.cache.as_ref().and_then(|settings| {
        Store::open(&settings.dir)
            .map_err(|error| {
                warnings.push(format!(
                    "the parse cache in {} cannot be used ({error}); parsing without it",
                    settings.dir.display()
                ));
            })
            .ok()
    });

    let mut tracker = Tracker::new().with_fuzzy_renames(options.fuzzy_renames);
    let mut cache = ParseCache::default();
    let mut stats = ReplayStats {
        commits: chain.commits.len(),
        ..ReplayStats::default()
    };

    for (window_number, window_commits) in chain.commits.chunks(WINDOW_COMMITS).enumerate() {
        let first_index = window_number * WINDOW_COMMITS;
        let updates = window::prepare(
            repository,
            window_commits,
            first_index,
            chain.horizon,
            &filter,
            window::Caches {
                memory: &mut cache,
                disk: store.as_ref(),
            },
            &mut stats,
        )?;
        for (offset, updates) in updates.into_iter().enumerate() {
            let index = first_index + offset;
            let origin = if index == 0 && chain.horizon != Horizon::Root {
                Origin::Inherited
            } else {
                Origin::Born
            };
            tracker.apply(CommitIdx::new(index), origin, updates);
        }
        on_progress(Progress {
            commits_done: first_index + window_commits.len(),
            commits_total: chain.commits.len(),
        });
    }

    if let (Some(store), Some(settings)) = (&store, &options.cache) {
        let counters = &store.counters;
        stats.cache_hits = counters.hits.load(Ordering::Relaxed);
        stats.cache_writes = counters.writes.load(Ordering::Relaxed);
        stats.cache_discarded = counters.discarded.load(Ordering::Relaxed);
        stats.cache_errors = counters.errors.load(Ordering::Relaxed);
        if stats.cache_writes > 0 {
            store.enforce_limit(settings.max_bytes);
        }
        if stats.cache_errors > 0 {
            warnings.push(format!(
                "{} parse cache operations in {} failed; those files were parsed instead",
                stats.cache_errors,
                settings.dir.display()
            ));
        }
    }

    Ok(Chronicle::new(
        repository.name(),
        commits,
        tracker.into_lives(),
        chain.horizon,
    )
    .with_stats(stats)
    .with_warnings(warnings))
}
