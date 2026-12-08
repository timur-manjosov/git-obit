use std::fmt;

use xxhash_rust::xxh3::xxh3_128;

use super::Language;

/// A body with fewer tokens than this is too generic to serve as a fingerprint.
///
/// Getters, `Default::default` and `fn main() {}` look alike in every codebase, so two
/// unrelated tiny functions must not be mistaken for one function that was renamed.
/// The braces of a body count as tokens, so 12 means "about ten meaningful tokens".
pub const MIN_FINGERPRINT_TOKENS: u32 = 12;

/// A signature longer than this (in characters) is cut, to bound memory on generated code.
pub(super) const MAX_SIGNATURE_CHARS: usize = 300;

/// A 128-bit hash of a function's *normalized* body.
///
/// Normalized means: whitespace, comments and (in Python) docstrings do not matter,
/// nested named functions are not part of their parent's body, and the tree structure is.
/// Two functions with equal hashes have the same code, character for character apart from
/// layout.
///
/// ```
/// use git_obit::extract::BodyHash;
///
/// assert_eq!(BodyHash::of("x + 1"), BodyHash::of("x + 1"));
/// assert_ne!(BodyHash::of("x + 1"), BodyHash::of("x + 2"));
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BodyHash(u128);

impl BodyHash {
    /// Hashes arbitrary text. Mostly useful for tests and examples; real hashes are
    /// produced by the extractors from token streams.
    #[must_use]
    pub fn of(text: &str) -> Self {
        Self(xxh3_128(text.as_bytes()))
    }

    /// Rebuilds a hash from its raw bits, as returned by [`as_u128`](Self::as_u128) (for
    /// caches that store extraction results).
    #[must_use]
    pub fn from_u128(raw: u128) -> Self {
        Self(raw)
    }

    /// The raw 128 bits.
    #[must_use]
    pub fn as_u128(self) -> u128 {
        self.0
    }
}

impl fmt::Display for BodyHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:032x}", self.0)
    }
}

impl fmt::Debug for BodyHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "BodyHash({self})")
    }
}

/// An inclusive, 1-based range of source lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LineSpan {
    /// First line of the function (its signature).
    pub start: u32,
    /// Last line of the function (its closing brace or last statement).
    pub end: u32,
}

impl LineSpan {
    /// How many lines the function spans (at least one).
    #[must_use]
    pub fn len(&self) -> u32 {
        self.end.saturating_sub(self.start) + 1
    }

    /// A span always covers at least one line; this exists for API symmetry with `len`.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        false
    }
}

/// One function (or method) found in one version of one file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Function {
    /// The simple identifier, e.g. `parse_config`.
    pub name: String,
    /// The name qualified by its enclosing scopes, e.g. `Config::parse_config`,
    /// `<Config as Display>::fmt` or `Config.parse`. Unique per file *except* for
    /// overloads and conditionally compiled twins.
    pub qualified_name: String,
    /// The declaration up to the body, whitespace collapsed.
    pub signature: String,
    /// Where the function lives in the file.
    pub lines: LineSpan,
    /// Hash of the normalized body.
    pub body_hash: BodyHash,
    /// Number of tokens in the body (comments excluded).
    pub body_tokens: u32,
}

impl Function {
    /// Whether the body is too short to identify a function across a rename.
    /// See [`MIN_FINGERPRINT_TOKENS`].
    #[must_use]
    pub fn is_trivial(&self) -> bool {
        self.body_tokens < MIN_FINGERPRINT_TOKENS
    }

    /// The signature with the function's own name cut out.
    ///
    /// A rename necessarily changes the signature text (`fn old()` → `fn new()`), but it is
    /// not an *edit* of the signature. Comparing shapes tells the two apart.
    ///
    /// ```
    /// use git_obit::extract::{extract, Language};
    ///
    /// let before = extract(Language::Rust, b"fn parse(x: u8) -> u8 { x }")?;
    /// let after = extract(Language::Rust, b"fn parse_config(x: u8) -> u8 { x }")?;
    /// assert_ne!(before.functions[0].signature, after.functions[0].signature);
    /// assert_eq!(before.functions[0].signature_shape(), after.functions[0].signature_shape());
    /// # Ok::<(), git_obit::extract::ExtractError>(())
    /// ```
    #[must_use]
    pub fn signature_shape(&self) -> String {
        let Some(start) = find_word(&self.signature, &self.name) else {
            return self.signature.clone();
        };
        let (before, rest) = self.signature.split_at(start);
        format!("{before}{}", &rest[self.name.len()..])
    }
}

