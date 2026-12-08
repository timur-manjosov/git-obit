//! A fingerprint of everything that decides what [`extract`](super::extract) returns.
//!
//! Persistent caches of extraction results must be thrown away when extraction changes,
//! because a stale entry would silently carry an old body hash into a new run. Rather than
//! trust people to bump a version number, the fingerprint is *derived* from the inputs:
//!
//! * the source code of this module (every file of `src/extract/`, embedded at compile
//!   time), so any change to an extractor, the walker, normalization or hashing changes it;
//! * the crate version;
//! * the tree-sitter runtime's ABI range;
//! * every grammar's structure: ABI version, metadata (if the grammar declares one), the
//!   number of parse states, and every node kind and field name. A regenerated or upgraded
//!   grammar changes at least one of these.
//!
//! The price is that harmless edits (a comment in `walker.rs`) also invalidate caches. That
//! is the safe direction.

use std::sync::LazyLock;

use xxhash_rust::xxh3::Xxh3;

use super::{Language, extractor_for};

/// The source files of the extraction layer. `every_extract_source_is_fingerprinted`
/// fails if a file is added to `src/extract/` without being listed here.
const SOURCES: &[(&str, &str)] = &[
    ("ecmascript.rs", include_str!("ecmascript.rs")),
    ("error.rs", include_str!("error.rs")),
    ("fingerprint.rs", include_str!("fingerprint.rs")),
    ("function.rs", include_str!("function.rs")),
    ("go.rs", include_str!("go.rs")),
    ("java.rs", include_str!("java.rs")),
    ("language.rs", include_str!("language.rs")),
    ("mod.rs", include_str!("mod.rs")),
    ("parser.rs", include_str!("parser.rs")),
    ("python.rs", include_str!("python.rs")),
    ("rust.rs", include_str!("rust.rs")),
    ("source.rs", include_str!("source.rs")),
    ("walker.rs", include_str!("walker.rs")),
];

static FINGERPRINT: LazyLock<u128> = LazyLock::new(compute);

/// The fingerprint of this build's extraction: equal fingerprints mean equal results for
/// equal input bytes (timeouts aside, which depend on the machine and are never cached).
///
/// ```
/// let a = git_obit::extract::fingerprint();
/// assert_eq!(a, git_obit::extract::fingerprint());
/// ```
#[must_use]
pub fn fingerprint() -> u128 {
    *FINGERPRINT
}

fn compute() -> u128 {
    let mut hasher = Xxh3::new();
    let mut field = |bytes: &[u8]| {
        hasher.update(&(bytes.len() as u64).to_le_bytes());
        hasher.update(bytes);
    };
    field(env!("CARGO_PKG_VERSION").as_bytes());
    field(&(tree_sitter::LANGUAGE_VERSION as u64).to_le_bytes());
    field(&(tree_sitter::MIN_COMPATIBLE_LANGUAGE_VERSION as u64).to_le_bytes());
    for (name, source) in SOURCES {
        field(name.as_bytes());
        field(source.as_bytes());
    }
    for language in Language::ALL {
        let grammar = extractor_for(language).grammar();
        field(language.slug().as_bytes());
        field(&(grammar.abi_version() as u64).to_le_bytes());
        match grammar.metadata() {
            Some(meta) => field(&[
                1,
                meta.major_version,
                meta.minor_version,
                meta.patch_version,
            ]),
            None => field(&[0]),
        }
        field(&(grammar.parse_state_count() as u64).to_le_bytes());
        let kinds = u16::try_from(grammar.node_kind_count()).unwrap_or(u16::MAX);
        for id in 0..kinds {
            field(grammar.node_kind_for_id(id).unwrap_or("").as_bytes());
            field(&[
                u8::from(grammar.node_kind_is_named(id)),
                u8::from(grammar.node_kind_is_visible(id)),
            ]);
        }
        let fields = u16::try_from(grammar.field_count()).unwrap_or(u16::MAX);
        for id in 1..=fields {
            field(grammar.field_name_for_id(id).unwrap_or("").as_bytes());
        }
    }
    hasher.digest128()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_extract_source_is_fingerprinted() {
        let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/extract");
        let mut on_disk: Vec<String> = std::fs::read_dir(directory)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| {
                std::path::Path::new(name)
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("rs"))
            })
            .collect();
        on_disk.sort();
        let listed: Vec<&str> = SOURCES.iter().map(|(name, _)| *name).collect();
        assert_eq!(on_disk, listed);
    }

    #[test]
    fn the_fingerprint_is_stable_within_a_build() {
        assert_eq!(compute(), compute());
        assert_ne!(fingerprint(), 0);
    }
}
