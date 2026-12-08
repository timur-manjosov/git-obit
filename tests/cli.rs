//! End-to-end tests of the `git-obit` binary against real repositories.

// Tests and their helpers may unwrap: a failing fixture is a failing test.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use assert_cmd::Command;
use predicates::prelude::*;
use support::{Commit, TestRepo, shallow_clone, story_repo};

/// The binary, with a parse cache under `target/` instead of the developer's own.
fn binary() -> Command {
    let mut command = Command::cargo_bin("git-obit").unwrap();
    command.env(
        "GIT_OBIT_CACHE_DIR",
        std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("parse-cache"),
    );
    command
}

fn obit(repo: &std::path::Path) -> Command {
    let mut command = binary();
    command.arg("-C").arg(repo).args(["--color", "never"]);
    // Tests must not depend on the developer's terminal or environment.
    command
        .env_remove("NO_COLOR")
        .env_remove("CLICOLOR_FORCE")
        .env_remove("CLICOLOR");
    command
}

fn stdout_of(command: &mut Command) -> String {
    String::from_utf8(command.assert().success().get_output().stdout.clone()).unwrap()
}

#[test]
fn default_output_shows_the_most_recent_deaths_as_obituary_cards() {
    let repo = story_repo();
    let out = stdout_of(obit(repo.path()).args(["-n", "2"]));
    assert!(out.contains("parse_legacy_config()"));
    assert!(out.contains("Cause of death:  Refactoring (natural causes)"));
    assert!(out.contains("Laid to rest by: Bob Example, in commit "));
    assert!(out.contains("Last words:      \"refactor: remove legacy config path again\""));
    assert!(out.contains("Showing 2 of 6 deaths in"));
    insta::assert_snapshot!("recent_deaths", out);
}

#[test]
fn name_finds_a_function_by_its_name_and_by_its_old_name() {
    let repo = story_repo();
    let by_name = stdout_of(obit(repo.path()).args(["--name", "parse_legacy_config"]));
    assert!(by_name.contains("fn parse_legacy_config()"));
    // `helper` was renamed to `assist`: the old name still finds it.
    let by_old_name = stdout_of(obit(repo.path()).args(["--name", "helper"]));
    assert!(by_old_name.contains("assist()"), "{by_old_name}");
}

#[test]
fn a_living_function_gets_a_status_report_instead_of_an_obituary() {
    let repo = story_repo();
    let out = stdout_of(obit(repo.path()).args(["--name", "parse_config"]));
    assert!(out.contains("Status:"), "{out}");
    assert!(out.contains("Alive and well"));
    assert!(!out.contains("Cause of death"));
    insta::assert_snapshot!("living_function", out);
}

