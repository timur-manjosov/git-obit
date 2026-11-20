//! Finding functions by name, for `--name`.

use std::cmp::Reverse;

use crate::chronicle::Chronicle;
use crate::lifecycle::{EventKind, Life};
use crate::obituary::{name_similarity, tokenize_name};

/// How many "did you mean" suggestions are offered at most.
const MAX_SUGGESTIONS: usize = 3;
/// Names less alike than this (word overlap, 0 to 1) are not suggested.
const MIN_SUGGESTION_SIMILARITY: f64 = 0.3;

/// The lives that answer to `query`.
///
/// A life matches if its simple name, its qualified name, or any *former* name equals the
/// query (case-sensitively, with a trailing `()` ignored). Only if nothing matches that
/// way, a case-insensitive substring match on the qualified name is tried. Results are the
/// dead first, most recent death first, then the living, oldest first.
#[must_use]
pub fn find<'a>(chronicle: &'a Chronicle, query: &str) -> Vec<&'a Life> {
    let query = query.trim().trim_end_matches("()");
    let mut matches: Vec<&Life> = chronicle
        .lives()
        .iter()
        .filter(|life| answers_to(life, query))
        .collect();
    if matches.is_empty() {
        let needle = query.to_lowercase();
        matches = chronicle
            .lives()
            .iter()
            .filter(|life| {
                life.last_seen
                    .qualified_name
                    .to_lowercase()
                    .contains(&needle)
            })
            .collect();
    }
    matches.sort_by_key(|life| {
        (
            life.is_alive(),
            Reverse(life.death().map(|(commit, _)| commit)),
            life.born_at(),
            life.id,
        )
    });
    matches
}

fn answers_to(life: &Life, query: &str) -> bool {
    let simple = |name: &str| name.rsplit([':', '.']).next().unwrap_or(name).to_owned();
    life.last_seen.name == query
        || life.last_seen.qualified_name == query
        || life.events.iter().any(|event| match &event.kind {
            EventKind::Reincarnation { former_name } => {
                former_name == query || simple(former_name) == query
            }
            _ => false,
        })
}

/// Names that look like `query`, best first.
#[must_use]
pub fn suggestions(chronicle: &Chronicle, query: &str) -> Vec<String> {
    let wanted = tokenize_name(query);
    let mut candidates: Vec<(f64, &str)> = chronicle
        .lives()
        .iter()
        .map(|life| {
            let score = name_similarity(&wanted, &tokenize_name(&life.last_seen.name));
            (score, life.last_seen.qualified_name.as_str())
        })
        .filter(|(score, _)| *score >= MIN_SUGGESTION_SIMILARITY)
        .collect();
    candidates.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(b.1)));
    candidates.dedup_by(|a, b| a.1 == b.1);
    candidates
        .into_iter()
        .take(MAX_SUGGESTIONS)
        .map(|(_, name)| name.to_owned())
        .collect()
}
