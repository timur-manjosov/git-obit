//! Scripted scenarios for the lifecycle state machine. They use hand-built parse results,
//! so no git repository and no parser are involved: what is tested is purely who is
//! who across commits.

use std::sync::Arc;

use crate::extract::{
    BodyHash, BodySketch, Function, Language, LineSpan, ParseQuality, ParsedFile, SkipReason,
};

use super::*;

/// A body long enough to be a fingerprint; tests append a tag to tell bodies apart.
const LONG: &str = "t0 t1 t2 t3 t4 t5 t6 t7 t8 t9 t10 t11 t12";

fn body(tag: &str) -> String {
    format!("{LONG} {tag}")
}

fn function(qualified_name: &str, body: &str, position: u32) -> Function {
    function_with_signature(
        qualified_name,
        body,
        position,
        &format!("fn {qualified_name}()"),
    )
}

fn function_with_signature(
    qualified_name: &str,
    body: &str,
    position: u32,
    signature: &str,
) -> Function {
    Function {
        name: qualified_name
            .rsplit("::")
            .next()
            .unwrap_or_default()
            .to_owned(),
        qualified_name: qualified_name.to_owned(),
        signature: signature.to_owned(),
        lines: LineSpan {
            start: 1 + position * 10,
            end: 5 + position * 10,
        },
        body_hash: BodyHash::of(body),
        body_tokens: u32::try_from(body.split_whitespace().count()).unwrap(),
        body_sketch: BodySketch::of_tokens(body.split_whitespace().map(str::as_bytes)),
    }
}

fn file_update(path: &str, functions: &[(&str, String)], quality: ParseQuality) -> FileUpdate {
    let functions = functions
        .iter()
        .zip(0..)
        .map(|((name, body), position)| function(name, body, position))
        .collect();
    FileUpdate {
        path: path.to_owned(),
        state: FileState::Present(Arc::new(ParsedFile {
            language: Language::Rust,
            functions,
            quality,
        })),
    }
}

fn present(path: &str, functions: &[(&str, String)]) -> FileUpdate {
    file_update(path, functions, ParseQuality::Clean)
}

fn deleted(path: &str) -> FileUpdate {
    FileUpdate {
        path: path.to_owned(),
        state: FileState::Deleted,
    }
}

/// Drives a tracker and checks the invariants after every commit.
struct Replay {
    tracker: Tracker,
    commits: usize,
}

impl Replay {
    fn new() -> Self {
        Self {
            tracker: Tracker::new(),
            commits: 0,
        }
    }

    fn commit(&mut self, updates: Vec<FileUpdate>) -> CommitIdx {
        self.commit_with(Origin::Born, updates)
    }

    fn commit_with(&mut self, origin: Origin, updates: Vec<FileUpdate>) -> CommitIdx {
        let commit = CommitIdx::new(self.commits);
        self.commits += 1;
        self.tracker.apply(commit, origin, updates);
        self.tracker
            .check_invariants()
            .unwrap_or_else(|violation| panic!("after commit {}: {violation}", commit.index()));
        commit
    }

    fn lives_named(&self, qualified_name: &str) -> Vec<&Life> {
        self.tracker
            .lives()
            .iter()
            .filter(|life| life.last_seen.qualified_name == qualified_name)
            .collect()
    }

    fn life(&self, qualified_name: &str) -> &Life {
        let lives = self.lives_named(qualified_name);
        assert_eq!(
            lives.len(),
            1,
            "expected exactly one life named {qualified_name}"
        );
        lives[0]
    }
}

fn name_tags(life: &Life) -> Vec<&'static str> {
    life.events
        .iter()
        .map(|event| match event.kind {
            EventKind::Birth { .. } => "birth",
            EventKind::Modification => "modification",
            EventKind::Reincarnation { .. } => "reincarnation",
            EventKind::Emigration { .. } => "emigration",
            EventKind::Death(_) => "death",
            EventKind::Resurrection { .. } => "resurrection",
        })
        .collect()
}

// --- birth ---------------------------------------------------------------------

#[test]
fn a_new_function_is_born_alive() {
    let mut replay = Replay::new();
    let commit = replay.commit(vec![present("a.rs", &[("alpha", body("1"))])]);

    let life = replay.life("alpha");
    assert!(life.is_alive());
    assert_eq!(life.born_at(), commit);
    assert_eq!(life.origin(), Origin::Born);
    assert_eq!(name_tags(life), ["birth"]);
    assert_eq!(life.language, Language::Rust);
}

