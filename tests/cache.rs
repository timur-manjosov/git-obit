//! The persistent parse cache must be invisible: same output with an empty cache, a full
//! cache, a damaged cache, no cache and several runs at once.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use git_obit::chronicle::{self, CacheSettings, DEFAULT_CACHE_BYTES, Options};
use git_obit::history::Repository;
use predicates::prelude::*;
use support::story_repo;

const MODES: &[&[&str]] = &[
    &[],
    &["--hall-of-fame"],
    &["--census"],
    &["--graveyard"],
    &["--name", "parse_legacy_config"],
];
const FORMATS: &[&str] = &["terminal", "markdown", "json"];

fn obit(repo: &Path, cache: &Path) -> Command {
    let mut command = Command::cargo_bin("git-obit").unwrap();
    command
        .arg("-C")
        .arg(repo)
        .args(["--color", "never"])
        .env_remove("NO_COLOR")
        .env_remove("CLICOLOR_FORCE")
        .env("GIT_OBIT_CACHE_DIR", cache);
    command
}

/// Every mode in every format, concatenated.
fn everything(repo: &Path, cache: &Path, extra: &[&str]) -> String {
    let mut all = String::new();
    for mode in MODES {
        for format in FORMATS {
            let output = obit(repo, cache)
                .args(*mode)
                .args(["--format", format])
                .args(extra)
                .assert()
                .success()
                .get_output()
                .stdout
                .clone();
            all.push_str(&String::from_utf8(output).unwrap());
        }
    }
    all
}

fn entries(cache: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![cache.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let Ok(read) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in read.flatten() {
            if entry.file_type().unwrap().is_dir() {
                pending.push(entry.path());
            } else {
                found.push(entry.path());
            }
        }
    }
    found.sort();
    found
}

#[test]
fn output_is_byte_identical_with_an_empty_cache_a_full_cache_and_no_cache() {
    let repo = story_repo();
    let cache = tempfile::tempdir().unwrap();
    let uncached = everything(repo.path(), cache.path(), &["--no-cache"]);
    assert!(
        entries(cache.path()).is_empty(),
        "--no-cache writes nothing"
    );

    let cold = everything(repo.path(), cache.path(), &[]);
    let written = entries(cache.path());
    assert!(!written.is_empty(), "the first run fills the cache");
    let warm = everything(repo.path(), cache.path(), &[]);

    assert_eq!(cold, uncached);
    assert_eq!(warm, uncached);
    assert_eq!(
        entries(cache.path()),
        written,
        "a warm run writes nothing new"
    );
}

#[test]
fn a_warm_replay_parses_nothing() {
    let repo = story_repo();
    let cache = tempfile::tempdir().unwrap();
    let options = Options {
        cache: Some(CacheSettings {
            dir: cache.path().to_path_buf(),
            max_bytes: DEFAULT_CACHE_BYTES,
        }),
        ..Options::default()
    };
    let repository = Repository::open(repo.path()).unwrap();
    let cold = chronicle::build(&repository, &options, &mut |_| {}).unwrap();
    assert!(cold.stats().blobs_parsed > 0);
    assert_eq!(cold.stats().cache_hits, 0);
    assert_eq!(cold.stats().cache_writes, cold.stats().blobs_parsed);

    let warm = chronicle::build(&repository, &options, &mut |_| {}).unwrap();
    assert_eq!(warm.stats().blobs_parsed, 0);
    assert_eq!(warm.stats().cache_hits, cold.stats().blobs_parsed);
    assert_eq!(warm.lives(), cold.lives());
    assert_eq!(warm.warnings(), [] as [String; 0]);
}

#[test]
fn a_damaged_cache_is_repaired_without_changing_the_output() {
    let repo = story_repo();
    let cache = tempfile::tempdir().unwrap();
    let reference = everything(repo.path(), cache.path(), &["--no-cache"]);
    everything(repo.path(), cache.path(), &[]);

    let files = entries(cache.path());
    for (n, file) in files.iter().enumerate() {
        let bytes = std::fs::read(file).unwrap();
        let damaged = match n % 4 {
            0 => Vec::new(),
            1 => bytes[..bytes.len() / 2].to_vec(),
            2 => bytes.iter().map(|b| b ^ 0xff).collect(),
            _ => {
                let mut flipped = bytes.clone();
                let middle = flipped.len() / 2;
                flipped[middle] ^= 1;
                flipped
            }
        };
        std::fs::write(file, damaged).unwrap();
    }
    // A foreign file where an entry would be, and a directory from another version.
    let shard = files[0].parent().unwrap();
    std::fs::write(shard.join(format!("{}.rust", "0".repeat(38))), b"not ours").unwrap();
    let stale = cache.path().join("parse-0123456789abcdef0123456789abcdef");
    std::fs::create_dir_all(&stale).unwrap();

    assert_eq!(everything(repo.path(), cache.path(), &[]), reference);
    assert!(!stale.exists(), "other versions are removed");
    assert_eq!(everything(repo.path(), cache.path(), &[]), reference);
}

#[test]
fn concurrent_runs_share_one_cache_safely() {
    let repo = story_repo();
    let cache = tempfile::tempdir().unwrap();
    let reference = everything(repo.path(), cache.path(), &["--no-cache"]);
    let outputs: Vec<String> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..4)
            .map(|_| scope.spawn(|| everything(repo.path(), cache.path(), &[])))
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    for output in outputs {
        assert_eq!(output, reference);
    }
    assert!(
        entries(cache.path()).iter().all(|path| !path
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with(".tmp-")),
        "no temporary files are left behind"
    );
}

#[test]
fn an_unusable_cache_directory_is_a_warning_not_an_error() {
    let repo = story_repo();
    let dir = tempfile::tempdir().unwrap();
    let not_a_directory = dir.path().join("file");
    std::fs::write(&not_a_directory, b"").unwrap();
    let reference = everything(repo.path(), dir.path(), &["--no-cache"]);
    obit(repo.path(), &not_a_directory)
        .assert()
        .success()
        .stderr(predicate::str::contains("cannot be used"));
    assert_eq!(everything(repo.path(), &not_a_directory, &[]), reference);
}

#[test]
fn clear_cache_removes_the_cache() {
    let repo = story_repo();
    let cache = tempfile::tempdir().unwrap();
    everything(repo.path(), cache.path(), &[]);
    assert_ne!(entries(cache.path()), Vec::<PathBuf>::new());
    Command::cargo_bin("git-obit")
        .unwrap()
        .arg("--clear-cache")
        .env("GIT_OBIT_CACHE_DIR", cache.path())
        .assert()
        .success()
        .stdout(predicate::str::contains("Cleared the parse cache"));
    assert_eq!(entries(cache.path()), Vec::<PathBuf>::new());
}

#[test]
fn a_bad_size_limit_is_reported() {
    let repo = story_repo();
    let cache = tempfile::tempdir().unwrap();
    obit(repo.path(), cache.path())
        .env("GIT_OBIT_CACHE_MAX_MB", "lots")
        .assert()
        .failure()
        .stderr(predicate::str::contains("GIT_OBIT_CACHE_MAX_MB"));
}
