//! Reading a function's name the way a eulogist would: what did it do for a living, and
//! what does its name give away about its character?

use std::collections::BTreeSet;

/// What a name says about a function's job.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Role {
    /// Nothing special.
    Plain,
    /// `new`, `default`, `from_*`, `with_*`: it brought other values into the world.
    Constructor,
    /// `is_*`, `has_*`, `can_*`: it answered one question. Holds the question's subject.
    Predicate(String),
    /// A test.
    Test,
    /// `main`.
    EntryPoint,
    /// `drop`, `__del__`, `finalize`, `close`-like finishers.
    Destructor,
    /// `fmt`, `to_string`, `__str__`, `toString`: it made things presentable.
    Presenter,
    /// `clone`, `copy`: it duplicated things.
    Cloner,
}

/// A character flaw or virtue visible in the name itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Smell {
    /// `legacy`, `old`, `deprecated`, `compat`: born old, or soon to be.
    Legacy,
    /// `temp`, `tmp`, `hack`, `workaround`, `todo`: never meant to stay.
    Temporary,
    /// `new`, `v2`, `next`, `improved`: a name that promises to stay fresh.
    Versioned,
    /// `foo`, `bar`, `dummy`, `example`: not meant to be real.
    Placeholder,
    /// `helper`, `util`, `misc`, `common`: a function without a job title.
    Helper,
}

/// Everything the prose may want to know about a name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NameTraits {
    /// The words of the name, lowercase.
    pub words: Vec<String>,
    /// "parsing legacy config" for `parse_legacy_config`, if the first word is a known verb.
    pub doing: Option<String>,
    /// Its job in a word.
    pub role: Role,
    /// Name-based character traits.
    pub smells: BTreeSet<Smell>,
}

/// Verbs that name a job, with the gerund used to describe it.
const VERBS: &[(&str, &str)] = &[
    ("add", "adding"),
    ("apply", "applying"),
    ("assert", "asserting"),
    ("authenticate", "authenticating"),
    ("authorize", "authorizing"),
    ("build", "building"),
    ("cache", "caching"),
    ("calc", "calculating"),
    ("calculate", "calculating"),
    ("check", "checking"),
    ("clear", "clearing"),
    ("close", "closing"),
    ("collect", "collecting"),
    ("compile", "compiling"),
    ("compute", "computing"),
    ("connect", "connecting"),
    ("convert", "converting"),
    ("copy", "copying"),
    ("count", "counting"),
    ("create", "creating"),
    ("decode", "decoding"),
    ("decrypt", "decrypting"),
    ("delete", "deleting"),
    ("dispatch", "dispatching"),
    ("download", "downloading"),
    ("draw", "drawing"),
    ("emit", "emitting"),
    ("encode", "encoding"),
    ("encrypt", "encrypting"),
    ("ensure", "ensuring"),
    ("escape", "escaping"),
    ("exec", "executing"),
    ("execute", "executing"),
    ("extract", "extracting"),
    ("fetch", "fetching"),
    ("filter", "filtering"),
    ("find", "finding"),
    ("flush", "flushing"),
    ("format", "formatting"),
    ("generate", "generating"),
    ("get", "fetching"),
    ("handle", "handling"),
    ("hash", "hashing"),
    ("init", "initializing"),
    ("initialize", "initializing"),
    ("insert", "inserting"),
    ("load", "loading"),
    ("lock", "locking"),
    ("log", "logging"),
    ("lookup", "looking up"),
    ("make", "making"),
    ("map", "mapping"),
    ("merge", "merging"),
    ("move", "moving"),
    ("normalize", "normalizing"),
    ("notify", "notifying"),
    ("open", "opening"),
    ("parse", "parsing"),
    ("poll", "polling"),
    ("print", "printing"),
    ("process", "processing"),
    ("push", "pushing"),
    ("put", "putting"),
    ("read", "reading"),
    ("receive", "receiving"),
    ("reduce", "reducing"),
    ("register", "registering"),
    ("remove", "removing"),
    ("rename", "renaming"),
    ("render", "rendering"),
    ("reset", "resetting"),
    ("resolve", "resolving"),
    ("retry", "retrying"),
    ("run", "running"),
    ("sanitize", "sanitizing"),
    ("save", "saving"),
    ("scan", "scanning"),
    ("search", "searching"),
    ("send", "sending"),
    ("serialize", "serializing"),
    ("set", "setting"),
    ("setup", "setting up"),
    ("sort", "sorting"),
    ("split", "splitting"),
    ("start", "starting"),
    ("stop", "stopping"),
    ("store", "storing"),
    ("sync", "synchronizing"),
    ("transform", "transforming"),
    ("translate", "translating"),
    ("try", "trying"),
    ("unlock", "unlocking"),
    ("update", "updating"),
    ("upload", "uploading"),
    ("validate", "validating"),
    ("verify", "verifying"),
    ("visit", "visiting"),
    ("wait", "waiting"),
    ("walk", "walking"),
    ("write", "writing"),
];

