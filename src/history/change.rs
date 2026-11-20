use super::BlobId;

/// What happened to one file in one commit.
///
/// Renames are deliberately **not** a variant: git's similarity-based rename detection
/// works on whole files, while this tool tracks functions and can see more precisely,
/// from the functions themselves, which of them moved. A renamed file therefore shows up
/// as a deletion plus an addition, and the lifecycle layer pairs the functions up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeKind {
    /// The file did not exist before this commit.
    Added {
        /// Content after the commit.
        new: BlobId,
    },
    /// The file's content changed.
    Modified {
        /// Content before the commit.
        old: BlobId,
        /// Content after the commit.
        new: BlobId,
    },
    /// The file no longer exists after this commit.
    Deleted {
        /// Content before the commit.
        old: BlobId,
    },
}

/// A changed regular file, as seen by a single commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileChange {
    /// Repository-relative path with `/` separators (lossily converted if the path is
    /// not valid UTF-8).
    pub path: String,
    /// What happened to it.
    pub kind: ChangeKind,
}

impl FileChange {
    /// The content after the commit, or `None` if the file was deleted.
    #[must_use]
    pub fn new_blob(&self) -> Option<BlobId> {
        match self.kind {
            ChangeKind::Added { new } | ChangeKind::Modified { new, .. } => Some(new),
            ChangeKind::Deleted { .. } => None,
        }
    }
}

/// What a commit is compared against.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiffBase {
    /// The commit's first parent, or the empty tree for a root commit.
    FirstParent,
    /// The empty tree, even if the commit has a parent: used for the *horizon* commit of
    /// a shallow or truncated history, whose whole tree is imported at once.
    EmptyTree,
}
