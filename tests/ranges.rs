//! Revision ranges: `git obit v1.0..v2.0` reports the deaths of that range only, while
//! lives are still traced from the beginning of history.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::doc_markdown
)]

mod support;

use std::path::Path;

use assert_cmd::Command;
use predicates::prelude::*;
use support::{BOB, CAROL, Commit, TestRepo, func, funcs};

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

fn json(repo: &TestRepo, args: &[&str]) -> serde_json::Value {
    let cache = tempfile::tempdir().unwrap();
    let mut command = obit(repo.path(), cache.path());
    command.args(args).args(["--format", "json"]);
    if !args.contains(&"--census") {
        command.args(["-n", "1000"]);
    }
    let output = command.assert().success().get_output().stdout.clone();
    serde_json::from_slice(&output).unwrap()
}

/// The names of the dead a run reports, sorted.
fn dead(repo: &TestRepo, args: &[&str]) -> Vec<String> {
    let mut names: Vec<String> = json(repo, args)["obituaries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|obituary| obituary["function"]["name"].as_str().unwrap().to_owned())
        .collect();
    names.sort();
    names
}

fn stdout(repo: &TestRepo, args: &[&str]) -> String {
    let cache = tempfile::tempdir().unwrap();
    let output = obit(repo.path(), cache.path())
        .args(args)
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    String::from_utf8(output).unwrap()
}

/// `main`: c1 (alpha, beta, gamma, delta) = v1 → c2 kills alpha = v2 → c3 kills beta.
fn linear() -> TestRepo {
    let repo = TestRepo::named("linear");
    let all = [("alpha", 1), ("beta", 2), ("gamma", 3), ("delta", 4)];
    repo.commit(
        Commit::new("birth of everyone")
            .on("2021-01-01")
            .write("src/lib.rs", funcs(&all)),
    );
    repo.git(&["tag", "v1"]);
    repo.commit(
        Commit::new("drop alpha")
            .by(BOB)
            .on("2021-02-01")
            .write("src/lib.rs", funcs(&all[1..])),
    );
    repo.git(&["tag", "-a", "-m", "annotated", "v2"]);
    repo.commit(
        Commit::new("drop beta")
            .by(CAROL)
            .on("2021-03-01")
            .write("src/lib.rs", funcs(&all[2..])),
    );
    repo
}

#[test]
fn a_range_reports_only_its_own_deaths() {
    let repo = linear();
    assert_eq!(dead(&repo, &[]), ["alpha", "beta"]);
    assert_eq!(dead(&repo, &["v1..v2"]), ["alpha"]);
    assert_eq!(dead(&repo, &["v2..HEAD"]), ["beta"]);
    assert_eq!(
        dead(&repo, &["v1.."]),
        ["alpha", "beta"],
        "`A..` ends at HEAD"
    );
    assert_eq!(
        dead(&repo, &["v1..v2", "--until", "2020-12-31"]),
        Vec::<String>::new()
    );
}

#[test]
fn lives_in_a_range_are_traced_from_the_beginning() {
    let repo = linear();
    let report = json(&repo, &["v1..v2"]);
    let alpha = &report["obituaries"][0];
    assert_eq!(alpha["born"]["date"], "2021-01-01", "born before the range");
    assert_eq!(alpha["born"]["inherited"], false);
    // Same death, same obituary: the text does not depend on the range.
    let full = json(&repo, &[]);
    let alpha_in_full = full["obituaries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|obituary| obituary["function"]["name"] == "alpha")
        .unwrap();
    assert_eq!(alpha["text"], alpha_in_full["text"]);
}

#[test]
fn a_single_revision_is_the_history_up_to_it() {
    let repo = linear();
    assert_eq!(dead(&repo, &["v2"]), ["alpha"], "annotated tags are peeled");
    let beta = stdout(&repo, &["v2", "--name", "beta"]);
    assert!(beta.contains("alive"), "{beta}");
    assert_eq!(dead(&repo, &["HEAD~2"]), Vec::<String>::new());
}

#[test]
fn an_empty_range_is_an_empty_report() {
    let repo = linear();
    let out = stdout(&repo, &["v2..v1"]);
    assert!(out.contains("Nobody died in linear in v2..v1"), "{out}");
    let report = json(&repo, &["HEAD..v1"]);
    assert_eq!(report["total_deaths"], 0);
}

#[test]
fn every_report_respects_the_range() {
    let repo = linear();
    let census = stdout(&repo, &["v1..v2", "--census"]);
    assert!(census.contains("3 living, 1 deceased"), "{census}");
    let census = json(&repo, &["v2", "--census"]);
    assert_eq!(census["census"]["living"], 3, "living as of the tip");

    let fame = stdout(&repo, &["v2..", "--hall-of-fame"]);
    assert!(
        fame.contains("Carol"),
        "only Carol buried anything in v2..: {fame}"
    );
    assert!(!fame.contains("Bob"), "{fame}");

    let graveyard = stdout(&repo, &["v1..v2", "--graveyard"]);
    assert!(graveyard.contains("alpha"), "{graveyard}");
    assert!(!graveyard.contains("beta"), "{graveyard}");

    let named = stdout(&repo, &["v1..v2", "--name", "alpha"]);
    assert!(named.contains("IN LOVING MEMORY"), "{named}");
    let cache = tempfile::tempdir().unwrap();
    obit(repo.path(), cache.path())
        .args(["v1..v2", "--name", "beta"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("none of them died in v1..v2"));
}

#[test]
fn unsupported_and_unknown_revisions_are_errors() {
    let repo = linear();
    let cache = tempfile::tempdir().unwrap();
    obit(repo.path(), cache.path())
        .arg("v1...v2")
        .assert()
        .failure()
        .stderr(predicate::str::contains("symmetric"));
    obit(repo.path(), cache.path())
        .arg("no-such-tag")
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "`no-such-tag` is not a revision or range",
        ));
}

/// `main`: c1 (keep, fix_me, main_only) → m1 kills main_only → merge of `release` (kills
/// fix_me). `release` branches off c1: r1 kills fix_me, tagged v1.1. The tag is not on
/// main's first-parent chain. One function per file, so the merges are clean.
fn release_branch() -> TestRepo {
    let repo = TestRepo::named("release");
    repo.commit(
        Commit::new("start")
            .on("2021-01-01")
            .write("src/keep.rs", func("keep", 1))
            .write("src/fix_me.rs", func("fix_me", 2))
            .write("src/main_only.rs", func("main_only", 3)),
    );
    repo.git(&["tag", "v1.0"]);
    repo.git(&["checkout", "--quiet", "-b", "release"]);
    repo.commit(
        Commit::new("release: drop fix_me")
            .by(BOB)
            .on("2021-02-01")
            .delete("src/fix_me.rs"),
    );
    repo.git(&["tag", "v1.1"]);
    repo.git(&["checkout", "--quiet", "main"]);
    repo.commit(
        Commit::new("main: drop main_only")
            .by(CAROL)
            .on("2021-03-01")
            .delete("src/main_only.rs"),
    );
    repo.git_as(
        CAROL,
        "2021-03-02T12:00:00+00:00",
        &[
            "merge",
            "--quiet",
            "--no-ff",
            "-m",
            "Merge release",
            "release",
        ],
    );
    repo
}

#[test]
fn an_endpoint_off_the_first_parent_chain_excludes_what_it_reaches() {
    let repo = release_branch();
    assert_eq!(dead(&repo, &[]), ["fix_me", "main_only"]);
    // fix_me died on the release branch, before v1.1: the merge that brings that death to
    // main brings in nothing new, so it is not part of v1.1..main.
    assert_eq!(dead(&repo, &["v1.1..main"]), ["main_only"]);
    // From v1.0, the release branch's work is new: the merge counts.
    assert_eq!(dead(&repo, &["v1.0..main"]), ["fix_me", "main_only"]);
    // The history of a tag off the chain is that tag's own first-parent history.
    assert_eq!(dead(&repo, &["v1.1"]), ["fix_me"]);
    assert_eq!(dead(&repo, &["v1.0..v1.1"]), ["fix_me"]);
}

/// `main`: c1 (mine, theirs, later) → m1 kills theirs. `feature` from c1: f1 kills mine →
/// merge of main (brings the death of theirs) → f2 kills later.
fn main_merged_into_feature() -> TestRepo {
    let repo = TestRepo::named("feature");
    repo.commit(
        Commit::new("start")
            .on("2021-01-01")
            .write("src/mine.rs", func("mine", 1))
            .write("src/theirs.rs", func("theirs", 2))
            .write("src/later.rs", func("later", 3)),
    );
    repo.git(&["checkout", "--quiet", "-b", "feature"]);
    repo.commit(
        Commit::new("feature: drop mine")
            .by(BOB)
            .on("2021-02-01")
            .delete("src/mine.rs"),
    );
    repo.git(&["checkout", "--quiet", "main"]);
    repo.commit(
        Commit::new("main: drop theirs")
            .by(CAROL)
            .on("2021-02-02")
            .delete("src/theirs.rs"),
    );
    repo.git(&["checkout", "--quiet", "feature"]);
    repo.git_as(
        BOB,
        "2021-02-03T12:00:00+00:00",
        &[
            "merge",
            "--quiet",
            "--no-ff",
            "-m",
            "Merge main into feature",
            "main",
        ],
    );
    repo.commit(
        Commit::new("feature: drop later")
            .by(BOB)
            .on("2021-02-04")
            .delete("src/later.rs"),
    );
    repo
}

#[test]
fn main_merged_into_a_feature_branch_does_not_count_mains_deaths() {
    let repo = main_merged_into_feature();
    assert_eq!(dead(&repo, &["feature"]), ["later", "mine", "theirs"]);
    // What did the feature branch kill? Not `theirs`: main killed it.
    assert_eq!(dead(&repo, &["main..feature"]), ["later", "mine"]);
    // Relative to the fork point, main's work is new to the feature branch too.
    assert_eq!(
        dead(&repo, &["main~1..feature"]),
        ["later", "mine", "theirs"]
    );
    // Everything main did is already in the feature branch.
    assert_eq!(dead(&repo, &["feature..main"]), Vec::<String>::new());
}
