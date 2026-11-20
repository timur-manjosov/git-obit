//! Choosing and assembling sentences.
//!
//! Each method here has one job: decide *whether* a sentence applies (from the facts),
//! *which* variant to use (from a seeded, per-slot random stream), and *how* to phrase it
//! (by filling placeholders). Nothing here computes a fact.

use crate::lifecycle::Origin;
use crate::obituary::calendar::{Moment, PartOfDay, SpecialDay};
use crate::obituary::cause::Cause;
use crate::obituary::facts::{Burial, Facts, Kinfolk, Relation, Relative, Visibility};
use crate::obituary::names::{Role, Smell};
use crate::obituary::picker::Slot;
use crate::obituary::text::capitalize;

use super::banks as bank;
use super::vars::Vars;

const DAYS_PER_YEAR: i64 = 365;
/// Younger than this (in days) counts as dying young.
const YOUNG_DAYS: i64 = 7;
/// Older than this (in days) counts as dying old.
const OLD_DAYS: i64 = 3 * DAYS_PER_YEAR;
/// From this many days on, a veteran remark is in order.
const VETERAN_DAYS: i64 = 8 * DAYS_PER_YEAR;
/// This many modifications make a "troubled" life.
const TROUBLED_MODIFICATIONS: u32 = 15;
/// This many peak lines make a big function; at most `TINY_LINES` make a tiny one.
const BIG_LINES: u32 = 150;
const TINY_LINES: u32 = 3;
/// From this many simultaneous deaths on, the commit is described as a clearing.
const CLEARING_COMPANIONS: u32 = 50;
/// Up to this many companions it is "good company", beyond it a mass casualty event.
const FEW_COMPANIONS: u32 = 4;
/// Commit-id fragments that make a funeral eerily appropriate.
const UNLUCKY_ID_FRAGMENTS: &[&str] = &["dead", "bad", "c0de", "beef"];

/// The sentences of an obituary, before layout.
#[derive(Debug)]
pub(in crate::obituary) struct Draft {
    pub(in crate::obituary) banner: String,
    /// Paragraphs above the ledger.
    pub(in crate::obituary) lead: Vec<String>,
    /// Paragraphs below the ledger.
    pub(in crate::obituary) kin: Vec<String>,
    pub(in crate::obituary) valediction: String,
    pub(in crate::obituary) epigram: Option<String>,
}

/// Writes the obituary of a dead function.
pub(in crate::obituary) fn deceased(facts: &Facts) -> Draft {
    let composer = Composer::new(facts);
    let opening = composer.opening_paragraph();
    let life = composer.life_paragraph();
    let family = composer.family_paragraph();
    Draft {
        banner: composer.banner(),
        lead: vec![opening, life],
        kin: family.into_iter().collect(),
        valediction: composer.valediction(),
        epigram: composer.epigram(),
    }
}

/// Writes the status report of a function that is still alive.
pub(in crate::obituary) fn living(facts: &Facts) -> Draft {
    let composer = Composer::new(facts);
    let opening = composer.portrait_opening();
    let life = composer.life_paragraph();
    Draft {
        banner: composer
            .slot("portrait banner")
            .pick(bank::PORTRAIT_BANNERS)
            .to_owned(),
        lead: vec![opening, life],
        kin: Vec::new(),
        valediction: composer
            .slot("portrait valediction")
            .pick(bank::PORTRAIT_VALEDICTIONS)
            .to_owned(),
        epigram: None,
    }
}

struct Composer<'a> {
    facts: &'a Facts,
    vars: Vars,
}

impl<'a> Composer<'a> {
    fn new(facts: &'a Facts) -> Self {
        Self {
            facts,
            vars: Vars::from_facts(facts),
        }
    }

    fn slot(&self, name: &str) -> Slot {
        self.facts.seed.slot(name)
    }