/// The byte offset of the first occurrence of `word` that is not part of a longer
/// identifier (`parse` in `fn parse()`, but not in `fn reparse()`).
fn find_word(haystack: &str, word: &str) -> Option<usize> {
    let is_identifier_char = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
    haystack
        .match_indices(word)
        .map(|(start, _)| start)
        .find(|&start| {
            let before = haystack[..start].chars().next_back();
            let after = haystack[start + word.len()..].chars().next();
            !before.is_some_and(is_identifier_char) && !after.is_some_and(is_identifier_char)
        })
}

/// Why a file version yielded no functions at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SkipReason {
    /// The content looks binary (NUL bytes).
    Binary,
    /// The file is larger than [`MAX_PARSE_BYTES`](super::MAX_PARSE_BYTES).
    TooLarge,
    /// Parsing took longer than the deadline.
    TimedOut,
}

/// How far a parse can be trusted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ParseQuality {
    /// The syntax tree has no errors; the function list is complete.
    Clean,
    /// tree-sitter recovered from syntax errors, but every one of them lies inside the
    /// body of a function that was extracted anyway (old Rust's `try!` macro is the
    /// classic). No declaration can have been swallowed, so the list is believed complete.
    LocalErrors,
    /// tree-sitter recovered from syntax errors *between* functions. Functions with intact
    /// nodes are listed, but others may be missing, so *absence* proves nothing.
    SyntaxErrors,
    /// The file was not parsed at all.
    Skipped(SkipReason),
}

impl ParseQuality {
    /// Whether a function missing from this parse can be believed to be really gone.
    #[must_use]
    pub fn is_trustworthy(self) -> bool {
        matches!(self, Self::Clean | Self::LocalErrors)
    }
}

/// The functions of one version of one file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedFile {
    /// The language the file was parsed as.
    pub language: Language,
    /// All functions, in source order.
    pub functions: Vec<Function>,
    /// How much to trust the list.
    pub quality: ParseQuality,
}

impl ParsedFile {
    /// A result for a file that could not be analysed.
    #[must_use]
    pub fn skipped(language: Language, reason: SkipReason) -> Self {
        Self {
            language,
            functions: Vec::new(),
            quality: ParseQuality::Skipped(reason),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_displays_as_32_hex_digits() {
        assert_eq!(BodyHash::of("anything").to_string().len(), 32);
    }

    #[test]
    fn line_span_counts_inclusively() {
        assert_eq!(LineSpan { start: 3, end: 3 }.len(), 1);
        assert_eq!(LineSpan { start: 3, end: 10 }.len(), 8);
    }

    fn function_with(name: &str, signature: &str) -> Function {
        Function {
            name: name.to_owned(),
            qualified_name: name.to_owned(),
            signature: signature.to_owned(),
            lines: LineSpan { start: 1, end: 1 },
            body_hash: BodyHash::of(""),
            body_tokens: 0,
        }
    }

    #[test]
    fn signature_shape_cuts_only_the_whole_word_name() {
        let shaped =
            function_with("parse", "pub fn parse(reparse: bool) -> Parse").signature_shape();
        assert_eq!(shaped, "pub fn (reparse: bool) -> Parse");
    }

    #[test]
    fn signature_shape_works_when_the_name_is_in_the_middle_or_missing() {
        assert_eq!(
            function_with("put", "public void put(int x)").signature_shape(),
            "public void (int x)"
        );
        assert_eq!(
            function_with("ghost", "fn other()").signature_shape(),
            "fn other()"
        );
    }

    #[test]
    fn only_parses_without_structural_damage_are_trustworthy() {
        assert!(ParseQuality::Clean.is_trustworthy());
        assert!(ParseQuality::LocalErrors.is_trustworthy());
        assert!(!ParseQuality::SyntaxErrors.is_trustworthy());
        assert!(!ParseQuality::Skipped(SkipReason::Binary).is_trustworthy());
    }
}
