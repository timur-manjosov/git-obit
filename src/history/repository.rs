use std::collections::HashSet;
use std::error::Error;
use std::path::Path;

use gix::bstr::ByteSlice;
use gix::diff::tree::recorder::Change as TreeChange;

use super::error::GitResultExt;
use super::{
    Author, BlobId, ChangeKind, CommitId, CommitInfo, CommitTime, DiffBase, FileChange,
    HistoryError, PathFilter, Verdict, commit::message_from_bytes,
};

/// The files one commit changed, as far as a [`PathFilter`] cares.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChangeSet {
    /// Accepted changes, sorted by path.
    pub files: Vec<FileChange>,
    /// How many changed files of a supported kind the filter left out (by language or
    /// path). Deleted files count too.
    pub excluded: usize,
}

/// What lies beyond the oldest commit of a [`Chain`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Horizon {
    /// The oldest commit is a real root commit: the records are complete.
    Root,
    /// The repository is a shallow clone: older history exists upstream but is missing.
    Shallow,
    /// The caller asked for only the most recent commits (`--max-commits`).
    Truncated,
}

/// The first-parent history of `HEAD`.
#[derive(Clone, Debug)]
pub struct Chain {
    /// Commits from oldest to newest.
    pub commits: Vec<CommitId>,
    /// Whether the oldest commit is a real beginning.
    pub horizon: Horizon,
}

/// A git repository, opened read-only.
///
/// `Repository` is `Sync`: share it freely between threads and give each worker its own
/// [`Reader`] via [`Repository::reader`].
pub struct Repository {
    inner: gix::ThreadSafeRepository,
    name: String,
}

