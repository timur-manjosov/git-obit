//! End-to-end tests: real git repositories in, exact function lives out.
//!
//! Each test builds a small repository with chosen authors and dates, replays it through
//! `history → extract → lifecycle`, and checks the resulting lives event by event.

// Tests and their helpers may unwrap: a failing fixture is a failing test.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use git_obit::chronicle::{Chronicle, ChronicleError, Options, WINDOW_COMMITS, build};
use git_obit::extract::Language;
use git_obit::history::{HistoryError, Horizon, Repository};
use git_obit::lifecycle::{CommitIdx, EventKind, Life, Origin};
use support::{ALICE, BOB, Commit, Import, TestRepo, shallow_clone};

/// A Rust function with a body long enough to be recognizable across renames and moves.
/// `tag` makes bodies distinguishable.
fn func(name: &str, tag: u32) -> String {
    format!(
        "pub fn {name}(input: &str) -> usize {{\n    let mut total = 0;\n    for part in input.split(',') {{\n        total += part.len() + {tag};\n    }}\n    total\n}}\n"
    )
}

fn replay_with(repo: &TestRepo, options: &Options) -> Chronicle {
    let repository = Repository::open(repo.path()).unwrap();
    build(&repository, options, &mut |_| {}).unwrap()
}

fn replay(repo: &TestRepo) -> Chronicle {
    replay_with(repo, &Options::default())
}

fn lives_named<'a>(chronicle: &'a Chronicle, qualified_name: &str) -> Vec<&'a Life> {
    chronicle
        .lives()
        .iter()
        .filter(|life| life.last_seen.qualified_name == qualified_name)
        .collect()
}

fn life<'a>(chronicle: &'a Chronicle, qualified_name: &str) -> &'a Life {
    let lives = lives_named(chronicle, qualified_name);
    assert_eq!(
        lives.len(),
        1,
        "expected exactly one life named {qualified_name}"
    );
    lives[0]
}

fn tags(life: &Life) -> Vec<&'static str> {
    life.events
        .iter()
        .map(|event| match event.kind {
            EventKind::Birth {
                origin: Origin::Born,
            } => "birth",
            EventKind::Birth {
                origin: Origin::Inherited,
            } => "inherited",
            EventKind::Modification => "modification",
            EventKind::Reincarnation { .. } => "reincarnation",
            EventKind::Emigration { .. } => "emigration",
            EventKind::Death(_) => "death",
            EventKind::Resurrection { .. } => "resurrection",
        })
        .collect()
}

#[test]
fn the_life_and_death_of_parse_legacy_config() {
    let repo = TestRepo::new();
    let source_v1 = format!(
        "{}{}",
        func("parse_legacy_config", 1),
        func("parse_config", 2)
    );
    repo.commit(
        Commit::new("add config parsing")
            .by(ALICE)
            .on("2021-03-14")
            .write("src/config.rs", &source_v1),
    );
    repo.commit(
        Commit::new("speed up parse_config")
            .by(ALICE)
            .on("2022-01-10")
            .write(
                "src/config.rs",
                format!(
                    "{}{}",
                    func("parse_legacy_config", 1),
                    func("parse_config", 22)
                ),
            ),
    );
    repo.commit(
        Commit::new("refactor: remove legacy config path, nobody uses this")
            .by(BOB)
            .on("2023-11-02")
            .write("src/config.rs", func("parse_config", 22)),
    );

    let chronicle = replay(&repo);
    assert_eq!(chronicle.commits().len(), 3);
    assert_eq!(chronicle.horizon(), Horizon::Root);

    let legacy = life(&chronicle, "parse_legacy_config");
    assert!(!legacy.is_alive());
    assert_eq!(legacy.born_at(), CommitIdx::new(0));
    assert_eq!(legacy.origin(), Origin::Born);
    let (death_commit, death) = legacy.death().unwrap();
    assert_eq!(death_commit, CommitIdx::new(2));
    assert_eq!(death.survivors.total, 1);
    assert_eq!(death.predeceased.total, 0);
    assert_eq!(
        chronicle.days_alive(legacy),
        963,
        "2021-03-14 to 2023-11-02"
    );
    assert_eq!(legacy.commits_survived(chronicle.head().unwrap()), 1);

    let birth = chronicle.commit(legacy.born_at());
    assert_eq!(birth.author.name, "Alice Example");
    let burial = chronicle.commit(death_commit);
    assert_eq!(burial.author.name, "Bob Example");
    assert_eq!(
        burial.headline(),
        "refactor: remove legacy config path, nobody uses this"
    );

    let config = life(&chronicle, "parse_config");
    assert!(config.is_alive());
    assert_eq!(tags(config), ["birth", "modification"]);
    assert_eq!(chronicle.dead().len(), 1);
    assert_eq!(chronicle.living().count(), 1);
}

