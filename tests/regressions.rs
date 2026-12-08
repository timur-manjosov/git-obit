//! Regression tests for the bugs fixed in 0.2.0. Each test names the situation it guards.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::path::Path;

use assert_cmd::Command;
use predicates::prelude::*;
use support::{ALICE, BOB, Commit, TestRepo, func, story_repo};

/// The binary, without `-C`, with a scrubbed environment and its own cache directory.
fn bare_obit(cache: &Path) -> Command {
    let mut command = Command::cargo_bin("git-obit").unwrap();
    command.args(["--color", "never"]);
    command
        .env_remove("NO_COLOR")
        .env_remove("CLICOLOR_FORCE")
        .env_remove("CLICOLOR")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env("GIT_OBIT_CACHE_DIR", cache);
    command
}

fn obit(repo: &Path, cache: &Path) -> Command {
    let mut command = bare_obit(cache);
    command.arg("-C").arg(repo);
    command
}

fn stdout_of(command: &mut Command) -> String {
    String::from_utf8(command.assert().success().get_output().stdout.clone()).unwrap()
}

fn json_of(command: &mut Command) -> serde_json::Value {
    serde_json::from_str(&stdout_of(command.args(["--format", "json"]))).unwrap()
}

// 1. `git --git-dir=<repo>/.git obit` and `GIT_DIR=… git obit`, from outside the repository.

#[test]
fn git_dir_from_the_environment_is_respected_without_repo() {
    let repo = story_repo();
    let cache = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let json = json_of(
        bare_obit(cache.path())
            .current_dir(elsewhere.path())
            .env("GIT_DIR", repo.path().join(".git")),
    );
    assert_eq!(json["total_deaths"], 6);
    assert_eq!(json["repository"]["name"], "story");
}

#[test]
fn git_dash_dash_git_dir_runs_the_subcommand_on_that_repository() {
    let repo = story_repo();
    let cache = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let binary = assert_cmd::cargo::cargo_bin("git-obit");
    let path = format!(
        "{}{}{}",
        binary.parent().unwrap().display(),
        if cfg!(windows) { ";" } else { ":" },
        std::env::var("PATH").unwrap_or_default()
    );
    let git_dir = format!("--git-dir={}", repo.path().join(".git").display());
    let output = std::process::Command::new("git")
        .current_dir(elsewhere.path())
        .args([git_dir.as_str(), "obit", "--format", "json"])
        .env("PATH", path)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_OBIT_CACHE_DIR", cache.path())
        .env_remove("GIT_DIR")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["total_deaths"], 6);
}

#[test]
fn an_explicit_repo_wins_over_git_dir() {
    let repo = story_repo();
    let other = TestRepo::new();
    other.commit(Commit::new("one").write("a.rs", func("alone", 1)));
    let cache = tempfile::tempdir().unwrap();
    let json = json_of(obit(repo.path(), cache.path()).env("GIT_DIR", other.path().join(".git")));
    assert_eq!(json["total_deaths"], 6);
}

// 2. `--path` is relative to the current directory (or to `-C`), like git's pathspecs.

#[test]
fn path_is_relative_to_the_current_directory() {
    let repo = story_repo();
    let cache = tempfile::tempdir().unwrap();
    let census = |command: &mut Command| json_of(command.arg("--census"))["census"].clone();

    let from_subdirectory = census(
        bare_obit(cache.path())
            .current_dir(repo.path().join("src"))
            .args(["--path", "config.rs"]),
    );
    assert_eq!(from_subdirectory["living"], 1, "{from_subdirectory}");
    // parse_legacy_config, and parse_yaml, which moved to a file outside the filter.
    assert_eq!(from_subdirectory["dead"], 2);

    let with_dash_c =
        census(obit(&repo.path().join("src"), cache.path()).args(["--path", "config.rs"]));
    assert_eq!(with_dash_c, from_subdirectory);

    let from_the_top = census(
        bare_obit(cache.path())
            .current_dir(repo.path().join("src"))
            .args(["--path", ":/src/config.rs"]),
    );
    assert_eq!(from_the_top, from_subdirectory);

    let parent = census(
        bare_obit(cache.path())
            .current_dir(repo.path().join("src/legacy"))
            .args(["--path", "../config.rs"]),
    );
    assert_eq!(parent, from_subdirectory);

    // Globs are relative too: `*.rs` from `src/legacy` sees only the legacy module.
    let glob = census(
        bare_obit(cache.path())
            .current_dir(repo.path().join("src/legacy"))
            .args(["--path", "*.rs"]),
    );
    assert_eq!(
        (glob["living"].clone(), glob["dead"].clone()),
        (0.into(), 3.into())
    );
}

#[test]
fn path_outside_the_repository_is_an_error() {
    let repo = story_repo();
    let cache = tempfile::tempdir().unwrap();
    obit(repo.path(), cache.path())
        .args(["--path", "../elsewhere"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("outside the repository"));
}

// 3. Telling "nothing to analyse", "the filter matches nothing" and "nobody died" apart.

#[test]
fn a_path_that_matches_nothing_is_an_error() {
    let repo = story_repo();
    let cache = tempfile::tempdir().unwrap();
    obit(repo.path(), cache.path())
        .args(["--path", "nope"])
        .assert()
        .failure()
        .code(1)
        .stderr(predicate::str::contains("matched no"))
        .stdout(predicate::str::contains("Nobody").not());
}

#[test]
fn a_language_that_matches_nothing_is_an_error() {
    let repo = story_repo();
    let cache = tempfile::tempdir().unwrap();
    obit(repo.path(), cache.path())
        .args(["--lang", "python"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("matched no"));
}

#[test]
fn a_repository_without_supported_files_says_so() {
    let repo = TestRepo::new();
    repo.commit(Commit::new("one").write("lib/a.rb", "def a\n  1\nend\n"));
    repo.commit(Commit::new("two").delete("lib/a.rb"));
    let cache = tempfile::tempdir().unwrap();
    obit(repo.path(), cache.path())
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "no source files in a supported language",
        ))
        .stdout(predicate::str::contains("Nobody").not());
}

