//! Function extraction with tree-sitter.
//!
//! Given the bytes of one version of one source file, [`extract`] returns every function
//! in it: its name, qualified name, signature, line span and a hash of its *normalized*
//! body (whitespace and comments do not matter). Nothing here knows about git; the
//! functions of different versions are matched up by the `lifecycle` module.
//!
//! ```
//! use git_obit::extract::{extract, Language};
//!
//! let source = "impl Config {\n    fn parse(&self) -> u32 { 1 }\n}\n";
//! let file = extract(Language::Rust, source.as_bytes())?;
//!
//! assert_eq!(file.functions[0].qualified_name, "Config::parse");
//! assert_eq!(file.functions[0].signature, "fn parse(&self) -> u32");
//! # Ok::<(), git_obit::extract::ExtractError>(())
//! ```
//!
//! Bad input is never an error. Binary files, files over [`MAX_PARSE_BYTES`] and parses
//! that exceed their deadline come back as [`ParseQuality::Skipped`]; files with syntax
//! errors are parsed on a best-effort basis: errors confined to function bodies are flagged
//! [`ParseQuality::LocalErrors`] (the function list is still believed complete), errors
//! elsewhere [`ParseQuality::SyntaxErrors`] (a declaration may have been swallowed).
//! Non-UTF-8 sources are transcoded first (see the `source` module for the rules).

mod ecmascript;
mod error;
mod fingerprint;
mod function;
mod go;
mod java;
mod language;
mod parser;
mod python;
mod rust;
mod source;
mod walker;

pub use ecmascript::{JavaScriptExtractor, TsxExtractor, TypeScriptExtractor, looks_generated};
pub use error::ExtractError;
pub use fingerprint::fingerprint;
pub use function::{
    BodyHash, BodySketch, Function, LineSpan, MIN_FINGERPRINT_TOKENS, MIN_SKETCH_TOKENS,
    ParseQuality, ParsedFile, SKETCH_SIZE, SkipReason,
};
pub use go::GoExtractor;
pub use java::JavaExtractor;
pub use language::Language;
pub use python::PythonExtractor;
pub use rust::RustExtractor;
pub use walker::{
    FunctionNode, LanguageExtractor, NodeRole, collapse_whitespace, is_comment, is_comment_kind,
    node_text,
};

/// Files larger than this are not parsed. Source files that big are generated or vendored
/// data, and parsing them would dominate the run time for no obituary worth reading.
pub const MAX_PARSE_BYTES: usize = 4 * 1024 * 1024;

/// The built-in extractor for `language`.
#[must_use]
pub fn extractor_for(language: Language) -> &'static dyn LanguageExtractor {
    match language {
        Language::Rust => &RustExtractor,
        Language::Python => &PythonExtractor,
        Language::Go => &GoExtractor,
        Language::Java => &JavaExtractor,
        Language::JavaScript => &JavaScriptExtractor,
        Language::TypeScript => &TypeScriptExtractor,
        Language::Tsx => &TsxExtractor,
    }
}

/// Extracts the functions from one version of one file.
///
/// # Errors
///
/// [`ExtractError`] only if the tree-sitter grammar cannot be loaded, which indicates a
/// broken build rather than bad input.
pub fn extract(language: Language, bytes: &[u8]) -> Result<ParsedFile, ExtractError> {
    extract_with(extractor_for(language), bytes)
}

