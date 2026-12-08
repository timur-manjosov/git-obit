use std::collections::BTreeSet;
use std::path::Path;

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
    /// Extensions worth counting when they are filtered out: every language the caller
    /// could have asked for. Lets a caller tell "your filter matched nothing" from "there
    /// is nothing here to analyse".
    known_extensions: BTreeSet<String>,
    pathspecs: Vec<PathSpec>,
    /// Extensions whose files under a `dist/` directory are build output and left out,
    /// unless a pattern names a `dist` directory itself.
    build_output_extensions: BTreeSet<String>,
}

/// What a [`PathFilter`] says about one path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Analyse it.
    Accepted,
    /// A supported kind of file, left out by the language or path patterns.
    Excluded,
    /// Not a kind of file the caller knows about.
    Unsupported,
}

#[derive(Debug)]
enum PathSpec {
    /// A plain path: matches itself and everything under it.
    Prefix(String),
    Glob(GlobMatcher),
    /// The whole repository.
    Everything,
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
        let extensions: BTreeSet<String> = extensions
            .into_iter()
            .map(|ext| ext.as_ref().to_ascii_lowercase())
            .collect();
        let pathspecs = patterns
            .iter()
            .map(|pattern| PathSpec::parse(pattern))
            .collect::<Result<_, _>>()?;
        Ok(Self {
            known_extensions: extensions.clone(),
            extensions,
            pathspecs,
            build_output_extensions: BTreeSet::new(),
        })
    }

    /// Also recognizes these extensions as supported-but-excluded (see [`Verdict`]); the
    /// filter's own extensions are always known.
    #[must_use]
    pub fn with_known_extensions<I, S>(mut self, extensions: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        self.known_extensions.extend(
            extensions
                .into_iter()
                .map(|ext| ext.as_ref().to_ascii_lowercase()),
        );
        self
    }

    /// Leaves out files with these extensions that lie under a directory called `dist`
    /// (build output), counting them as [`Verdict::Excluded`]. A `--path` pattern with a
    /// `dist` component turns this off: whoever asks for `dist/` gets it.
    ///
    /// ```
    /// use git_obit::history::PathFilter;
    ///
    /// let filter = PathFilter::new(["js", "rs"], &[]).unwrap().with_build_output_skipped(["js"]);
    /// assert!(filter.accepts("src/index.js"));
    /// assert!(!filter.accepts("dist/index.js"));
    /// assert!(!filter.accepts("packages/core/dist/index.js"));
    /// assert!(filter.accepts("dist/main.rs"));
    /// assert!(filter.accepts("distribution/index.js"));
    ///
    /// let asked = PathFilter::new(["js"], &["dist".to_owned()]).unwrap().with_build_output_skipped(["js"]);
    /// assert!(asked.accepts("dist/index.js"));
    /// ```
    #[must_use]
    pub fn with_build_output_skipped<I, S>(mut self, extensions: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let names_dist = self.pathspecs.iter().any(PathSpec::names_dist);
        if !names_dist {
            self.build_output_extensions.extend(
                extensions
                    .into_iter()
                    .map(|ext| ext.as_ref().to_ascii_lowercase()),
            );
        }
        self
    }

    /// Classifies a repository-relative path.
    #[must_use]
    pub fn verdict(&self, path: &str) -> Verdict {
        if self.accepts(path) {
            Verdict::Accepted
        } else if has_extension_in(&self.known_extensions, path.as_bytes()) {
            Verdict::Excluded
        } else {
            Verdict::Unsupported
        }
    }

    /// Whether a repository-relative path (with `/` separators) should be analysed.
    #[must_use]
    pub fn accepts(&self, path: &str) -> bool {
        self.accepts_extension(path.as_bytes())
            && !self.is_build_output(path)
            && (self.pathspecs.is_empty() || self.pathspecs.iter().any(|spec| spec.matches(path)))
    }

    fn is_build_output(&self, path: &str) -> bool {
        !self.build_output_extensions.is_empty()
            && has_extension_in(&self.build_output_extensions, path.as_bytes())
            && path
                .rsplit_once('/')
                .is_some_and(|(directories, _)| directories.split('/').any(|dir| dir == "dist"))
    }

    /// Cheap pre-check on raw bytes, so unsupported files never get a `String` allocated.
    pub(super) fn accepts_extension(&self, path: &[u8]) -> bool {
        has_extension_in(&self.extensions, path)
    }

    /// Cheap pre-check: whether the path could be accepted or excluded at all.
    pub(super) fn knows_extension(&self, path: &[u8]) -> bool {
        has_extension_in(&self.known_extensions, path)
    }

    /// The extensions this filter lets through, lowercase and without the dot.
    pub fn extensions(&self) -> impl Iterator<Item = &str> {
        self.extensions.iter().map(String::as_str)
    }
}

fn has_extension_in(extensions: &BTreeSet<String>, path: &[u8]) -> bool {
    let Some(dot) = path.iter().rposition(|&byte| byte == b'.') else {
        return false;
    };
    let extension = &path[dot + 1..];
    extensions
        .iter()
        .any(|supported| supported.as_bytes().eq_ignore_ascii_case(extension))
}

