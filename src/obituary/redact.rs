//! Taking people out of commit headlines, for `--anonymous`.
//!
//! Author fields are easy to hide; the trouble is the *text*. A GitHub merge subject says
//! `Merge pull request #7 from alice-smith/cleanup`, a pull from a fork says `Merge branch
//! 'bob/fix' of github.com:bob/project`, and people thank `@carol`. Everything that has a
//! recognizable structure is removed here:
//!
//! * the source of `Merge pull request #N from owner/branch` (owner *and* branch, because
//!   branches are routinely named after their author);
//! * the `of <url>` part of `Merge branch '…' of <url>`, and the namespace of branch names
//!   quoted in merge subjects (`'bob/fix'` → `'fix'`);
//! * `@mentions` and e-mail addresses anywhere;
//! * the display names of the repository's own authors, as whole words: case-insensitively
//!   for names of several words ("alice example"), exactly as written for one-word names
//!   ("Alex", "dependabot[bot]"), which keeps "further" intact for an author called
//!   "Further" but not "Further work…" at the start of a subject. Over-redaction is the
//!   price, and the safe direction.
//!
//! What it cannot see: a first name or nickname that is not an author's display name ("as
//! Al suggested"), names in languages without word boundaries, names hidden in issue
//! titles quoted elsewhere. `--anonymous` is a courtesy, not a guarantee.

use std::sync::LazyLock;

use regex::{Captures, Regex, RegexBuilder};

use super::facts::ANONYMOUS_AUTHOR;

/// What an `@mention` becomes.
const ANONYMOUS_MENTION: &str = "@someone";
/// What an e-mail address becomes.
const ANONYMOUS_EMAIL: &str = "<e-mail>";
/// Author names shorter than this are not searched for in text: two letters match too
/// much ordinary prose.
const MIN_NAME_CHARS: usize = 3;

fn regex(pattern: &str) -> Option<Regex> {
    Regex::new(pattern).ok()
}