impl Repository {
    /// Opens the repository containing `path` (searching upwards, like git does).
    ///
    /// Bare repositories, linked worktrees and a detached `HEAD` are fine: only the
    /// object database and `HEAD` are read.
    ///
    /// # Errors
    ///
    /// [`HistoryError::NotARepository`] if there is no repository at or above `path`,
    /// [`HistoryError::Git`] for anything the backend rejects.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, HistoryError> {
        let path = path.as_ref();
        let start = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        if let Err(error) = gix::discover::upwards(&start) {
            return Err(if is_missing_repository(&error) {
                HistoryError::NotARepository { path: start }
            } else {
                HistoryError::Git {
                    context: "looking for a repository",
                    source: Box::new(error),
                }
            });
        }
        let inner =
            gix::ThreadSafeRepository::discover(&start).git_context("opening the repository")?;
        Ok(Self::from_inner(inner))
    }

    /// Opens the repository the way git itself would for a subcommand: `GIT_DIR` (and with
    /// it `GIT_WORK_TREE`) if set, which is how `git --git-dir=… obit` and hooks pass the
    /// repository on; otherwise discovery upwards from `start`, honouring
    /// `GIT_CEILING_DIRECTORIES` and `GIT_DISCOVERY_ACROSS_FILESYSTEM`.
    ///
    /// # Errors
    ///
    /// Like [`open`](Self::open); if `GIT_DIR` names something that is not a repository,
    /// [`HistoryError::NotARepository`] carries that path.
    pub fn open_from_environment(start: impl AsRef<Path>) -> Result<Self, HistoryError> {
        let Some(git_dir) = std::env::var_os("GIT_DIR") else {
            return Self::open(start);
        };
        let start = start.as_ref();
        let start = std::fs::canonicalize(start).unwrap_or_else(|_| start.to_path_buf());
        match gix::ThreadSafeRepository::discover_with_environment_overrides(&start) {
            Ok(inner) => Ok(Self::from_inner(inner)),
            Err(_) => Err(HistoryError::NotARepository {
                path: git_dir.into(),
            }),
        }
    }

    fn from_inner(inner: gix::ThreadSafeRepository) -> Self {
        let name = display_name(&inner);
        Self { inner, name }
    }

    /// The working tree's root directory, if the repository has one (bare repositories do
    /// not).
    #[must_use]
    pub fn workdir(&self) -> Option<&Path> {
        self.inner.work_dir()
    }

    /// Where `directory` lies inside the working tree, as a repository-relative path with
    /// `/` separators (`""` for the root), or `None` if it lies outside the working tree
    /// or there is none. This is git's "prefix": what relative pathspecs are relative to.
    #[must_use]
    pub fn prefix_of(&self, directory: &Path) -> Option<String> {
        let workdir = std::fs::canonicalize(self.workdir()?).ok()?;
        let directory = std::fs::canonicalize(directory).ok()?;
        let relative = directory.strip_prefix(&workdir).ok()?;
        let parts: Vec<String> = relative
            .components()
            .map(|part| part.as_os_str().to_string_lossy().into_owned())
            .collect();
        Some(parts.join("/"))
    }

    /// A short human-readable name: the working directory's name, or the git directory's
    /// without its `.git` suffix for bare repositories.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Whether this is a shallow clone, i.e. whether older history is missing.
    ///
    /// # Errors
    ///
    /// [`HistoryError::Git`] if the shallow file cannot be inspected.
    pub fn is_shallow(&self) -> Result<bool, HistoryError> {
        self.inner
            .to_thread_local()
            .is_shallow()
            .git_context("checking whether the clone is shallow")
    }

    /// Walks `HEAD`'s history along first parents, oldest commit first.
    ///
    /// Merge commits appear once and are compared against their first parent, so the
    /// commits of a merged branch are not counted a second time. With `limit`, only the
    /// newest `limit` commits are returned and the horizon is [`Horizon::Truncated`].
    ///
    /// # Errors
    ///
    /// [`HistoryError::EmptyRepository`] if `HEAD` has no commit yet.
    pub fn first_parent_chain(&self, limit: Option<usize>) -> Result<Chain, HistoryError> {
        self.first_parent_chain_from(None, limit)
    }

    /// [`first_parent_chain`](Self::first_parent_chain), starting at `tip` instead of
    /// `HEAD` when one is given.
    ///
    /// # Errors
    ///
    /// As for [`first_parent_chain`](Self::first_parent_chain).
    pub fn first_parent_chain_from(
        &self,
        tip: Option<CommitId>,
        limit: Option<usize>,
    ) -> Result<Chain, HistoryError> {
        let repo = self.inner.to_thread_local();
        let tip = if let Some(tip) = tip {
            tip.object_id()
        } else {
            let head = repo.head().git_context("reading HEAD")?;
            head.id().ok_or(HistoryError::EmptyRepository)?.detach()
        };
        if limit == Some(0) {
            return Ok(Chain {
                commits: Vec::new(),
                horizon: Horizon::Truncated,
            });
        }

        let walk = repo
            .rev_walk([tip])
            .first_parent_only()
            .all()
            .git_context("starting the history walk")?;
        let mut newest_first = Vec::new();
        for info in walk {
            let info = info.git_context("walking the history")?;
            newest_first.push(CommitId::from_object_id(info.id().detach()));
            if limit.is_some_and(|limit| newest_first.len() >= limit) {
                break;
            }
        }

        // The commit object lists its parents even when they are missing from the
        // object database (shallow boundary), so it tells us whether history goes on.
        let oldest = *newest_first.last().ok_or(HistoryError::EmptyRepository)?;
        let history_continues = repo
            .find_commit(oldest.object_id())
            .git_context("reading the oldest commit")?
            .parent_ids()
            .next()
            .is_some();
        let cut_by_limit = limit.is_some_and(|limit| newest_first.len() >= limit);
        let horizon = match (history_continues, cut_by_limit) {
            (false, _) => Horizon::Root,
            (true, true) => Horizon::Truncated,
            (true, false) => Horizon::Shallow,
        };

        newest_first.reverse();
        Ok(Chain {
            commits: newest_first,
            horizon,
        })
    }

    /// Resolves what the user asked for on the command line: one revision (`v2.0`, `HEAD~10`,
    /// a commit id) or a range `A..B` (`A..` means `A..HEAD`, `..B` means `HEAD..B`).
    ///
    /// # Errors
    ///
    /// [`HistoryError::InvalidRevision`] if a name does not resolve to a commit,
    /// [`HistoryError::UnsupportedRevision`] for `A...B` and other forms that do not describe
    /// a history with one tip.
    pub fn resolve_revisions(&self, spec: &str) -> Result<Revisions, HistoryError> {
        use gix::revision::plumbing::Spec;

        let repo = self.inner.to_thread_local();
        let invalid = |source: Box<dyn Error + Send + Sync>| HistoryError::InvalidRevision {
            spec: spec.to_owned(),
            source,
        };
        let unsupported = |reason| HistoryError::UnsupportedRevision {
            spec: spec.to_owned(),
            reason,
        };
        let parsed = repo
            .rev_parse(spec)
            .map_err(|error| invalid(Box::new(error)))?
            .detach();
        let commit = |id: gix::ObjectId| -> Result<CommitId, HistoryError> {
            let object = repo
                .find_object(id)
                .map_err(|error| invalid(Box::new(error)))?;
            let commit = object
                .peel_to_commit()
                .map_err(|error| invalid(Box::new(error)))?;
            Ok(CommitId::from_object_id(commit.id))
        };
        match parsed {
            Spec::Include(tip) => Ok(Revisions {
                tip: commit(tip)?,
                excluded: None,
            }),
            Spec::Range { from, to } => Ok(Revisions {
                tip: commit(to)?,
                excluded: Some(commit(from)?),
            }),
            Spec::Merge { .. } => Err(unsupported(
                "symmetric differences (A...B) have two tips; use A..B or B..A",
            )),
            _ => Err(unsupported("use one revision or a range A..B")),
        }
    }

    /// For every commit of `chain` (oldest first, as [`Chain::commits`]), whether its
    /// changes belong to the range `excluded..tip`, where `tip` is the chain's newest commit.
    ///
    /// A commit belongs to the range if it is not reachable from `excluded`, as in
    /// `git log excluded..tip`, with one exception: a merge whose merged-in parents are all
    /// reachable from `excluded` (typically `main` merged into a feature branch, then asked
    /// about with `main..feature`) only brings in work that is outside the range, so it does
    /// not belong to it either. `excluded` does not have to be on the chain, nor an ancestor
    /// of `tip`.
    ///
    /// # Errors
    ///
    /// [`HistoryError::Git`] if the history cannot be walked.
    pub fn range_membership(
        &self,
        chain: &[CommitId],
        excluded: CommitId,
    ) -> Result<Vec<bool>, HistoryError> {
        let Some(&tip) = chain.last() else {
            return Ok(Vec::new());
        };
        let repo = self.inner.to_thread_local();
        let walk = repo
            .rev_walk([tip.object_id()])
            .with_hidden([excluded.object_id()])
            .all()
            .git_context("walking the range")?;
        let mut in_range = HashSet::new();
        for info in walk {
            let info = info.git_context("walking the range")?;
            in_range.insert(info.id);
        }
        chain
            .iter()
            .map(|commit| {
                let id = commit.object_id();
                if !in_range.contains(&id) {
                    return Ok(false);
                }
                let commit = repo
                    .find_commit(id)
                    .git_context("reading a commit of the range")?;
                let merged_in: Vec<_> = commit.parent_ids().skip(1).collect();
                let only_brings_in_excluded_work = !merged_in.is_empty()
                    && merged_in
                        .iter()
                        .all(|parent| !in_range.contains(&parent.detach()));
                Ok(!only_brings_in_excluded_work)
            })
            .collect()
    }

    /// A per-thread handle for reading commits, diffs and blobs.
    #[must_use]
    pub fn reader(&self) -> Reader {
        Reader {
            repo: self.inner.to_thread_local(),
        }
    }
}