    fn banner(&self) -> String {
        let mut slot = self.slot("banner");
        // The classic is favoured; the rest keep it interesting.
        let chosen = if slot.chance(2, 5) {
            bank::BANNERS.first().copied().unwrap_or_default()
        } else {
            slot.pick(bank::BANNERS)
        };
        chosen.to_owned()
    }

    // --- the opening paragraph: the passing, the birth, the youth -----------------------

    fn opening_paragraph(&self) -> String {
        let passing = self.passing_sentence();
        let birth = self.birth_sentence();
        tidy(&format!("{passing} {birth}"))
    }

    fn portrait_opening(&self) -> String {
        let survived = self.survived_clause();
        let lead = self.slot("portrait lead").pick(bank::PORTRAIT_LEAD);
        let lead = self.vars.say_with(lead, &[("survived", survived)]);
        let birth = self.birth_sentence();
        tidy(&format!("{lead} {birth}"))
    }

    fn passing_sentence(&self) -> String {
        let Some(burial) = &self.facts.burial else {
            return String::new();
        };
        let when = self.when_phrase(burial.commit.moment);
        let extras = [
            ("died", self.died_phrase(burial).to_owned()),
            ("when_cap", capitalize(&when)),
            ("when", when),
            ("survived", self.survived_clause()),
        ];
        let frame = self.slot("passing").pick(bank::PASSING_FRAMES);
        self.vars.say_with(frame, &extras)
    }

