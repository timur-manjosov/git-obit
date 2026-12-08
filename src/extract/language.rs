use std::fmt;

use serde::Serialize;

/// A programming language `git obit` can read.
///
/// ```
/// use git_obit::extract::Language;
///
/// assert_eq!(Language::from_path("src/main.rs"), Some(Language::Rust));
/// assert_eq!(Language::from_path("README.md"), None);
/// assert_eq!(Language::Go.definition_keyword(), Some("func"));
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    /// Rust (`.rs`).
    Rust,
    /// Python (`.py`, `.pyi`).
    Python,
    /// Go (`.go`).
    Go,
    /// Java (`.java`).
    Java,
}

impl Language {
    /// Every supported language, in a stable order.
    pub const ALL: [Self; 4] = [Self::Rust, Self::Python, Self::Go, Self::Java];

    /// The language's display name.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Rust => "Rust",
            Self::Python => "Python",
            Self::Go => "Go",
            Self::Java => "Java",
        }
    }

    /// Lowercase identifier used on the command line and in JSON.
    #[must_use]
    pub fn slug(self) -> &'static str {
        match self {
            Self::Rust => "rust",
            Self::Python => "python",
            Self::Go => "go",
            Self::Java => "java",
        }
    }

    /// The language with this [`slug`](Self::slug), if any.
    #[must_use]
    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|language| language.slug() == slug)
    }

    /// File extensions (lowercase, no dot) that belong to this language.
    #[must_use]
    pub fn extensions(self) -> &'static [&'static str] {
        match self {
            Self::Rust => &["rs"],
            Self::Python => &["py", "pyi"],
            Self::Go => &["go"],
            Self::Java => &["java"],
        }
    }

    /// The keyword that introduces a function in this language, if it has one.
    /// Used to caption obituaries: `fn parse_config()`, `def parse_config()`.
    #[must_use]
    pub fn definition_keyword(self) -> Option<&'static str> {
        match self {
            Self::Rust => Some("fn"),
            Self::Python => Some("def"),
            Self::Go => Some("func"),
            Self::Java => None,
        }
    }

    /// Guesses the language from a file path's extension.
    #[must_use]
    pub fn from_path(path: &str) -> Option<Self> {
        let (_, extension) = path.rsplit_once('.')?;
        let extension = extension.to_ascii_lowercase();
        Self::ALL
            .into_iter()
            .find(|language| language.extensions().contains(&extension.as_str()))
    }
}

impl fmt::Display for Language {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extensions_round_trip_through_from_path() {
        for language in Language::ALL {
            for extension in language.extensions() {
                assert_eq!(
                    Language::from_path(&format!("dir/file.{extension}")),
                    Some(language)
                );
            }
        }
    }

    #[test]
    fn slugs_round_trip() {
        for language in Language::ALL {
            assert_eq!(Language::from_slug(language.slug()), Some(language));
        }
        assert_eq!(Language::from_slug("cobol"), None);
    }

    #[test]
    fn from_path_ignores_case_and_unknown_files() {
        assert_eq!(Language::from_path("A/B.JAVA"), Some(Language::Java));
        assert_eq!(Language::from_path("Makefile"), None);
        assert_eq!(Language::from_path("archive.tar.gz"), None);
    }

    #[test]
    fn extensions_are_unique_across_languages() {
        let mut seen = std::collections::BTreeSet::new();
        for language in Language::ALL {
            for extension in language.extensions() {
                assert!(seen.insert(*extension), "{extension} claimed twice");
            }
        }
    }
}