/// The commits a report is about, as resolved by [`Repository::resolve_revisions`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Revisions {
    /// The newest commit: history is replayed up to here.
    pub tip: CommitId,
    /// With a range `A..B`, `A`: deaths in commits reachable from it are not reported.
    pub excluded: Option<CommitId>,
}

/// A single-threaded handle on a [`Repository`]. Create one per worker thread.
pub struct Reader {
    repo: gix::Repository,
}

impl Reader {
    /// Loads author, time and message for each commit, resolving authors through
    /// `.mailmap` so one person with three e-mail addresses counts once.
    ///
    /// # Errors
    ///
    /// [`HistoryError::Git`] if a commit cannot be read or decoded.
    pub fn commit_infos(&self, ids: &[CommitId]) -> Result<Vec<CommitInfo>, HistoryError> {
        let mailmap = self.repo.open_mailmap();
        ids.iter()
            .map(|&id| self.commit_info(id, &mailmap))
            .collect()
    }

    fn commit_info(
        &self,
        id: CommitId,
        mailmap: &gix::mailmap::Snapshot,
    ) -> Result<CommitInfo, HistoryError> {
        let commit = self
            .repo
            .find_commit(id.object_id())
            .git_context("reading a commit")?;
        let decoded = commit.decode().git_context("decoding a commit")?;
        let author = mailmap.resolve(decoded.author().git_context("decoding an author")?);
        Ok(CommitInfo {
            id,
            author: Author {
                name: author.name.to_str_lossy().into_owned(),
                email: author.email.to_str_lossy().into_owned(),
            },
            time: CommitTime {
                seconds: author.time.seconds,
                offset_seconds: author.time.offset,
            },
            message: message_from_bytes(decoded.message),
            parent_count: decoded.parents.len(),
        })
    }

