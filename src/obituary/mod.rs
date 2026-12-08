//! Obituaries: dignified, slightly absurd, entirely deterministic.
//!
//! No language model is involved. An obituary is assembled from
//!
//! 1. **facts** about a function's life ([`Facts`]), gathered once and never computed in
//!    prose, so a sentence can only claim what the data supports;
//! 2. **banks** of sentence variants, each with conditions (a mayfly gets a different
//!    eulogy than a veteran; "famous for #88" exists only if a commit really mentioned
//!    `#88`);
//! 3. a **seed** derived from the function's identity: the same death always produces the
//!    same obituary, on every machine, and every sentence slot draws from its own stream
//!    so improving one slot never reshuffles the others.
//!
//! ```
//! use git_obit::obituary::Cause;
//!
//! // The cause of death comes from the commit message that killed the function.
//! assert_eq!(Cause::classify("refactor: remove legacy config path"), Cause::Refactoring);
//! assert_eq!(Cause::Refactoring.label(), "Refactoring (natural causes)");
//! ```

mod calendar;
mod cause;
mod facts;
mod names;
mod picker;
mod prose;
mod redact;
mod text;

use crate::chronicle::Chronicle;
use crate::lifecycle::{Life, LifeId, Origin};

pub use calendar::{Moment, PartOfDay, SpecialDay, describe_days, describe_duration, whole_days};
pub use cause::{Cause, MASS_EXTINCTION_THRESHOLD};
pub use facts::{
    ANONYMOUS_AUTHOR, Burial, CommitFacts, Facts, Fame, Kinfolk, Person, Relation, Relative,
    Settings, Visibility,
};
pub use names::{
    NameTraits, Role, Smell, analyze as analyze_name, similarity as name_similarity,
    tokenize as tokenize_name,
};
pub use picker::Seed;
pub use redact::Redactor;
pub use text::thousands;

/// Last words longer than this many characters are cut with an ellipsis.
const MAX_LAST_WORDS_CHARS: usize = 72;

/// Whether the subject has died.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// It has: this is an obituary.
    Deceased,
    /// It has not: this is a status report.
    Living,
}

/// One labelled line of the facts block ("Cause of death: …").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LedgerEntry {
    /// The label, without trailing colon.
    pub label: &'static str,
    /// The value.
    pub value: String,
}

/// A finished obituary (or status report), ready for layout.
#[derive(Clone, Debug)]
pub struct Obituary {
    /// Dead or alive.
    pub status: Status,
    /// The line above the name: "IN LOVING MEMORY OF".
    pub banner: String,
    /// The name, with its keyword: `fn parse_legacy_config()`.
    pub title: String,
    /// Place and lifetime: `src/config.rs · 2021-03-14 – 2023-11-02`.
    pub subtitle: String,
    /// The file it lived in.
    pub location: String,
    /// When it lived: `2021-03-14 – 2023-11-02`, or `born 2021-03-14` if it is alive.
    pub lifetime: String,
    /// Paragraphs above the ledger.
    pub lead: Vec<String>,
    /// The facts block.
    pub ledger: Vec<LedgerEntry>,
    /// Paragraphs below the ledger.
    pub kin: Vec<String>,
    /// The closing line.
    pub valediction: String,
    /// A rare parenthetical remark after everything else.
    pub epigram: Option<String>,
    /// The data it was written from.
    pub facts: Facts,
}

impl Obituary {
    /// All prose paragraphs in reading order: lead, then kin.
    pub fn paragraphs(&self) -> impl Iterator<Item = &str> {
        self.lead.iter().chain(&self.kin).map(String::as_str)
    }
}

/// Writes the obituary of a dead function, or the status report of a living one.
///
/// ```no_run
/// use git_obit::chronicle::{build, Options};
/// use git_obit::history::Repository;
/// use git_obit::obituary::{write, Settings};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let chronicle = build(&Repository::open(".")?, &Options::default(), &mut |_| {})?;
/// if let Some(life) = chronicle.dead().last() {
///     let obituary = write(&chronicle, life, Settings::default());
///     println!("{}", obituary.title);
/// }
/// # Ok(())
/// # }
/// ```
#[must_use]
pub fn write(chronicle: &Chronicle, life: &Life, settings: Settings) -> Obituary {
    from_facts(Facts::gather(chronicle, life, settings))
}

