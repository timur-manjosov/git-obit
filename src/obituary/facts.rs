//! Everything an obituary may say, gathered in one place.
//!
//! Prose never computes anything; it only phrases what is in [`Facts`]. That separation is
//! what keeps the jokes honest: a sentence can only claim what the data supports.

use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;

use crate::chronicle::Chronicle;
use crate::extract::Language;
use crate::history::CommitInfo;
use crate::lifecycle::{CommitIdx, EventKind, Kin, Life, LifeId, Origin};

use super::calendar::Moment;
use super::cause::Cause;
use super::names::{NameTraits, Role, Smell, analyze, similarity};
use super::picker::Seed;
use super::redact::Redactor;

/// What to call an author who prefers not to be named.
pub const ANONYMOUS_AUTHOR: &str = "a developer";

/// Qualified names longer than this are shortened to their simple name in prose.
const MAX_QUALIFIED_NAME_IN_PROSE: usize = 40;

/// How many relatives an obituary may name.
const MAX_FEATURED_RELATIVES: usize = 2;

/// Options that change what an obituary reveals.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    /// Replace every author name with "a developer".
    pub anonymous: bool,
}

/// A person as shown to readers: a name, or "a developer" when anonymized.
///
/// E-mail addresses never get this far.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct Person(String);

impl Person {
    pub(super) fn of(commit: &CommitInfo, settings: Settings) -> Self {
        if settings.anonymous || commit.author.name.trim().is_empty() {
            Self(ANONYMOUS_AUTHOR.to_owned())
        } else {
            Self(commit.author.name.trim().to_owned())
        }
    }

    /// The name to print.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The name as it reads at the start of a sentence. A real name stays exactly as the
    /// person wrote it (`dependabot[bot]`, `timur-manjosov`); only the anonymous
    /// placeholder, which is ordinary prose, gets a capital letter.
    #[must_use]
    pub fn at_sentence_start(&self) -> String {
        if self.0 == ANONYMOUS_AUTHOR {
            let mut chars = self.0.chars();
            chars
                .next()
                .map(|first| first.to_uppercase().chain(chars).collect())
                .unwrap_or_default()
        } else {
            self.0.clone()
        }
    }
}

/// A commit, as far as prose is concerned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitFacts {
    /// Full hexadecimal id.
    pub id: String,
    /// Abbreviated id.
    pub short_id: String,
    /// The author.
    pub person: Person,
    /// The line that best summarizes the commit.
    pub headline: String,
    /// When it happened, in the author's time.
    pub moment: Moment,
    /// Whether it is a merge commit.
    pub is_merge: bool,
}

impl CommitFacts {
    /// `redactor` is `Some` exactly when anonymizing: it takes people out of the headline.
    fn of(commit: &CommitInfo, settings: Settings, redactor: Option<&Redactor>) -> Self {
        Self {
            id: commit.id.to_hex(),
            short_id: commit.id.short(),
            person: Person::of(commit, settings),
            headline: redactor.map_or_else(
                || commit.headline().to_owned(),
                |redactor| redactor.headline(commit.headline()),
            ),
            moment: Moment::from_commit_time(commit.time),
            is_merge: commit.is_merge(),
        }
    }
}

/// How a relative stands to the function by birth.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Relation {
    /// Born before it.
    Older,
    /// Born after it.
    Younger,
    /// Born in the same commit.
    Twin,
}

/// A named relative.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Relative {
    /// Qualified name.
    pub name: String,
    /// Older, younger or twin.
    pub relation: Relation,
}

/// Relatives in the same file: an exact count and the ones worth naming.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Kinfolk {
    /// How many there are.
    pub total: u32,
    /// Up to two of them, those whose names look most like the function's.
    pub featured: Vec<Relative>,
}

/// Whether the function was part of the public face of its file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Visibility {
    /// Visible to others.
    Public,
    /// Kept to itself.
    Private,
    /// Cannot tell.
    Unknown,
}

/// A mention of an issue or pull request in a commit that modified the function.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fame {
    /// `#88`.
    pub reference: String,
    /// The year of the commit.
    pub year: i16,
    /// The commit that mentioned it.
    pub short_id: String,
}

/// The circumstances of a death.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Burial {
    /// The commit that killed the function.
    pub commit: CommitFacts,
    /// Why, as far as the message tells.
    pub cause: Cause,
    /// How many other functions died in the same commit.
    pub companions: u32,
    /// Whether the whole file was deleted.
    pub file_deleted: bool,
}