#[test]
fn functions_in_the_first_commit_of_a_truncated_history_are_inherited() {
    let mut replay = Replay::new();
    replay.commit_with(
        Origin::Inherited,
        vec![present("a.rs", &[("alpha", body("1"))])],
    );
    replay.commit(vec![present(
        "a.rs",
        &[("alpha", body("1")), ("beta", body("2"))],
    )]);

    assert_eq!(replay.life("alpha").origin(), Origin::Inherited);
    assert_eq!(replay.life("beta").origin(), Origin::Born);
}

// --- modification --------------------------------------------------------------

#[test]
fn touching_a_file_without_changing_a_function_creates_no_events() {
    let mut replay = Replay::new();
    replay.commit(vec![present(
        "a.rs",
        &[("alpha", body("1")), ("beta", body("2"))],
    )]);
    replay.commit(vec![present(
        "a.rs",
        &[
            ("alpha", body("1")),
            ("beta", body("2")),
            ("gamma", body("3")),
        ],
    )]);

    assert_eq!(name_tags(replay.life("alpha")), ["birth"]);
    assert_eq!(name_tags(replay.life("beta")), ["birth"]);
}

#[test]
fn editing_a_body_is_a_modification_of_the_same_life() {
    let mut replay = Replay::new();
    replay.commit(vec![present("a.rs", &[("alpha", body("1"))])]);
    replay.commit(vec![present("a.rs", &[("alpha", body("2"))])]);
    replay.commit(vec![present("a.rs", &[("alpha", body("3"))])]);

    assert_eq!(replay.tracker.lives().len(), 1);
    assert_eq!(
        name_tags(replay.life("alpha")),
        ["birth", "modification", "modification"]
    );
    assert_eq!(replay.life("alpha").modifications(), 2);
}

#[test]
fn changing_only_the_signature_is_a_modification() {
    let mut replay = Replay::new();
    let update = |signature: &str| {
        let functions = vec![function_with_signature("alpha", &body("1"), 0, signature)];
        FileUpdate {
            path: "a.rs".into(),
            state: FileState::Present(Arc::new(ParsedFile {
                language: Language::Rust,
                functions,
                quality: ParseQuality::Clean,
            })),
        }
    };
    replay.commit(vec![update("fn alpha()")]);
    replay.commit(vec![update("fn alpha(verbose: bool)")]);

    assert_eq!(name_tags(replay.life("alpha")), ["birth", "modification"]);
}

#[test]
fn moving_a_function_within_its_file_is_not_an_event() {
    let mut replay = Replay::new();
    replay.commit(vec![present(
        "a.rs",
        &[("alpha", body("1")), ("beta", body("2"))],
    )]);
    replay.commit(vec![present(
        "a.rs",
        &[("beta", body("2")), ("alpha", body("1"))],
    )]);

    assert_eq!(name_tags(replay.life("alpha")), ["birth"]);
}

// --- death ---------------------------------------------------------------------

#[test]
fn removing_a_function_kills_it_and_records_who_survives() {
    let mut replay = Replay::new();
    replay.commit(vec![present(
        "a.rs",
        &[
            ("alpha", body("1")),
            ("beta", body("2")),
            ("gamma", body("3")),
        ],
    )]);
    let death_commit = replay.commit(vec![present(
        "a.rs",
        &[("alpha", body("1")), ("gamma", body("3"))],
    )]);

    let beta = replay.life("beta");
    assert!(!beta.is_alive());
    let (commit, death) = beta.death().unwrap();
    assert_eq!(commit, death_commit);
    assert_eq!(death.companions, 0);
    assert!(!death.file_deleted);
    assert_eq!(death.survivors.total, 2);
    assert_eq!(death.predeceased.total, 0);
    let mut survivor_names: Vec<_> = death
        .survivors
        .sample
        .iter()
        .map(|id| {
            replay.tracker.lives()[id.index()]
                .last_seen
                .qualified_name
                .as_str()
        })
        .collect();
    survivor_names.sort_unstable();
    assert_eq!(survivor_names, ["alpha", "gamma"]);
}

