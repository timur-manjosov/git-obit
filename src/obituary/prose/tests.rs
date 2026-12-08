use std::collections::BTreeSet;

use crate::extract::Language;
use crate::history::CommitTime;
use crate::lifecycle::{LifeId, Origin};
use crate::obituary::calendar::Moment;
use crate::obituary::cause::Cause;
use crate::obituary::facts::{
    Burial, CommitFacts, Facts, Fame, Kinfolk, Person, Relation, Relative, Visibility,
};
use crate::obituary::names::analyze;
use crate::obituary::picker::Seed;
use crate::obituary::text::placeholders;

use super::banks::ALL;
use super::compose::{deceased, living};
use super::vars::{KNOWN_KEYS, Vars};

const DAY: i64 = 86_400;
/// 2021-03-14T15:09:26Z: a Sunday afternoon and Pi Day.
const BIRTH_TIME: i64 = 1_615_734_566;

fn moment(seconds: i64) -> Moment {
    Moment::from_commit_time(CommitTime {
        seconds,
        offset_seconds: 0,
    })
}

fn commit(short_id: &str, person: &str, headline: &str, seconds: i64) -> CommitFacts {
    CommitFacts {
        id: format!("{short_id}{}", "0".repeat(33)),
        short_id: short_id.to_owned(),
        person: person_named(person),
        headline: headline.to_owned(),
        moment: moment(seconds),
        is_merge: false,
    }
}

fn person_named(name: &str) -> Person {
    // `Person` is deliberately not constructible outside `facts`; go through the real path.
    use crate::history::{Author, CommitId, CommitInfo};
    let info = CommitInfo {
        id: CommitId::from_hex(&"ab".repeat(20)).unwrap(),
        author: Author {
            name: name.to_owned(),
            email: String::new(),
        },
        time: CommitTime {
            seconds: 0,
            offset_seconds: 0,
        },
        message: String::new(),
        parent_count: 1,
    };
    Person::of(&info, crate::obituary::Settings::default())
}

/// A function with every optional fact present: the example from the brief, and then some.
fn rich() -> Facts {
    let death_time = BIRTH_TIME + 963 * DAY;
    Facts {
        life: LifeId::new(0),
        language: Language::Rust,
        name: "parse_legacy_config".to_owned(),
        qualified_name: "parse_legacy_config".to_owned(),
        path: "src/config.rs".to_owned(),
        signature: "pub fn parse_legacy_config()".to_owned(),
        keyword: Some("fn"),
        visibility: Visibility::Public,
        is_test: false,
        name_traits: analyze("parse_legacy_config"),
        origin: Origin::Born,
        birth: commit("a1b2c3d", "Alice Example", "add config parsing", BIRTH_TIME),
        burial: Some(Burial {
            commit: commit(
                "9f8e7d6",
                "Bob Example",
                "remove legacy config path, nobody uses this",
                death_time,
            ),
            cause: Cause::Refactoring,
            companions: 3,
            file_deleted: false,
        }),
        seconds_alive: 963 * DAY,
        commits_survived: 412,
        modifications: 14,
        refactorings: 7,
        fixes: 2,
        optimizations: 1,
        former_names: vec!["parse_cfg".to_owned(), "parse".to_owned()],
        former_paths: vec!["src/old.rs".to_owned(), "src/older.rs".to_owned()],
        resurrections: 1,
        first_death_year: Some(2021),
        days_in_the_beyond: Some(417),
        peak_lines: 214,
        final_lines: 12,
        fame: Some(Fame {
            reference: "#88".to_owned(),
            year: 2022,
            short_id: "4f3a2b1".to_owned(),
        }),
        survivors: Kinfolk {
            total: 11,
            featured: vec![Relative {
                name: "parse_config_v2".to_owned(),
                relation: Relation::Younger,
            }],
        },
        predeceased: Kinfolk {
            total: 3,
            featured: vec![Relative {
                name: "parse_yaml".to_owned(),
                relation: Relation::Older,
            }],
        },
        seed: Seed::from_parts(["rich"]),
    }
}

/// A function stripped of everything optional.
fn plain(seed: &str) -> Facts {
    Facts {
        name: "frobnicate".to_owned(),
        qualified_name: "frobnicate".to_owned(),
        signature: "fn frobnicate()".to_owned(),
        visibility: Visibility::Unknown,
        name_traits: analyze("frobnicate"),
        birth: commit("1111111", "Alice Example", "add frobnicate", BIRTH_TIME),
        burial: Some(Burial {
            commit: commit("2222222", "Bob Example", "asdf", BIRTH_TIME + 30 * DAY),
            cause: Cause::Unknown,
            companions: 0,
            file_deleted: false,
        }),
        seconds_alive: 30 * DAY,
        commits_survived: 12,
        modifications: 0,
        refactorings: 0,
        fixes: 0,
        optimizations: 0,
        former_names: Vec::new(),
        former_paths: Vec::new(),
        resurrections: 0,
        first_death_year: None,
        days_in_the_beyond: None,
        peak_lines: 20,
        final_lines: 20,
        fame: None,
        survivors: Kinfolk::default(),
        predeceased: Kinfolk::default(),
        seed: Seed::from_parts([seed]),
        ..rich()
    }
}

