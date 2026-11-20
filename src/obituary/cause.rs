//! Cause of death: what the commit message that killed a function says it was doing.
//!
//! Classification is an ordered table of rules; the first rule with a matching pattern
//! wins. Order encodes specificity: a revert is a revert whatever else the message says, and
//! "remove unused import" is about dead code even though it also says "remove". To teach it
//! a new cause, add a [`Cause`] variant, a row in [`RULES`] and a case in the tests below
//! (see `CONTRIBUTING.md`).

use std::sync::LazyLock;

use regex::RegexSet;
use serde::Serialize;

/// Deaths in a single commit from which a death counts as part of a mass extinction.
pub const MASS_EXTINCTION_THRESHOLD: u32 = 20;

/// Why a function died, as far as its death commit lets us tell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Cause {
    /// The commit reverted something.
    Revert,
    /// Work in progress, temporary or fixup commit.
    Wip,
    /// The code was unused.
    DeadCode,
    /// A security fix.
    Security,
    /// An optimization.
    Perf,
    /// A refactoring.
    Refactoring,
    /// A bug fix.
    Fix,
    /// A rewrite or replacement.
    Rewrite,
    /// A migration or upgrade.
    Migration,
    /// A deprecation or end of life.
    Deprecation,
    /// General cleanup.
    Cleanup,
    /// A rename or move the tracker did not recognize as one.
    Rename,
    /// Formatting or linting.
    Formatting,
    /// A plain removal.
    Removal,
    /// A merge commit.
    Merge,
    /// A new feature crowded it out.
    Feature,
    /// A documentation change.
    Docs,
    /// A test change.
    Tests,
    /// Build, CI or release housekeeping.
    Chore,
    /// The message says nothing, but the whole file was deleted.
    Demolition,
    /// The message says nothing, but dozens of functions died with it.
    MassExtinction,
    /// The message says nothing useful.
    Unknown,
}

impl Cause {
    /// The line printed after "Cause of death:".
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Revert => "Unborn by revert",
            Self::Wip => "Tragic workplace accident",
            Self::DeadCode => "Died of loneliness, never called",
            Self::Security => "Eliminated for security reasons",
            Self::Perf => "Replaced by a faster model",
            Self::Refactoring => "Refactoring (natural causes)",
            Self::Fix => "Fell in the line of duty",
            Self::Rewrite => "Overwritten by its successor",
            Self::Migration => "Left behind in a migration",
            Self::Deprecation => "Forced into retirement",
            Self::Cleanup => "Spring cleaning",
            Self::Rename => "Lost in a rename",
            Self::Formatting => "Collateral damage of a formatting run",
            Self::Removal => "Deliberate removal, no questions asked",
            Self::Merge => "Casualty of a merge",
            Self::Feature => "Crowded out by a new feature",
            Self::Docs => "Documentation-related incident",
            Self::Tests => "Sacrificed to the test suite",
            Self::Chore => "Occupational hazard (chores)",
            Self::Demolition => "Demolished along with its home",
            Self::MassExtinction => "Extinction event",
            Self::Unknown => "Undisclosed circumstances",
        }
    }

    /// One short word for a headstone (at most eleven characters).
    #[must_use]
    pub fn epitaph(self) -> &'static str {
        match self {
            Self::Revert => "Reverted",
            Self::Wip => "WIP",
            Self::DeadCode => "Unused",
            Self::Security => "Unsafe",
            Self::Perf => "Outpaced",
            Self::Refactoring => "Refactored",
            Self::Fix => "Fixed",
            Self::Rewrite => "Rewritten",
            Self::Migration => "Migrated",
            Self::Deprecation => "Retired",
            Self::Cleanup => "Swept away",
            Self::Rename => "Renamed?",
            Self::Formatting => "Reformatted",
            Self::Removal => "Removed",
            Self::Merge => "Merged",
            Self::Feature => "Displaced",
            Self::Docs => "Documented",
            Self::Tests => "Tested",
            Self::Chore => "Chored",
            Self::Demolition => "Demolished",
            Self::MassExtinction => "Extinct",
            Self::Unknown => "Unknown",
        }
    }

    /// Classifies a commit headline.
    ///
    /// ```
    /// use git_obit::obituary::Cause;
    ///
    /// assert_eq!(Cause::classify("refactor: split config module"), Cause::Refactoring);
    /// assert_eq!(Cause::classify("remove unused helper"), Cause::DeadCode);
    /// assert_eq!(Cause::classify("Revert \"add feature\""), Cause::Revert);
    /// assert_eq!(Cause::classify("asdf"), Cause::Unknown);
    /// ```
    #[must_use]
    pub fn classify(headline: &str) -> Self {
        CLASSIFIER.classify(headline)
    }

    /// Classifies a death: the headline first, and if it says nothing, the circumstances
    /// (a deleted file, many simultaneous deaths).
    #[must_use]
    pub fn classify_death(headline: &str, companions: u32, file_deleted: bool) -> Self {
        match Self::classify(headline) {
            Self::Unknown if file_deleted => Self::Demolition,
            Self::Unknown if companions >= MASS_EXTINCTION_THRESHOLD => Self::MassExtinction,
            cause => cause,
        }
    }
}

