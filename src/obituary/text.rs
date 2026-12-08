//! Small text helpers: placeholders, plurals, number words, lists.

/// Fills `{placeholder}`s in `template` using `lookup`. Unknown placeholders are left in
/// place verbatim, which makes a missing variable visible in the output instead of silently
/// swallowed; a unit test renders every template of every bank to guarantee there are none.
pub(super) fn fill(template: &str, lookup: impl Fn(&str) -> Option<String>) -> String {
    let mut output = String::with_capacity(template.len() + 32);
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        output.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            output.push_str(&rest[open..]);
            return output;
        };
        let key = &after[..close];
        if let Some(value) = lookup(key) {
            output.push_str(&value);
        } else {
            output.push('{');
            output.push_str(key);
            output.push('}');
        }
        rest = &after[close + 1..];
    }
    output.push_str(rest);
    output
}

/// The `{names}` a template uses, in order.
#[cfg(test)]
pub(super) fn placeholders(template: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else { break };
        found.push(&after[..close]);
        rest = &after[close + 1..];
    }
    found
}

/// Upper-cases the first character.
pub(super) fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// `1234567` → `1,234,567`.
#[must_use]
pub fn thousands(number: u64) -> String {
    let digits = number.to_string();
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
    for (position, digit) in digits.chars().enumerate() {
        if position > 0 && (digits.len() - position).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    grouped
}

const NUMBER_WORDS: [&str; 11] = [
    "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
];

/// A number the way a newspaper writes it: spelled out up to ten, digits with thousands
/// separators above.
pub(super) fn cardinal(number: u64) -> String {
    usize::try_from(number)
        .ok()
        .and_then(|index| NUMBER_WORDS.get(index))
        .map_or_else(|| thousands(number), |word| (*word).to_owned())
}

/// A count and its noun, newspaper style: numbers up to ten are spelled out, larger ones
/// use digits with separators, zero is "no".
///
/// ```text
/// count(0, "commit", "commits")     → "no commits"
/// count(1, "commit", "commits")     → "one commit"
/// count(7, "refactoring", …)        → "seven refactorings"
/// count(1204, "day", "days")        → "1,204 days"
/// ```
pub(super) fn count(number: u64, singular: &str, plural: &str) -> String {
    let noun = if number == 1 { singular } else { plural };
    match number {
        0 => format!("no {plural}"),
        _ => format!("{} {noun}", cardinal(number)),
    }
}

/// Like [`count`] but always with digits ("1 day", "14 modifications"), for facts blocks.
pub(super) fn numeric_count(number: u64, singular: &str, plural: &str) -> String {
    let noun = if number == 1 { singular } else { plural };
    format!("{} {noun}", thousands(number))
}

/// `1` → `1st`, `2` → `2nd`, `11` → `11th`, `23` → `23rd`.
pub(super) fn ordinal(number: u64) -> String {
    let suffix = match (number % 100, number % 10) {
        (11..=13, _) => "th",
        (_, 1) => "st",
        (_, 2) => "nd",
        (_, 3) => "rd",
        _ => "th",
    };
    format!("{number}{suffix}")
}

/// `["a"]` → `a`, `["a", "b"]` → `a and b`, `["a", "b", "c"]` → `a, b and c`.
pub(super) fn join_list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [only] => only.clone(),
        [init @ .., last] => format!("{} and {last}", init.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars(key: &str) -> Option<String> {
        match key {
            "name" => Some("parse()".to_owned()),
            "age" => Some("963 days".to_owned()),
            _ => None,
        }
    }

    #[test]
    fn fill_replaces_known_placeholders() {
        assert_eq!(
            fill("{name} died at {age}.", vars),
            "parse() died at 963 days."
        );
    }

    #[test]
    fn fill_leaves_unknown_placeholders_visible() {
        assert_eq!(fill("{name} {oops}", vars), "parse() {oops}");
    }

    #[test]
    fn fill_survives_unbalanced_braces() {
        assert_eq!(fill("a { b", vars), "a { b");
        assert_eq!(fill("no placeholders", vars), "no placeholders");
        assert_eq!(fill("", vars), "");
    }

    #[test]
    fn placeholders_lists_keys_in_order() {
        assert_eq!(placeholders("{a} and {b}, {a}"), ["a", "b", "a"]);
        assert_eq!(placeholders("plain"), Vec::<&str>::new());
    }

    #[test]
    fn capitalize_handles_unicode_and_empty() {
        assert_eq!(capitalize("on a Thursday"), "On a Thursday");
        assert_eq!(capitalize("élan"), "Élan");
        assert_eq!(capitalize(""), "");
    }

    #[test]
    fn thousands_groups_digits() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1000), "1,000");
        assert_eq!(thousands(1_234_567), "1,234,567");
    }

    #[test]
    fn cardinals_are_words_up_to_ten() {
        assert_eq!(cardinal(0), "zero");
        assert_eq!(cardinal(10), "ten");
        assert_eq!(cardinal(11), "11");
        assert_eq!(cardinal(12_345), "12,345");
    }

    #[test]
    fn counts_read_like_a_newspaper() {
        assert_eq!(count(0, "commit", "commits"), "no commits");
        assert_eq!(count(1, "commit", "commits"), "one commit");
        assert_eq!(
            count(7, "refactoring", "refactorings"),
            "seven refactorings"
        );
        assert_eq!(count(10, "day", "days"), "ten days");
        assert_eq!(count(11, "day", "days"), "11 days");
        assert_eq!(count(1204, "day", "days"), "1,204 days");
    }

    #[test]
    fn numeric_counts_always_use_digits() {
        assert_eq!(numeric_count(1, "day", "days"), "1 day");
        assert_eq!(numeric_count(0, "day", "days"), "0 days");
        assert_eq!(numeric_count(2048, "commit", "commits"), "2,048 commits");
    }

    #[test]
    fn ordinals_handle_the_teens() {
        let all: Vec<_> = [1, 2, 3, 4, 11, 12, 13, 21, 22, 23, 101, 111]
            .map(ordinal)
            .into();
        assert_eq!(
            all,
            [
                "1st", "2nd", "3rd", "4th", "11th", "12th", "13th", "21st", "22nd", "23rd",
                "101st", "111th"
            ]
        );
    }

    #[test]
    fn lists_are_joined_with_and() {
        let list =
            |items: &[&str]| join_list(&items.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>());
        assert_eq!(list(&[]), "");
        assert_eq!(list(&["a"]), "a");
        assert_eq!(list(&["a", "b"]), "a and b");
        assert_eq!(list(&["a", "b", "c"]), "a, b and c");
    }
}
