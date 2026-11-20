use std::path::Path;

use gix::bstr::ByteSlice;
use gix::diff::tree::recorder::Change as TreeChange;

use super::error::GitResultExt;
use super::{
    Author, BlobId, ChangeKind, CommitId, CommitInfo, CommitTime, DiffBase, FileChange,
    HistoryError, PathFilter, commit::message_from_bytes,
};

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
        let name = display_name(&inner);
        Ok(Self { inner, name })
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
        let repo = self.inner.to_thread_local();
        let head = repo.head().git_context("reading HEAD")?;
        let tip = head.id().ok_or(HistoryError::EmptyRepository)?.detach();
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

    /// A per-thread handle for reading commits, diffs and blobs.
    #[must_use]
    pub fn reader(&self) -> Reader {
        Reader {
            repo: self.inner.to_thread_local(),
        }
    }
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

        let mut changes: Vec<FileChange> = recorder
            .records
            .into_iter()
            .filter_map(|change| to_file_change(change, filter))
            .collect();
        changes.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(changes)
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

/// Turns one raw tree-diff record into a file change, or drops it.
fn to_file_change(change: TreeChange, filter: &PathFilter) -> Option<FileChange> {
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

    if !filter.accepts_extension(path.as_bytes()) {
        return None;
    }
    let path = path.to_str_lossy().into_owned();
    filter.accepts(&path).then_some(FileChange { path, kind })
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
    let directory = repo.work_dir().unwrap_or_else(|| repo.git_dir());
    let Some(file_name) = directory.file_name() else {
        return "this repository".to_owned();
    };
    let file_name = file_name.to_string_lossy();
    file_name
        .strip_suffix(".git")
        .unwrap_or(&file_name)
        .to_owned()
}