fn text_of(facts: &Facts) -> String {
    let draft = deceased(facts);
    let mut parts = vec![draft.banner];
    parts.extend(draft.lead);
    parts.extend(draft.kin);
    parts.push(draft.valediction);
    parts.extend(draft.epigram);
    parts.join("\n\n")
}

/// Values for every key, so that rendering a template can only fail by a typo in a key.
fn vars_with_everything() -> Vars {
    let mut vars = Vars::from_facts(&rich());
    for key in KNOWN_KEYS {
        if vars.get(key).is_none() {
            vars.set(key, "X");
        }
    }
    vars
}

// --- hygiene of the banks ------------------------------------------------------------

/// Banks that are one of several variants *within* a larger building block (a special day,
/// a cause-specific wording) need fewer lines than a block's main bank.
fn minimum_variants(name: &str) -> usize {
    if name.starts_with("SPECIAL_") { 2 } else { 4 }
}

#[test]
fn every_bank_has_enough_variants() {
    for (name, variants) in ALL {
        assert!(
            variants.len() >= minimum_variants(name),
            "{name} has only {} variants",
            variants.len()
        );
    }
}

#[test]
fn the_main_building_blocks_have_at_least_five_to_eight_variants() {
    let core = [
        "BANNERS",
        "DIED_ANY",
        "PASSING_FRAMES",
        "SURVIVED_BASE",
        "BIRTH_BORN",
        "YOUTH_DOING",
        "YOUTH_PLAIN",
        "LIFE_NEVER_EDITED",
        "LIFE_EDITED_FEW",
        "LIFE_EDITED_SOME",
        "LIFE_EDITED_MANY",
        "LIFE_RENAMED",
        "LIFE_FAMOUS",
        "VERDICT_REFACTORING",
        "VERDICT_UNKNOWN",
        "FAMILY_SURVIVED_BY",
        "FAMILY_PREDECEASED",
        "VALEDICTIONS",
    ];
    for name in core {
        let (_, variants) = ALL.iter().find(|(n, _)| *n == name).unwrap();
        assert!(variants.len() >= 5, "{name}: {} variants", variants.len());
    }
    let (_, passing) = ALL.iter().find(|(n, _)| *n == "PASSING_FRAMES").unwrap();
    assert!(passing.len() >= 8);
}

#[test]
fn every_placeholder_is_a_known_key() {
    for (name, variants) in ALL {
        for variant in *variants {
            for key in placeholders(variant) {
                assert!(
                    KNOWN_KEYS.contains(&key),
                    "{name}: unknown placeholder {{{key}}} in {variant:?}"
                );
            }
        }
    }
}

#[test]
fn every_variant_renders_without_leftover_braces() {
    let vars = vars_with_everything();
    for (name, variants) in ALL {
        for variant in *variants {
            let rendered = vars.say(variant);
            assert!(
                !rendered.contains('{') && !rendered.contains('}'),
                "{name}: {rendered:?}"
            );
        }
    }
}

/// Frames put their own commas after these phrases, so the phrases bring none.
#[test]
fn phrases_that_slot_into_a_frame_have_no_commas_of_their_own() {
    for (name, variants) in ALL {
        if name.starts_with("DIED_") || name.starts_with("SPECIAL_") {
            for variant in *variants {
                assert!(!variant.contains(','), "{name}: {variant:?}");
            }
        }
    }
}

#[test]
fn variants_are_unique_within_their_bank() {
    for (name, variants) in ALL {
        let unique: BTreeSet<_> = variants.iter().collect();
        assert_eq!(unique.len(), variants.len(), "{name} repeats itself");
    }
}

#[test]
fn full_sentences_start_and_end_like_sentences() {
    let sentence_banks = [
        "PASSING_FRAMES",
        "BIRTH_",
        "LIFE_",
        "QUIP_",
        "EGG_",
        "VERDICT_",
        "FAMILY_",
        "VALEDICTION",
        "PORTRAIT_LEAD",
        "PORTRAIT_VALEDICTIONS",
    ];
    for (name, variants) in ALL {
        if !sentence_banks.iter().any(|prefix| name.starts_with(prefix)) {
            continue;
        }
        for variant in *variants {
            let first = variant.chars().next().unwrap();
            assert!(
                first.is_uppercase() || matches!(first, '{' | '(' | '"'),
                "{name}: {variant:?}"
            );
            assert!(
                variant.ends_with(['.', '!', '?', ')', '"']),
                "{name}: {variant:?} does not end like a sentence"
            );
        }
    }
}