struct Rule {
    cause: Cause,
    patterns: &'static [&'static str],
}

/// The rules, most specific first. Patterns are matched case-insensitively against the
/// commit's headline.
const RULES: &[Rule] = &[
    Rule {
        cause: Cause::Revert,
        patterns: &[
            r"^revert\b",
            r"\breverts?\b",
            r"\breverted\b",
            r"\bthis reverts commit\b",
            r"\broll(ed|ing)?[ -]?back\b",
            r"\bback(ed)?[ -]?out\b",
            r"\bundo(es|ne|ing)?\b",
        ],
    },
    Rule {
        cause: Cause::Wip,
        patterns: &[
            r"\bwip\b",
            r"^tmp\b",
            r"\btmp\b",
            r"\btemp(orary)?\b",
            r"^(fixup|squash)!",
            r"\bwork in progress\b",
            r"\bcheckpoint\b",
            r"\bstash\b",
        ],
    },
    Rule {
        cause: Cause::DeadCode,
        patterns: &[
            r"\bdead[- ]code\b",
            r"\bunused\b",
            r"\bunreferenced\b",
            r"\bno longer (used|needed|called|required|referenced)\b",
            r"\bnot (used|needed|called|referenced) anymore\b",
            r"\bnever (used|called|referenced)\b",
            r"\bnobody (uses|calls|needs)\b",
            r"\borphan(ed)?\b",
            r"\bunreachable\b",
            r"\bdead\b",
        ],
    },
    Rule {
        cause: Cause::Security,
        patterns: &[r"\bsecurity\b", r"\bcve-\d", r"\bvulnerab", r"\bexploit"],
    },
    Rule {
        cause: Cause::Perf,
        patterns: &[
            r"^perf(\(.*\))?!?:",
            r"\bperf(ormance)?\b",
            r"\boptimi[sz]",
            r"\bfaster\b",
            r"\bspeed[- ]?up\b",
            r"\bfast path\b",
        ],
    },
    // The author's own classification, in Conventional Commits style.
    Rule {
        cause: Cause::Refactoring,
        patterns: &[r"^refactor(\(.*\))?!?:"],
    },
    Rule {
        cause: Cause::Fix,
        patterns: &[r"^fix(\(.*\))?!?:"],
    },
    Rule {
        cause: Cause::Feature,
        patterns: &[r"^feat(ure)?(\(.*\))?!?:"],
    },
    Rule {
        cause: Cause::Docs,
        patterns: &[r"^docs?(\(.*\))?!?:"],
    },
    Rule {
        cause: Cause::Tests,
        patterns: &[r"^tests?(\(.*\))?!?:"],
    },
    Rule {
        cause: Cause::Chore,
        patterns: &[r"^(chore|build|ci|release)(\(.*\))?!?:"],
    },
    Rule {
        cause: Cause::Formatting,
        patterns: &[r"^style(\(.*\))?!?:"],
    },
    // Keywords, for everyone who does not write Conventional Commits.
    Rule {
        cause: Cause::Refactoring,
        patterns: &[
            r"\brefactor",
            r"\brestructur",
            r"\breorgani[sz]",
            r"\bsimplif",
            r"\bconsolidat",
            r"\bdeduplicat",
            r"\bextract(ed|ing)?\b",
            r"\binline[sd]?\b",
        ],
    },
    Rule {
        cause: Cause::Rewrite,
        patterns: &[
            r"\brewrit(e|es|ten|ing)\b",
            r"\bredesign",
            r"\boverhaul",
            r"\bre-?implement",
            r"\bfrom scratch\b",
            r"\breplac(e|es|ed|ing)\b",
        ],
    },
    Rule {
        cause: Cause::Migration,
        patterns: &[
            r"\bmigrat",
            r"\bport(ed|ing)? (to|from)\b",
            r"\bswitch(ed|ing)? (to|over)\b",
            r"\bupgrad",
            r"\bconvert(ed|ing)? to\b",
        ],
    },
    Rule {
        cause: Cause::Deprecation,
        patterns: &[
            r"\bdeprecat",
            r"\bobsolete\b",
            r"\blegacy\b",
            r"\bdrop(ped|ping)? support\b",
            r"\bend[- ]of[- ]life\b",
            r"\bsunset",
            r"\bretire",
        ],
    },
    Rule {
        cause: Cause::Cleanup,
        patterns: &[
            r"\bclean[- ]?(ing )?up\b",
            r"\bcleanup\b",
            r"\btidy",
            r"\bhousekeeping\b",
            r"\bspring[- ]clean",
            r"\bprune",
            r"\bpurge",
        ],
    },
    Rule {
        cause: Cause::Fix,
        patterns: &[
            r"\bfix(es|ed|ing)?\b",
            r"\bbug\b",
            r"\bhotfix\b",
            r"\bpatch(es|ed|ing)?\b",
            r"\bregression\b",
            r"\bcrash",
            r"\brepair",
        ],
    },
    Rule {
        cause: Cause::Rename,
        patterns: &[r"\brename", r"\brelocat", r"\bmov(e|ed|es|ing)\b"],
    },
    Rule {
        cause: Cause::Formatting,
        patterns: &[
            r"\bformat(ting|ted)?\b",
            r"\blint",
            r"\bwhitespace\b",
            r"\brustfmt\b",
            r"\bgofmt\b",
            r"\bprettier\b",
        ],
    },
    Rule {
        cause: Cause::Removal,
        patterns: &[
            r"\bremov(e|es|ed|ing)\b",
            r"\bdelet(e|es|ed|ing)\b",
            r"\bdrop(s|ped|ping)?\b",
            r"\bget(ting)? rid of\b",
            r"\bkill(s|ed|ing)?\b",
            r"\bgone\b",
        ],
    },
    Rule {
        cause: Cause::Merge,
        patterns: &[r"^merge\b", r"\bmerge[ds]?\b"],
    },
    Rule {
        cause: Cause::Feature,
        patterns: &[
            r"\bfeat(ure)?\b",
            r"\badd(s|ed|ing)?\b",
            r"\bimplement",
            r"\bintroduc",
            r"\bsupport",
        ],
    },
    Rule {
        cause: Cause::Docs,
        patterns: &[r"\bdocs?\b", r"\breadme\b", r"\btypo", r"\bcomments?\b"],
    },
    Rule {
        cause: Cause::Tests,
        patterns: &[r"\btests?\b", r"\bspecs?\b", r"\bcoverage\b"],
    },
    Rule {
        cause: Cause::Chore,
        patterns: &[
            r"\bchore\b",
            r"\bci\b",
            r"\bbuild\b",
            r"\brelease\b",
            r"\bbump\b",
            r"\bdependenc",
        ],
    },
];