#[test]
fn a_renamed_function_is_reincarnated_not_buried() {
    let repo = TestRepo::new();
    repo.commit(Commit::new("add").write("a.rs", func("parse", 1)));
    repo.commit(Commit::new("rename").write("a.rs", func("parse_config", 1)));

    let chronicle = replay(&repo);
    assert_eq!(chronicle.lives().len(), 1);
    let life = life(&chronicle, "parse_config");
    assert_eq!(tags(life), ["birth", "reincarnation"]);
    assert!(life.is_alive());
}

#[test]
fn a_function_moved_to_another_file_emigrates() {
    let repo = TestRepo::new();
    repo.commit(Commit::new("add").write(
        "src/a.rs",
        format!("{}{}", func("helper", 1), func("stays", 2)),
    ));
    repo.commit(
        Commit::new("move helper")
            .write("src/a.rs", func("stays", 2))
            .write("src/b.rs", func("helper", 1)),
    );

    let chronicle = replay(&repo);
    let helper = life(&chronicle, "helper");
    assert_eq!(tags(helper), ["birth", "emigration"]);
    assert_eq!(helper.last_seen.path, "src/b.rs");
    assert_eq!(tags(life(&chronicle, "stays")), ["birth"]);
}

#[test]
fn a_renamed_file_moves_all_its_functions_without_a_single_death() {
    let repo = TestRepo::new();
    let source = format!("{}{}", func("alpha", 1), func("beta", 2));
    repo.commit(Commit::new("add").write("src/old_name.rs", &source));
    repo.commit(
        Commit::new("git mv old_name.rs new_name.rs")
            .delete("src/old_name.rs")
            .write("src/new_name.rs", &source),
    );

    let chronicle = replay(&repo);
    assert_eq!(chronicle.dead(), Vec::<&git_obit::lifecycle::Life>::new());
    assert_eq!(chronicle.lives().len(), 2);
    for name in ["alpha", "beta"] {
        assert_eq!(
            tags(life(&chronicle, name)),
            ["birth", "emigration"],
            "{name}"
        );
    }
}

#[test]
fn a_reverted_deletion_resurrects_the_function() {
    let repo = TestRepo::new();
    repo.commit(Commit::new("add").on("2021-01-01").write(
        "a.rs",
        format!("{}{}", func("lazarus", 1), func("other", 2)),
    ));
    repo.commit(
        Commit::new("remove lazarus")
            .on("2021-02-01")
            .write("a.rs", func("other", 2)),
    );
    repo.git_as(
        BOB,
        "2021-03-01T12:00:00+00:00",
        &["revert", "--no-edit", "HEAD"],
    );

    let chronicle = replay(&repo);
    assert_eq!(
        chronicle.lives().len(),
        2,
        "the revert brought back the same identity"
    );
    let lazarus = life(&chronicle, "lazarus");
    assert_eq!(tags(lazarus), ["birth", "death", "resurrection"]);
    assert_eq!(lazarus.resurrections(), 1);
    assert!(lazarus.is_alive());
    // Alive for Jan 1 → Feb 1 (31 days) plus Mar 1 → Mar 1 (0 days, still the head): 31.
    assert_eq!(chronicle.days_alive(lazarus), 31);
    let revert = chronicle.commit(CommitIdx::new(2));
    assert!(revert.headline().starts_with("Revert"));
    assert_eq!(revert.author.name, "Bob Example");
}

#[test]
fn deleting_and_recreating_a_file_resurrects_its_functions() {
    let repo = TestRepo::new();
    let source = format!("{}{}", func("alpha", 1), func("beta", 2));
    repo.commit(Commit::new("add").write("a.rs", &source));
    repo.commit(Commit::new("delete").delete("a.rs"));
    repo.commit(Commit::new("bring it back").write("a.rs", &source));

    let chronicle = replay(&repo);
    assert_eq!(chronicle.lives().len(), 2);
    for name in ["alpha", "beta"] {
        assert_eq!(
            tags(life(&chronicle, name)),
            ["birth", "death", "resurrection"],
            "{name}"
        );
    }
}