/// All facts about one function's life.
#[derive(Clone, Debug)]
pub struct Facts {
    /// Identity within the chronicle.
    pub life: LifeId,
    /// Source language.
    pub language: Language,
    /// Simple name.
    pub name: String,
    /// Qualified name.
    pub qualified_name: String,
    /// Path of the file it lived in at the end.
    pub path: String,
    /// Declaration text.
    pub signature: String,
    /// `fn`, `def`, `func`, if the language has one.
    pub keyword: Option<&'static str>,
    /// Public or private.
    pub visibility: Visibility,
    /// Whether it looks like a test.
    pub is_test: bool,
    /// What its name says.
    pub name_traits: NameTraits,
    /// Whether its birth is known.
    pub origin: Origin,
    /// The commit that gave birth to it.
    pub birth: CommitFacts,
    /// The death, if it has died.
    pub burial: Option<Burial>,
    /// Seconds spent alive, over all incarnations.
    pub seconds_alive: i64,
    /// Commits lived through, over all incarnations.
    pub commits_survived: u32,
    /// How often it was edited.
    pub modifications: u32,
    /// Of which refactorings.
    pub refactorings: u32,
    /// Of which bug fixes.
    pub fixes: u32,
    /// Of which optimizations.
    pub optimizations: u32,
    /// Earlier qualified names, oldest first.
    pub former_names: Vec<String>,
    /// Earlier paths, oldest first.
    pub former_paths: Vec<String>,
    /// How often it came back from the dead.
    pub resurrections: u32,
    /// The year of its first death, if it ever came back.
    pub first_death_year: Option<i16>,
    /// Days between the last death and the last resurrection.
    pub days_in_the_beyond: Option<i64>,
    /// The most lines it ever spanned.
    pub peak_lines: u32,
    /// How many lines it spanned at the end.
    pub final_lines: u32,
    /// An issue or pull request it appeared in.
    pub fame: Option<Fame>,
    /// Relatives alive in its file at its death (or now).
    pub survivors: Kinfolk,
    /// Relatives that died in its file before it.
    pub predeceased: Kinfolk,
    /// The source of all random choices.
    pub seed: Seed,
}

impl Facts {
    /// Whether the function has died.
    #[must_use]
    pub fn is_dead(&self) -> bool {
        self.burial.is_some()
    }

    /// The age in whole days.
    #[must_use]
    pub fn age_days(&self) -> i64 {
        super::calendar::whole_days(self.seconds_alive)
    }

    /// The name with parentheses, as in a title: `Config::parse()`.
    #[must_use]
    pub fn display_name(&self) -> String {
        format!("{}()", self.qualified_name)
    }

    /// The name as it reads in a sentence: qualified if that is short enough to read aloud,
    /// otherwise just the simple name, so a sentence never starts with a 70-character
    /// identifier that the line wrapper has to break.
    #[must_use]
    pub fn prose_name(&self) -> String {
        if self.qualified_name.chars().count() <= MAX_QUALIFIED_NAME_IN_PROSE {
            self.display_name()
        } else {
            format!("{}()", self.name)
        }
    }

    /// Whether its name carries the given trait.
    #[must_use]
    pub fn has_smell(&self, smell: Smell) -> bool {
        self.name_traits.smells.contains(&smell)
    }

    /// Gathers the facts about `life` from the chronicle.
    #[must_use]
    pub fn gather(chronicle: &Chronicle, life: &Life, settings: Settings) -> Self {
        let head = chronicle.head().unwrap_or_else(|| CommitIdx::new(0));
        let redactor = settings
            .anonymous
            .then(|| Redactor::new(chronicle.author_names()));
        let birth = CommitFacts::of(
            chronicle.commit(life.born_at()),
            settings,
            redactor.as_ref(),
        );
        let burial = life.death().map(|(commit, death)| {
            Burial::of(
                chronicle,
                commit,
                (death.companions, death.file_deleted),
                settings,
                redactor.as_ref(),
            )
        });

        let (survivors, predeceased) = life.death().map_or_else(
            || (Kinfolk::default(), Kinfolk::default()),
            |(_, death)| {
                (
                    Kinfolk::from_kin(chronicle, life, &death.survivors),
                    Kinfolk::from_kin(chronicle, life, &death.predeceased),
                )
            },
        );

        let tally = tally_modifications(chronicle, life);
        let name_traits = analyze(&life.last_seen.name);
        let seed = Seed::from_parts([
            life.last_seen.qualified_name.as_str(),
            &life.last_seen.body_hash.to_string(),
            &birth.id,
            burial.as_ref().map_or("", |b| b.commit.id.as_str()),
        ]);

        Self {
            life: life.id,
            language: life.language,
            name: life.last_seen.name.clone(),
            qualified_name: life.last_seen.qualified_name.clone(),
            path: life.last_seen.path.clone(),
            signature: life.last_seen.signature.clone(),
            keyword: life.language.definition_keyword(),
            visibility: visibility(
                life.language,
                &life.last_seen.name,
                &life.last_seen.signature,
                &life.last_seen.qualified_name,
            ),
            is_test: is_test(
                &name_traits,
                &life.last_seen.path,
                &life.last_seen.qualified_name,
            ),
            name_traits,
            origin: life.origin(),
            birth,
            burial,
            seconds_alive: chronicle.seconds_alive(life),
            commits_survived: life.commits_survived(head),
            modifications: life.modifications(),
            refactorings: tally.refactorings,
            fixes: tally.fixes,
            optimizations: tally.optimizations,
            former_names: former_names(life),
            former_paths: former_paths(life),
            resurrections: life.resurrections(),
            first_death_year: first_death_year(chronicle, life),
            days_in_the_beyond: days_in_the_beyond(chronicle, life),
            peak_lines: life.peak_lines,
            final_lines: life.last_seen.lines.len(),
            fame: tally.fame,
            survivors,
            predeceased,
            seed,
        }
    }
}