/// Turns a `--path` argument as the user typed it into a repository-relative pattern, the
/// way git reads pathspecs:
///
/// * relative patterns are relative to `prefix`, the current directory's place in the
///   working tree (see [`Repository::prefix_of`](super::Repository::prefix_of)); `.` and
///   `..` are resolved;
/// * `:/pattern` and `:(top)pattern` are relative to the top of the working tree;
/// * absolute paths must lie inside `workdir`.
///
/// Glob characters in the prefix are escaped, so `*.rs` typed in `src/` means `src/*.rs`
/// (and, as in git, its `*` crosses directories).
///
/// ```
/// use git_obit::history::resolve_pathspec;
///
/// assert_eq!(resolve_pathspec("a.rs", "src", None).unwrap(), "src/a.rs");
/// assert_eq!(resolve_pathspec("../b.rs", "src/x", None).unwrap(), "src/b.rs");
/// assert_eq!(resolve_pathspec(":/README.rs", "src", None).unwrap(), "README.rs");
/// assert!(resolve_pathspec("../../c.rs", "src", None).is_err());
/// ```
///
/// # Errors
///
/// [`HistoryError::PathOutsideRepository`] if the pattern leaves the working tree.
pub fn resolve_pathspec(
    pattern: &str,
    prefix: &str,
    workdir: Option<&Path>,
) -> Result<String, HistoryError> {
    let outside = || HistoryError::PathOutsideRepository {
        pattern: pattern.to_owned(),
    };
    let typed = if cfg!(windows) {
        pattern.replace('\\', "/")
    } else {
        pattern.to_owned()
    };
    let (base, rest): (String, &str) = if let Some(rest) = typed.strip_prefix(":(top)") {
        (String::new(), rest)
    } else if let Some(rest) = typed.strip_prefix(":/") {
        (String::new(), rest)
    } else if Path::new(&typed).is_absolute() {
        let workdir = workdir.and_then(|dir| std::fs::canonicalize(dir).ok());
        let absolute = std::fs::canonicalize(&typed).unwrap_or_else(|_| typed.clone().into());
        let relative = workdir
            .as_deref()
            .and_then(|dir| absolute.strip_prefix(dir).ok())
            .ok_or_else(outside)?;
        let parts: Vec<String> = relative
            .components()
            .map(|part| part.as_os_str().to_string_lossy().into_owned())
            .collect();
        return Ok(parts.join("/"));
    } else {
        (prefix.to_owned(), typed.as_str())
    };

    // Resolve `.` and `..` against the prefix. If the pattern is a glob, the prefix is
    // literal text inside it, so its glob characters (a directory called `[legacy]`) must
    // not become wildcards.
    let is_glob = rest.contains(GLOB_METACHARACTERS);
    let mut parts: Vec<String> = base
        .split('/')
        .filter(|part| !part.is_empty())
        .map(|part| {
            if is_glob {
                globset::escape(part)
            } else {
                part.to_owned()
            }
        })
        .collect();
    for part in rest.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop().ok_or_else(outside)?;
            }
            other => parts.push(other.to_owned()),
        }
    }
    Ok(parts.join("/"))
}

impl PathSpec {
    fn parse(pattern: &str) -> Result<Self, HistoryError> {
        let normalized = pattern.trim_start_matches("./");
        if normalized.is_empty() || normalized == "." {
            // `--path .` at the top of the working tree: everything.
            return Ok(Self::Everything);
        }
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

    /// Whether the pattern itself goes into a directory called `dist`.
    fn names_dist(&self) -> bool {
        let text = match self {
            Self::Prefix(prefix) => prefix.as_str(),
            Self::Glob(matcher) => matcher.glob().glob(),
            Self::Everything => return false,
        };
        text.split('/').any(|part| part == "dist")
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
            Self::Everything => true,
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
    fn verdicts_tell_excluded_from_unsupported() {
        let filter = PathFilter::new(["rs"], &["src".to_owned()])
            .unwrap()
            .with_known_extensions(["py"]);
        assert_eq!(filter.verdict("src/a.rs"), Verdict::Accepted);
        assert_eq!(filter.verdict("tests/a.rs"), Verdict::Excluded);
        assert_eq!(filter.verdict("src/a.py"), Verdict::Excluded);
        assert_eq!(filter.verdict("src/a.rb"), Verdict::Unsupported);
    }

    #[test]
    fn the_whole_repository_can_be_named() {
        assert!(filter(&["."]).accepts("deep/a.rs"));
        assert!(filter(&[""]).accepts("a.rs"));
    }

    #[test]
    fn pathspecs_resolve_against_the_prefix() {
        assert_eq!(resolve_pathspec("a.rs", "", None).unwrap(), "a.rs");
        assert_eq!(resolve_pathspec("./a.rs", "src", None).unwrap(), "src/a.rs");
        assert_eq!(resolve_pathspec("*.rs", "src", None).unwrap(), "src/*.rs");
        assert_eq!(resolve_pathspec("..", "src", None).unwrap(), "");
        assert_eq!(resolve_pathspec(".", "", None).unwrap(), "");
        assert_eq!(resolve_pathspec(":(top)x/y", "src", None).unwrap(), "x/y");
        assert_eq!(
            resolve_pathspec("*.rs", "src/[old]", None).unwrap(),
            "src/[[]old[]]/*.rs"
        );
        assert!(matches!(
            resolve_pathspec("..", "", None),
            Err(HistoryError::PathOutsideRepository { .. })
        ));
    }

    #[test]
    fn absolute_paths_must_be_inside_the_working_tree() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("src")).unwrap();
        let inside = dir.path().join("src");
        assert_eq!(
            resolve_pathspec(inside.to_str().unwrap(), "", Some(dir.path())).unwrap(),
            "src"
        );
        let elsewhere = tempfile::tempdir().unwrap();
        assert!(
            resolve_pathspec(elsewhere.path().to_str().unwrap(), "", Some(dir.path())).is_err()
        );
        assert!(resolve_pathspec(inside.to_str().unwrap(), "", None).is_err());
    }

    #[test]
    fn invalid_globs_are_reported_with_their_pattern() {
        let error = PathFilter::new(["rs"], &["src/[".to_owned()]).unwrap_err();
        assert!(
            matches!(error, HistoryError::InvalidPattern { ref pattern, .. } if pattern == "src/[")
        );
    }
}