    /// How it died: sometimes in terms of its age, its troubles or its cause, otherwise
    /// in one of the general phrasings.
    fn died_phrase(&self, burial: &Burial) -> &'static str {
        let facts = self.facts;
        let mut slot = self.slot("died");
        let mut specific: Vec<&'static [&'static str]> = Vec::new();
        if facts.age_days() < YOUNG_DAYS {
            specific.push(bank::DIED_YOUNG);
        }
        if facts.age_days() >= OLD_DAYS {
            specific.push(bank::DIED_OLD);
        }
        if facts.modifications >= TROUBLED_MODIFICATIONS {
            specific.push(bank::DIED_TROUBLED);
        }
        specific.extend(died_bank_for(burial.cause));
        match slot.pick_from(&specific) {
            Some(bank) if slot.chance(2, 3) => slot.pick(bank),
            _ => slot.pick(bank::DIED_ANY),
        }
    }

    fn when_phrase(&self, moment: Moment) -> String {
        let mut slot = self.slot("when");
        let template = match moment.special() {
            Some(day) if slot.chance(3, 4) => slot.pick(special_day_bank(day)),
            _ if moment.weekday_name() == "Friday" && slot.chance(1, 4) => {
                slot.pick(bank::WHEN_FRIDAY)
            }
            _ if moment.is_weekend() && slot.chance(1, 4) => slot.pick(bank::WHEN_WEEKEND),
            _ => slot.pick(part_of_day_bank(moment.part_of_day())),
        };
        self.vars
            .say_with(template, &[("weekday", moment.weekday_name().to_owned())])
    }

    fn survived_clause(&self) -> String {
        let facts = self.facts;
        let bank = if facts.commits_survived == 0 {
            bank::SURVIVED_NONE
        } else if facts.refactorings > 0 {
            bank::SURVIVED_WITH_REFACTORS
        } else {
            bank::SURVIVED_BASE
        };
        self.vars.say(self.slot("survived").pick(bank))
    }

    fn birth_sentence(&self) -> String {
        let facts = self.facts;
        let mut slot = self.slot("birth");
        let birth_bank = if facts.origin == Origin::Inherited {
            bank::BIRTH_INHERITED
        } else if facts.birth.is_merge {
            bank::BIRTH_MERGE
        } else if is_night(facts.birth.moment.part_of_day()) && slot.chance(1, 2) {
            bank::BIRTH_NIGHT
        } else {
            bank::BIRTH_BORN
        };
        let template = slot.pick(birth_bank);
        self.vars.say_with(template, &[("youth", self.youth())])
    }

    /// What it did for a living, as a verb phrase continuing "it …".
    fn youth(&self) -> String {
        let facts = self.facts;
        let traits = &facts.name_traits;
        let (youth_bank, extras): (&[&str], Vec<(&'static str, String)>) = match &traits.role {
            Role::EntryPoint => (bank::YOUTH_ENTRY_POINT, Vec::new()),
            Role::Test => (bank::YOUTH_TEST, Vec::new()),
            Role::Constructor => (bank::YOUTH_CONSTRUCTOR, Vec::new()),
            Role::Presenter => (bank::YOUTH_PRESENTER, Vec::new()),
            Role::Destructor => (bank::YOUTH_DESTRUCTOR, Vec::new()),
            Role::Cloner => (bank::YOUTH_CLONER, Vec::new()),
            Role::Predicate(_) => (
                bank::YOUTH_PREDICATE,
                vec![(
                    "question",
                    format!("{}?", capitalize(&traits.words.join(" "))),
                )],
            ),
            Role::Plain if facts.is_test => (bank::YOUTH_TEST, Vec::new()),
            Role::Plain => match &traits.doing {
                Some(doing) => (bank::YOUTH_DOING, vec![("doing", doing.clone())]),
                None => (bank::YOUTH_PLAIN, Vec::new()),
            },
        };
        let template = self.slot("youth").pick(youth_bank);
        self.vars.say_with(template, &extras)
    }

    // --- the life paragraph -------------------------------------------------------------

    fn life_paragraph(&self) -> String {
        let mut sentences = vec![self.edit_history()];
        sentences.extend(self.edit_addendum());
        sentences.extend(self.resurrection_sentence());
        sentences.extend(self.rename_sentence());
        sentences.extend(self.move_sentence());
        sentences.extend(self.fame_sentence());
        sentences.extend(self.size_sentence());
        sentences.extend(self.character_sentences());
        sentences.extend(self.verdict());
        tidy(&sentences.join(" "))
    }

    fn edit_history(&self) -> String {
        let bank = match self.facts.modifications {
            0 if self.facts.age_days() < YOUNG_DAYS => bank::LIFE_NEVER_EDITED_YOUNG,
            0 => bank::LIFE_NEVER_EDITED,
            1 => bank::LIFE_EDITED_ONCE,
            2..=5 => bank::LIFE_EDITED_FEW,
            6..=14 => bank::LIFE_EDITED_SOME,
            15..=39 => bank::LIFE_EDITED_MANY,
            _ => bank::LIFE_EDITED_ENDLESSLY,
        };
        self.vars.say(self.slot("edits").pick(bank))
    }

    /// One remark about *what kind* of edits they were, if any kind stands out.
    fn edit_addendum(&self) -> Option<String> {
        let facts = self.facts;
        let mut slot = self.slot("edit kinds");
        let mut kinds: Vec<&'static [&'static str]> = Vec::new();
        if facts.refactorings > 0 {
            kinds.push(bank::LIFE_REFACTORED);
        }
        if facts.fixes > 0 {
            kinds.push(bank::LIFE_FIXED);
        }
        if facts.optimizations > 0 {
            kinds.push(bank::LIFE_OPTIMIZED);
        }
        let chosen = *slot.pick_from(&kinds)?;
        slot.chance(2, 3).then(|| self.vars.say(slot.pick(chosen)))
    }

    fn resurrection_sentence(&self) -> Option<String> {
        let bank = match self.facts.resurrections {
            0 => return None,
            1 => bank::LIFE_RESURRECTED,
            _ => bank::LIFE_RESURRECTED_OFTEN,
        };
        Some(self.vars.say(self.slot("resurrection").pick(bank)))
    }

    fn rename_sentence(&self) -> Option<String> {
        if self.facts.former_names.is_empty() {
            return None;
        }
        Some(self.vars.say(self.slot("rename").pick(bank::LIFE_RENAMED)))
    }

    fn move_sentence(&self) -> Option<String> {
        if self.facts.former_paths.is_empty() {
            return None;
        }
        let mut slot = self.slot("move");
        slot.chance(2, 3)
            .then(|| self.vars.say(slot.pick(bank::LIFE_MOVED)))
    }

    fn fame_sentence(&self) -> Option<String> {
        self.facts.fame.as_ref()?;
        Some(self.vars.say(self.slot("fame").pick(bank::LIFE_FAMOUS)))
    }

    fn size_sentence(&self) -> Option<String> {
        let facts = self.facts;
        let mut slot = self.slot("size");
        let (size_bank, odds) = if facts.peak_lines >= BIG_LINES {
            (bank::LIFE_BIG, (1, 2))
        } else if facts.peak_lines <= TINY_LINES {
            (bank::LIFE_TINY, (1, 3))
        } else {
            return None;
        };
        slot.chance(odds.0, odds.1)
            .then(|| self.vars.say(slot.pick(size_bank)))
    }

    /// Remarks about its name, role, visibility and the calendar: the surprises. Rare ones
    /// (round ages, ominous commit ids) are always told, up to two; one common remark is
    /// added if there is room.
    fn character_sentences(&self) -> Vec<String> {
        const MOST_REMARKS: usize = 2;
        let mut slot = self.slot("character");
        let say = |remark: &[&'static str], slot: &mut Slot| self.vars.say(slot.pick(remark));

        let mut remarks: Vec<String> = self
            .rare_remarks()
            .into_iter()
            .map(|bank| say(bank, &mut slot))
            .collect();
        remarks.truncate(MOST_REMARKS);
        let common = self.common_remarks();
        if remarks.len() < MOST_REMARKS
            && let Some(bank) = slot.pick_from(&common)
        {
            remarks.push(say(bank, &mut slot));
        }
        remarks
    }

    fn rare_remarks(&self) -> Vec<&'static [&'static str]> {
        let facts = self.facts;
        let days = facts.age_days();
        let mut remarks: Vec<&'static [&'static str]> = Vec::new();
        if days >= DAYS_PER_YEAR && days % DAYS_PER_YEAR == 0 {
            remarks.push(bank::EGG_BIRTHDAY);
        }
        match days {
            42 => remarks.push(bank::EGG_FORTY_TWO),
            404 => remarks.push(bank::EGG_FOUR_OH_FOUR),
            _ => {}
        }
        if let Some(burial) = &facts.burial {
            let id = &burial.commit.short_id;
            if UNLUCKY_ID_FRAGMENTS
                .iter()
                .any(|fragment| id.contains(fragment))
            {
                remarks.push(bank::EGG_UNLUCKY_COMMIT);
            }
            if burial.companions >= CLEARING_COMPANIONS {
                remarks.push(bank::EGG_CLEARING);
            }
        }
        remarks
    }

    fn common_remarks(&self) -> Vec<&'static [&'static str]> {
        let facts = self.facts;
        let days = facts.age_days();
        let mut remarks: Vec<&'static [&'static str]> = Vec::new();

        match &facts.name_traits.role {
            Role::EntryPoint => remarks.push(bank::QUIP_MAIN),
            Role::Destructor => remarks.push(bank::QUIP_DROP),
            Role::Test => remarks.push(bank::QUIP_TEST),
            _ if facts.is_test => remarks.push(bank::QUIP_TEST),
            _ => {}
        }
        if facts.has_smell(Smell::Legacy) && days < 90 {
            remarks.push(bank::QUIP_LEGACY_YOUNG);
        }
        if facts.has_smell(Smell::Legacy) && days >= DAYS_PER_YEAR {
            remarks.push(bank::QUIP_LEGACY_OLD);
        }
        if facts.has_smell(Smell::Temporary) && days >= DAYS_PER_YEAR {
            remarks.push(bank::QUIP_TEMPORARY_STAYED);
        }
        if facts.has_smell(Smell::Temporary) && days <= 30 {
            remarks.push(bank::QUIP_TEMPORARY_BRIEF);
        }
        if facts.has_smell(Smell::Versioned) && days >= 2 * DAYS_PER_YEAR {
            remarks.push(bank::QUIP_VERSIONED_LONG);
        }
        if facts.has_smell(Smell::Placeholder) {
            remarks.push(bank::QUIP_PLACEHOLDER);
        }
        if facts.has_smell(Smell::Helper) {
            remarks.push(bank::QUIP_HELPER);
        }
        if facts
            .signature
            .split_whitespace()
            .any(|word| word == "unsafe")
        {
            remarks.push(bank::QUIP_UNSAFE);
        }
        match facts.visibility {
            Visibility::Private => remarks.push(bank::QUIP_PRIVATE),
            Visibility::Public => remarks.push(bank::QUIP_PUBLIC),
            Visibility::Unknown => {}
        }
        if days < 1 && facts.is_dead() {
            remarks.push(bank::EGG_FIRST_DAY);
        }
        if days >= VETERAN_DAYS {
            remarks.push(bank::EGG_VETERAN);
        }
        if let Some(burial) = &facts.burial {
            let moment = &burial.commit.moment;
            if moment.weekday_name() == "Friday" {
                remarks.push(bank::EGG_FRIDAY);
            }
            if moment.part_of_day() == PartOfDay::SmallHours {
                remarks.push(bank::EGG_NIGHT_OWL);
            }
        }
        remarks
    }

    /// The coroner's ruling, most of the time.
    fn verdict(&self) -> Option<String> {
        let burial = self.facts.burial.as_ref()?;
        let mut slot = self.slot("verdict");
        slot.chance(4, 5)
            .then(|| self.vars.say(slot.pick(verdict_bank(burial.cause))))
    }

    // --- after the ledger -----------------------------------------------------------------

    fn family_paragraph(&self) -> Option<String> {
        let mut sentences: Vec<String> = Vec::new();
        sentences.extend(self.circumstances_sentence());
        sentences.extend(self.survivors_sentence());
        sentences.extend(self.predeceased_sentence());
        (!sentences.is_empty()).then(|| sentences.join(" "))
    }

    /// Who else died with it, or whether its whole home came down.
    fn circumstances_sentence(&self) -> Option<String> {
        let burial = self.facts.burial.as_ref()?;
        let mut slot = self.slot("circumstances");
        let circumstance_bank = if burial.file_deleted {
            bank::FAMILY_DEMOLITION
        } else if burial.companions > FEW_COMPANIONS {
            bank::FAMILY_COMPANIONS_MANY
        } else if burial.companions > 0 {
            bank::FAMILY_COMPANIONS_FEW
        } else {
            return None;
        };
        Some(self.vars.say(slot.pick(circumstance_bank)))
    }

    fn survivors_sentence(&self) -> Option<String> {
        let burial = self.facts.burial.as_ref()?;
        if burial.file_deleted {
            return None; // The demolition sentence already said it.
        }
        let kin = &self.facts.survivors;
        let mut slot = self.slot("survivors");
        let relative = kin.featured.first();
        let (survivor_bank, extras) = match (kin.total, relative) {
            (0, _) => (bank::FAMILY_LAST_OF_LINE, Vec::new()),
            (1, Some(relative)) => (
                bank::FAMILY_SURVIVED_BY_ONE,
                relative_vars(relative, &mut slot),
            ),
            (_, Some(relative)) => (bank::FAMILY_SURVIVED_BY, relative_vars(relative, &mut slot)),
            (_, None) => return None,
        };
        Some(self.vars.say_with(slot.pick(survivor_bank), &extras))
    }

    fn predeceased_sentence(&self) -> Option<String> {
        let kin: &Kinfolk = &self.facts.predeceased;
        let relative = kin.featured.first()?;
        let mut slot = self.slot("predeceased");
        let extras = vec![("pre_relative", format!("{}()", simple_name(&relative.name)))];
        let predeceased_bank = if kin.total == 1 {
            bank::FAMILY_PREDECEASED_BY_ONE
        } else {
            bank::FAMILY_PREDECEASED
        };
        Some(self.vars.say_with(slot.pick(predeceased_bank), &extras))
    }

    fn valediction(&self) -> String {
        let facts = self.facts;
        let mut slot = self.slot("valediction");
        let specific = facts.burial.as_ref().and_then(|burial| {
            if facts.name_traits.role == Role::EntryPoint {
                Some(bank::VALEDICTION_ENTRY_POINT)
            } else if facts.is_test {
                Some(bank::VALEDICTION_TEST)
            } else {
                valediction_bank_for(burial.cause)
            }
        });
        let chosen = match specific {
            Some(specific) if slot.chance(1, 2) => slot.pick(specific),
            _ => slot.pick(bank::VALEDICTIONS),
        };
        self.vars.say(chosen)
    }

    fn epigram(&self) -> Option<String> {
        let mut slot = self.slot("epigram");
        slot.chance(1, 12)
            .then(|| slot.pick(bank::EPIGRAMS).to_owned())
    }
}