/// Like [`extract`], with a caller-supplied extractor (for languages added outside this
/// crate).
///
/// # Errors
///
/// See [`extract`].
pub fn extract_with(
    extractor: &dyn LanguageExtractor,
    bytes: &[u8],
) -> Result<ParsedFile, ExtractError> {
    let language = extractor.language();
    if bytes.len() > MAX_PARSE_BYTES {
        return Ok(ParsedFile::skipped(language, SkipReason::TooLarge));
    }
    let source::Decoded::Text(text) = source::decode(bytes) else {
        return Ok(ParsedFile::skipped(language, SkipReason::Binary));
    };
    if extractor.looks_generated(&text) {
        return Ok(ParsedFile::skipped(language, SkipReason::Generated));
    }
    let Some(tree) = parser::parse(extractor, text.as_bytes())? else {
        return Ok(ParsedFile::skipped(language, SkipReason::TimedOut));
    };

    let root = tree.root_node();
    let extraction = walker::collect_functions(extractor, root, text.as_bytes());
    let quality = match (root.has_error(), extraction.structural_damage) {
        (false, _) => ParseQuality::Clean,
        (true, false) => ParseQuality::LocalErrors,
        (true, true) => ParseQuality::SyntaxErrors,
    };
    Ok(ParsedFile {
        language,
        functions: extraction.functions,
        quality,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binary_content_is_skipped_not_parsed() {
        let file = extract(Language::Rust, b"\x7fELF\x00\x01\x02\x03 fn main() {}").unwrap();
        assert_eq!(file.quality, ParseQuality::Skipped(SkipReason::Binary));
        assert_eq!(file.functions, Vec::<Function>::new());
    }

    #[test]
    fn oversized_content_is_skipped() {
        let big = vec![b' '; MAX_PARSE_BYTES + 1];
        let file = extract(Language::Python, &big).unwrap();
        assert_eq!(file.quality, ParseQuality::Skipped(SkipReason::TooLarge));
    }

    #[test]
    fn utf16_sources_with_bom_are_read() {
        let mut bytes = vec![0xff, 0xfe];
        bytes.extend(
            "def f():\n    return 1\n"
                .encode_utf16()
                .flat_map(u16::to_le_bytes),
        );
        let file = extract(Language::Python, &bytes).unwrap();
        assert_eq!(file.quality, ParseQuality::Clean);
        assert_eq!(file.functions[0].qualified_name, "f");
    }

    #[test]
    fn utf8_bom_does_not_break_parsing() {
        let file = extract(Language::Rust, b"\xef\xbb\xbffn f() { 1; }").unwrap();
        assert_eq!(file.quality, ParseQuality::Clean);
        assert_eq!(file.functions.len(), 1);
    }

    #[test]
    fn crlf_line_endings_do_not_change_hashes() {
        let unix = extract(Language::Rust, b"fn f() {\n    work();\n}\n").unwrap();
        let windows = extract(Language::Rust, b"fn f() {\r\n    work();\r\n}\r\n").unwrap();
        assert_eq!(unix.functions[0].body_hash, windows.functions[0].body_hash);
    }

    #[test]
    fn pathologically_deep_nesting_does_not_overflow_the_stack() {
        // 20 000 nested blocks: a recursive walker would crash here.
        let depth = 20_000;
        let source = format!("fn deep() {}{}", "{".repeat(depth), "}".repeat(depth));
        let handle = std::thread::Builder::new()
            // A small stack makes a regression fail fast instead of passing by luck.
            .stack_size(512 * 1024)
            .spawn(move || {
                extract(Language::Rust, source.as_bytes())
                    .unwrap()
                    .functions
                    .len()
            })
            .unwrap();
        assert_eq!(handle.join().unwrap(), 1);
    }

    #[test]
    fn every_language_has_an_extractor_for_its_own_language() {
        for language in Language::ALL {
            assert_eq!(extractor_for(language).language(), language);
        }
    }

    #[test]
    fn extensions_of_every_language_are_actually_parsed_as_that_language() {
        // Guards the wiring: a grammar crate swapped for the wrong one would fail here.
        let samples = [
            (Language::Rust, "fn sample() { work(); }"),
            (Language::Python, "def sample():\n    work()\n"),
            (Language::Go, "package p\nfunc sample() { work() }\n"),
            (Language::Java, "class A { void sample() { work(); } }"),
            (Language::JavaScript, "function sample() { work(); }"),
            (Language::TypeScript, "function sample(): void { work(); }"),
            (
                Language::Tsx,
                "function sample() { return <b>{work()}</b>; }",
            ),
        ];
        for (language, source) in samples {
            let file = extract(language, source.as_bytes()).unwrap();
            assert_eq!(file.quality, ParseQuality::Clean, "{language}");
            assert_eq!(file.functions.len(), 1, "{language}");
            assert_eq!(file.functions[0].name, "sample", "{language}");
        }
    }
}