#[test]
fn a_death_remembers_siblings_that_died_before_it() {
    let mut replay = Replay::new();
    replay.commit(vec![present(
        "a.rs",
        &[
            ("alpha", body("1")),
            ("beta", body("2")),
            ("gamma", body("3")),
        ],
    )]);
    replay.commit(vec![present(
        "a.rs",
        &[("beta", body("2")), ("gamma", body("3"))],
    )]);
    replay.commit(vec![present("a.rs", &[("gamma", body("3"))])]);

    let (_, death) = replay.life("beta").death().unwrap();
    assert_eq!(death.predeceased.total, 1);
    assert_eq!(death.survivors.total, 1);
    let predeceased = death.predeceased.sample[0];
    assert_eq!(
        replay.tracker.lives()[predeceased.index()]
            .last_seen
            .qualified_name,
        "alpha"
    );
}

#[test]
fn functions_dying_together_are_companions_not_predeceased() {
    let mut replay = Replay::new();
    replay.commit(vec![present(
        "a.rs",
        &[
            ("alpha", body("1")),
            ("beta", body("2")),
            ("gamma", body("3")),
        ],
    )]);
    replay.commit(vec![present("a.rs", &[("gamma", body("3"))])]);

    for name in ["alpha", "beta"] {
        let (_, death) = replay.life(name).death().unwrap();
        assert_eq!(death.companions, 1, "{name}");
        assert_eq!(death.predeceased.total, 0, "{name}");
        assert_eq!(death.survivors.total, 1, "{name}");
    }
}

#[test]
fn deleting_a_file_kills_everything_in_it_together() {
    let mut replay = Replay::new();
    replay.commit(vec![
        present("doomed.rs", &[("alpha", body("1")), ("beta", body("2"))]),
        present("safe.rs", &[("gamma", body("3"))]),
    ]);
    replay.commit(vec![deleted("doomed.rs")]);

    for name in ["alpha", "beta"] {
        let (_, death) = replay.life(name).death().unwrap();
        assert!(death.file_deleted, "{name}");
        assert_eq!(death.companions, 1, "{name}");
        assert_eq!(death.survivors.total, 0, "{name}");
    }
    assert!(replay.life("gamma").is_alive());
}

#[test]
fn deleting_a_file_the_tracker_never_saw_is_harmless() {
    let mut replay = Replay::new();
    replay.commit(vec![deleted("never-parsed.rs")]);
    assert!(replay.tracker.lives().is_empty());
}

// --- rename and move -----------------------------------------------------------

#[test]
fn renaming_a_function_is_a_reincarnation_not_a_death() {
    let mut replay = Replay::new();
    replay.commit(vec![present("a.rs", &[("parse", body("x"))])]);
    replay.commit(vec![present("a.rs", &[("parse_config", body("x"))])]);

    assert_eq!(replay.tracker.lives().len(), 1);
    let life = replay.life("parse_config");
    assert!(life.is_alive());
    assert_eq!(name_tags(life), ["birth", "reincarnation"]);
    assert!(
        matches!(&life.events[1].kind, EventKind::Reincarnation { former_name } if former_name == "parse")
    );
}

#[test]
fn a_rename_that_also_edits_the_body_looks_like_a_death_and_a_birth() {
    // The documented limit of the heuristic: nothing in the evidence links the two.
    let mut replay = Replay::new();
    replay.commit(vec![present("a.rs", &[("parse", body("x"))])]);
    replay.commit(vec![present("a.rs", &[("parse_config", body("y"))])]);

    assert!(!replay.life("parse").is_alive());
    assert!(replay.life("parse_config").is_alive());
}

#[test]
fn moving_a_function_to_another_file_is_an_emigration() {
    let mut replay = Replay::new();
    replay.commit(vec![
        present("old.rs", &[("helper", body("x")), ("stays", body("y"))]),
        present("new.rs", &[]),
    ]);
    replay.commit(vec![
        present("old.rs", &[("stays", body("y"))]),
        present("new.rs", &[("helper", body("x"))]),
    ]);

    let life = replay.life("helper");
    assert!(life.is_alive());
    assert_eq!(name_tags(life), ["birth", "emigration"]);
    assert_eq!(life.last_seen.path, "new.rs");
    assert!(
        matches!(&life.events[1].kind, EventKind::Emigration { former_path } if former_path == "old.rs")
    );
}