#[test]
fn a_death_in_a_deleted_file_knows_it_was_part_of_a_demolition() {
    let repo = TestRepo::new();
    repo.commit(
        Commit::new("add")
            .write(
                "doomed.rs",
                format!("{}{}", func("alpha", 1), func("beta", 2)),
            )
            .write("safe.rs", func("gamma", 3)),
    );
    repo.commit(Commit::new("delete doomed.rs").delete("doomed.rs"));

    let chronicle = replay(&repo);
    let (_, death) = life(&chronicle, "alpha").death().unwrap();
    assert!(death.file_deleted);
    assert_eq!(death.companions, 1);
    assert_eq!(death.survivors.total, 0);
}

#[test]
fn merged_branches_are_attributed_to_the_merge_commit() {
    let repo = TestRepo::new();
    repo.commit(Commit::new("base").write("a.rs", func("base_fn", 1)));
    repo.git(&["checkout", "--quiet", "-b", "feature"]);
    repo.commit(
        Commit::new("feature work")
            .by(ALICE)
            .write("f.rs", func("feature_fn", 2)),
    );
    repo.git(&["checkout", "--quiet", "main"]);
    repo.commit(Commit::new("mainline work").write("m.rs", func("main_fn", 3)));
    repo.git_as(
        BOB,
        "2021-04-01T12:00:00+00:00",
        &[
            "merge",
            "--quiet",
            "--no-ff",
            "-m",
            "Merge branch 'feature'",
            "feature",
        ],
    );

    let chronicle = replay(&repo);
    assert_eq!(
        chronicle.commits().len(),
        3,
        "base, mainline, merge: the feature commit is not on the chain"
    );
    let feature = life(&chronicle, "feature_fn");
    assert_eq!(feature.born_at(), CommitIdx::new(2));
    assert_eq!(
        chronicle.commit(feature.born_at()).author.name,
        "Bob Example"
    );
    assert!(chronicle.commit(feature.born_at()).is_merge());
}

#[test]
fn a_shallow_clone_inherits_what_existed_at_the_boundary() {
    let origin = TestRepo::new();
    for number in 0..4 {
        origin.commit(Commit::new(&format!("add f{number}")).write(
            &format!("f{number}.rs"),
            func(&format!("f{number}"), number),
        ));
    }
    let (_guard, clone) = shallow_clone(&origin, 2);

    let repository = Repository::open(&clone).unwrap();
    let chronicle = build(&repository, &Options::default(), &mut |_| {}).unwrap();

    assert_eq!(chronicle.horizon(), Horizon::Shallow);
    assert_eq!(chronicle.commits().len(), 2);
    for name in ["f0", "f1", "f2"] {
        let inherited = life(&chronicle, name);
        assert_eq!(inherited.origin(), Origin::Inherited, "{name}");
        assert_eq!(inherited.born_at(), CommitIdx::new(0), "{name}");
    }
    assert_eq!(life(&chronicle, "f3").origin(), Origin::Born);
}

#[test]
fn max_commits_truncates_and_inherits() {
    let repo = TestRepo::new();
    for number in 0..5 {
        repo.commit(Commit::new(&format!("add f{number}")).write(
            &format!("f{number}.rs"),
            func(&format!("f{number}"), number),
        ));
    }
    let options = Options {
        max_commits: Some(2),
        ..Options::default()
    };

    let chronicle = replay_with(&repo, &options);

    assert_eq!(chronicle.horizon(), Horizon::Truncated);
    assert_eq!(chronicle.commits().len(), 2);
    assert_eq!(tags(life(&chronicle, "f0")), ["inherited"]);
    assert_eq!(tags(life(&chronicle, "f3")), ["inherited"]);
    assert_eq!(tags(life(&chronicle, "f4")), ["birth"]);
}

#[test]
fn binary_files_with_source_extensions_are_skipped_without_fuss() {
    let repo = TestRepo::new();
    repo.commit(
        Commit::new("add a fixture that merely looks like Rust")
            .write(
                "fixture.rs",
                b"\x00\x01\x02 fn not_really() {}\x00".as_slice(),
            )
            .write("real.rs", func("real", 1)),
    );

    let chronicle = replay(&repo);

    assert_eq!(chronicle.stats().skipped, 1);
    assert_eq!(chronicle.lives().len(), 1);
    assert_eq!(life(&chronicle, "real").last_seen.path, "real.rs");
}