    /// The regular files that `commit` added, modified or deleted relative to `base`,
    /// restricted to what `filter` accepts, sorted by path.
    ///
    /// Symlinks and submodules are ignored; a file that only changed its mode is not a
    /// change. Unchanged subtrees are skipped by object id, so the cost follows the size
    /// of the change, not of the repository.
    ///
    /// # Errors
    ///
    /// [`HistoryError::Git`] if a commit or tree cannot be read.
    pub fn changes(
        &self,
        commit: CommitId,
        base: DiffBase,
        filter: &PathFilter,
    ) -> Result<Vec<FileChange>, HistoryError> {
        Ok(self.change_set(commit, base, filter)?.files)
    }

    /// Like [`changes`](Self::changes), and also counts what the filter left out.
    ///
    /// # Errors
    ///
    /// [`HistoryError::Git`] if a commit or tree cannot be read.
    pub fn change_set(
        &self,
        commit: CommitId,
        base: DiffBase,
        filter: &PathFilter,
    ) -> Result<ChangeSet, HistoryError> {
        let commit = self
            .repo
            .find_commit(commit.object_id())
            .git_context("reading a commit")?;
        let new_tree = commit.tree().git_context("reading a commit's tree")?;
        let base_tree = match (base, commit.parent_ids().next()) {
            (DiffBase::FirstParent, Some(parent)) => Some(
                self.repo
                    .find_commit(parent.detach())
                    .and_then(|parent| parent.tree())
                    .git_context("reading the parent's tree")?,
            ),
            _ => None,
        };
        let empty_tree = self.repo.empty_tree();
        let old_tree = base_tree.as_ref().unwrap_or(&empty_tree);

        let mut recorder = gix::diff::tree::Recorder::default();
        gix::diff::tree(
            gix::objs::TreeRefIter::from_bytes(&old_tree.data, old_tree.id.kind()),
            gix::objs::TreeRefIter::from_bytes(&new_tree.data, new_tree.id.kind()),
            &mut gix::diff::tree::State::default(),
            &self.repo.objects,
            &mut recorder,
        )
        .git_context("diffing two trees")?;

        let mut set = ChangeSet::default();
        for record in recorder.records {
            match to_file_change(record, filter) {
                Some((Verdict::Accepted, change)) => set.files.push(change),
                Some((Verdict::Excluded, _)) => set.excluded += 1,
                Some((Verdict::Unsupported, _)) | None => {}
            }
        }
        set.files.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(set)
    }

