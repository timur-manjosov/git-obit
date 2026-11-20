//! Text layout by *display width*, not by `char` count: identifiers may contain CJK
//! characters, which take two terminal columns each.

use textwrap::{Options, WordSplitter};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// The ellipsis used when text has to be cut.
const ELLIPSIS: char = '…';

/// The number of terminal columns `text` occupies.
#[must_use]
pub fn width_of(text: &str) -> usize {
    UnicodeWidthStr::width(text)
}

/// Pads `text` on the left so it sits in the middle of `width` columns. No padding on the
/// right: centred lines should not end in invisible spaces.
#[must_use]
pub fn center(text: &str, width: usize) -> String {
    let padding = width.saturating_sub(width_of(text)) / 2;
    format!("{}{text}", " ".repeat(padding))
}

/// Pads `text` on both sides so it fills exactly `width` columns (cut with an ellipsis if
/// it is wider).
#[must_use]
pub fn fit_centered(text: &str, width: usize) -> String {
    let text = truncate(text, width);
    let spare = width.saturating_sub(width_of(&text));
    let left = spare / 2;
    format!("{}{text}{}", " ".repeat(left), " ".repeat(spare - left))
}

/// Cuts `text` to at most `max` columns, ending in an ellipsis if anything was removed.
#[must_use]
pub fn truncate(text: &str, max: usize) -> String {
    if width_of(text) <= max {
        return text.to_owned();
    }
    let budget = max.saturating_sub(1);
    let mut kept = String::new();
    let mut used = 0;
    for c in text.chars() {
        let w = c.width().unwrap_or(0);
        if used + w > budget {
            break;
        }
        kept.push(c);
        used += w;
    }
    if max > 0 {
        kept.push(ELLIPSIS);
    }
    kept
}

/// Cuts `text` to at most `max` columns by removing its *beginning*, which is the less
/// interesting end of a path: `crates/searcher/src/core.rs` becomes `…/src/core.rs`.
#[must_use]
pub(super) fn truncate_left(text: &str, max: usize) -> String {
    if width_of(text) <= max {
        return text.to_owned();
    }
    let budget = max.saturating_sub(1);
    let mut kept: Vec<char> = Vec::new();
    let mut used = 0;
    for c in text.chars().rev() {
        let w = c.width().unwrap_or(0);
        if used + w > budget {
            break;
        }
        kept.push(c);
        used += w;
    }
    kept.reverse();
    let tail: String = kept.into_iter().collect();
    // Start at a directory boundary rather than in the middle of a name.
    let tail = match tail.find('/') {
        Some(boundary) if boundary > 0 => tail[boundary..].to_owned(),
        _ => tail,
    };
    if max > 0 {
        format!("{ELLIPSIS}{tail}")
    } else {
        String::new()
    }
}

/// Word-wraps `text` to `width` columns. Never breaks inside a hyphenated word, but does
/// break an over-long word (a deep path) rather than overflow.
#[must_use]
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let options = Options::new(width.max(1))
        .word_splitter(WordSplitter::NoHyphenation)
        .break_words(true);
    textwrap::wrap(text, options)
        .into_iter()
        .map(std::borrow::Cow::into_owned)
        .collect()
}

/// Wraps `value` after a `label`, with continuation lines aligned under the value:
///
/// ```text
/// Laid to rest by: Bob Example, in commit 9f8e7d6
/// Last words:      "remove legacy config path,
///                  nobody uses this"
/// ```
#[must_use]
pub(super) fn hang(
    label: &str,
    value: &str,
    label_column: usize,
    width: usize,
) -> Vec<(String, String)> {
    let value_width = width.saturating_sub(label_column).max(1);
    wrap(value, value_width)
        .into_iter()
        .enumerate()
        .map(|(index, line)| {
            let head = if index == 0 {
                format!("{label:<label_column$}")
            } else {
                " ".repeat(label_column)
            };
            (head, line)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn width_counts_columns_not_chars() {
        assert_eq!(width_of("abc"), 3);
        assert_eq!(width_of("日本語"), 6);
        assert_eq!(width_of(""), 0);
    }

    #[test]
    fn centering_pads_only_on_the_left() {
        assert_eq!(center("ab", 6), "  ab");
        assert_eq!(center("toolong", 3), "toolong");
    }

    #[test]
    fn fit_centered_always_fills_exactly_the_width() {
        for text in [
            "",
            "a",
            "abcd",
            "abcdefghijklmnop",
            "日本",
            "日本語の関数名",
            "çñ",
        ] {
            for width in [1, 5, 11, 12] {
                assert_eq!(
                    width_of(&fit_centered(text, width)),
                    width,
                    "{text:?} in {width}"
                );
            }
        }
    }

    #[test]
    fn truncation_ends_in_an_ellipsis_and_respects_wide_characters() {
        assert_eq!(truncate("abcdef", 4), "abc…");
        assert_eq!(truncate("abc", 4), "abc");
        assert_eq!(truncate("日本語", 4), "日…");
        assert_eq!(truncate("abc", 0), "");
        assert!(width_of(&truncate("日本語日本語", 5)) <= 5);
    }

    #[test]
    fn left_truncation_keeps_the_end_of_a_path() {
        assert_eq!(
            truncate_left("crates/searcher/src/core.rs", 14),
            "…/src/core.rs"
        );
        assert_eq!(truncate_left("core.rs", 14), "core.rs");
        assert!(width_of(&truncate_left("日本語日本語日本語", 7)) <= 7);
        assert_eq!(truncate_left("abc", 0), "");
    }

    #[test]
    fn wrapping_keeps_lines_within_the_width_and_does_not_split_hyphens() {
        let lines = wrap(
            "a well-known fact about hyphen-ated words that keep going",
            20,
        );
        assert!(lines.iter().all(|line| width_of(line) <= 20), "{lines:?}");
        assert!(lines.iter().any(|line| line.contains("well-known")));
    }

    #[test]
    fn over_long_words_are_broken_instead_of_overflowing() {
        let lines = wrap("crates/some/very/deep/directory/structure/file.rs", 12);
        assert!(lines.iter().all(|line| width_of(line) <= 12), "{lines:?}");
    }

    #[test]
    fn hanging_indent_aligns_continuation_lines() {
        let lines = hang("Last words:", "one two three four five six seven", 12, 30);
        assert_eq!(lines[0].0, "Last words: ");
        assert_eq!(lines[1].0, "            ");
        assert!(
            lines
                .iter()
                .all(|(head, line)| width_of(head) + width_of(line) <= 30)
        );
    }
}