#[test]
fn a_transient_syntax_error_does_not_cause_a_death_and_a_resurrection() {
    let repo = TestRepo::new();
    let healthy = format!("{}{}", func("alpha", 1), func("beta", 2));
    repo.commit(Commit::new("add").write("a.rs", &healthy));
    repo.commit(Commit::new("broken commit").write("a.rs", format!("{})))\n", func("alpha", 1))));
    repo.commit(Commit::new("fixed").write("a.rs", &healthy));

    let chronicle = replay(&repo);

    assert_eq!(chronicle.lives().len(), 2);
    assert_eq!(tags(life(&chronicle, "beta")), ["birth"]);
    assert_eq!(chronicle.stats().with_syntax_errors, 1);
}

#[test]
fn a_legacy_latin1_source_is_still_read() {
    let repo = TestRepo::new();
    let source = b"class Legacy {\n  // Gr\xfc\xdfe aus M\xfcnchen\n  void greet() { a(); b(); c(); d(); e(); f(); g(); h(); }\n}\n";
    repo.commit(Commit::new("add latin-1 java").write("Legacy.java", source.as_slice()));

    let chronicle = replay(&repo);

    let greet = life(&chronicle, "Legacy.greet");
    assert_eq!(greet.language, Language::Java);
}

#[test]
fn removing_one_java_overload_kills_only_that_overload() {
    let repo = TestRepo::new();
    let both = "class A {\n  void put(int x) { a(); b(); c(); d(); e(); f(); g(); h(); i(); }\n  void put(String x) { j(); k(); l(); m(); n(); o(); p(); q(); r(); }\n}\n";
    let one = "class A {\n  void put(int x) { a(); b(); c(); d(); e(); f(); g(); h(); i(); }\n}\n";
    repo.commit(Commit::new("add").write("A.java", both));
    repo.commit(Commit::new("drop the String overload").write("A.java", one));

    let chronicle = replay(&repo);

    let overloads = lives_named(&chronicle, "A.put");
    assert_eq!(overloads.len(), 2);
    let alive: Vec<_> = overloads.iter().filter(|l| l.is_alive()).collect();
    assert_eq!(alive.len(), 1);
    assert!(alive[0].last_seen.signature.contains("int x"));
}

#[test]
fn identical_blobs_are_parsed_only_once() {
    let repo = TestRepo::new();
    let same = func("shared", 1);
    repo.commit(
        Commit::new("three copies")
            .write("one.rs", &same)
            .write("two.rs", &same)
            .write("three.rs", &same),
    );

    let chronicle = replay(&repo);

    assert_eq!(chronicle.stats().file_versions, 3);
    assert_eq!(chronicle.stats().blobs_parsed, 1, "same blob id: one parse");
    assert_eq!(chronicle.lives().len(), 3);
}

#[test]
fn a_blob_that_returns_later_is_served_from_the_cache() {
    let repo = TestRepo::new();
    repo.commit(Commit::new("v1").write("a.rs", func("f", 1)));
    repo.commit(Commit::new("v2").write("a.rs", func("f", 2)));
    repo.commit(Commit::new("back to v1").write("a.rs", func("f", 1)));

    let chronicle = replay(&repo);

    assert_eq!(chronicle.stats().file_versions, 3);
    assert_eq!(chronicle.stats().blobs_parsed, 2);
    assert_eq!(life(&chronicle, "f").modifications(), 2);
}

#[test]
fn path_and_language_options_restrict_the_analysis() {
    let repo = TestRepo::new();
    repo.commit(
        Commit::new("mixed project")
            .write("src/a.rs", func("in_src", 1))
            .write("tests/b.rs", func("in_tests", 2))
            .write(
                "tools/c.py",
                "def in_tools():\n    return sum(range(10)) + sum(range(20)) + 1\n",
            ),
    );

    let only_src = replay_with(
        &repo,
        &Options {
            paths: vec!["src".to_owned()],
            ..Options::default()
        },
    );
    assert_eq!(only_src.lives().len(), 1);
    assert_eq!(only_src.lives()[0].last_seen.qualified_name, "in_src");

    let only_python = replay_with(
        &repo,
        &Options {
            languages: vec![Language::Python],
            ..Options::default()
        },
    );
    assert_eq!(only_python.lives().len(), 1);
    assert_eq!(only_python.lives()[0].language, Language::Python);
}

#[test]
fn the_replay_is_deterministic() {
    let repo = TestRepo::new();
    for number in 0..30 {
        repo.commit(Commit::new(&format!("commit {number}")).write(
            &format!("f{}.rs", number % 7),
            func(&format!("fn_{}", number % 5), number),
        ));
    }

    let first = replay(&repo);
    let second = replay(&repo);

    assert_eq!(first.lives(), second.lives());
}

