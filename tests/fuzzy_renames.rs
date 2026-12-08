//! A function renamed and edited in the same commit lives on (matching pass 6), unless
//! `--exact-renames` asks for 0.1.0's behaviour.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use assert_cmd::Command;
use support::{Commit, TestRepo};

const BEFORE: &str = r"
pub fn load_config(path: &str) -> Result<Config, Error> {
    let text = std::fs::read_to_string(path)?;
    let mut config = Config::default();
    for line in text.lines() {
        let (key, value) = line.split_once('=').ok_or(Error::Syntax)?;
        config.set(key.trim(), value.trim())?;
    }
    config.validate()?;
    Ok(config)
}

pub fn unrelated(x: u32) -> u32 {
    let mut total = 0;
    for i in 0..x {
        total += i * i;
    }
    total
}
";

const AFTER: &str = r"
pub fn read_settings(path: &str) -> Result<Config, Error> {
    let text = std::fs::read_to_string(path)?;
    let mut config = Config::default();
    for line in text.lines() {
        let (key, value) = line.split_once('=').ok_or(Error::Syntax)?;
        config.set(key.trim(), value.trim())?;
    }
    config.validate_strictly()?;
    Ok(config)
}

pub fn unrelated(x: u32) -> u32 {
    let mut total = 0;
    for i in 0..x {
        total += i * i;
    }
    total
}
";

fn repo() -> TestRepo {
    let repo = TestRepo::named("fuzzy");
    repo.commit(
        Commit::new("add config loading")
            .on("2021-01-01")
            .write("src/lib.rs", BEFORE),
    );
    repo.commit(
        Commit::new("rename load_config to read_settings, validate strictly")
            .on("2021-02-01")
            .write("src/lib.rs", AFTER),
    );
    repo
}

fn json(repo: &TestRepo, extra: &[&str]) -> serde_json::Value {
    let cache = tempfile::tempdir().unwrap();
    let output = Command::cargo_bin("git-obit")
        .unwrap()
        .arg("-C")
        .arg(repo.path())
        .args(["--format", "json", "--name", "load_config"])
        .args(extra)
        .env("GIT_OBIT_CACHE_DIR", cache.path())
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    serde_json::from_slice(&output).unwrap()
}

#[test]
fn a_function_renamed_and_edited_at_once_lives_on() {
    let repo = repo();
    let report = json(&repo, &[]);
    let found = &report["obituaries"][0];
    assert_eq!(found["status"], "living", "{report}");
    assert_eq!(found["function"]["name"], "read_settings");
    assert_eq!(found["life"]["former_names"][0], "load_config");
    assert_eq!(found["life"]["modifications"], 1);
}

#[test]
fn exact_renames_restores_the_death() {
    let repo = repo();
    let report = json(&repo, &["--exact-renames"]);
    assert_eq!(report["obituaries"][0]["status"], "deceased", "{report}");
    assert_eq!(report["obituaries"][0]["function"]["name"], "load_config");
}
