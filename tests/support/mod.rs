//! Shared helpers for the integration tests: build throw-away git repositories with
//! exact authors, dates and contents, using the real `git` binary.
//!
//! The environment is scrubbed (no global or system config, no signing) so a test run on
//! a developer machine behaves like one on CI.

// Each test crate uses a different subset of these helpers, and `pub` is how the
// including crates reach them.
#![allow(dead_code, unreachable_pub)]
// Helpers abort loudly: a broken fixture is a broken test.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Builder-style helpers read best when they take their argument by value.
#![allow(clippy::needless_pass_by_value)]

use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use tempfile::TempDir;

/// A person with a fixed identity.
#[derive(Clone, Copy, Debug)]
pub struct Person {
    pub name: &'static str,
    pub email: &'static str,
}

pub const ALICE: Person = Person {
    name: "Alice Example",
    email: "alice@example.com",
};
pub const BOB: Person = Person {
    name: "Bob Example",
    email: "bob@example.com",
};
pub const CAROL: Person = Person {
    name: "Carol Example",
    email: "carol@example.com",
};

/// The default commit date: noon UTC, so the weekday is the same in every time zone
/// within a few hours.
const DEFAULT_TIME: &str = "12:00:00+00:00";

/// A commit to be made: who, when, what message, which files change.
#[derive(Clone, Debug)]
pub struct Commit {
    author: Person,
    date: String,
    message: String,
    writes: Vec<(String, Vec<u8>)>,
    deletes: Vec<String>,
}

impl Commit {
    pub fn new(message: &str) -> Self {
        Self {
            author: ALICE,
            date: format!("2021-03-14T{DEFAULT_TIME}"),
            message: message.to_owned(),
            writes: Vec::new(),
            deletes: Vec::new(),
        }
    }

    pub fn by(mut self, author: Person) -> Self {
        self.author = author;
        self
    }

    /// `"2021-03-14"` (noon UTC) or a full ISO-8601 timestamp with offset.
    pub fn on(mut self, date: &str) -> Self {
        self.date = if date.contains('T') {
            date.to_owned()
        } else {
            format!("{date}T{DEFAULT_TIME}")
        };
        self
    }

    pub fn write(mut self, path: &str, content: impl AsRef<[u8]>) -> Self {
        self.writes
            .push((path.to_owned(), content.as_ref().to_vec()));
        self
    }

    pub fn delete(mut self, path: &str) -> Self {
        self.deletes.push(path.to_owned());
        self
    }
}

/// One commit for [`TestRepo::fast_import`]: cheap enough to create thousands.
#[derive(Clone, Debug)]
pub struct Import {
    pub message: String,
    /// Seconds since the epoch, UTC.
    pub timestamp: i64,
    pub files: Vec<(String, String)>,
    pub deletes: Vec<String>,
}

impl Import {
    pub fn new(message: &str, timestamp: i64) -> Self {
        Self {
            message: message.to_owned(),
            timestamp,
            files: Vec::new(),
            deletes: Vec::new(),
        }
    }

    pub fn write(mut self, path: &str, content: &str) -> Self {
        self.files.push((path.to_owned(), content.to_owned()));
        self
    }

    pub fn delete(mut self, path: &str) -> Self {
        self.deletes.push(path.to_owned());
        self
    }
}

/// A repository in a temporary directory that disappears with the value.
pub struct TestRepo {
    /// Keeps the temporary directory alive; the repository lives in a fixed-name
    /// subdirectory so that its name, which appears in output, is stable.
    _guard: TempDir,
    root: PathBuf,
}

impl TestRepo {
    pub fn new() -> Self {
        Self::named("repo")
    }

    /// A repository whose directory (and therefore display name) is `name`.
    pub fn named(name: &str) -> Self {
        let guard = tempfile::tempdir().expect("temporary directory");
        let root = guard.path().join(name);
        fs::create_dir_all(&root).unwrap();
        let repo = Self {
            _guard: guard,
            root,
        };
        repo.git(&["init", "--quiet", "--initial-branch=main"]);
        repo
    }