/// `relative` (`parse_config_v2()`) and `relation` (`younger brother`).
fn relative_vars(relative: &Relative, slot: &mut Slot) -> Vec<(&'static str, String)> {
    let sibling = match relation_word_index(slot) {
        0 => "brother",
        1 => "sister",
        _ => "sibling",
    };
    let relation = match relative.relation {
        Relation::Older => format!("older {sibling}"),
        Relation::Younger => format!("younger {sibling}"),
        Relation::Twin => "twin".to_owned(),
    };
    vec![
        ("relative", format!("{}()", simple_name(&relative.name))),
        ("relation", relation),
    ]
}

/// The last segment of a qualified name: relatives live in the same file, so their scope
/// adds length but not information (`DefaultTypeAdaptersTest.testX` becomes `testX`).
fn simple_name(qualified: &str) -> &str {
    qualified.rsplit([':', '.']).next().unwrap_or(qualified)
}

/// Which of "brother", "sister" and "sibling" to use: 2 in 5 each way, 1 in 5 neutral.
fn relation_word_index(slot: &mut Slot) -> usize {
    match slot.below(5) {
        0 | 1 => 0,
        2 | 3 => 1,
        _ => 2,
    }
}

/// Typographic clean-up after templates have been spliced together: a sentence that ends
/// in a quoted question would otherwise end in `?".`.
fn tidy(text: &str) -> String {
    text.replace("?\".", "?\"")
        .replace("!\".", "!\"")
        .replace(" ,", ",")
}

