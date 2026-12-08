use std::collections::BTreeMap;

use serde::Serialize;

use crate::chronicle::Chronicle;
use crate::history::Horizon;
use crate::lifecycle::{CommitIdx, EventKind, Life};
use crate::obituary::{ANONYMOUS_AUTHOR, Moment, Redactor, Seed, Settings};

use super::{LifeCard, Window};

/// A record category.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Title {
    /// The oldest function still alive.
    Elder,
    /// The shortest life on record.
    Mayfly,
    /// The function that rose from the dead most often.
    Lazarus,
    /// The most edited function that is still alive.
    Survivor,
    /// The person who buried the most functions.
    SerialUndertaker,
    /// The function that moved between files most often.
    Nomad,
    /// The function with the most names.
    Chameleon,
    /// The single commit that killed the most functions.
    GreatExtinction,
}

impl Title {
    /// The heading in a printed hall of fame.
    #[must_use]
    pub fn heading(self) -> &'static str {
        match self {
            Self::Elder => "The Elder",
            Self::Mayfly => "The Mayfly",
            Self::Lazarus => "Lazarus",
            Self::Survivor => "The Survivor",
            Self::SerialUndertaker => "Serial Undertaker",
            Self::Nomad => "The Nomad",
            Self::Chameleon => "The Chameleon",
            Self::GreatExtinction => "The Great Extinction",
        }
    }

    /// What the record is for, in a few words.
    #[must_use]
    pub fn criterion(self) -> &'static str {
        match self {
            Self::Elder => "oldest function still alive",
            Self::Mayfly => "shortest life on record",
            Self::Lazarus => "most often risen from the dead",
            Self::Survivor => "most edited function still alive",
            Self::SerialUndertaker => "most functions laid to rest",
            Self::Nomad => "most moves between files",
            Self::Chameleon => "most names",
            Self::GreatExtinction => "deadliest single commit",
        }
    }
}

/// Who holds a record.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Holder {
    /// A function.
    Function {
        /// Its card.
        card: LifeCard,
        /// The record itself: "4,203 days", "5 resurrections", …
        measure: String,
    },
    /// A person.
    Person {
        /// Their name, or "a developer" when anonymized.
        name: String,
        /// How many functions they buried.
        burials: u32,
    },
    /// A commit.
    Commit {
        /// Abbreviated id.
        short_id: String,
        /// Its headline.
        headline: String,
        /// Its author.
        author: String,
        /// Its date.
        date: String,
        /// How many functions died in it.
        casualties: u32,
    },
}

/// One record, its holder and a few kind words.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Honour {
    /// The category.
    pub title: Title,
    /// The record holder.
    pub holder: Holder,
    /// A tender sentence about them.
    pub citation: String,
}

/// All records.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct HallOfFame {
    /// The honours, in a fixed order; categories nobody qualifies for are left out.
    pub honours: Vec<Honour>,
    /// Whether the records begin in the middle of history (shallow or truncated), which
    /// makes ages lower bounds.
    pub history_is_partial: bool,
}

/// Computes the records. See the module documentation for how `window` applies.
#[must_use]
pub fn hall_of_fame(chronicle: &Chronicle, window: &Window, settings: Settings) -> HallOfFame {
    let honours = [
        elder(chronicle),
        mayfly(chronicle, window),
        lazarus(chronicle),
        survivor(chronicle),
        serial_undertaker(chronicle, window, settings),
        nomad(chronicle),
        chameleon(chronicle),
        great_extinction(chronicle, window, settings),
    ]
    .into_iter()
    .flatten()
    .collect();
    HallOfFame {
        honours,
        history_is_partial: chronicle.horizon() != Horizon::Root,
    }
}