#[test]
fn empty_repositories_report_it() {
    let repo = TestRepo::new();
    let repository = Repository::open(repo.path()).unwrap();
    let error = build(&repository, &Options::default(), &mut |_| {}).unwrap_err();
    assert!(matches!(
        error,
        ChronicleError::History(HistoryError::EmptyRepository)
    ));
}

#[test]
fn a_repository_without_supported_files_has_commits_but_no_lives() {
    let repo = TestRepo::new();
    repo.commit(Commit::new("docs only").write("README.md", "hello"));
    let chronicle = replay(&repo);
    assert_eq!(chronicle.commits().len(), 1);
    assert_eq!(chronicle.lives(), []);
}

#[test]
fn lives_survive_the_window_boundary() {
    // Crosses the boundary between two windows of the replay: the function is born in the
    // first window and dies in the second.
    let total = WINDOW_COMMITS * 2 + 90;
    let birth = WINDOW_COMMITS - 2;
    let death = WINDOW_COMMITS + 3;
    let repo = TestRepo::new();
    let commits: Vec<Import> = (0..total)
        .map(|number| {
            let mut commit = Import::new(
                &format!("commit {number}"),
                1_600_000_000 + number as i64 * 3600,
            );
            commit = commit.write("always.rs", &func("always", 1));
            if number >= birth && number < death {
                commit = commit.write("mayfly.rs", &func("mayfly", 2));
            }
            if number == death {
                commit = commit.delete("mayfly.rs");
            }
            commit
        })
        .collect();
    repo.fast_import(ALICE, &commits);

    let chronicle = replay(&repo);

    assert_eq!(chronicle.commits().len(), total);
    let mayfly = life(&chronicle, "mayfly");
    assert_eq!(mayfly.born_at(), CommitIdx::new(birth));
    assert_eq!(mayfly.death().unwrap().0, CommitIdx::new(death));
    assert_eq!(mayfly.commits_survived(chronicle.head().unwrap()), 4);
    assert_eq!(
        chronicle.days_alive(mayfly),
        0,
        "5 hours between birth and death"
    );
    assert_eq!(chronicle.seconds_alive(mayfly), 5 * 3600);
    assert_eq!(
        chronicle.stats().blobs_parsed,
        2,
        "always.rs and mayfly.rs, each parsed once"
    );
}

#[test]
fn progress_is_reported_per_window() {
    let repo = TestRepo::new();
    let commits: Vec<Import> = (0..WINDOW_COMMITS + 10)
        .map(|number| {
            Import::new(&format!("c{number}"), 1_600_000_000 + number as i64)
                .write("a.rs", &func("a", 1))
        })
        .collect();
    repo.fast_import(ALICE, &commits);

    let repository = Repository::open(repo.path()).unwrap();
    let mut reports = Vec::new();
    build(&repository, &Options::default(), &mut |progress| {
        reports.push(progress);
    })
    .unwrap();

    let done: Vec<_> = reports.iter().map(|p| p.commits_done).collect();
    assert_eq!(done, [WINDOW_COMMITS, WINDOW_COMMITS + 10]);
    assert!(
        reports
            .iter()
            .all(|p| p.commits_total == WINDOW_COMMITS + 10)
    );
}

#[test]
fn a_namesake_is_not_named_as_a_relative() {
    use git_obit::obituary::{Settings, write};
    let repo = TestRepo::new();
    let siblings = |put_tag: u32| support::funcs(&[("put", put_tag), ("keep", 9), ("other", 10)]);
    repo.commit(Commit::new("first put").write("a.rs", siblings(1)));
    repo.commit(
        Commit::new("drop put").write("a.rs", support::funcs(&[("keep", 9), ("other", 10)])),
    );
    repo.commit(Commit::new("a different put").write("a.rs", siblings(2)));
    repo.commit(
        Commit::new("drop it again").write("a.rs", support::funcs(&[("keep", 9), ("other", 10)])),
    );

    let chronicle = replay(&repo);
    let second_put = chronicle
        .lives()
        .iter()
        .filter(|life| life.last_seen.qualified_name == "put")
        .nth(1)
        .unwrap();
    let obituary = write(&chronicle, second_put, Settings::default());

    let names = obituary
        .facts
        .predeceased
        .featured
        .iter()
        .chain(&obituary.facts.survivors.featured)
        .map(|relative| relative.name.as_str());
    assert!(
        names.clone().all(|name| name != "put"),
        "{:?}",
        names.collect::<Vec<_>>()
    );
    assert!(
        obituary.facts.survivors.total >= 2,
        "keep and other are still alive"
    );
}