#[test]
fn renaming_a_file_moves_all_its_functions() {
    let mut replay = Replay::new();
    replay.commit(vec![present(
        "config.rs",
        &[("alpha", body("1")), ("beta", body("2"))],
    )]);
    replay.commit(vec![
        deleted("config.rs"),
        present("settings.rs", &[("alpha", body("1")), ("beta", body("2"))]),
    ]);

    assert_eq!(
        replay.tracker.lives().len(),
        2,
        "nobody died, nobody was born"
    );
    for name in ["alpha", "beta"] {
        let life = replay.life(name);
        assert!(life.is_alive());
        assert_eq!(name_tags(life), ["birth", "emigration"]);
    }
}

#[test]
fn a_move_and_a_rename_in_one_commit_fire_both_events() {
    let mut replay = Replay::new();
    replay.commit(vec![
        present("a.rs", &[("old_name", body("x"))]),
        present("b.rs", &[]),
    ]);
    replay.commit(vec![
        present("a.rs", &[]),
        present("b.rs", &[("new_name", body("x"))]),
    ]);

    let life = replay.life("new_name");
    assert_eq!(name_tags(life), ["birth", "emigration", "reincarnation"]);
    assert_eq!(life.last_seen.path, "b.rs");
}

#[test]
fn a_moved_and_edited_function_follows_its_file_when_the_file_clearly_moved() {
    let mut replay = Replay::new();
    replay.commit(vec![present(
        "old.rs",
        &[("kept", body("1")), ("edited", body("2"))],
    )]);
    replay.commit(vec![
        deleted("old.rs"),
        present("new.rs", &[("kept", body("1")), ("edited", body("2b"))]),
    ]);

    assert_eq!(replay.tracker.lives().len(), 2);
    assert_eq!(
        name_tags(replay.life("edited")),
        ["birth", "emigration", "modification"]
    );
}

#[test]
fn an_edited_function_in_a_different_file_without_evidence_is_a_new_function() {
    let mut replay = Replay::new();
    replay.commit(vec![present("old.rs", &[("edited", body("2"))])]);
    replay.commit(vec![
        deleted("old.rs"),
        present("new.rs", &[("edited", body("2b"))]),
    ]);

    assert_eq!(replay.lives_named("edited").len(), 2);
    assert_eq!(
        replay
            .lives_named("edited")
            .iter()
            .filter(|l| l.is_alive())
            .count(),
        1
    );
}

#[test]
fn trivial_functions_do_not_migrate_between_files_when_ambiguous() {
    let mut replay = Replay::new();
    replay.commit(vec![
        present("a.rs", &[("main", "run".into())]),
        present("b.rs", &[("main", "run".into())]),
        present("c.rs", &[]),
    ]);
    replay.commit(vec![
        deleted("a.rs"),
        deleted("b.rs"),
        present("c.rs", &[("main", "run".into())]),
    ]);

    // Two identical tiny functions vanish and one appears: we cannot know whose it is.
    let alive: Vec<_> = replay
        .lives_named("main")
        .into_iter()
        .filter(|l| l.is_alive())
        .collect();
    assert_eq!(alive.len(), 1);
    assert_eq!(name_tags(alive[0]), ["birth"], "a newborn, not an emigrant");
}

// --- resurrection --------------------------------------------------------------

#[test]
fn a_dead_function_that_returns_unchanged_is_resurrected() {
    let mut replay = Replay::new();
    replay.commit(vec![present(
        "a.rs",
        &[("lazarus", body("x")), ("other", body("o"))],
    )]);
    replay.commit(vec![present("a.rs", &[("other", body("o"))])]);
    replay.commit(vec![present("a.rs", &[("other", body("o"))])]);
    replay.commit(vec![present(
        "a.rs",
        &[("lazarus", body("x")), ("other", body("o"))],
    )]);

    assert_eq!(
        replay.tracker.lives().len(),
        2,
        "no new identity was created"
    );
    let life = replay.life("lazarus");
    assert!(life.is_alive());
    assert_eq!(name_tags(life), ["birth", "death", "resurrection"]);
    assert_eq!(life.resurrections(), 1);
    let incarnations = life.incarnations();
    assert_eq!(incarnations.len(), 2);
    assert!(!incarnations[0].resurrected && incarnations[1].resurrected);
}

#[test]
fn a_function_can_die_and_return_more_than_once() {
    let mut replay = Replay::new();
    for round in 0..3 {
        replay.commit(vec![present("a.rs", &[("lazarus", body("x"))])]);
        replay.commit(vec![present(
            "a.rs",
            &[("filler", body(&round.to_string()))],
        )]);
    }

    let life = replay.life("lazarus");
    assert_eq!(life.resurrections(), 2);
    assert!(!life.is_alive());
    assert_eq!(life.incarnations().len(), 3);
}