fn is_night(part: PartOfDay) -> bool {
    matches!(part, PartOfDay::SmallHours | PartOfDay::LateNight)
}

fn part_of_day_bank(part: PartOfDay) -> &'static [&'static str] {
    match part {
        PartOfDay::SmallHours => bank::WHEN_SMALL_HOURS,
        PartOfDay::EarlyMorning => bank::WHEN_EARLY_MORNING,
        PartOfDay::Morning => bank::WHEN_MORNING,
        PartOfDay::Lunchtime => bank::WHEN_LUNCHTIME,
        PartOfDay::Afternoon => bank::WHEN_AFTERNOON,
        PartOfDay::LateAfternoon => bank::WHEN_LATE_AFTERNOON,
        PartOfDay::Evening => bank::WHEN_EVENING,
        PartOfDay::LateNight => bank::WHEN_LATE_NIGHT,
    }
}

fn special_day_bank(day: SpecialDay) -> &'static [&'static str] {
    match day {
        SpecialDay::NewYearsDay => bank::SPECIAL_NEW_YEARS_DAY,
        SpecialDay::ValentinesDay => bank::SPECIAL_VALENTINES_DAY,
        SpecialDay::PiDay => bank::SPECIAL_PI_DAY,
        SpecialDay::AprilFools => bank::SPECIAL_APRIL_FOOLS,
        SpecialDay::StarWarsDay => bank::SPECIAL_STAR_WARS_DAY,
        SpecialDay::TowelDay => bank::SPECIAL_TOWEL_DAY,
        SpecialDay::ProgrammersDay => bank::SPECIAL_PROGRAMMERS_DAY,
        SpecialDay::Halloween => bank::SPECIAL_HALLOWEEN,
        SpecialDay::ChristmasEve => bank::SPECIAL_CHRISTMAS_EVE,
        SpecialDay::ChristmasDay => bank::SPECIAL_CHRISTMAS_DAY,
        SpecialDay::NewYearsEve => bank::SPECIAL_NEW_YEARS_EVE,
        SpecialDay::LeapDay => bank::SPECIAL_LEAP_DAY,
        SpecialDay::FridayThe13th => bank::SPECIAL_FRIDAY_THE_13TH,
    }
}

