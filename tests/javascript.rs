//! JavaScript and TypeScript end to end: which functions are seen, and that build output
//! (minified files, bundles, copies under `dist/`) produces no deaths.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::fmt::Write as _;

use assert_cmd::Command;
use support::{Commit, TestRepo};

const UTIL_JS: &str = "\
export function parseQuery(text) {
  const params = {};
  for (const pair of text.split('&')) {
    const [key, value] = pair.split('=');
    params[decodeURIComponent(key)] = decodeURIComponent(value ?? '');
  }
  return params;
}

export const formatQuery = (params) =>
  Object.entries(params)
    .map(([key, value]) => `${encodeURIComponent(key)}=${encodeURIComponent(value)}`)
    .join('&');
";

const UTIL_JS_AFTER: &str = "\
export function parseQuery(text) {
  const params = {};
  for (const pair of text.split('&')) {
    const [key, value] = pair.split('=');
    params[decodeURIComponent(key)] = decodeURIComponent(value ?? '');
  }
  return params;
}
";

const STORE_TS: &str = "\
export class Store<T> {
  private items: Map<string, T> = new Map();

  put(key: string, item: T): void {
    this.items.set(key, item);
  }

  evict(key: string): boolean {
    return this.items.delete(key);
  }
}

interface Ignored { evict(key: string): boolean; }
";

const STORE_TS_AFTER: &str = "\
export class Store<T> {
  private items: Map<string, T> = new Map();

  put(key: string, item: T): void {
    this.items.set(key, item);
  }
}

interface Ignored { evict(key: string): boolean; }
";

const BUTTON_TSX: &str = "\
export function Button({ label }: { label: string }) {
  return <button>{label}</button>;
}
";

/// A one-line file, as minifiers write them.
fn minified() -> String {
    let mut text = String::from("!function(){");
    for i in 0..40 {
        write!(text, "function f{i}(a,b){{return a+b*{i}}}").unwrap();
    }
    text.push_str("}();\n");
    text
}

fn repo() -> TestRepo {
    let repo = TestRepo::named("web");
    repo.commit(
        Commit::new("add sources and a build")
            .on("2021-01-01")
            .write("src/util.js", UTIL_JS)
            .write("src/store.ts", STORE_TS)
            .write("src/button.tsx", BUTTON_TSX)
            .write("dist/util.js", UTIL_JS)
            .write("packages/core/dist/store.ts", STORE_TS)
            .write("vendor/lib.min.js", minified()),
    );
    repo.commit(
        Commit::new("drop formatQuery and evict, rebuild")
            .on("2021-02-01")
            .write("src/util.js", UTIL_JS_AFTER)
            .write("src/store.ts", STORE_TS_AFTER)
            .write("dist/util.js", UTIL_JS_AFTER)
            .write("packages/core/dist/store.ts", STORE_TS_AFTER)
            .delete("vendor/lib.min.js")
            .delete("src/button.tsx"),
    );
    repo
}

fn json(repo: &TestRepo, args: &[&str]) -> serde_json::Value {
    let cache = tempfile::tempdir().unwrap();
    let output = Command::cargo_bin("git-obit")
        .unwrap()
        .arg("-C")
        .arg(repo.path())
        .args(["--format", "json", "-n", "1000"])
        .args(args)
        .env("GIT_OBIT_CACHE_DIR", cache.path())
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    serde_json::from_slice(&output).unwrap()
}

/// `(qualified name, language, file)` of every reported death, sorted.
fn dead(repo: &TestRepo, args: &[&str]) -> Vec<(String, String, String)> {
    let report = json(repo, args);
    let mut found: Vec<_> = report["obituaries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|obituary| {
            let function = &obituary["function"];
            (
                function["qualified_name"].as_str().unwrap().to_owned(),
                function["language"].as_str().unwrap().to_owned(),
                function["path"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    found.sort();
    found
}

fn owned(rows: &[(&str, &str, &str)]) -> Vec<(String, String, String)> {
    rows.iter()
        .map(|(a, b, c)| ((*a).to_owned(), (*b).to_owned(), (*c).to_owned()))
        .collect()
}

#[test]
fn deaths_in_sources_are_reported_and_build_output_is_left_out() {
    let repo = repo();
    assert_eq!(
        dead(&repo, &[]),
        owned(&[
            ("Button", "tsx", "src/button.tsx"),
            ("Store.evict", "typescript", "src/store.ts"),
            ("formatQuery", "javascript", "src/util.js"),
        ])
    );
}

#[test]
fn asking_for_dist_brings_it_back() {
    let repo = repo();
    assert_eq!(
        dead(&repo, &["--path", "dist"]),
        owned(&[("formatQuery", "javascript", "dist/util.js")])
    );
}

#[test]
fn typescript_includes_tsx() {
    let repo = repo();
    let names: Vec<String> = dead(&repo, &["--lang", "typescript"])
        .into_iter()
        .map(|(name, _, _)| name)
        .collect();
    assert_eq!(names, ["Button", "Store.evict"]);
    let names: Vec<String> = dead(&repo, &["--lang", "javascript"])
        .into_iter()
        .map(|(name, _, _)| name)
        .collect();
    assert_eq!(names, ["formatQuery"]);
}

#[test]
fn a_history_of_nothing_but_build_output_says_so() {
    let repo = TestRepo::named("only-dist");
    repo.commit(
        Commit::new("check in the build")
            .on("2021-01-01")
            .write("dist/util.js", UTIL_JS),
    );
    let cache = tempfile::tempdir().unwrap();
    let assert = Command::cargo_bin("git-obit")
        .unwrap()
        .arg("-C")
        .arg(repo.path())
        .env("GIT_OBIT_CACHE_DIR", cache.path())
        .assert()
        .failure();
    let stderr = String::from_utf8_lossy(&assert.get_output().stderr).into_owned();
    assert!(stderr.contains("build output under dist/"), "{stderr}");
    assert!(stderr.contains("--path dist"), "{stderr}");
}
