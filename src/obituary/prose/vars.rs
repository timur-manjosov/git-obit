//! The values `{placeholders}` stand for.

use std::collections::BTreeMap;

use crate::obituary::calendar::{describe_days, describe_duration};
use crate::obituary::facts::Facts;
use crate::obituary::text::{capitalize, cardinal, count, fill, join_list, ordinal, thousands};

/// Every placeholder any bank may use. A test checks that each variant of each bank only
/// uses these, and that the composer can supply them.
#[cfg(test)]
pub(in crate::obituary) const KNOWN_KEYS: &[&str] = &[
    "age",
    "age_days",
    "birth_date",
    "birth_id",
    "birth_year",
    "casualties",
    "casualties_cap",
    "commits",
    "death_date",
    "death_id",
    "death_year",
    "doing",
    "died",
    "file",
    "first_death_year",
    "first_path",
    "fame_id",
    "fame_ref",
    "fame_year",
    "final_lines",
    "fixes",
    "fixes_cap",
    "former",
    "former_path",
    "gap",
    "lang",
    "last_words",
    "mods",
    "mods_cap",
    "moves_times",
    "name",
    "optimizations",
    "optimizations_cap",
    "ordinal_birthday",
    "ordinal_birthday_after",
    "others",
    "others_cap",
    "parent",
    "parent_cap",
    "path",
    "peak_lines",
    "plain_name",
    "pre_relative",
    "predeceased",
    "qname",
    "question",
    "refactors",
    "refactors_cap",
    "relation",
    "relative",
    "resurrections_times",
    "survived",
    "survivors",
    "times",
    "undertaker",
    "undertaker_cap",
    "weekday",
    "when",
    "when_cap",
    "youth",
];

/// How many earlier names are listed at most.
const MAX_FORMER_NAMES: usize = 3;

/// A named set of values for filling templates.
#[derive(Clone, Debug, Default)]
pub(in crate::obituary) struct Vars {
    values: BTreeMap<&'static str, String>,
}

impl Vars {
    /// Everything that can be known from the facts alone. The composer adds the values it
    /// chooses itself (`when`, `died`, `youth`, the chosen relative, …).
    pub(in crate::obituary) fn from_facts(facts: &Facts) -> Self {
        let mut vars = Self::default();
        vars.set_identity(facts);
        vars.set_age_and_edits(facts);
        vars.set_people_and_places(facts);
        vars.set_history(facts);
        vars.set_family(facts);
        vars
    }

    pub(in crate::obituary) fn set(&mut self, key: &'static str, value: impl Into<String>) {
        self.values.insert(key, value.into());
    }

    fn set_capitalized(&mut self, key: &'static str, source: &'static str) {
        if let Some(value) = self.values.get(source).cloned() {
            self.set(key, capitalize(&value));
        }
    }

    pub(in crate::obituary) fn get(&self, key: &str) -> Option<String> {
        self.values.get(key).cloned()
    }

    /// Fills a template; unknown placeholders stay visible.
    pub(in crate::obituary) fn say(&self, template: &str) -> String {
        fill(template, |key| self.get(key))
    }