/// Writes an obituary from facts that were gathered (or, in tests and examples, built by
/// hand): everything after fact-gathering is a pure function of `facts`.
#[must_use]
pub fn from_facts(facts: Facts) -> Obituary {
    let (status, draft) = if facts.is_dead() {
        (Status::Deceased, prose::deceased(&facts))
    } else {
        (Status::Living, prose::living(&facts))
    };
    Obituary {
        status,
        banner: draft.banner,
        title: title(&facts),
        subtitle: subtitle(&facts),
        location: facts.path.clone(),
        lifetime: lifetime(&facts),
        lead: draft.lead,
        ledger: ledger(&facts),
        kin: draft.kin,
        valediction: draft.valediction,
        epigram: draft.epigram,
        facts,
    }
}

/// Writes the obituary for the life with the given id.
///
/// # Panics
///
/// Like slice indexing, if `id` does not belong to `chronicle`.
#[must_use]
pub fn write_for(chronicle: &Chronicle, id: LifeId, settings: Settings) -> Obituary {
    write(chronicle, chronicle.life(id), settings)
}

fn title(facts: &Facts) -> String {
    match facts.keyword {
        Some(keyword) => format!("{keyword} {}", facts.display_name()),
        None => facts.display_name(),
    }
}

fn subtitle(facts: &Facts) -> String {
    format!("{} · {}", facts.path, lifetime(facts))
}

fn lifetime(facts: &Facts) -> String {
    let born = facts.birth.moment.iso_date();
    let born = match facts.origin {
        Origin::Born => born,
        Origin::Inherited => format!("before {born}"),
    };
    match &facts.burial {
        Some(burial) => format!("{born} – {}", burial.commit.moment.iso_date()),
        None => format!("born {born}"),
    }
}

fn ledger(facts: &Facts) -> Vec<LedgerEntry> {
    match &facts.burial {
        Some(burial) => vec![
            LedgerEntry {
                label: "Cause of death",
                value: burial.cause.label().to_owned(),
            },
            LedgerEntry {
                label: "Laid to rest by",
                value: format!(
                    "{}, in commit {}",
                    burial.commit.person.as_str(),
                    burial.commit.short_id
                ),
            },
            LedgerEntry {
                label: "Last words",
                value: last_words(&burial.commit.headline),
            },
        ],
        None => vec![
            LedgerEntry {
                label: "Status",
                value: "Alive and well".to_owned(),
            },
            LedgerEntry {
                label: "Born",
                value: format!(
                    "{} to {}, in commit {}",
                    facts.birth.moment.iso_date(),
                    facts.birth.person.as_str(),
                    facts.birth.short_id
                ),
            },
            LedgerEntry {
                label: "Residence",
                value: facts.path.clone(),
            },
        ],
    }
}

fn last_words(headline: &str) -> String {
    let headline = headline.trim();
    if headline.is_empty() {
        return "(none recorded)".to_owned();
    }
    let mut words: String = headline.chars().take(MAX_LAST_WORDS_CHARS).collect();
    if headline.chars().count() > MAX_LAST_WORDS_CHARS {
        words.push('…');
    }
    format!("\"{words}\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_words_are_quoted_and_trimmed() {
        assert_eq!(
            last_words("  remove legacy path "),
            "\"remove legacy path\""
        );
    }

    #[test]
    fn long_last_words_are_cut_on_a_character_boundary() {
        let long = "ä".repeat(200);
        let words = last_words(&long);
        assert!(words.ends_with("…\""));
        assert_eq!(words.chars().count(), MAX_LAST_WORDS_CHARS + 3);
    }

    #[test]
    fn silence_is_reported_as_silence() {
        assert_eq!(last_words("   "), "(none recorded)");
    }
}