#[test]
fn a_new_function_that_reuses_a_dead_name_with_another_body_is_a_namesake() {
    let mut replay = Replay::new();
    replay.commit(vec![present("a.rs", &[("parse", body("v1"))])]);
    replay.commit(vec![present("a.rs", &[])]);
    replay.commit(vec![present("a.rs", &[("parse", body("v2"))])]);

    let lives = replay.lives_named("parse");
    assert_eq!(lives.len(), 2, "two different functions that share a name");
    assert!(lives.iter().all(|l| l.resurrections() == 0));
}

#[test]
fn deleting_and_recreating_a_file_resurrects_its_functions() {
    let mut replay = Replay::new();
    replay.commit(vec![present(
        "a.rs",
        &[("alpha", body("1")), ("beta", body("2"))],
    )]);
    replay.commit(vec![deleted("a.rs")]);
    replay.commit(vec![present(
        "a.rs",
        &[("alpha", body("1")), ("beta", body("2"))],
    )]);

    assert_eq!(replay.tracker.lives().len(), 2);
    for name in ["alpha", "beta"] {
        assert_eq!(
            name_tags(replay.life(name)),
            ["birth", "death", "resurrection"],
            "{name}"
        );
    }
}

#[test]
fn a_function_may_return_in_another_file() {
    let mut replay = Replay::new();
    replay.commit(vec![present("old.rs", &[("wanderer", body("x"))])]);
    replay.commit(vec![present("old.rs", &[])]);
    replay.commit(vec![present("new.rs", &[("wanderer", body("x"))])]);

    let life = replay.life("wanderer");
    assert_eq!(name_tags(life), ["birth", "death", "resurrection"]);
    assert!(
        matches!(&life.events[2].kind, EventKind::Resurrection { died_in } if died_in == "old.rs")
    );
}

#[test]
fn a_trivial_function_may_not_return_in_another_file() {
    let mut replay = Replay::new();
    replay.commit(vec![present("a.rs", &[("main", "run".into())])]);
    replay.commit(vec![present("a.rs", &[])]);
    replay.commit(vec![present("b.rs", &[("main", "run".into())])]);

    assert_eq!(
        replay.lives_named("main").len(),
        2,
        "tiny bodies prove nothing across files"
    );
}

#[test]
fn resurrection_prefers_the_same_file() {
    let mut replay = Replay::new();
    replay.commit(vec![
        present("a.rs", &[("twin", body("x"))]),
        present("b.rs", &[("twin", body("x"))]),
    ]);
    replay.commit(vec![present("a.rs", &[]), present("b.rs", &[])]);
    replay.commit(vec![present("b.rs", &[("twin", body("x"))])]);

    let in_b: Vec<_> = replay
        .lives_named("twin")
        .into_iter()
        .filter(|l| l.is_alive())
        .collect();
    assert_eq!(in_b.len(), 1);
    assert_eq!(in_b[0].born_at(), CommitIdx::new(0));
    assert_eq!(in_b[0].events[0].commit, CommitIdx::new(0));
    // It must be the life that died in b.rs, i.e. the one whose snapshot says b.rs.
    assert_eq!(in_b[0].last_seen.path, "b.rs");
}

// --- combinations within one commit --------------------------------------------

#[test]
fn rename_move_death_birth_and_edit_in_one_commit() {
    let mut replay = Replay::new();
    replay.commit(vec![
        present(
            "a.rs",
            &[
                ("renamed_old", body("r")),
                ("moved", body("m")),
                ("doomed", body("d")),
                ("edited", body("e1")),
            ],
        ),
        present("b.rs", &[]),
    ]);
    replay.commit(vec![
        present(
            "a.rs",
            &[
                ("renamed_new", body("r")),
                ("edited", body("e2")),
                ("newborn", body("n")),
            ],
        ),
        present("b.rs", &[("moved", body("m"))]),
    ]);

    assert_eq!(
        name_tags(replay.life("renamed_new")),
        ["birth", "reincarnation"]
    );
    assert_eq!(name_tags(replay.life("moved")), ["birth", "emigration"]);
    assert_eq!(name_tags(replay.life("doomed")), ["birth", "death"]);
    assert_eq!(name_tags(replay.life("edited")), ["birth", "modification"]);
    assert_eq!(name_tags(replay.life("newborn")), ["birth"]);
    assert_eq!(replay.tracker.lives().len(), 5);
}