impl Burial {
    fn of(
        chronicle: &Chronicle,
        commit: CommitIdx,
        (companions, file_deleted): (u32, bool),
        settings: Settings,
        redactor: Option<&Redactor>,
    ) -> Self {
        let info = chronicle.commit(commit);
        let facts = CommitFacts::of(info, settings, redactor);
        Self {
            // The cause is read from what the commit really says, before any redaction.
            cause: Cause::classify_death(info.headline(), companions, file_deleted),
            commit: facts,
            companions,
            file_deleted,
        }
    }
}

impl Kinfolk {
    /// Picks the relatives whose names look most like `life`'s own.
    fn from_kin(chronicle: &Chronicle, life: &Life, kin: &Kin) -> Self {
        let own_words = &analyze(&life.last_seen.name).words;
        let mut candidates: Vec<(f64, usize, &Life)> = kin
            .sample
            .iter()
            .enumerate()
            // A namesake (an earlier or later function with the very same name) is not
            // family, and would otherwise always win on name similarity.
            .filter(|&(_, &id)| {
                chronicle.life(id).last_seen.qualified_name != life.last_seen.qualified_name
            })
            .map(|(rank, &id)| {
                let relative = chronicle.life(id);
                let score = similarity(own_words, &analyze(&relative.last_seen.name).words);
                (score, rank, relative)
            })
            .collect();
        // Most similar first; among equals the one nearest in the file, then by identity.
        candidates.sort_by(|a, b| {
            b.0.total_cmp(&a.0)
                .then(a.1.cmp(&b.1))
                .then(a.2.id.cmp(&b.2.id))
        });
        let featured = candidates
            .into_iter()
            .take(MAX_FEATURED_RELATIVES)
            .map(|(_, _, relative)| Relative {
                name: relative.last_seen.qualified_name.clone(),
                relation: relation(life.born_at(), relative.born_at()),
            })
            .collect();
        Self {
            total: kin.total,
            featured,
        }
    }
}

fn relation(own_birth: CommitIdx, relative_birth: CommitIdx) -> Relation {
    match relative_birth.cmp(&own_birth) {
        std::cmp::Ordering::Less => Relation::Older,
        std::cmp::Ordering::Greater => Relation::Younger,
        std::cmp::Ordering::Equal => Relation::Twin,
    }
}

/// Counts what kind of commits modified the function, and finds its brush with fame.
struct ModificationTally {
    refactorings: u32,
    fixes: u32,
    optimizations: u32,
    fame: Option<Fame>,
}

static REFERENCE: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"#(\d{1,7})\b").ok());
static FIXING: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?i)\b(fix(es|ed)?|close[sd]?|resolve[sd]?|issue|bug)\b").ok());

fn tally_modifications(chronicle: &Chronicle, life: &Life) -> ModificationTally {
    let mut tally = ModificationTally {
        refactorings: 0,
        fixes: 0,
        optimizations: 0,
        fame: None,
    };
    let mut fallback_fame: Option<Fame> = None;
    for event in life
        .events
        .iter()
        .filter(|event| matches!(event.kind, EventKind::Modification))
    {
        let commit = chronicle.commit(event.commit);
        match Cause::classify(commit.headline()) {
            Cause::Refactoring => tally.refactorings += 1,
            Cause::Fix => tally.fixes += 1,
            Cause::Perf => tally.optimizations += 1,
            _ => {}
        }
        if tally.fame.is_some() {
            continue;
        }
        let Some(reference) = find_reference(&commit.message) else {
            continue;
        };
        let fame = Fame {
            reference,
            year: Moment::from_commit_time(commit.time).year(),
            short_id: commit.id.short(),
        };
        if FIXING
            .as_ref()
            .is_some_and(|fixing| fixing.is_match(&commit.message))
        {
            tally.fame = Some(fame);
        } else if fallback_fame.is_none() {
            fallback_fame = Some(fame);
        }
    }
    tally.fame = tally.fame.or(fallback_fame);
    tally
}