#[test]
fn swapped_dates_are_an_error() {
    let repo = story_repo();
    let cache = tempfile::tempdir().unwrap();
    obit(repo.path(), cache.path())
        .args(["--since", "2030-01-01", "--until", "2000-01-01"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("--since"))
        .stderr(predicate::str::contains("after"));
}

#[test]
fn nobody_died_in_the_window_is_not_nobody_died_ever() {
    let repo = story_repo();
    let cache = tempfile::tempdir().unwrap();
    let out = stdout_of(obit(repo.path(), cache.path()).args(["--since", "2030-01-01"]));
    assert!(!out.contains(" yet"), "{out}");
    assert!(out.contains("2030-01-01"), "{out}");
}

// 4. An empty `--name`.

#[test]
fn an_empty_name_is_rejected() {
    let repo = story_repo();
    let cache = tempfile::tempdir().unwrap();
    for name in ["", "()", "   ", " () "] {
        obit(repo.path(), cache.path())
            .args(["--name", name])
            .assert()
            .failure()
            .code(2)
            .stderr(predicate::str::contains("empty"));
    }
}

// 5. `--name` with `--since`/`--until`.

#[test]
fn name_respects_the_date_window() {
    let repo = story_repo();
    let cache = tempfile::tempdir().unwrap();
    // parse_legacy_config died for good on 2023-11-02.
    let json = json_of(obit(repo.path(), cache.path()).args([
        "--name",
        "parse_legacy_config",
        "--since",
        "2023-01-01",
    ]));
    assert_eq!(json["total_deaths"], 1);

    obit(repo.path(), cache.path())
        .args(["--name", "parse_legacy_config", "--since", "2030-01-01"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("parse_legacy_config"))
        .stderr(predicate::str::contains("2030-01-01"));
}

// 6. `-n` with reports that have no list to cut.

#[test]
fn limit_is_rejected_where_it_means_nothing() {
    let repo = story_repo();
    let cache = tempfile::tempdir().unwrap();
    for mode in ["--census", "--hall-of-fame"] {
        obit(repo.path(), cache.path())
            .args([mode, "-n", "1"])
            .assert()
            .failure()
            .code(2);
    }
}

// 7. `--anonymous` and names hidden in merge subjects.

fn merged_pull_request_repo(subject: &str) -> TestRepo {
    let repo = TestRepo::named("merges");
    repo.commit(Commit::new("initial").on("2021-01-01").write(
        "src/lib.rs",
        format!("{}{}", func("keep", 1), func("doomed", 2)),
    ));
    repo.git(&["checkout", "--quiet", "-b", "cleanup"]);
    repo.commit(
        Commit::new("drop doomed")
            .by(BOB)
            .on("2021-02-01")
            .write("src/lib.rs", func("keep", 1)),
    );
    repo.git(&["checkout", "--quiet", "main"]);
    repo.git_as(
        ALICE,
        "2021-02-02T12:00:00+00:00",
        &["merge", "--quiet", "--no-ff", "-m", subject, "cleanup"],
    );
    repo
}

#[test]
fn anonymous_strips_user_names_from_merge_subjects() {
    let repo = merged_pull_request_repo("Merge pull request #7 from alice-smith/cleanup");
    let cache = tempfile::tempdir().unwrap();
    for format in ["terminal", "markdown", "json"] {
        let out =
            stdout_of(obit(repo.path(), cache.path()).args(["--anonymous", "--format", format]));
        assert!(!out.contains("alice"), "{format}: {out}");
        assert!(out.contains("pull request #7"), "{format}: {out}");
    }
    let fame = stdout_of(obit(repo.path(), cache.path()).args(["--anonymous", "--hall-of-fame"]));
    assert!(!fame.contains("alice"), "{fame}");

    // Without --anonymous nothing is hidden.
    let named = stdout_of(&mut obit(repo.path(), cache.path()));
    assert!(named.contains("alice-smith"), "{named}");
}

#[test]
fn anonymous_strips_names_from_other_merge_shapes_and_mentions() {
    let repo = merged_pull_request_repo(
        "Merge branch 'bob/cleanup' of github.com:bob-example/project, thanks @carol",
    );
    let cache = tempfile::tempdir().unwrap();
    let out = stdout_of(obit(repo.path(), cache.path()).args(["--anonymous", "--format", "json"]));
    for leak in ["bob", "carol", "Bob", "Example"] {
        assert!(!out.contains(leak), "{leak} leaked: {out}");
    }
}

// 8. Markdown must not notify people when pasted into GitHub.

#[test]
fn markdown_neutralizes_mentions() {
    let repo = merged_pull_request_repo("remove doomed, as discussed with @octocat and @org/team");
    let cache = tempfile::tempdir().unwrap();
    let out = stdout_of(obit(repo.path(), cache.path()).args(["--format", "markdown"]));
    assert!(out.contains("octocat"), "{out}");
    assert!(!out.contains("@octocat"), "{out}");
    assert!(!out.contains("@org"), "{out}");
}