#[test]
fn a_death_and_a_resurrection_of_two_different_functions_in_one_commit() {
    let mut replay = Replay::new();
    replay.commit(vec![present(
        "a.rs",
        &[("old_timer", body("o")), ("lazarus", body("l"))],
    )]);
    replay.commit(vec![present("a.rs", &[("old_timer", body("o"))])]);
    replay.commit(vec![present("a.rs", &[("lazarus", body("l"))])]);

    assert_eq!(name_tags(replay.life("old_timer")), ["birth", "death"]);
    assert_eq!(
        name_tags(replay.life("lazarus")),
        ["birth", "death", "resurrection"]
    );
}

#[test]
fn overloads_have_independent_lives() {
    let mut replay = Replay::new();
    let overloads = |first: &str, second: &str| {
        let functions = vec![
            function_with_signature("put", first, 0, "void put(int x)"),
            function_with_signature("put", second, 1, "void put(String x)"),
        ];
        FileUpdate {
            path: "A.java".into(),
            state: FileState::Present(Arc::new(ParsedFile {
                language: Language::Java,
                functions,
                quality: ParseQuality::Clean,
            })),
        }
    };
    replay.commit(vec![overloads(&body("i1"), &body("s1"))]);
    replay.commit(vec![overloads(&body("i1"), &body("s2"))]);

    let lives = replay.lives_named("put");
    assert_eq!(lives.len(), 2);
    let tags: Vec<_> = lives.iter().map(|l| name_tags(l)).collect();
    assert_eq!(tags, [vec!["birth"], vec!["birth", "modification"]]);
}

// --- unreliable parses ---------------------------------------------------------

#[test]
fn a_version_with_syntax_errors_cannot_kill_a_function() {
    let mut replay = Replay::new();
    replay.commit(vec![present(
        "a.rs",
        &[("alpha", body("1")), ("beta", body("2"))],
    )]);
    // One transient broken commit loses `beta` from the parse.
    replay.commit(vec![file_update(
        "a.rs",
        &[("alpha", body("1"))],
        ParseQuality::SyntaxErrors,
    )]);
    assert!(
        replay.life("beta").is_alive(),
        "absence in a broken parse proves nothing"
    );

    // The next, clean commit has it again: nothing ever happened.
    replay.commit(vec![present(
        "a.rs",
        &[("alpha", body("1")), ("beta", body("2"))],
    )]);
    assert_eq!(name_tags(replay.life("beta")), ["birth"]);
    assert_eq!(
        replay.tracker.lives().len(),
        2,
        "no fake death, no fake resurrection"
    );
}

#[test]
fn a_function_missing_from_a_clean_version_after_a_broken_one_dies_then() {
    let mut replay = Replay::new();
    replay.commit(vec![present(
        "a.rs",
        &[("alpha", body("1")), ("beta", body("2"))],
    )]);
    replay.commit(vec![file_update(
        "a.rs",
        &[("alpha", body("1"))],
        ParseQuality::SyntaxErrors,
    )]);
    let settled = replay.commit(vec![present("a.rs", &[("alpha", body("1"))])]);

    let (commit, _) = replay.life("beta").death().unwrap();
    assert_eq!(commit, settled);
}

#[test]
fn broken_versions_can_still_birth_and_edit() {
    let mut replay = Replay::new();
    replay.commit(vec![present("a.rs", &[("alpha", body("1"))])]);
    replay.commit(vec![file_update(
        "a.rs",
        &[("alpha", body("2")), ("beta", body("3"))],
        ParseQuality::SyntaxErrors,
    )]);

    assert_eq!(name_tags(replay.life("alpha")), ["birth", "modification"]);
    assert_eq!(name_tags(replay.life("beta")), ["birth"]);
}

#[test]
fn a_skipped_file_version_holds_everything_and_births_nothing() {
    let mut replay = Replay::new();
    replay.commit(vec![present("a.rs", &[("alpha", body("1"))])]);
    replay.commit(vec![FileUpdate {
        path: "a.rs".into(),
        state: FileState::Present(Arc::new(ParsedFile::skipped(
            Language::Rust,
            SkipReason::TooLarge,
        ))),
    }]);

    assert!(replay.life("alpha").is_alive());
    assert_eq!(replay.tracker.lives().len(), 1);
    assert_eq!(replay.tracker.alive_in("a.rs").count(), 1);
}