fn function_honour(
    title: Title,
    chronicle: &Chronicle,
    life: &Life,
    measure: String,
    stat: &str,
    citations: &[&'static str],
) -> Honour {
    let card = LifeCard::of(chronicle, life);
    let seed = Seed::from_parts([title.heading(), &life.last_seen.qualified_name, &card.born]);
    let template = seed.slot("citation").pick(citations);
    let citation = template
        .replace("{name}", &format!("{}()", card.name))
        .replace("{stat}", stat)
        .replace("{born}", &card.born);
    Honour {
        title,
        holder: Holder::Function { card, measure },
        citation,
    }
}

fn plural(count: u32, singular: &str) -> String {
    if count == 1 {
        format!("1 {singular}")
    } else {
        format!(
            "{} {singular}s",
            crate::obituary::thousands(u64::from(count))
        )
    }
}

/// The living function with the highest `key` (at least `minimum`), earliest-born on ties.
fn best_living(chronicle: &Chronicle, minimum: i64, key: impl Fn(&Life) -> i64) -> Option<&Life> {
    chronicle
        .living()
        .filter(|life| key(life) >= minimum)
        .max_by_key(|life| (key(life), std::cmp::Reverse(life.id)))
}

fn elder(chronicle: &Chronicle) -> Option<Honour> {
    let life = best_living(chronicle, 0, |life| chronicle.seconds_alive(life))?;
    let age = LifeCard::of(chronicle, life).age;
    Some(function_honour(
        Title::Elder,
        chronicle,
        life,
        age.clone(),
        &age,
        &[
            "{name} has been at its post for {stat} and shows no intention of retiring.",
            "Born {born}, {name} is the oldest resident and has outlived everyone who remembers why it was written.",
            "At {stat}, {name} is the senior citizen of this codebase; please offer it your seat.",
            "{name} has given {stat} of faithful service and has not once asked for a raise.",
        ],
    ))
}

fn mayfly(chronicle: &Chronicle, window: &Window) -> Option<Honour> {
    let life = chronicle
        .dead()
        .into_iter()
        .filter(|life| died_in(chronicle, life, window))
        .min_by_key(|life| {
            (
                chronicle.seconds_alive(life),
                life.commits_survived(chronicle.head().unwrap_or_else(|| CommitIdx::new(0))),
                life.id,
            )
        })?;
    let age = LifeCard::of(chronicle, life).age;
    Some(function_honour(
        Title::Mayfly,
        chronicle,
        life,
        age.clone(),
        &age,
        &[
            "{name} lived for {stat}: a full career, compressed.",
            "Here and gone within {stat}, {name} is the shortest-lived function on record, and a brilliant one.",
            "{name} burned briefly and brightly for {stat}.",
            "A life of {stat}: {name} proves that it is not the years that count.",
        ],
    ))
}

fn lazarus(chronicle: &Chronicle) -> Option<Honour> {
    let life = chronicle
        .lives()
        .iter()
        .filter(|life| life.resurrections() > 0)
        .max_by_key(|life| (life.resurrections(), std::cmp::Reverse(life.id)))?;
    let times = plural(life.resurrections(), "resurrection");
    Some(function_honour(
        Title::Lazarus,
        chronicle,
        life,
        times.clone(),
        &times,
        &[
            "{name} has risen from the dead, {stat} in all, and has never learned its lesson.",
            "Death does not take {name} seriously: {stat}, and counting.",
            "{name} is the reason this codebase keeps the graveyard gates unlocked ({stat}).",
            "With {stat}, {name} is the repository's most persistent resident.",
        ],
    ))
}

fn survivor(chronicle: &Chronicle) -> Option<Honour> {
    let life = best_living(chronicle, 1, |life| i64::from(life.modifications()))?;
    let edits = plural(life.modifications(), "modification");
    Some(function_honour(
        Title::Survivor,
        chronicle,
        life,
        edits.clone(),
        &edits,
        &[
            "{name} has endured {stat} and is still standing.",
            "{stat} later, {name} is still here: a survivor in the truest sense.",
            "Through {stat}, {name} has persevered, mostly out of stubbornness.",
            "{name}: {stat}, and no signs of giving up.",
        ],
    ))
}

fn nomad(chronicle: &Chronicle) -> Option<Honour> {
    let life = chronicle
        .lives()
        .iter()
        .filter(|life| life.moves() > 1)
        .max_by_key(|life| (life.moves(), std::cmp::Reverse(life.id)))?;
    let moves = plural(life.moves(), "move");
    Some(function_honour(
        Title::Nomad,
        chronicle,
        life,
        moves.clone(),
        &moves,
        &[
            "{name} has changed addresses {stat} and still has boxes unpacked.",
            "{stat}: {name} has never met a file it could not outgrow.",
            "A restless soul, {name} has relocated {stat} and shows no sign of settling.",
        ],
    ))
}

fn chameleon(chronicle: &Chronicle) -> Option<Honour> {
    let life = chronicle
        .lives()
        .iter()
        .filter(|life| life.renames() > 1)
        .max_by_key(|life| (life.renames(), std::cmp::Reverse(life.id)))?;
    let renames = plural(life.renames(), "rename");
    Some(function_honour(
        Title::Chameleon,
        chronicle,
        life,
        renames.clone(),
        &renames,
        &[
            "{name} has been renamed {stat} and answers to whatever you call it.",
            "{stat}: {name} is a function of many names and, the maintainers suspect, no fixed identity.",
            "{name} went through {stat} and still could not decide what it wanted to be called.",
        ],
    ))
}

fn died_in(chronicle: &Chronicle, life: &Life, window: &Window) -> bool {
    life.death().is_some_and(|(commit, _)| {
        window.contains(Moment::from_commit_time(chronicle.commit(commit).time))
    })
}

fn serial_undertaker(chronicle: &Chronicle, window: &Window, settings: Settings) -> Option<Honour> {
    // key → (display name, burials). BTreeMap: deterministic iteration.
    let mut burials: BTreeMap<String, (String, u32)> = BTreeMap::new();
    for event in chronicle.lives().iter().flat_map(|life| &life.events) {
        if !matches!(event.kind, EventKind::Death(_)) {
            continue;
        }
        let commit = chronicle.commit(event.commit);
        if !window.contains(Moment::from_commit_time(commit.time)) {
            continue;
        }
        let entry = burials
            .entry(commit.author.identity_key())
            .or_insert_with(|| (commit.author.name.clone(), 0));
        entry.1 += 1;
    }
    let (key, (name, count)) = burials
        .into_iter()
        .max_by(|a, b| a.1.1.cmp(&b.1.1).then_with(|| b.0.cmp(&a.0)))?;
    let name = if settings.anonymous || name.trim().is_empty() {
        ANONYMOUS_AUTHOR.to_owned()
    } else {
        name
    };
    let seed = Seed::from_parts([Title::SerialUndertaker.heading(), &key]);
    let funerals = plural(count, "function");
    // `{Name}` opens a sentence; `{name}` sits inside one ("A true professional: a developer…").
    let citation = seed
        .slot("citation")
        .pick(&[
            "{Name} has lovingly laid {stat} to rest: never rushed, always tidy.",
            "{Name} has buried {stat} personally, each with a short but sincere commit message.",
            "A true professional: {name} has presided over the funerals of {stat} and kept every one dignified.",
            "{Name} has seen {stat} out and not once forgotten the flowers.",
        ])
        .replace("{Name}", &sentence_start(&name))
        .replace("{name}", &name)
        .replace("{stat}", &funerals);
    Some(Honour {
        title: Title::SerialUndertaker,
        holder: Holder::Person {
            name,
            burials: count,
        },
        citation,
    })
}

fn great_extinction(chronicle: &Chronicle, window: &Window, settings: Settings) -> Option<Honour> {
    let mut deaths_per_commit: BTreeMap<CommitIdx, u32> = BTreeMap::new();
    for event in chronicle.lives().iter().flat_map(|life| &life.events) {
        if matches!(event.kind, EventKind::Death(_)) {
            *deaths_per_commit.entry(event.commit).or_insert(0) += 1;
        }
    }
    let (commit_index, casualties) = deaths_per_commit
        .into_iter()
        .filter(|(commit, _)| {
            window.contains(Moment::from_commit_time(chronicle.commit(*commit).time))
        })
        .filter(|(_, deaths)| *deaths > 1)
        .max_by_key(|&(commit, deaths)| (deaths, std::cmp::Reverse(commit)))?;
    let commit = chronicle.commit(commit_index);
    let author = if settings.anonymous || commit.author.name.trim().is_empty() {
        ANONYMOUS_AUTHOR.to_owned()
    } else {
        commit.author.name.clone()
    };
    let seed = Seed::from_parts([Title::GreatExtinction.heading(), &commit.id.to_hex()]);
    let citation = seed
        .slot("citation")
        .pick(&[
            "{stat} fell in a single commit; the repository has not been the same since.",
            "Historians refer to it simply as \"the incident\": {stat} in one commit.",
            "{stat}, gone in one commit; it was, in the end, a landscaping decision.",
        ])
        .replace("{stat}", &plural(casualties, "function"));
    Some(Honour {
        title: Title::GreatExtinction,
        holder: Holder::Commit {
            short_id: commit.id.short(),
            headline: if settings.anonymous {
                Redactor::new(chronicle.author_names()).headline(commit.headline())
            } else {
                commit.headline().to_owned()
            },
            author,
            date: Moment::from_commit_time(commit.time).iso_date(),
            casualties,
        },
        citation,
    })
}

/// A name at the start of a sentence: real names stay as written, the anonymous placeholder
/// ("a developer") gets its capital.
fn sentence_start(name: &str) -> String {
    if name == ANONYMOUS_AUTHOR {
        let mut chars = name.chars();
        chars
            .next()
            .map(|first| first.to_uppercase().chain(chars).collect())
            .unwrap_or_default()
    } else {
        name.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_anonymous_placeholder_is_capitalized() {
        assert_eq!(sentence_start("a developer"), "A developer");
        assert_eq!(sentence_start("dependabot[bot]"), "dependabot[bot]");
        assert_eq!(sentence_start("timur-manjosov"), "timur-manjosov");
        assert_eq!(sentence_start(""), "");
    }

    #[test]
    fn plurals_count_correctly() {
        assert_eq!(plural(1, "function"), "1 function");
        assert_eq!(plural(2, "function"), "2 functions");
        assert_eq!(plural(1_500, "function"), "1,500 functions");
    }
}
