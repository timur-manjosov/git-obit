//! Turning a window of commits into parsed file updates, using all cores.
//!
//! Two parallel steps, then a hand-over: diff every commit of the window against its first
//! parent; parse every distinct blob that the diffs mention and the cache does not know;
//! finally attach the parse results to the changes, in commit order, for the sequential
//! lifecycle replay.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use rayon::prelude::*;

use crate::extract::{Language, MAX_PARSE_BYTES, ParseQuality, ParsedFile, SkipReason, extract};
use crate::history::{
    ChangeKind, ChangeSet, CommitId, DiffBase, FileChange, Horizon, PathFilter, Reader, Repository,
};
use crate::lifecycle::{FileState, FileUpdate};

use super::cache::{ParseCache, ParseKey};
use super::store::Store;
use super::{ChronicleError, ReplayStats};

/// Where parse results may already be waiting.
pub(super) struct Caches<'a> {
    /// The in-memory cache of recent parses.
    pub(super) memory: &'a mut ParseCache,
    /// The persistent cache, if enabled.
    pub(super) disk: Option<&'a Store>,
}

/// Diffs and parses one window of the chain.
///
/// `first_index` is the chain position of `commits[0]`; the very first commit of a chain
/// that does not reach a real root is compared against the empty tree.
pub(super) fn prepare(
    repository: &Repository,
    commits: &[CommitId],
    first_index: usize,
    horizon: Horizon,
    filter: &PathFilter,
    caches: Caches<'_>,
    stats: &mut ReplayStats,
) -> Result<Vec<Vec<FileUpdate>>, ChronicleError> {
    let change_sets = diff_commits(repository, commits, first_index, horizon, filter)?;
    let changes: Vec<Vec<FileChange>> = change_sets
        .into_iter()
        .map(|set| {
            stats.excluded_file_versions += set.excluded;
            stats.analysed_file_changes += set.files.len();
            set.files
        })
        .collect();
    let Caches { memory, disk } = caches;
    let parses = parse_blobs(repository, &changes, memory, disk, stats)?;
    changes
        .into_iter()
        .map(|changes| changes.into_iter().map(|c| to_update(c, &parses)).collect())
        .collect()
}

fn diff_commits(
    repository: &Repository,
    commits: &[CommitId],
    first_index: usize,
    horizon: Horizon,
    filter: &PathFilter,
) -> Result<Vec<ChangeSet>, ChronicleError> {
    commits
        .par_iter()
        .enumerate()
        .map_init(
            || repository.reader(),
            |reader, (offset, &commit)| {
                let imports_whole_tree = first_index + offset == 0 && horizon != Horizon::Root;
                let base = if imports_whole_tree {
                    DiffBase::EmptyTree
                } else {
                    DiffBase::FirstParent
                };
                reader.change_set(commit, base, filter)
            },
        )
        .collect::<Result<_, _>>()
        .map_err(ChronicleError::from)
}

/// Parses every blob mentioned by `changes` that is not cached yet (in memory or on disk)
/// and returns the parse of *every* mentioned blob, cached or fresh.
fn parse_blobs(
    repository: &Repository,
    changes: &[Vec<FileChange>],
    cache: &mut ParseCache,
    store: Option<&Store>,
    stats: &mut ReplayStats,
) -> Result<HashMap<ParseKey, Arc<ParsedFile>>, ChronicleError> {
    let mut seen = HashSet::new();
    let mut available = HashMap::new();
    let mut missing: Vec<ParseKey> = Vec::new();
    for change in changes.iter().flatten() {
        let Some(key) = parse_key(change) else {
            continue;
        };
        stats.file_versions += 1;
        if !seen.insert(key) {
            continue;
        }
        match cache.get(&key) {
            Some(cached) => {
                available.insert(key, cached);
            }
            None => missing.push(key),
        }
    }

    let fresh: Vec<(ParseKey, Arc<ParsedFile>, bool)> = missing
        .par_iter()
        .map_init(
            || repository.reader(),
            |reader, &key| {
                if let Some(stored) = store.and_then(|store| store.load(key)) {
                    return Ok((key, Arc::new(stored), false));
                }
                let parsed = parse_blob(reader, key)?;
                if let Some(store) = store {
                    store.save(key, &parsed);
                }
                Ok::<_, ChronicleError>((key, parsed, true))
            },
        )
        .collect::<Result<_, _>>()?;

    for (key, parsed, was_parsed) in fresh {
        if was_parsed {
            stats.blobs_parsed += 1;
        }
        match parsed.quality {
            ParseQuality::Clean => {}
            ParseQuality::LocalErrors => stats.with_local_errors += 1,
            ParseQuality::SyntaxErrors => stats.with_syntax_errors += 1,
            ParseQuality::Skipped(_) => stats.skipped += 1,
        }
        cache.insert(key, Arc::clone(&parsed));
        available.insert(key, parsed);
    }
    Ok(available)
}

fn parse_key(change: &FileChange) -> Option<ParseKey> {
    Some((change.new_blob()?, Language::from_path(&change.path)?))
}

fn parse_blob(
    reader: &Reader,
    (blob, language): ParseKey,
) -> Result<Arc<ParsedFile>, ChronicleError> {
    // Ask for the size first: a vendored 80 MB file is not worth reading just to refuse it.
    if reader.blob_size(blob)? > MAX_PARSE_BYTES as u64 {
        return Ok(Arc::new(ParsedFile::skipped(
            language,
            SkipReason::TooLarge,
        )));
    }
    let bytes = reader.read_blob(blob)?;
    Ok(Arc::new(extract(language, &bytes)?))
}

fn to_update(
    change: FileChange,
    parses: &HashMap<ParseKey, Arc<ParsedFile>>,
) -> Result<FileUpdate, ChronicleError> {
    let state = match change.kind {
        ChangeKind::Deleted { .. } => FileState::Deleted,
        ChangeKind::Added { .. } | ChangeKind::Modified { .. } => {
            let found = parse_key(&change)
                .and_then(|key| parses.get(&key))
                .ok_or_else(|| ChronicleError::MissingParse {
                    path: change.path.clone(),
                })?;
            FileState::Present(Arc::clone(found))
        }
    };
    Ok(FileUpdate {
        path: change.path,
        state,
    })
}