    pub fn path(&self) -> &Path {
        &self.root
    }

    /// Writes the files, stages everything, commits, and returns the full commit id.
    pub fn commit(&self, commit: Commit) -> String {
        for (path, content) in &commit.writes {
            let target = self.path().join(path);
            fs::create_dir_all(target.parent().expect("file has a parent")).unwrap();
            fs::write(target, content).unwrap();
        }
        for path in &commit.deletes {
            fs::remove_file(self.path().join(path)).unwrap();
        }
        self.git(&["add", "--all"]);
        self.git_as(
            commit.author,
            &commit.date,
            &["commit", "--quiet", "--allow-empty", "-m", &commit.message],
        );
        self.head()
    }

    pub fn head(&self) -> String {
        self.git(&["rev-parse", "HEAD"])
    }

    /// Creates a linear history on `main` with `git fast-import`, orders of magnitude faster
    /// than one `git commit` per commit. Only for freshly initialized repositories.
    pub fn fast_import(&self, author: Person, commits: &[Import]) {
        let mut stream = String::new();
        for (number, commit) in commits.iter().enumerate() {
            let signature = format!(
                "{} <{}> {} +0000",
                author.name, author.email, commit.timestamp
            );
            write!(
                stream,
                "commit refs/heads/main\nmark :{}\nauthor {signature}\ncommitter {signature}\ndata {}\n{}\n",
                number + 1,
                commit.message.len(),
                commit.message
            )
            .unwrap();
            for (path, content) in &commit.files {
                write!(
                    stream,
                    "M 100644 inline {path}\ndata {}\n{content}\n",
                    content.len()
                )
                .unwrap();
            }
            for path in &commit.deletes {
                writeln!(stream, "D {path}").unwrap();
            }
            stream.push('\n');
        }
        let mut child = Command::new("git")
            .current_dir(self.path())
            .args(["fast-import", "--quiet"])
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .stdin(Stdio::piped())
            .spawn()
            .expect("git is installed");
        child
            .stdin
            .take()
            .expect("piped stdin")
            .write_all(stream.as_bytes())
            .unwrap();
        assert!(
            child.wait().expect("git finishes").success(),
            "git fast-import failed"
        );
    }

    /// Runs git with the default test identity.
    pub fn git(&self, args: &[&str]) -> String {
        self.git_as(ALICE, &format!("2021-03-14T{DEFAULT_TIME}"), args)
    }

    /// Runs git as `who` at `date` and returns trimmed stdout. Panics on failure.
    pub fn git_as(&self, who: Person, date: &str, args: &[&str]) -> String {
        run_git(self.path(), who, date, args)
    }
}

impl Default for TestRepo {
    fn default() -> Self {
        Self::new()
    }
}

