use std::collections::BTreeSet;

use globset::{Glob, GlobMatcher};

use super::HistoryError;

/// Characters that make a `--path` argument a glob instead of a plain path prefix.
const GLOB_METACHARACTERS: &[char] = &['*', '?', '[', '{'];

/// Decides which changed files are worth looking at.
///
/// A file passes when its extension is one of the supported ones **and** it matches at
/// least one `--path` pattern (or there are no patterns). Patterns follow git's default
/// pathspec behaviour: a plain path such as `src/config` matches that file or directory
/// and everything beneath it, and a glob's `*` also crosses directory separators, so
/// `*.rs` matches at any depth.
///
/// ```
/// use git_obit::history::PathFilter;
///
/// let filter = PathFilter::new(["rs"], &["src/config".to_owned()]).unwrap();
/// assert!(filter.accepts("src/config/mod.rs"));
/// assert!(!filter.accepts("src/other.rs"));
/// assert!(!filter.accepts("src/config/notes.txt"));
/// ```
#[derive(Debug)]
pub struct PathFilter {
    extensions: BTreeSet<String>,
    pathspecs: Vec<PathSpec>,
}

#[derive(Debug)]
enum PathSpec {
    /// A plain path: matches itself and everything under it.
    Prefix(String),
    Glob(GlobMatcher),
}

impl PathFilter {
    /// Builds a filter from supported file extensions (without the dot) and `--path`
    /// patterns.
    ///
    /// # Errors
    ///
    /// [`HistoryError::InvalidPattern`] if a pattern is not a valid glob.
    pub fn new<I, S>(extensions: I, patterns: &[String]) -> Result<Self, HistoryError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let extensions = extensions
            .into_iter()
            .map(|ext| ext.as_ref().to_ascii_lowercase())
            .collect();
        let pathspecs = patterns
            .iter()
            .map(|pattern| PathSpec::parse(pattern))
            .collect::<Result<_, _>>()?;
        Ok(Self {
            extensions,
            pathspecs,
        })
    }

    /// Whether a repository-relative path (with `/` separators) should be analysed.
    #[must_use]
    pub fn accepts(&self, path: &str) -> bool {
        self.accepts_extension(path.as_bytes())
            && (self.pathspecs.is_empty() || self.pathspecs.iter().any(|spec| spec.matches(path)))
    }

    /// Cheap pre-check on raw bytes, so unsupported files never get a `String` allocated.
    pub(super) fn accepts_extension(&self, path: &[u8]) -> bool {
        let Some(dot) = path.iter().rposition(|&byte| byte == b'.') else {
            return false;
        };
        let extension = &path[dot + 1..];
        self.extensions
            .iter()
            .any(|supported| supported.as_bytes().eq_ignore_ascii_case(extension))
    }

    /// The extensions this filter lets through, lowercase and without the dot.
    pub fn extensions(&self) -> impl Iterator<Item = &str> {
        self.extensions.iter().map(String::as_str)
    }
}

impl PathSpec {
    fn parse(pattern: &str) -> Result<Self, HistoryError> {
        let normalized = pattern.trim_start_matches("./");
        if normalized.contains(GLOB_METACHARACTERS) {
            let glob = Glob::new(normalized).map_err(|source| HistoryError::InvalidPattern {
                pattern: pattern.to_owned(),
                source,
            })?;
            Ok(Self::Glob(glob.compile_matcher()))
        } else {
            Ok(Self::Prefix(normalized.trim_end_matches('/').to_owned()))
        }
    }

    fn matches(&self, path: &str) -> bool {
        match self {
            Self::Prefix(prefix) => {
                path == prefix
                    || path
                        .strip_prefix(prefix.as_str())
                        .is_some_and(|rest| rest.starts_with('/'))
            }
            Self::Glob(matcher) => matcher.is_match(path),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filter(patterns: &[&str]) -> PathFilter {
        let patterns: Vec<String> = patterns.iter().map(|&p| p.to_owned()).collect();
        PathFilter::new(["rs", "PY"], &patterns).unwrap()
    }

    #[test]
    fn no_patterns_accepts_every_supported_extension() {
        let filter = filter(&[]);
        assert!(filter.accepts("a.rs"));
        assert!(filter.accepts("deep/dir/b.py"));
        assert!(!filter.accepts("README.md"));
        assert!(!filter.accepts("Makefile"));
    }

    #[test]
    fn extensions_are_case_insensitive() {
        let filter = filter(&[]);
        assert!(filter.accepts("LEGACY.RS"));
        assert!(filter.accepts("script.Py"));
    }

    #[test]
    fn plain_paths_match_prefixes_on_directory_boundaries() {
        let filter = filter(&["src/config"]);
        assert!(filter.accepts("src/config/a.rs"));
        assert!(!filter.accepts("src/configuration/a.rs"));
        assert!(!filter.accepts("other/src/config/a.rs"));
    }

    #[test]
    fn plain_path_may_name_a_single_file() {
        let filter = filter(&["src/lib.rs"]);
        assert!(filter.accepts("src/lib.rs"));
        assert!(!filter.accepts("src/lib.py"));
    }

    #[test]
    fn leading_dot_slash_and_trailing_slash_are_ignored() {
        let filter = filter(&["./src/"]);
        assert!(filter.accepts("src/a.rs"));
    }

    #[test]
    fn star_crosses_directory_separators() {
        let filter = filter(&["*.rs"]);
        assert!(filter.accepts("a.rs"));
        assert!(filter.accepts("x/y/z.rs"));
        assert!(!filter.accepts("x/y/z.py"));
    }

    #[test]
    fn globs_with_directories_work() {
        let filter = filter(&["src/**/gen_*.rs"]);
        assert!(filter.accepts("src/a/b/gen_x.rs"));
        assert!(!filter.accepts("tests/gen_x.rs"));
    }

    #[test]
    fn any_pattern_may_match() {
        let filter = filter(&["a/", "b/"]);
        assert!(filter.accepts("a/x.rs"));
        assert!(filter.accepts("b/x.rs"));
        assert!(!filter.accepts("c/x.rs"));
    }

    #[test]
    fn invalid_globs_are_reported_with_their_pattern() {
        let error = PathFilter::new(["rs"], &["src/[".to_owned()]).unwrap_err();
        assert!(
            matches!(error, HistoryError::InvalidPattern { ref pattern, .. } if pattern == "src/[")
        );
    }
}