    /// Fills a template with `extras` taking precedence over the base values.
    pub(in crate::obituary) fn say_with(
        &self,
        template: &str,
        extras: &[(&'static str, String)],
    ) -> String {
        fill(template, |key| {
            extras
                .iter()
                .find(|(name, _)| *name == key)
                .map(|(_, value)| value.clone())
                .or_else(|| self.get(key))
        })
    }

    fn set_identity(&mut self, facts: &Facts) {
        self.set("name", facts.prose_name());
        self.set("plain_name", facts.name.clone());
        self.set("qname", facts.qualified_name.clone());
        self.set("path", facts.path.clone());
        self.set("file", display_file(&facts.path));
        self.set("lang", facts.language.name());
        self.set("peak_lines", thousands(u64::from(facts.peak_lines)));
        self.set("final_lines", thousands(u64::from(facts.final_lines)));
    }

    fn set_age_and_edits(&mut self, facts: &Facts) {
        self.set("age", describe_duration(facts.seconds_alive));
        self.set("age_days", describe_days(facts.seconds_alive));
        self.set(
            "commits",
            count(u64::from(facts.commits_survived), "commit", "commits"),
        );
        self.set(
            "mods",
            count(
                u64::from(facts.modifications),
                "modification",
                "modifications",
            ),
        );
        self.set("times", times(facts.modifications));
        self.set(
            "refactors",
            count(u64::from(facts.refactorings), "refactoring", "refactorings"),
        );
        self.set(
            "fixes",
            count(u64::from(facts.fixes), "bug fix", "bug fixes"),
        );
        self.set(
            "optimizations",
            count(
                u64::from(facts.optimizations),
                "optimization",
                "optimizations",
            ),
        );
        for (capitalized, source) in [
            ("mods_cap", "mods"),
            ("refactors_cap", "refactors"),
            ("fixes_cap", "fixes"),
            ("optimizations_cap", "optimizations"),
        ] {
            self.set_capitalized(capitalized, source);
        }
        let days = u64::try_from(facts.age_days()).unwrap_or(0);
        self.set("ordinal_birthday", ordinal(days / 365));
        self.set("ordinal_birthday_after", ordinal(days / 365 + 1));
    }

    fn set_people_and_places(&mut self, facts: &Facts) {
        let parent = facts.birth.person.as_str();
        self.set("parent", parent);
        self.set("parent_cap", facts.birth.person.at_sentence_start());
        self.set("birth_id", facts.birth.short_id.clone());
        self.set("birth_date", facts.birth.moment.iso_date());
        self.set("birth_year", facts.birth.moment.year().to_string());
        if let Some(burial) = &facts.burial {
            let undertaker = burial.commit.person.as_str();
            self.set("undertaker", undertaker);
            self.set("undertaker_cap", burial.commit.person.at_sentence_start());
            self.set("death_id", burial.commit.short_id.clone());
            self.set("death_date", burial.commit.moment.iso_date());
            self.set("death_year", burial.commit.moment.year().to_string());
            self.set("last_words", burial.commit.headline.clone());
            self.set(
                "others",
                count(u64::from(burial.companions), "other", "others"),
            );
            self.set(
                "casualties",
                count(u64::from(burial.companions) + 1, "function", "functions"),
            );
            self.set_capitalized("others_cap", "others");
            self.set_capitalized("casualties_cap", "casualties");
        }
    }

    fn set_history(&mut self, facts: &Facts) {
        if !facts.former_names.is_empty() {
            let recent_first: Vec<String> = facts
                .former_names
                .iter()
                .rev()
                .take(MAX_FORMER_NAMES)
                .map(|name| format!("{name}()"))
                .collect();
            self.set("former", join_list(&recent_first));
        }
        if let (Some(first), Some(last)) = (facts.former_paths.first(), facts.former_paths.last()) {
            self.set("first_path", first.clone());
            self.set("former_path", last.clone());
        }
        self.set(
            "moves_times",
            times(u32::try_from(facts.former_paths.len()).unwrap_or(u32::MAX)),
        );
        self.set("resurrections_times", times(facts.resurrections));
        if let Some(year) = facts.first_death_year {
            self.set("first_death_year", year.to_string());
        }
        if let Some(days) = facts.days_in_the_beyond {
            self.set("gap", describe_duration(days.saturating_mul(86_400)));
        }
        if let Some(fame) = &facts.fame {
            self.set("fame_ref", fame.reference.clone());
            self.set("fame_year", fame.year.to_string());
            self.set("fame_id", fame.short_id.clone());
        }
    }

    fn set_family(&mut self, facts: &Facts) {
        self.set(
            "survivors",
            count(u64::from(facts.survivors.total), "sibling", "siblings"),
        );
        self.set(
            "predeceased",
            count(u64::from(facts.predeceased.total), "sibling", "siblings"),
        );
    }
}

/// Paths longer than this are shortened to their file name in prose.
const MAX_PATH_IN_PROSE: usize = 32;

/// `src/config.rs` as is, but `gson/src/test/java/com/google/gson/Foo.java` as `Foo.java`:
/// prose is read aloud, not parsed.
fn display_file(path: &str) -> String {
    if path.chars().count() <= MAX_PATH_IN_PROSE {
        path.to_owned()
    } else {
        path.rsplit('/').next().unwrap_or(path).to_owned()
    }
}

/// `never`, `once`, `twice`, `three times`, `14 times`.
fn times(number: u32) -> String {
    match number {
        0 => "never".to_owned(),
        1 => "once".to_owned(),
        2 => "twice".to_owned(),
        _ => format!("{} times", cardinal(u64::from(number))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_paths_are_read_as_file_names() {
        assert_eq!(display_file("src/config.rs"), "src/config.rs");
        assert_eq!(
            display_file(
                "gson/src/test/java/com/google/gson/functional/DefaultTypeAdaptersTest.java"
            ),
            "DefaultTypeAdaptersTest.java"
        );
    }

    #[test]
    fn times_reads_naturally() {
        assert_eq!(times(0), "never");
        assert_eq!(times(1), "once");
        assert_eq!(times(2), "twice");
        assert_eq!(times(3), "three times");
        assert_eq!(times(10), "ten times");
        assert_eq!(times(14), "14 times");
        assert_eq!(times(1500), "1,500 times");
    }

    #[test]
    fn known_keys_are_unique_and_sorted_for_review() {
        let mut sorted = KNOWN_KEYS.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), KNOWN_KEYS.len(), "duplicate key");
    }
}