static PULL_REQUEST: LazyLock<Option<Regex>> =
    LazyLock::new(|| regex(r#"(?i)\b(merge pull request #\d+) from [^\s"']+"#));
static MERGE_SUBJECT: LazyLock<Option<Regex>> =
    LazyLock::new(|| regex(r"(?i)^\s*(revert\s+\W*)?merge\b"));
static FROM_URL: LazyLock<Option<Regex>> =
    LazyLock::new(|| regex(r"(?i)\s+of\s+(?:[a-z+]+://|git@)?[^\s,']*[:/][^\s,']*"));
static QUOTED_BRANCH: LazyLock<Option<Regex>> =
    LazyLock::new(|| regex(r#"(['"])([^'"\s]*/)([^'"/\s]+)(['"])"#));
static EMAIL: LazyLock<Option<Regex>> =
    LazyLock::new(|| regex(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)+"));
// GitHub logins: letters, digits and single hyphens, up to 39 characters, optionally a team.
static MENTION: LazyLock<Option<Regex>> = LazyLock::new(|| {
    regex(r"(^|[^A-Za-z0-9_.`])@[A-Za-z0-9](?:[A-Za-z0-9-]{0,38})(?:/[A-Za-z0-9_.-]+)?")
});

/// Removes people from headlines; built once per report from the authors of a history.
#[derive(Debug)]
pub struct Redactor {
    /// Display names with a space in them, matched ignoring case.
    full_names: Option<Regex>,
    /// One-word names (logins, first names), matched as written.
    single_names: Option<Regex>,
}

impl Redactor {
    /// A redactor that also knows these author display names.
    #[must_use]
    pub fn new<'a>(author_names: impl IntoIterator<Item = &'a str>) -> Self {
        let mut names: Vec<&str> = author_names
            .into_iter()
            .map(str::trim)
            .filter(|name| name.chars().count() >= MIN_NAME_CHARS && *name != ANONYMOUS_AUTHOR)
            .collect();
        // Longest first, so "Alice Example" wins over "Alice".
        names.sort_by(|a, b| b.len().cmp(&a.len()).then(a.cmp(b)));
        names.dedup();
        let (full, single): (Vec<&str>, Vec<&str>) = names
            .into_iter()
            .partition(|name| name.contains(char::is_whitespace));
        Self {
            full_names: alternation(&full, true),
            single_names: alternation(&single, false),
        }
    }

    /// The headline with every recognizable person removed.
    ///
    /// ```
    /// use git_obit::obituary::Redactor;
    ///
    /// let redactor = Redactor::new(["Alice Example"]);
    /// assert_eq!(
    ///     redactor.headline("Merge pull request #7 from alice-smith/cleanup"),
    ///     "Merge pull request #7 from a developer"
    /// );
    /// assert_eq!(
    ///     redactor.headline("revert Alice Example's change, thanks @bob"),
    ///     "revert a developer's change, thanks @someone"
    /// );
    /// ```
    #[must_use]
    pub fn headline(&self, headline: &str) -> String {
        let mut text = headline.to_owned();
        if let Some(pull_request) = PULL_REQUEST.as_ref() {
            text = pull_request
                .replace_all(&text, |caps: &Captures<'_>| {
                    format!("{} from {ANONYMOUS_AUTHOR}", &caps[1])
                })
                .into_owned();
        }
        if MERGE_SUBJECT
            .as_ref()
            .is_some_and(|merge| merge.is_match(&text))
        {
            if let Some(from_url) = FROM_URL.as_ref() {
                text = from_url.replace_all(&text, "").into_owned();
            }
            if let Some(quoted) = QUOTED_BRANCH.as_ref() {
                text = quoted.replace_all(&text, "$1$3$4").into_owned();
            }
        }
        if let Some(email) = EMAIL.as_ref() {
            text = email.replace_all(&text, ANONYMOUS_EMAIL).into_owned();
        }
        if let Some(mention) = MENTION.as_ref() {
            text = mention
                .replace_all(&text, |caps: &Captures<'_>| {
                    format!("{}{ANONYMOUS_MENTION}", &caps[1])
                })
                .into_owned();
        }
        for names in [&self.full_names, &self.single_names].into_iter().flatten() {
            text = replace_whole_words(names, &text, ANONYMOUS_AUTHOR);
        }
        text
    }
}

fn alternation(names: &[&str], ignore_case: bool) -> Option<Regex> {
    if names.is_empty() {
        return None;
    }
    let escaped: Vec<String> = names.iter().map(|name| regex::escape(name)).collect();
    RegexBuilder::new(&format!("(?:{})", escaped.join("|")))
        .case_insensitive(ignore_case)
        .size_limit(64 << 20)
        .build()
        .ok()
}

/// Replaces matches that are not glued to letters or digits on either side.
fn replace_whole_words(pattern: &Regex, text: &str, replacement: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut last = 0;
    for found in pattern.find_iter(text) {
        let before = text[..found.start()].chars().next_back();
        let after = text[found.end()..].chars().next();
        let glued = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
        if glued(before) || glued(after) {
            continue;
        }
        result.push_str(&text[last..found.start()]);
        result.push_str(replacement);
        last = found.end();
    }
    result.push_str(&text[last..]);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn redact(headline: &str) -> String {
        Redactor::new(["Alice Example", "Bob", "dependabot[bot]", "Al", "Further"])
            .headline(headline)
    }

    #[test]
    fn pull_request_merges_lose_owner_and_branch() {
        assert_eq!(
            redact("Merge pull request #7 from alice-smith/cleanup"),
            "Merge pull request #7 from a developer"
        );
        assert_eq!(
            redact("Revert \"Merge pull request #12 from x/y\""),
            "Revert \"Merge pull request #12 from a developer\""
        );
    }

    #[test]
    fn branch_merges_lose_urls_and_namespaces() {
        assert_eq!(
            redact("Merge branch 'bob/cleanup' of github.com:bob-example/project"),
            "Merge branch 'cleanup'"
        );
        assert_eq!(
            redact("Merge branch 'main' of https://gitlab.com/carol/x into main"),
            "Merge branch 'main' into main"
        );
        assert_eq!(
            redact("Merge remote-tracking branch 'origin/carol/topic'"),
            "Merge remote-tracking branch 'topic'"
        );
        // Outside merge subjects, quotes and slashes are just text.
        assert_eq!(redact("rename 'a/b' to 'c'"), "rename 'a/b' to 'c'");
    }

    #[test]
    fn mentions_and_addresses_go() {
        assert_eq!(
            redact("thanks @carol and @org/team"),
            "thanks @someone and @someone"
        );
        assert_eq!(
            redact("reported by carol@example.com"),
            "reported by <e-mail>"
        );
        assert_eq!(redact("use `@Override` here"), "use `@Override` here");
    }

    #[test]
    fn author_names_go_as_whole_words_only() {
        assert_eq!(
            redact("apply alice example's patch"),
            "apply a developer's patch"
        );
        assert_eq!(redact("bump by dependabot[bot]"), "bump by a developer");
        assert_eq!(redact("Bob's fix"), "a developer's fix");
        assert_eq!(redact("bobsled fix"), "bobsled fix", "not inside a word");
        assert_eq!(redact("Al fix"), "Al fix", "too short to search for");
        assert_eq!(
            redact("bob's fix"),
            "bob's fix",
            "one-word names match as written"
        );
        assert_eq!(redact("further work"), "further work");
    }

    #[test]
    fn nothing_to_hide_stays_as_is() {
        assert_eq!(redact("refactor: split parser"), "refactor: split parser");
        assert_eq!(Redactor::new([]).headline("plain"), "plain");
    }
}