#[test]
fn deleting_a_file_kills_even_the_functions_held_over_from_a_broken_version() {
    let mut replay = Replay::new();
    replay.commit(vec![present(
        "a.rs",
        &[("alpha", body("1")), ("beta", body("2"))],
    )]);
    replay.commit(vec![file_update(
        "a.rs",
        &[("alpha", body("1"))],
        ParseQuality::SyntaxErrors,
    )]);
    replay.commit(vec![deleted("a.rs")]);

    assert!(!replay.life("alpha").is_alive());
    assert!(!replay.life("beta").is_alive());
}

// --- derived facts -------------------------------------------------------------

#[test]
fn commits_survived_counts_only_the_commits_in_between() {
    let mut replay = Replay::new();
    replay.commit(vec![present("a.rs", &[("alpha", body("1"))])]); // 0: born
    replay.commit(vec![present("b.rs", &[("filler", body("f1"))])]); // 1
    replay.commit(vec![present("b.rs", &[("filler", body("f2"))])]); // 2
    replay.commit(vec![present("a.rs", &[])]); // 3: dies
    replay.commit(vec![present("b.rs", &[("filler", body("f3"))])]); // 4

    let head = CommitIdx::new(4);
    assert_eq!(replay.life("alpha").commits_survived(head), 2);
    // Alive functions count up to the head.
    assert_eq!(replay.life("filler").commits_survived(head), 3);
}

#[test]
fn peak_lines_remember_the_largest_size() {
    let mut replay = Replay::new();
    replay.commit(vec![present("a.rs", &[("alpha", body("1"))])]);
    assert_eq!(replay.life("alpha").peak_lines, 5);
}

// --- randomized replay ---------------------------------------------------------

/// A small deterministic generator, so a failing seed can be replayed.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self, bound: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) as usize) % bound
    }
}

/// What a trusted file should look like to the tracker after a commit.
fn expected_names(update: &FileUpdate) -> Option<Vec<String>> {
    match &update.state {
        FileState::Deleted => Some(Vec::new()),
        FileState::Present(parsed) if parsed.quality.is_trustworthy() => {
            let mut names: Vec<String> = parsed
                .functions
                .iter()
                .map(|f| f.qualified_name.clone())
                .collect();
            names.sort();
            Some(names)
        }
        FileState::Present(_) => None,
    }
}

#[test]
fn randomized_replays_never_break_an_invariant_and_always_agree_with_the_files() {
    // Few names and bodies on purpose: collisions make renames, moves, namesakes and
    // resurrections happen constantly instead of once in a blue moon.
    let names = [
        "alpha", "beta", "gamma", "delta", "epsilon", "zeta", "eta", "theta",
    ];
    let paths = ["a.rs", "b.rs", "c.rs", "d.rs"];

    for seed in 0..40_u64 {
        let mut rng = Lcg(seed);
        let mut replay = Replay::new();
        for _ in 0..120 {
            let mut updates = Vec::new();
            for path in paths {
                if rng.next(3) != 0 {
                    continue;
                }
                updates.push(match rng.next(10) {
                    0 => deleted(path),
                    roll => {
                        let mut chosen = Vec::new();
                        for name in names {
                            if rng.next(3) == 0 {
                                let variant = rng.next(3);
                                let body = if rng.next(4) == 0 {
                                    "tiny".to_owned()
                                } else {
                                    body(&format!("{name}{variant}"))
                                };
                                chosen.push((name, body));
                            }
                        }
                        let quality = if roll == 1 {
                            ParseQuality::SyntaxErrors
                        } else {
                            ParseQuality::Clean
                        };
                        file_update(path, &chosen, quality)
                    }
                });
            }
            let expectations: Vec<_> = updates
                .iter()
                .map(|u| (u.path.clone(), expected_names(u)))
                .collect();
            replay.commit(updates);

            for (path, expected) in expectations {
                let Some(expected) = expected else { continue };
                let mut actual: Vec<String> = replay
                    .tracker
                    .alive_in(&path)
                    .map(|(_, f)| f.qualified_name.clone())
                    .collect();
                actual.sort();
                assert_eq!(
                    actual, expected,
                    "seed {seed}: tracker and file disagree about {path}"
                );
            }
        }
    }
}