fn find_reference(message: &str) -> Option<String> {
    let captures = REFERENCE.as_ref()?.captures(message)?;
    Some(format!("#{}", captures.get(1)?.as_str()))
}

fn former_names(life: &Life) -> Vec<String> {
    life.events
        .iter()
        .filter_map(|event| match &event.kind {
            EventKind::Reincarnation { former_name } => Some(former_name.clone()),
            _ => None,
        })
        .collect()
}

fn former_paths(life: &Life) -> Vec<String> {
    life.events
        .iter()
        .filter_map(|event| match &event.kind {
            EventKind::Emigration { former_path } => Some(former_path.clone()),
            _ => None,
        })
        .collect()
}

fn first_death_year(chronicle: &Chronicle, life: &Life) -> Option<i16> {
    if life.resurrections() == 0 {
        return None;
    }
    let first_death = life
        .events
        .iter()
        .find(|event| matches!(event.kind, EventKind::Death(_)))?;
    Some(Moment::from_commit_time(chronicle.commit(first_death.commit).time).year())
}

/// Days spent dead between the most recent death and the resurrection that followed it.
fn days_in_the_beyond(chronicle: &Chronicle, life: &Life) -> Option<i64> {
    let mut last_death: Option<CommitIdx> = None;
    let mut gap = None;
    for event in &life.events {
        match event.kind {
            EventKind::Death(_) => last_death = Some(event.commit),
            EventKind::Resurrection { .. } => {
                if let Some(death) = last_death {
                    let seconds = chronicle.commit(event.commit).time.seconds
                        - chronicle.commit(death).time.seconds;
                    gap = Some(super::calendar::whole_days(seconds));
                }
            }
            _ => {}
        }
    }
    gap
}

fn visibility(language: Language, name: &str, signature: &str, qualified_name: &str) -> Visibility {
    let has_word = |word: &str| {
        signature
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .any(|w| w == word)
    };
    match language {
        // Methods of trait implementations carry no `pub` but are part of the public face.
        Language::Rust if qualified_name.starts_with('<') => Visibility::Unknown,
        Language::Rust if has_word("pub") => Visibility::Public,
        Language::Rust => Visibility::Private,
        Language::Java => {
            if has_word("private") {
                Visibility::Private
            } else if has_word("public") {
                Visibility::Public
            } else {
                Visibility::Unknown
            }
        }
        Language::Python => {
            let is_dunder = name.starts_with("__") && name.ends_with("__");
            if !is_dunder && name.starts_with('_') {
                Visibility::Private
            } else {
                Visibility::Public
            }
        }
        Language::Go => {
            if name.chars().next().is_some_and(char::is_uppercase) {
                Visibility::Public
            } else {
                Visibility::Private
            }
        }
        Language::JavaScript | Language::TypeScript | Language::Tsx => {
            if name.starts_with('#') || has_word("private") || has_word("protected") {
                Visibility::Private
            } else if has_word("public") {
                Visibility::Public
            } else {
                Visibility::Unknown
            }
        }
    }
}

fn is_test(traits: &NameTraits, path: &str, qualified_name: &str) -> bool {
    let in_test_directory = path
        .split('/')
        .any(|segment| matches!(segment, "tests" | "test" | "__tests__" | "spec" | "specs"));
    let file_name = path.rsplit('/').next().unwrap_or(path);
    let test_file = file_name.starts_with("test_")
        || file_name.ends_with("_test.go")
        || file_name.ends_with("_test.py")
        || file_name.ends_with("Test.java")
        || file_name.ends_with("Tests.java")
        || (matches!(
            Language::from_path(file_name),
            Some(Language::JavaScript | Language::TypeScript | Language::Tsx)
        ) && (file_name.contains(".test.") || file_name.contains(".spec.")));
    let in_test_module = qualified_name
        .split("::")
        .any(|segment| matches!(segment, "tests" | "test"));
    traits.role == Role::Test || in_test_directory || test_file || in_test_module
}