/// Trailing words that say nothing about what the function is about.
const FILLER_WORDS: &[&str] = &[
    "impl", "inner", "internal", "helper", "with", "for", "ex", "raw",
];

const CONSTRUCTOR_WORDS: &[&str] = &["new", "default", "from", "with", "create"];
const PREDICATE_WORDS: &[&str] = &[
    "is", "has", "can", "should", "will", "was", "does", "supports",
];
const LEGACY_WORDS: &[&str] = &[
    "legacy",
    "old",
    "deprecated",
    "compat",
    "obsolete",
    "ancient",
    "classic",
];
const TEMPORARY_WORDS: &[&str] = &[
    "temp",
    "tmp",
    "temporary",
    "hack",
    "workaround",
    "kludge",
    "todo",
    "fixme",
    "xxx",
    "wip",
    "quick",
    "draft",
];
const VERSIONED_WORDS: &[&str] = &[
    "new", "next", "v2", "v3", "v4", "ng", "modern", "improved", "better", "final", "real",
];
const PLACEHOLDER_WORDS: &[&str] = &[
    "foo",
    "bar",
    "baz",
    "qux",
    "dummy",
    "example",
    "sample",
    "stub",
    "mock",
    "fake",
    "placeholder",
];
const HELPER_WORDS: &[&str] = &[
    "helper", "helpers", "util", "utils", "misc", "common", "shared",
];

/// Splits an identifier into lowercase words: `parse_legacyConfig`, `ParseLegacyConfig`
/// and `parse::legacy_config` all give `parse legacy config`; acronyms stay together
/// (`parseHTTPRequest` → `parse http request`).
///
/// ```text
/// tokenize("parseHTTPRequest")  → ["parse", "http", "request"]
/// tokenize("Config::new_v2")    → ["config", "new", "v2"]
/// ```
#[must_use]
pub fn tokenize(identifier: &str) -> Vec<String> {
    let chars: Vec<char> = identifier.chars().collect();
    let mut words: Vec<String> = Vec::new();
    let mut current = String::new();
    let flush = |current: &mut String, words: &mut Vec<String>| {
        if !current.is_empty() {
            words.push(std::mem::take(current).to_lowercase());
        }
    };
    for (index, &c) in chars.iter().enumerate() {
        if !c.is_alphanumeric() {
            flush(&mut current, &mut words);
            continue;
        }
        let previous = index.checked_sub(1).and_then(|i| chars.get(i)).copied();
        let next = chars.get(index + 1).copied();
        let starts_new_word = c.is_uppercase()
            && previous.is_some_and(|p| {
                p.is_lowercase()
                    || p.is_ascii_digit()
                    || (p.is_uppercase() && next.is_some_and(char::is_lowercase))
            });
        if starts_new_word {
            flush(&mut current, &mut words);
        }
        current.push(c);
    }
    flush(&mut current, &mut words);
    words
}

/// Reads a name.
#[must_use]
pub fn analyze(simple_name: &str) -> NameTraits {
    let words = tokenize(simple_name);
    let role = role_of(simple_name, &words);
    let doing = doing_of(&words, &role);
    let smells = smells_of(&words);
    NameTraits {
        words,
        doing,
        role,
        smells,
    }
}

fn role_of(simple_name: &str, words: &[String]) -> Role {
    let first = words.first().map_or("", String::as_str);
    let rest = || words[1..].join(" ");
    match simple_name {
        "main" => return Role::EntryPoint,
        "drop" | "__del__" | "finalize" | "destroy" | "dispose" => return Role::Destructor,
        "fmt" | "to_string" | "__str__" | "__repr__" | "toString" | "String" | "display" => {
            return Role::Presenter;
        }
        "clone" | "copy" | "__copy__" | "__deepcopy__" | "deepcopy" => return Role::Cloner,
        _ => {}
    }
    if first == "test"
        || (words.len() > 1 && first == "it" && words.get(1).is_some_and(|w| w == "should"))
    {
        Role::Test
    } else if words.len() > 1 && PREDICATE_WORDS.contains(&first) {
        Role::Predicate(rest())
    } else if CONSTRUCTOR_WORDS.contains(&first) && (words.len() == 1 || first != "create") {
        Role::Constructor
    } else {
        Role::Plain
    }
}

fn doing_of(words: &[String], role: &Role) -> Option<String> {
    if *role != Role::Plain {
        return None;
    }
    let (verb, object) = words.split_first()?;
    let gerund = VERBS
        .iter()
        .find_map(|(base, gerund)| (base == verb).then_some(*gerund))?;
    let object: Vec<&str> = object
        .iter()
        .map(String::as_str)
        .filter(|word| !FILLER_WORDS.contains(word))
        .collect();
    Some(if object.is_empty() {
        gerund.to_owned()
    } else {
        format!("{gerund} {}", object.join(" "))
    })
}