#[test]
fn no_variant_has_double_spaces_or_edge_whitespace() {
    for (name, variants) in ALL {
        for variant in *variants {
            assert!(!variant.contains("  "), "{name}: {variant:?}");
            assert_eq!(variant.trim(), *variant, "{name}: {variant:?}");
        }
    }
}

// --- the composer ----------------------------------------------------------------------

#[test]
fn obituaries_are_deterministic() {
    let facts = rich();
    assert_eq!(text_of(&facts), text_of(&facts));
    assert_eq!(text_of(&plain("a")), text_of(&plain("a")));
}

#[test]
fn different_seeds_give_different_obituaries() {
    let texts: BTreeSet<String> = (0..40).map(|n| text_of(&plain(&n.to_string()))).collect();
    assert!(
        texts.len() >= 30,
        "only {} distinct obituaries out of 40",
        texts.len()
    );
}

fn assert_well_formed(text: &str, context: &str) {
    assert!(
        !text.contains('{') && !text.contains('}'),
        "{context}: placeholder left in {text:?}"
    );
    assert!(!text.contains("  "), "{context}: double space in {text:?}");
    for paragraph in text.split("\n\n") {
        assert!(
            !paragraph.trim().is_empty(),
            "{context}: empty paragraph in {text:?}"
        );
        assert_eq!(
            paragraph.trim(),
            paragraph,
            "{context}: stray whitespace around {paragraph:?}"
        );
    }
}

#[test]
fn the_composer_never_leaves_a_placeholder_whatever_the_facts() {
    let causes = [
        Cause::Revert,
        Cause::Wip,
        Cause::DeadCode,
        Cause::Security,
        Cause::Perf,
        Cause::Refactoring,
        Cause::Fix,
        Cause::Rewrite,
        Cause::Migration,
        Cause::Deprecation,
        Cause::Cleanup,
        Cause::Rename,
        Cause::Formatting,
        Cause::Removal,
        Cause::Merge,
        Cause::Feature,
        Cause::Docs,
        Cause::Tests,
        Cause::Chore,
        Cause::Demolition,
        Cause::MassExtinction,
        Cause::Unknown,
    ];
    let names = [
        "parse_config",
        "main",
        "drop",
        "test_it_works",
        "is_empty",
        "new",
        "fmt",
        "clone",
        "legacy_helper",
        "tmp_hack",
        "new_v2",
        "foo",
        "util_fn",
        "frobnicate",
    ];
    for seed in 0..600_u64 {
        let mut facts = if seed % 2 == 0 { rich() } else { plain("seed") };
        let tag = seed.to_string();
        facts.seed = Seed::from_parts([tag.as_str()]);
        let name = names[seed as usize % names.len()];
        facts.name = name.to_owned();
        facts.qualified_name = name.to_owned();
        facts.name_traits = analyze(name);
        facts.is_test = seed % 11 == 0;
        facts.visibility =
            [Visibility::Public, Visibility::Private, Visibility::Unknown][seed as usize % 3];
        facts.origin = if seed % 13 == 0 {
            Origin::Inherited
        } else {
            Origin::Born
        };
        facts.birth.is_merge = seed % 7 == 0;
        facts.seconds_alive = (seed as i64 % 40) * 97 * DAY + (seed as i64 % 5) * 1000;
        facts.modifications = (seed as u32 * 7) % 60;
        facts.commits_survived = if seed % 9 == 0 { 0 } else { seed as u32 * 3 };
        facts.refactorings = if seed % 3 == 0 { 0 } else { (seed as u32) % 9 };
        facts.peak_lines = [2, 20, 400][seed as usize % 3];
        if let Some(burial) = facts.burial.as_mut() {
            burial.cause = causes[seed as usize % causes.len()];
            burial.companions = [0, 1, 4, 5, 30, 80][seed as usize % 6];
            burial.file_deleted = seed % 5 == 0;
            burial.commit.moment =
                moment(BIRTH_TIME + seed as i64 * 37 * DAY + seed as i64 * 3_001);
        }
        facts.survivors.total = [0, 1, 2, 40][seed as usize % 4];
        if facts.survivors.total == 0 {
            facts.survivors.featured.clear();
        }
        assert_well_formed(&text_of(&facts), &format!("seed {seed}, name {name}"));
    }
}