    /// The size in bytes of a blob, without reading its content.
    ///
    /// # Errors
    ///
    /// [`HistoryError::Git`] if the object does not exist.
    pub fn blob_size(&self, id: BlobId) -> Result<u64, HistoryError> {
        Ok(self
            .repo
            .find_header(id.object_id())
            .git_context("reading a file version's header")?
            .size())
    }

    /// The raw bytes of a blob.
    ///
    /// # Errors
    ///
    /// [`HistoryError::Git`] if the object does not exist.
    pub fn read_blob(&self, id: BlobId) -> Result<Vec<u8>, HistoryError> {
        let mut blob = self
            .repo
            .find_blob(id.object_id())
            .git_context("reading a file version")?;
        Ok(std::mem::take(&mut blob.data))
    }
}

/// Turns one raw tree-diff record into a file change and the filter's verdict on it, or
/// drops it (directories, symlinks, submodules, unknown extensions).
fn to_file_change(change: TreeChange, filter: &PathFilter) -> Option<(Verdict, FileChange)> {
    let (path, kind) = match change {
        TreeChange::Addition {
            entry_mode,
            oid,
            path,
            ..
        } if entry_mode.is_blob() => (
            path,
            ChangeKind::Added {
                new: BlobId::from_object_id(oid),
            },
        ),
        TreeChange::Deletion {
            entry_mode,
            oid,
            path,
            ..
        } if entry_mode.is_blob() => (
            path,
            ChangeKind::Deleted {
                old: BlobId::from_object_id(oid),
            },
        ),
        TreeChange::Modification {
            previous_entry_mode,
            previous_oid,
            entry_mode,
            oid,
            path,
        } => {
            let old = BlobId::from_object_id(previous_oid);
            let new = BlobId::from_object_id(oid);
            let kind = match (previous_entry_mode.is_blob(), entry_mode.is_blob()) {
                // Only the executable bit changed: not a change to the code.
                (true, true) if previous_oid == oid => return None,
                (true, true) => ChangeKind::Modified { old, new },
                // A file turned into a symlink or submodule: for us, it is gone.
                (true, false) => ChangeKind::Deleted { old },
                (false, true) => ChangeKind::Added { new },
                (false, false) => return None,
            };
            (path, kind)
        }
        _ => return None,
    };

    if !filter.knows_extension(path.as_bytes()) {
        return None;
    }
    let path = path.to_str_lossy().into_owned();
    Some((filter.verdict(&path), FileChange { path, kind }))
}

/// Whether discovery failed because there simply is no repository (as opposed to, say,
/// an unreadable directory). gix wraps the typed error, so it has to be dug out.
fn is_missing_repository(error: &gix::Error) -> bool {
    use gix::discover::upwards::Error;
    matches!(
        error.downcast_any_ref::<Error>(),
        Some(
            Error::NoGitRepository { .. }
                | Error::NoGitRepositoryWithinCeiling { .. }
                | Error::NoGitRepositoryWithinFs { .. }
        )
    )
}

fn display_name(repo: &gix::ThreadSafeRepository) -> String {
    // Named after the project, not after where it happens to be checked out: `GIT_DIR=…/x/.git`
    // from another directory is still "x".
    let git_dir = repo.git_dir();
    let directory = if git_dir.file_name().is_some_and(|name| name == ".git") {
        git_dir.parent().unwrap_or(git_dir)
    } else {
        repo.work_dir().unwrap_or(git_dir)
    };
    let Some(file_name) = directory.file_name() else {
        return "this repository".to_owned();
    };
    let file_name = file_name.to_string_lossy();
    file_name
        .strip_suffix(".git")
        .unwrap_or(&file_name)
        .to_owned()
}
