//! `git obit` on its own repository: the program must be able to write the obituary of its
//! own history without crashing, however the history looks at the time.
//!
//! Skipped when the sources are not a git checkout (a `cargo package` tarball, say).

// Tests may unwrap: a failing fixture is a failing test.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

use assert_cmd::Command;

/// The binary, with a parse cache under `target/` instead of the developer's own.
fn binary() -> Command {
    let mut command = Command::cargo_bin("git-obit").unwrap();
    command.env(
        "GIT_OBIT_CACHE_DIR",
        std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("parse-cache"),
    );
    command
}

fn checkout() -> Option<&'static Path> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    root.join(".git").exists().then_some(root)
}

#[test]
fn git_obit_can_read_its_own_history() {
    let Some(root) = checkout() else {
        return;
    };
    let assert = binary()
        .arg("-C")
        .arg(root)
        .args(["--format", "json", "--color", "never"])
        .assert()
        .success();
    let json: serde_json::Value = serde_json::from_slice(&assert.get_output().stdout).unwrap();
    assert_eq!(json["schema_version"], 1);
    assert!(json["repository"]["commits_analyzed"].as_u64().unwrap() > 0);
}

#[test]
fn every_mode_works_on_this_repository() {
    let Some(root) = checkout() else {
        return;
    };
    for mode in ["--graveyard", "--hall-of-fame", "--census"] {
        binary()
            .arg("-C")
            .arg(root)
            .args([mode, "--color", "never"])
            .assert()
            .success();
    }
}