#[test]
fn an_unknown_name_fails_with_suggestions() {
    let repo = story_repo();
    obit(repo.path())
        .args(["--name", "parse_confg"])
        .assert()
        .failure()
        .code(1)
        .stderr(predicate::str::contains("no function called `parse_confg`"));
    obit(repo.path())
        .args(["--name", "parse_config_yaml"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("did you mean"));
}

#[test]
fn json_output_follows_the_documented_schema() {
    let repo = story_repo();
    let out = stdout_of(obit(repo.path()).args(["--format", "json", "-n", "1"]));
    let json: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(json["schema_version"], 1);
    assert_eq!(json["tool"], "git-obit");
    assert_eq!(json["command"], "obituaries");
    assert_eq!(json["repository"]["history"], "complete");
    assert_eq!(json["total_deaths"], 6);
    let first = &json["obituaries"][0];
    assert_eq!(first["status"], "deceased");
    assert_eq!(first["function"]["qualified_name"], "parse_legacy_config");
    assert_eq!(first["died"]["cause"]["slug"], "refactoring");
    assert_eq!(first["died"]["author"], "Bob Example");
    assert_eq!(first["age"]["days"], 932);
    assert_eq!(first["life"]["resurrections"], 1);
    assert!(first["text"]["paragraphs"].as_array().unwrap().len() >= 2);
    assert!(
        first.get("email").is_none(),
        "e-mail addresses never appear"
    );
    assert!(
        !out.contains("@example.com"),
        "e-mail addresses never appear"
    );
    insta::assert_snapshot!("recent_deaths_json", out);
}

#[test]
fn markdown_output_is_a_document() {
    let repo = story_repo();
    let out = stdout_of(obit(repo.path()).args(["--format", "markdown", "-n", "1"]));
    assert!(out.starts_with("## Recent deaths in"));
    assert!(
        out.contains("| **Cause of death** | Refactoring \\(natural causes\\) |")
            || out.contains("**Cause of death**")
    );
    insta::assert_snapshot!("recent_deaths_markdown", out);
}

#[test]
fn anonymous_hides_every_author_in_every_format() {
    let repo = story_repo();
    for mode in [
        &[][..],
        &["--hall-of-fame"],
        &["--graveyard"],
        &["--census"],
        &["--name", "scratch"],
    ] {
        for format in ["terminal", "markdown", "json"] {
            let out =
                stdout_of(
                    obit(repo.path())
                        .args(mode)
                        .args(["--format", format, "--anonymous"]),
                );
            for name in ["Alice", "Bob", "Carol", "Example"] {
                assert!(!out.contains(name), "{name} leaked in {mode:?} / {format}");
            }
        }
    }
    let text = stdout_of(obit(repo.path()).args(["--anonymous", "-n", "1"]));
    assert!(text.contains("a developer"));
}

#[test]
fn hall_of_fame_crowns_the_story_s_record_holders() {
    let repo = story_repo();
    let out = stdout_of(obit(repo.path()).arg("--hall-of-fame"));
    assert!(out.contains("The Elder"));
    assert!(out.contains("Lazarus"));
    assert!(
        out.contains("parse_legacy_config()"),
        "the only resurrected function"
    );
    assert!(out.contains("scratch()"), "the mayfly lived two days");
    assert!(out.contains("Bob Example"), "the serial undertaker");
    assert!(out.contains("The Great Extinction"));
    insta::assert_snapshot!("hall_of_fame", out);
}

#[test]
fn census_counts_everyone() {
    let repo = story_repo();
    let out = stdout_of(obit(repo.path()).arg("--census"));
    assert!(out.contains("Population"));
    assert!(out.contains("6 deceased"));
    insta::assert_snapshot!("census", out);
}

#[test]
fn graveyard_draws_headstones() {
    let repo = story_repo();
    let out = stdout_of(obit(repo.path()).arg("--graveyard"));
    assert!(out.contains("MEMORIAL GARDEN"));
    assert!(out.contains("scratch"));
    assert!(out.contains("\\o/"), "the resurrected get disturbed earth");
    assert!(out.contains("6 souls rest here"));
    insta::assert_snapshot!("graveyard", out);
}

#[test]
fn since_and_until_select_which_deaths_count() {
    let repo = story_repo();
    let only_2022 = stdout_of(obit(repo.path()).args([
        "--since",
        "2022-01-01",
        "--until",
        "2022-12-31",
        "--format",
        "json",
    ]));
    let json: serde_json::Value = serde_json::from_str(&only_2022).unwrap();
    // temp_fix, and old_a/old_b/old_c with their demolished module. parse_legacy_config died in
    // 2022 too, but it came back and only its final death (2023) counts.
    assert_eq!(json["total_deaths"], 4);
}

#[test]
fn bad_dates_are_reported_helpfully() {
    let repo = story_repo();
    obit(repo.path())
        .args(["--since", "last tuesday"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("YYYY-MM-DD"));
}

#[test]
fn path_lang_and_max_commits_restrict_the_analysis() {
    let repo = story_repo();
    let out = stdout_of(obit(repo.path()).args([
        "--census",
        "--format",
        "json",
        "--path",
        "src/config.rs",
    ]));
    let json: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(
        json["census"]["living"], 1,
        "only parse_config lives in src/config.rs"
    );

    // A story without Python: the language filter leaves nothing to analyse, which is an
    // error rather than an empty report (0.1.0 printed "Nobody has died").
    obit(repo.path())
        .args(["--lang", "python", "--format", "json"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("--lang python matched no file"));

    let recent = obit(repo.path())
        .args(["--max-commits", "3"])
        .assert()
        .success();
    let stderr = String::from_utf8_lossy(&recent.get_output().stderr).into_owned();
    assert!(stderr.contains("--max-commits"), "{stderr}");
}

#[test]
fn shallow_clones_are_detected_and_warned_about() {
    let origin = story_repo();
    let (_guard, clone) = shallow_clone(&origin, 3);
    let assert = obit(&clone).assert().success();
    let stderr = String::from_utf8_lossy(&assert.get_output().stderr).into_owned();
    assert!(stderr.contains("shallow clone"), "{stderr}");
    assert!(stderr.contains("git fetch --unshallow"), "{stderr}");
}

#[test]
fn directories_outside_a_repository_fail_with_a_clear_message() {
    let dir = tempfile::tempdir().unwrap();
    obit(dir.path())
        .assert()
        .failure()
        .code(1)
        .stderr(predicate::str::contains("not a git repository"));
}

#[test]
fn an_empty_repository_has_nobody_to_bury() {
    let repo = TestRepo::new();
    obit(repo.path())
        .assert()
        .success()
        .stdout(predicate::str::contains("Nobody has died in"));
    let json = stdout_of(obit(repo.path()).args(["--format", "json"]));
    let json: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(json["total_deaths"], 0);
    assert_eq!(json["repository"]["commits_analyzed"], 0);
}

#[test]
fn a_repository_where_nobody_died_says_so() {
    let repo = TestRepo::new();
    repo.commit(Commit::new("one").write("a.rs", support::func("alive", 1)));
    obit(repo.path())
        .assert()
        .success()
        .stdout(predicate::str::contains("The undertaker is bored"));
}

#[test]
fn colour_follows_the_flags_and_the_environment() {
    let repo = story_repo();
    let mut always = binary();
    always
        .arg("-C")
        .arg(repo.path())
        .args(["--color", "always", "-n", "1"]);
    assert!(stdout_of(&mut always).contains("\u{1b}["));

    let never = stdout_of(obit(repo.path()).args(["-n", "1"]));
    assert!(!never.contains('\u{1b}'));

    // Not a terminal, so automatic mode stays plain...
    let mut auto = binary();
    auto.arg("-C")
        .arg(repo.path())
        .args(["-n", "1"])
        .env_remove("CLICOLOR_FORCE")
        .env_remove("NO_COLOR");
    assert!(!stdout_of(&mut auto).contains('\u{1b}'));

    // ...unless colour is forced, and NO_COLOR wins over nothing but force.
    let mut forced = binary();
    forced
        .arg("-C")
        .arg(repo.path())
        .args(["-n", "1"])
        .env("CLICOLOR_FORCE", "1")
        .env_remove("NO_COLOR");
    assert!(stdout_of(&mut forced).contains("\u{1b}["));

    let mut no_color = binary();
    no_color
        .arg("-C")
        .arg(repo.path())
        .args(["-n", "1"])
        .env("NO_COLOR", "1")
        .env_remove("CLICOLOR_FORCE");
    assert!(!stdout_of(&mut no_color).contains('\u{1b}'));
}

#[test]
fn modes_are_mutually_exclusive_and_help_works() {
    binary()
        .args(["--graveyard", "--census"])
        .assert()
        .failure()
        .code(2);
    binary()
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("--hall-of-fame"))
        .stdout(predicate::str::contains("git obit"));
    binary()
        .arg("--version")
        .assert()
        .success()
        .stdout(predicate::str::contains(env!("CARGO_PKG_VERSION")));
}

#[test]
fn generate_writes_a_man_page_and_completions_without_a_repository() {
    let outside = tempfile::tempdir().unwrap();
    binary()
        .current_dir(outside.path())
        .env("GIT_CEILING_DIRECTORIES", outside.path())
        .args(["--generate", "man"])
        .assert()
        .success()
        .stdout(predicate::str::contains(".TH git-obit 1"))
        .stdout(predicate::str::contains(env!("CARGO_PKG_VERSION")));
    binary()
        .current_dir(outside.path())
        .args(["--generate", "complete-fish"])
        .assert()
        .success()
        .stdout(predicate::str::contains("complete -c git-obit"));
    binary()
        .args(["--generate", "man", "--census"])
        .assert()
        .failure()
        .code(2);
}

#[test]
fn the_same_run_twice_gives_byte_identical_output() {
    let repo = story_repo();
    let first = stdout_of(&mut obit(repo.path()));
    let second = stdout_of(&mut obit(repo.path()));
    assert_eq!(first, second);
}