fn died_bank_for(cause: Cause) -> Option<&'static [&'static str]> {
    match cause {
        Cause::Wip => Some(bank::DIED_WIP),
        Cause::Revert => Some(bank::DIED_REVERT),
        Cause::DeadCode => Some(bank::DIED_DEADCODE),
        Cause::Fix => Some(bank::DIED_FIX),
        Cause::Perf => Some(bank::DIED_PERF),
        Cause::Refactoring => Some(bank::DIED_REFACTORING),
        Cause::Demolition => Some(bank::DIED_DEMOLITION),
        Cause::MassExtinction => Some(bank::DIED_EXTINCTION),
        _ => None,
    }
}

fn verdict_bank(cause: Cause) -> &'static [&'static str] {
    match cause {
        Cause::Revert => bank::VERDICT_REVERT,
        Cause::Wip => bank::VERDICT_WIP,
        Cause::DeadCode => bank::VERDICT_DEAD_CODE,
        Cause::Security => bank::VERDICT_SECURITY,
        Cause::Perf => bank::VERDICT_PERF,
        Cause::Refactoring => bank::VERDICT_REFACTORING,
        Cause::Fix => bank::VERDICT_FIX,
        Cause::Rewrite => bank::VERDICT_REWRITE,
        Cause::Migration => bank::VERDICT_MIGRATION,
        Cause::Deprecation => bank::VERDICT_DEPRECATION,
        Cause::Cleanup => bank::VERDICT_CLEANUP,
        Cause::Rename => bank::VERDICT_RENAME,
        Cause::Formatting => bank::VERDICT_FORMATTING,
        Cause::Removal => bank::VERDICT_REMOVAL,
        Cause::Merge => bank::VERDICT_MERGE,
        Cause::Feature => bank::VERDICT_FEATURE,
        Cause::Docs => bank::VERDICT_DOCS,
        Cause::Tests => bank::VERDICT_TESTS,
        Cause::Chore => bank::VERDICT_CHORE,
        Cause::Demolition => bank::VERDICT_DEMOLITION,
        Cause::MassExtinction => bank::VERDICT_EXTINCTION,
        Cause::Unknown => bank::VERDICT_UNKNOWN,
    }
}

fn valediction_bank_for(cause: Cause) -> Option<&'static [&'static str]> {
    match cause {
        Cause::DeadCode => Some(bank::VALEDICTION_DEAD_CODE),
        Cause::Revert => Some(bank::VALEDICTION_REVERT),
        Cause::Wip => Some(bank::VALEDICTION_WIP),
        Cause::Perf => Some(bank::VALEDICTION_PERF),
        Cause::Fix => Some(bank::VALEDICTION_FIX),
        Cause::Refactoring => Some(bank::VALEDICTION_REFACTORING),
        _ => None,
    }
}