/// Runs `git` in `dir` with a fully controlled environment.
pub fn run_git(dir: &Path, who: Person, date: &str, args: &[&str]) -> String {
    let output = Command::new("git")
        .current_dir(dir)
        .args(["-c", "commit.gpgsign=false", "-c", "core.autocrlf=false"])
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_AUTHOR_NAME", who.name)
        .env("GIT_AUTHOR_EMAIL", who.email)
        .env("GIT_AUTHOR_DATE", date)
        .env("GIT_COMMITTER_NAME", who.name)
        .env("GIT_COMMITTER_EMAIL", who.email)
        .env("GIT_COMMITTER_DATE", date)
        .output()
        .expect("git is installed");
    assert!(
        output.status.success(),
        "git {args:?} failed in {}:\n{}",
        dir.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

/// A shallow clone (`--depth`) of `source`, living in its own temporary directory.
pub fn shallow_clone(source: &TestRepo, depth: u32) -> (TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("temporary directory");
    let target = dir.path().join("clone");
    let url = format!("file://{}", source.path().display());
    run_git(
        dir.path(),
        ALICE,
        "2021-03-14T12:00:00+00:00",
        &[
            "clone",
            "--quiet",
            "--depth",
            &depth.to_string(),
            &url,
            target.to_str().expect("utf-8 path"),
        ],
    );
    (dir, target)
}

/// A Rust function with a body long enough to be recognizable across renames and moves;
/// `tag` tells bodies apart.
pub fn func(name: &str, tag: u32) -> String {
    format!(
        "pub fn {name}(input: &str) -> usize {{\n    let mut total = 0;\n    for part in input.split(',') {{\n        total += part.len() + {tag};\n    }}\n    total\n}}\n"
    )
}

/// Several functions in one file.
pub fn funcs(functions: &[(&str, u32)]) -> String {
    functions
        .iter()
        .map(|(name, tag)| func(name, *tag))
        .collect()
}

/// A small repository with a plot: a function born in 2021 that dies for the second time
/// on 2023-11-02, a rename, a move, a death by neglect, a two-day mayfly, a demolished
/// file and an issue-mentioning fix. Every id and date is fixed, so output is stable.
pub fn story_repo() -> TestRepo {
    let repo = TestRepo::named("story");
    repo.commit(
        Commit::new("initial import")
            .by(ALICE)
            .on("2021-03-14")
            .write(
                "src/config.rs",
                funcs(&[
                    ("parse_legacy_config", 1),
                    ("parse_config", 2),
                    ("parse_yaml", 5),
                ]),
            )
            .write("src/util.rs", funcs(&[("helper", 3), ("temp_fix", 4)]))
            .write(
                "src/legacy/mod.rs",
                funcs(&[("old_a", 6), ("old_b", 7), ("old_c", 8)]),
            ),
    );
    repo.commit(
        Commit::new("fix: crash on empty config (#88)")
            .by(ALICE)
            .on("2021-06-01")
            .write(
                "src/config.rs",
                funcs(&[
                    ("parse_legacy_config", 1),
                    ("parse_config", 22),
                    ("parse_yaml", 5),
                ]),
            ),
    );
    repo.commit(
        Commit::new("rename helper to assist, move yaml parsing")
            .by(BOB)
            .on("2021-09-10")
            .write("src/util.rs", funcs(&[("assist", 3), ("temp_fix", 4)]))
            .write(
                "src/config.rs",
                funcs(&[("parse_legacy_config", 1), ("parse_config", 22)]),
            )
            .write("src/yaml.rs", func("parse_yaml", 5)),
    );
    repo.commit(
        Commit::new("wip")
            .by(CAROL)
            .on("2021-10-02")
            .write("src/scratch.rs", func("scratch", 9)),
    );
    repo.commit(
        Commit::new("wip: tmp")
            .by(CAROL)
            .on("2021-10-04")
            .delete("src/scratch.rs"),
    );
    repo.commit(
        Commit::new("remove unused temp_fix")
            .by(BOB)
            .on("2022-02-14")
            .write("src/util.rs", func("assist", 3)),
    );
    repo.commit(
        Commit::new("drop the legacy module")
            .by(BOB)
            .on("2022-05-20")
            .delete("src/legacy/mod.rs"),
    );
    repo.commit(
        Commit::new("refactor: remove legacy config path, nobody uses this")
            .by(ALICE)
            .on("2022-07-01")
            .write("src/config.rs", func("parse_config", 22)),
    );
    repo.commit(
        Commit::new("oops: bring back the legacy config path")
            .by(ALICE)
            .on("2022-08-01")
            .write(
                "src/config.rs",
                funcs(&[("parse_legacy_config", 1), ("parse_config", 22)]),
            ),
    );
    repo.commit(
        Commit::new("refactor: remove legacy config path again")
            .by(BOB)
            .on("2023-11-02")
            .write("src/config.rs", func("parse_config", 22)),
    );
    repo
}
