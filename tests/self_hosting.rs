//! `git obit` on its own repository: the program must be able to write the obituary of its
//! own history without crashing, however the history looks at the time.
//!
//! Skipped when the sources are not a git checkout (a `cargo package` tarball, say).

// Tests may unwrap: a failing fixture is a failing test.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

use assert_cmd::Command;

fn checkout() -> Option<&'static Path> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    root.join(".git").exists().then_some(root)
}

#[test]
fn git_obit_can_read_its_own_history() {
    let Some(root) = checkout() else {
        return;
    };
    let assert = Command::cargo_bin("git-obit")
        .unwrap()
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
        Command::cargo_bin("git-obit")
            .unwrap()
            .arg("-C")
            .arg(root)
            .args([mode, "--color", "never"])
            .assert()
            .success();
    }
}