fn smells_of(words: &[String]) -> BTreeSet<Smell> {
    let groups: [(&[&str], Smell); 5] = [
        (LEGACY_WORDS, Smell::Legacy),
        (TEMPORARY_WORDS, Smell::Temporary),
        (VERSIONED_WORDS, Smell::Versioned),
        (PLACEHOLDER_WORDS, Smell::Placeholder),
        (HELPER_WORDS, Smell::Helper),
    ];
    let mut smells = BTreeSet::new();
    for word in words {
        for (list, smell) in groups {
            if list.contains(&word.as_str()) {
                smells.insert(smell);
            }
        }
    }
    smells
}

/// How alike two names are, from 0 (nothing shared) to 1 (same words): the Jaccard
/// similarity of their word sets. Used to pick the sibling that "looks most like" a
/// function for the family section.
#[must_use]
pub(super) fn similarity(a: &[String], b: &[String]) -> f64 {
    let left: BTreeSet<&String> = a.iter().collect();
    let right: BTreeSet<&String> = b.iter().collect();
    let union = left.union(&right).count();
    if union == 0 {
        return 0.0;
    }
    left.intersection(&right).count() as f64 / union as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(name: &str) -> Vec<String> {
        tokenize(name)
    }

    #[test]
    fn identifiers_are_split_into_words() {
        assert_eq!(words("parse_legacy_config"), ["parse", "legacy", "config"]);
        assert_eq!(words("parseLegacyConfig"), ["parse", "legacy", "config"]);
        assert_eq!(words("ParseLegacyConfig"), ["parse", "legacy", "config"]);
        assert_eq!(words("parseHTTPRequest"), ["parse", "http", "request"]);
        assert_eq!(words("Config::new_v2"), ["config", "new", "v2"]);
        assert_eq!(words("utf8_decode"), ["utf8", "decode"]);
        assert_eq!(words("__init__"), ["init"]);
        assert_eq!(words(""), Vec::<String>::new());
    }

    #[test]
    fn a_leading_verb_gives_a_job_description() {
        assert_eq!(
            analyze("parse_legacy_config").doing.as_deref(),
            Some("parsing legacy config")
        );
        assert_eq!(
            analyze("getUserName").doing.as_deref(),
            Some("fetching user name")
        );
        assert_eq!(analyze("load").doing.as_deref(), Some("loading"));
        assert_eq!(analyze("frobnicate_widgets").doing, None);
    }

    #[test]
    fn filler_words_do_not_make_it_into_the_job_description() {
        assert_eq!(
            analyze("parse_config_impl").doing.as_deref(),
            Some("parsing config")
        );
    }

    #[test]
    fn roles_are_recognized() {
        assert_eq!(analyze("main").role, Role::EntryPoint);
        assert_eq!(analyze("drop").role, Role::Destructor);
        assert_eq!(analyze("fmt").role, Role::Presenter);
        assert_eq!(analyze("clone").role, Role::Cloner);
        assert_eq!(analyze("new").role, Role::Constructor);
        assert_eq!(analyze("from_str").role, Role::Constructor);
        assert_eq!(analyze("test_parse").role, Role::Test);
        assert_eq!(
            analyze("is_empty").role,
            Role::Predicate("empty".to_owned())
        );
        assert_eq!(
            analyze("has_children").role,
            Role::Predicate("children".to_owned())
        );
        assert_eq!(analyze("parse").role, Role::Plain);
    }

    #[test]
    fn roles_replace_the_job_description() {
        assert_eq!(analyze("test_parse").doing, None);
        assert_eq!(analyze("is_valid").doing, None);
    }

    #[test]
    fn smells_come_from_words_not_substrings() {
        assert!(
            analyze("parse_legacy_config")
                .smells
                .contains(&Smell::Legacy)
        );
        assert!(analyze("tmp_dir").smells.contains(&Smell::Temporary));
        assert!(analyze("render_v2").smells.contains(&Smell::Versioned));
        assert!(analyze("foo").smells.contains(&Smell::Placeholder));
        assert!(analyze("string_utils").smells.contains(&Smell::Helper));
        // Substrings of a word are not the word.
        assert!(analyze("template").smells.is_empty());
        assert!(analyze("bold_text").smells.is_empty());
        assert!(analyze("outdated_value").smells.is_empty());
    }

    #[test]
    fn similarity_is_jaccard_over_words() {
        let a = words("parse_legacy_config");
        let b = words("parse_config_v2");
        let c = words("render_page");
        assert!(
            (similarity(&a, &b) - 0.5).abs() < 1e-9,
            "2 shared of 4 total"
        );
        assert!(similarity(&a, &c).abs() < 1e-9);
        assert!((similarity(&a, &a) - 1.0).abs() < 1e-9);
        assert!(similarity(&[], &[]).abs() < 1e-9);
    }
}