/// All patterns compiled into one automaton, remembering which cause each belongs to.
struct Classifier {
    set: RegexSet,
    causes: Vec<Cause>,
}

static CLASSIFIER: LazyLock<Classifier> = LazyLock::new(Classifier::build);

impl Classifier {
    fn build() -> Self {
        let mut patterns = Vec::new();
        let mut causes = Vec::new();
        for rule in RULES {
            for pattern in rule.patterns {
                patterns.push(format!("(?i){pattern}"));
                causes.push(rule.cause);
            }
        }
        // A broken pattern must not take the program down; a test compiles every pattern
        // individually, so this can only trigger in a broken build.
        let set = RegexSet::new(&patterns).unwrap_or_else(|_| RegexSet::empty());
        Self { set, causes }
    }

    fn classify(&self, headline: &str) -> Cause {
        self.set
            .matches(headline)
            .iter()
            .min()
            .and_then(|first| self.causes.get(first).copied())
            .unwrap_or(Cause::Unknown)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pattern_compiles() {
        for rule in RULES {
            for pattern in rule.patterns {
                regex::Regex::new(&format!("(?i){pattern}"))
                    .unwrap_or_else(|error| panic!("{pattern}: {error}"));
            }
        }
        assert!(
            CLASSIFIER.set.len() > 50,
            "the automaton must actually be built"
        );
    }

    #[test]
    fn the_examples_from_the_brief() {
        let cases = [
            ("refactor: clean up config loading", Cause::Refactoring),
            ("remove dead code", Cause::DeadCode),
            ("remove unused imports", Cause::DeadCode),
            ("fix: crash on empty input", Cause::Fix),
            ("Revert \"add yaml support\"", Cause::Revert),
            ("perf: avoid allocating in the hot loop", Cause::Perf),
            ("optimize parser", Cause::Perf),
            ("wip", Cause::Wip),
            ("tmp commit", Cause::Wip),
            ("asdf", Cause::Unknown),
            ("", Cause::Unknown),
        ];
        for (message, expected) in cases {
            assert_eq!(Cause::classify(message), expected, "{message:?}");
        }
    }

    #[test]
    fn specific_causes_beat_general_ones() {
        // "refactor:" is the author's classification, but "unused" is the real story.
        assert_eq!(
            Cause::classify("refactor: remove unused code"),
            Cause::DeadCode
        );
        // A revert is a revert even if it mentions a fix.
        assert_eq!(Cause::classify("Revert \"fix: the thing\""), Cause::Revert);
        // The prefix wins over keywords further down the table.
        assert_eq!(Cause::classify("fix: remove the helper"), Cause::Fix);
        assert_eq!(
            Cause::classify("refactor: replace helper"),
            Cause::Refactoring
        );
    }

    #[test]
    fn keyword_rules_work_without_conventional_commits() {
        let cases = [
            ("Rewrite the tokenizer", Cause::Rewrite),
            ("Migrate to the new API", Cause::Migration),
            ("Deprecate and remove the old shim", Cause::Deprecation),
            ("Clean up leftovers", Cause::Cleanup),
            ("Fixes #123", Cause::Fix),
            ("Rename Foo to Bar", Cause::Rename),
            ("Run rustfmt on everything", Cause::Formatting),
            ("Delete the helper", Cause::Removal),
            ("Merge branch 'main' into feature", Cause::Merge),
            ("Add support for TOML", Cause::Feature),
            ("Fix typo in README", Cause::Fix),
            ("Update README", Cause::Docs),
            ("Add tests for parser", Cause::Feature),
            ("Bump version to 1.2", Cause::Chore),
            ("Security: sanitize paths", Cause::Security),
            ("Simplify the lexer", Cause::Refactoring),
        ];
        for (message, expected) in cases {
            assert_eq!(Cause::classify(message), expected, "{message:?}");
        }
    }

    #[test]
    fn matching_is_case_insensitive_and_respects_word_boundaries() {
        assert_eq!(Cause::classify("REFACTOR: shuffle"), Cause::Refactoring);
        assert_eq!(Cause::classify("Unfixable"), Cause::Unknown);
        assert_eq!(Cause::classify("Prefix handling"), Cause::Unknown);
        assert_eq!(Cause::classify("Undone"), Cause::Revert);
    }

    #[test]
    fn context_decides_when_the_message_does_not() {
        assert_eq!(Cause::classify_death("asdf", 0, true), Cause::Demolition);
        assert_eq!(
            Cause::classify_death("asdf", 25, false),
            Cause::MassExtinction
        );
        assert_eq!(Cause::classify_death("asdf", 3, false), Cause::Unknown);
        // A stated cause is never overridden by context.
        assert_eq!(Cause::classify_death("fix: it", 99, true), Cause::Fix);
    }

    #[test]
    fn every_cause_has_a_distinct_label() {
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
        let labels: std::collections::BTreeSet<_> = causes.iter().map(|c| c.label()).collect();
        assert_eq!(labels.len(), causes.len());
    }

    #[test]
    fn epitaphs_fit_on_a_headstone() {
        let all = [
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
        for cause in all {
            assert!(cause.epitaph().chars().count() <= 11, "{cause:?}");
        }
    }

    #[test]
    fn the_labels_from_the_brief_are_verbatim() {
        assert_eq!(Cause::Refactoring.label(), "Refactoring (natural causes)");
        assert_eq!(Cause::DeadCode.label(), "Died of loneliness, never called");
        assert_eq!(Cause::Fix.label(), "Fell in the line of duty");
        assert_eq!(Cause::Revert.label(), "Unborn by revert");
        assert_eq!(Cause::Perf.label(), "Replaced by a faster model");
        assert_eq!(Cause::Wip.label(), "Tragic workplace accident");
        assert_eq!(Cause::Unknown.label(), "Undisclosed circumstances");
    }
}
