use std::fmt;

/// How many hex digits of a commit id are shown to humans (`a1b2c3d`).
pub const SHORT_ID_LEN: usize = 7;

/// Commit messages are capped at this many bytes: a changelog pasted into a commit body
/// must not bloat memory for a repository with a hundred thousand commits.
const MAX_MESSAGE_BYTES: usize = 4096;

/// Subjects of GitHub-style merge commits whose *body* carries the interesting text.
const PULL_REQUEST_MERGE_PREFIX: &str = "Merge pull request";

macro_rules! object_id_newtype {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(gix::ObjectId);

        impl $name {
            pub(crate) fn from_object_id(id: gix::ObjectId) -> Self {
                Self(id)
            }

            pub(crate) fn object_id(self) -> gix::ObjectId {
                self.0
            }

            /// Parses a full hexadecimal object id; `None` if it is malformed.
            #[must_use]
            pub fn from_hex(hex: &str) -> Option<Self> {
                gix::ObjectId::from_hex(hex.as_bytes()).ok().map(Self)
            }

            /// The full lowercase hexadecimal id.
            #[must_use]
            pub fn to_hex(&self) -> String {
                self.0.to_string()
            }

            /// The abbreviated id used in prose, [`SHORT_ID_LEN`] hex digits long.
            #[must_use]
            pub fn short(&self) -> String {
                self.0.to_hex_with_len(SHORT_ID_LEN).to_string()
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Display::fmt(&self.0, f)
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}({})", stringify!($name), self.short())
            }
        }
    };
}

object_id_newtype! {
    /// The id of a commit.
    ///
    /// ```
    /// use git_obit::history::CommitId;
    ///
    /// let id = CommitId::from_hex("a1b2c3d4e5f60718293a4b5c6d7e8f9012345678").unwrap();
    /// assert_eq!(id.short(), "a1b2c3d");
    /// assert!(CommitId::from_hex("not a hash").is_none());
    /// ```
    CommitId
}

object_id_newtype! {
    /// The id of a blob, i.e. of one exact version of a file's content.
    BlobId
}

/// A point in time as recorded in a commit: UTC seconds plus the author's UTC offset.
///
/// The offset is kept because "died on a Thursday afternoon" is about the *author's*
/// afternoon, not Greenwich's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CommitTime {
    /// Seconds since the Unix epoch, UTC.
    pub seconds: i64,
    /// The author's offset from UTC in seconds (positive east of Greenwich).
    pub offset_seconds: i32,
}

/// The person who wrote a commit, after `.mailmap` resolution.
///
/// The e-mail address is used to tell people apart and is never printed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Author {
    /// Display name.
    pub name: String,
    /// E-mail address; identity key only.
    pub email: String,
}

impl Author {
    /// A stable key identifying this person: the lowercased e-mail, or the name if the
    /// e-mail is empty.
    #[must_use]
    pub fn identity_key(&self) -> String {
        if self.email.is_empty() {
            self.name.to_lowercase()
        } else {
            self.email.to_lowercase()
        }
    }
}

/// Everything about a commit that the rest of the program cares about.
#[derive(Clone, Debug)]
pub struct CommitInfo {
    /// The commit's id.
    pub id: CommitId,
    /// Who wrote it (author, not committer), after `.mailmap`.
    pub author: Author,
    /// When the author wrote it.
    pub time: CommitTime,
    /// The raw message, capped at a few KiB.
    pub message: String,
    /// Number of parents; more than one means a merge.
    pub parent_count: usize,
}

impl CommitInfo {
    /// The line that best summarizes what this commit did.
    ///
    /// Normally the subject line. For GitHub-style `Merge pull request #1 from x/y`
    /// commits the subject says nothing, but the first body line is the pull request's
    /// title, so that is used instead.
    ///
    /// ```
    /// use git_obit::history::{Author, CommitId, CommitInfo, CommitTime};
    ///
    /// let merge = CommitInfo {
    ///     id: CommitId::from_hex("a1b2c3d4e5f60718293a4b5c6d7e8f9012345678").unwrap(),
    ///     author: Author { name: "Bob Example".into(), email: "bob@example.com".into() },
    ///     time: CommitTime { seconds: 0, offset_seconds: 0 },
    ///     message: "Merge pull request #7 from bob/cleanup\n\nRemove the legacy config path\n".into(),
    ///     parent_count: 2,
    /// };
    /// assert_eq!(merge.headline(), "Remove the legacy config path");
    /// ```
    #[must_use]
    pub fn headline(&self) -> &str {
        let mut lines = self.message.lines();
        let subject = lines.next().unwrap_or("").trim();
        if subject.starts_with(PULL_REQUEST_MERGE_PREFIX)
            && let Some(title) = lines.map(str::trim).find(|line| !line.is_empty())
        {
            return title;
        }
        subject
    }

    /// Whether this commit has more than one parent.
    #[must_use]
    pub fn is_merge(&self) -> bool {
        self.parent_count > 1
    }
}

/// Converts raw message bytes to a capped, valid UTF-8 string.
pub(super) fn message_from_bytes(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    if text.len() <= MAX_MESSAGE_BYTES {
        return text.into_owned();
    }
    let mut end = MAX_MESSAGE_BYTES;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commit_with_message(message: &str) -> CommitInfo {
        CommitInfo {
            id: CommitId::from_hex("0123456789abcdef0123456789abcdef01234567").unwrap(),
            author: Author {
                name: "Alice Example".into(),
                email: "Alice@Example.com".into(),
            },
            time: CommitTime {
                seconds: 0,
                offset_seconds: 0,
            },
            message: message.into(),
            parent_count: 1,
        }
    }

    #[test]
    fn headline_is_the_subject_line() {
        let commit = commit_with_message("fix: parse empty files\n\nLong explanation.\n");
        assert_eq!(commit.headline(), "fix: parse empty files");
    }

    #[test]
    fn headline_of_pull_request_merge_is_the_pr_title() {
        let commit = commit_with_message("Merge pull request #12 from a/b\n\n\nDrop the old API\n");
        assert_eq!(commit.headline(), "Drop the old API");
    }

    #[test]
    fn headline_of_pull_request_merge_without_body_falls_back_to_subject() {
        let commit = commit_with_message("Merge pull request #12 from a/b\n");
        assert_eq!(commit.headline(), "Merge pull request #12 from a/b");
    }

    #[test]
    fn plain_branch_merges_keep_their_subject() {
        // Their bodies are usually conflict lists, which make poor last words.
        let commit = commit_with_message("Merge branch 'x' into main\n\nConflicts:\n\ta.rs\n");
        assert_eq!(commit.headline(), "Merge branch 'x' into main");
    }

    #[test]
    fn empty_message_has_empty_headline() {
        assert_eq!(commit_with_message("").headline(), "");
    }

    #[test]
    fn identity_key_prefers_lowercased_email() {
        let commit = commit_with_message("x");
        assert_eq!(commit.author.identity_key(), "alice@example.com");
        let nameless = Author {
            name: "Alice".into(),
            email: String::new(),
        };
        assert_eq!(nameless.identity_key(), "alice");
    }

    #[test]
    fn long_messages_are_cut_on_a_char_boundary() {
        let long = "ä".repeat(MAX_MESSAGE_BYTES);
        let capped = message_from_bytes(long.as_bytes());
        assert!(capped.len() <= MAX_MESSAGE_BYTES);
        assert!(capped.chars().all(|c| c == 'ä'));
    }

    #[test]
    fn invalid_utf8_messages_are_repaired() {
        assert_eq!(message_from_bytes(b"caf\xe9"), "caf\u{fffd}");
    }
}