#[test]
fn living_functions_get_a_status_report_not_an_obituary() {
    let mut facts = rich();
    facts.burial = None;
    facts.survivors = Kinfolk::default();
    facts.predeceased = Kinfolk::default();
    let draft = living(&facts);
    let text = draft.lead.join("\n\n");
    assert!(text.contains("parse_legacy_config()"));
    assert!(!draft.banner.contains("MEMORY"));
    assert_eq!(draft.kin, Vec::<String>::new());
    assert_well_formed(&text, "living");
}

#[test]
fn survivors_and_the_most_similar_relative_are_named() {
    let text = text_of(&rich());
    assert!(text.contains("parse_config_v2()"), "{text}");
    assert!(
        text.contains("11 siblings") || text.contains("11 "),
        "{text}"
    );
}

#[test]
fn a_demolished_file_is_not_also_survived_by_anybody() {
    let mut facts = rich();
    if let Some(burial) = facts.burial.as_mut() {
        burial.file_deleted = true;
    }
    let draft = deceased(&facts);
    let family = draft.kin.join(" ");
    assert!(family.contains("src/config.rs"), "{family}");
    assert!(!family.contains("survived by"), "{family}");
}

#[test]
fn the_brief_s_example_is_in_the_spirit_of_the_output() {
    let text = text_of(&rich());
    assert!(text.contains("parse_legacy_config()"));
    assert!(text.contains("963 days"));
    assert!(text.contains("412 commits"));
    assert!(text.contains("a1b2c3d"));
    assert!(text.contains("Alice Example"));
}

// --- the prose itself, pinned ------------------------------------------------------------

fn snapshot_cases() -> Vec<(&'static str, Facts)> {
    let mut cases = vec![("the_example_from_the_brief", rich())];

    let mut mayfly = plain("mayfly");
    mayfly.name = "tmp_hack".to_owned();
    mayfly.qualified_name = "tmp_hack".to_owned();
    mayfly.name_traits = analyze("tmp_hack");
    mayfly.seconds_alive = 4 * 3600;
    mayfly.commits_survived = 0;
    if let Some(burial) = mayfly.burial.as_mut() {
        burial.cause = Cause::Wip;
        burial.commit.headline = "wip".to_owned();
        burial.commit.moment = moment(BIRTH_TIME + 4 * 3600);
    }
    cases.push(("a_mayfly_in_a_wip_commit", mayfly));

    let mut veteran = plain("veteran");
    veteran.name = "render_page".to_owned();
    veteran.qualified_name = "Renderer::render_page".to_owned();
    veteran.name_traits = analyze("render_page");
    veteran.seconds_alive = 2900 * DAY;
    veteran.modifications = 63;
    veteran.commits_survived = 5120;
    veteran.peak_lines = 340;
    if let Some(burial) = veteran.burial.as_mut() {
        burial.cause = Cause::Rewrite;
        burial.commit.headline = "Rewrite the renderer".to_owned();
        burial.commit.moment = moment(BIRTH_TIME + 2900 * DAY);
    }
    veteran.survivors = Kinfolk {
        total: 1,
        featured: vec![Relative {
            name: "Renderer::render_post".to_owned(),
            relation: Relation::Older,
        }],
    };
    cases.push(("a_veteran_replaced_by_a_rewrite", veteran));

    let mut unused = plain("unused");
    unused.name = "is_empty".to_owned();
    unused.qualified_name = "Stack::is_empty".to_owned();
    unused.name_traits = analyze("is_empty");
    unused.seconds_alive = 800 * DAY;
    if let Some(burial) = unused.burial.as_mut() {
        burial.cause = Cause::DeadCode;
        burial.commit.headline = "remove unused helpers".to_owned();
        burial.commit.moment = moment(BIRTH_TIME + 800 * DAY);
    }
    cases.push(("a_predicate_that_nobody_called", unused));

    let mut demolished = plain("demolished");
    demolished.name = "main".to_owned();
    demolished.qualified_name = "main".to_owned();
    demolished.name_traits = analyze("main");
    if let Some(burial) = demolished.burial.as_mut() {
        burial.cause = Cause::Demolition;
        burial.file_deleted = true;
        burial.companions = 6;
        burial.commit.headline = "delete the old tool".to_owned();
    }
    cases.push(("main_goes_down_with_its_file", demolished));
    cases
}

#[test]
fn snapshot_obituary_prose() {
    for (name, facts) in snapshot_cases() {
        insta::assert_snapshot!(name, text_of(&facts));
    }
}

#[test]
fn snapshot_status_report_of_a_living_function() {
    let mut facts = rich();
    facts.burial = None;
    facts.survivors = Kinfolk::default();
    facts.predeceased = Kinfolk::default();
    let draft = living(&facts);
    let text = format!(
        "{}\n\n{}\n\n{}",
        draft.banner,
        draft.lead.join("\n\n"),
        draft.valediction
    );
    insta::assert_snapshot!("status_report_of_a_living_function", text);
}
