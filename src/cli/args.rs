use std::path::PathBuf;

use clap::{ArgGroup, Parser, ValueEnum};

use crate::extract::Language;
use crate::render::Format;

/// `git obit`: obituaries for deleted code.
///
/// Walks the first-parent history of the current branch, follows every function through
/// its life (birth, edits, renames, moves, death) and writes a dignified, slightly absurd
/// obituary for each one that died.
#[derive(Debug, Parser)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "each bool is one independent command-line flag, not hidden state"
)]
#[allow(
    clippy::doc_markdown,
    reason = "these comments are clap's --help text, where backticks would show literally"
)]
#[command(
    name = "git-obit",
    version,
    about = "Obituaries for deleted code",
    after_help = "Run as `git obit` once the git-obit binary is on your PATH. \
                  `git obit --help` is answered by git, which opens the man page: install it \
                  with `git-obit --generate man` (see the README). `git obit -h` always works.",
    group(
        ArgGroup::new("mode")
            .args(["name", "graveyard", "hall_of_fame", "census"])
            .multiple(false)
    )
)]
pub struct Args {
    /// Which history to report on: a revision (`v2.0`: the history up to v2.0) or a range
    /// (`v1.0..v2.0`, `main..HEAD`: only deaths in commits of that range count; lives are
    /// still traced from the beginning). Default: HEAD.
    #[arg(value_name = "REVISION-RANGE")]
    pub revisions: Option<String>,

    /// Write the obituary of a specific function, by simple or qualified name. Finds
    /// functions by their former names too. A function that is still alive gets a status
    /// report instead.
    #[arg(long, value_name = "NAME", value_parser = function_name)]
    pub name: Option<String>,

    /// Draw the cemetery: headstones with names and dates, the oldest graves at the back.
    #[arg(long)]
    pub graveyard: bool,

    /// Show the records: the oldest function, the shortest life, the most resurrections,
    /// and the person who buried the most.
    #[arg(long)]
    pub hall_of_fame: bool,

    /// Count the living and the dead: average age, births and deaths per month, causes.
    #[arg(long)]
    pub census: bool,

    /// Only count deaths on or after this day (YYYY-MM-DD).
    #[arg(long, value_name = "DATE")]
    pub since: Option<String>,

    /// Only count deaths on or before this day (YYYY-MM-DD).
    #[arg(long, value_name = "DATE")]
    pub until: Option<String>,

    /// Only look at files matching this path prefix or glob (repeatable).
    #[arg(long, value_name = "GLOB")]
    pub path: Vec<String>,

    /// Only look at these languages (comma-separated or repeated).
    #[arg(long, value_enum, value_delimiter = ',', value_name = "LANG")]
    pub lang: Vec<LanguageArg>,

    /// Only replay the newest N commits of the first-parent chain. Functions that already
    /// existed at the start of that window are recorded as inherited.
    #[arg(long, value_name = "N", value_parser = positive_number)]
    pub max_commits: Option<usize>,

    /// Output format.
    #[arg(long, value_enum, default_value_t = FormatArg::Terminal)]
    pub format: FormatArg,

    /// Replace every author name with "a developer".
    #[arg(long)]
    pub anonymous: bool,

    /// How many obituaries or graves to show (default: 10 obituaries, 24 graves). Not for
    /// --census or --hall-of-fame, which have no list to cut.
    #[arg(
        short = 'n',
        long,
        value_name = "N",
        value_parser = positive_number,
        conflicts_with_all = ["census", "hall_of_fame"]
    )]
    pub limit: Option<usize>,

    /// Only recognize renames that kept the body exactly. By default a function that was
    /// renamed and edited in the same commit is recognized by the similarity of its body.
    #[arg(long)]
    pub exact_renames: bool,

    /// Do not read or write the parse cache (results are identical, only slower).
    #[arg(long)]
    pub no_cache: bool,

    /// Delete the parse cache and exit. The cache lives in the operating system's cache
    /// directory (override with GIT_OBIT_CACHE_DIR; size limit GIT_OBIT_CACHE_MAX_MB,
    /// default 1024).
    #[arg(long, exclusive = true)]
    pub clear_cache: bool,

    /// Write a man page (`man`) or a shell completion script (`complete-bash`,
    /// `complete-zsh`, `complete-fish`, `complete-powershell`, `complete-elvish`) to
    /// standard output and exit.
    #[arg(long, value_enum, exclusive = true, value_name = "WHAT")]
    pub generate: Option<GenerateArg>,

    /// When to use colour.
    #[arg(long, value_enum, default_value_t = ColorArg::Auto, value_name = "WHEN")]
    pub color: ColorArg,

    /// The repository to read (any path inside it). Default: the repository git points at
    /// (`GIT_DIR`, as set by `git --git-dir=…`), or the one containing the current
    /// directory. Relative `--path` patterns are relative to this directory.
    #[arg(short = 'C', long = "repo", value_name = "PATH")]
    pub repo: Option<PathBuf>,
}

/// A `--name`: anything but nothing. `()` alone, or blanks, would match every function.
fn function_name(text: &str) -> Result<String, String> {
    if text.trim().trim_end_matches("()").trim().is_empty() {
        Err("the name is empty; give a function name such as `parse_config`".to_owned())
    } else {
        Ok(text.to_owned())
    }
}

/// A whole number of at least one, for `--limit` and `--max-commits`.
fn positive_number(text: &str) -> Result<usize, String> {
    match text.parse::<usize>() {
        Ok(0) => Err("must be at least 1".to_owned()),
        Ok(number) => Ok(number),
        Err(_) => Err(format!("`{text}` is not a whole number")),
    }
}

/// The languages of `--lang`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum LanguageArg {
    /// Rust
    Rust,
    /// Python
    Python,
    /// Go
    Go,
    /// Java
    Java,
    /// JavaScript (.js .jsx .mjs .cjs)
    Javascript,
    /// TypeScript (.ts .mts .cts .tsx)
    Typescript,
}

impl LanguageArg {
    /// The languages this choice stands for: `typescript` means TypeScript and TSX.
    #[must_use]
    pub fn languages(self) -> &'static [Language] {
        match self {
            Self::Rust => &[Language::Rust],
            Self::Python => &[Language::Python],
            Self::Go => &[Language::Go],
            Self::Java => &[Language::Java],
            Self::Javascript => &[Language::JavaScript],
            Self::Typescript => &[Language::TypeScript, Language::Tsx],
        }
    }
}

/// What `--generate` writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum GenerateArg {
    /// The man page, git-obit(1), in roff.
    Man,
    /// Completions for bash.
    CompleteBash,
    /// Completions for zsh.
    CompleteZsh,
    /// Completions for fish.
    CompleteFish,
    /// Completions for PowerShell.
    #[value(name = "complete-powershell")]
    CompletePowerShell,
    /// Completions for elvish.
    CompleteElvish,
}

/// The formats of `--format`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum FormatArg {
    /// Cards and tables for a terminal.
    Terminal,
    /// Markdown.
    Markdown,
    /// JSON with a versioned schema.
    Json,
}

impl From<FormatArg> for Format {
    fn from(arg: FormatArg) -> Self {
        match arg {
            FormatArg::Terminal => Self::Terminal,
            FormatArg::Markdown => Self::Markdown,
            FormatArg::Json => Self::Json,
        }
    }
}

/// The values of `--color`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum ColorArg {
    /// Colour if stdout is a terminal and `NO_COLOR` is unset.
    Auto,
    /// Always colour.
    Always,
    /// Never colour.
    Never,
}

/// What the user asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mode {
    /// The most recent deaths (the default).
    RecentDeaths,
    /// A specific function.
    Name(String),
    /// The cemetery.
    Graveyard,
    /// The records.
    HallOfFame,
    /// The demographics.
    Census,
}

impl Args {
    /// The selected mode; clap guarantees at most one was given.
    #[must_use]
    pub fn mode(&self) -> Mode {
        if let Some(name) = &self.name {
            Mode::Name(name.clone())
        } else if self.graveyard {
            Mode::Graveyard
        } else if self.hall_of_fame {
            Mode::HallOfFame
        } else if self.census {
            Mode::Census
        } else {
            Mode::RecentDeaths
        }
    }

    /// The languages to look at; empty means all.
    #[must_use]
    pub fn languages(&self) -> Vec<Language> {
        let mut languages: Vec<Language> = self
            .lang
            .iter()
            .flat_map(|arg| arg.languages().iter().copied())
            .collect();
        languages.sort_unstable();
        languages.dedup();
        languages
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(arguments: &[&str]) -> Result<Args, clap::Error> {
        Args::try_parse_from(std::iter::once("git-obit").chain(arguments.iter().copied()))
    }

    #[test]
    fn no_arguments_means_recent_deaths() {
        assert_eq!(parse(&[]).unwrap().mode(), Mode::RecentDeaths);
    }

    #[test]
    fn each_mode_flag_selects_its_mode() {
        assert_eq!(parse(&["--graveyard"]).unwrap().mode(), Mode::Graveyard);
        assert_eq!(parse(&["--hall-of-fame"]).unwrap().mode(), Mode::HallOfFame);
        assert_eq!(parse(&["--census"]).unwrap().mode(), Mode::Census);
        assert_eq!(
            parse(&["--name", "parse"]).unwrap().mode(),
            Mode::Name("parse".into())
        );
    }

    #[test]
    fn modes_are_mutually_exclusive() {
        assert!(parse(&["--graveyard", "--census"]).is_err());
        assert!(parse(&["--name", "x", "--hall-of-fame"]).is_err());
    }

    #[test]
    fn filters_and_formats_parse() {
        let args = parse(&[
            "--since",
            "2021-01-01",
            "--until",
            "2021-12-31",
            "--path",
            "src",
            "--path",
            "*.rs",
            "--lang",
            "rust,go",
            "--max-commits",
            "500",
            "--format",
            "json",
            "--anonymous",
            "-n",
            "3",
        ])
        .unwrap();
        assert_eq!(args.since.as_deref(), Some("2021-01-01"));
        assert_eq!(args.path, ["src", "*.rs"]);
        assert_eq!(args.languages(), [Language::Rust, Language::Go]);
        assert_eq!(args.max_commits, Some(500));
        assert_eq!(args.format, FormatArg::Json);
        assert!(args.anonymous);
        assert_eq!(args.limit, Some(3));
    }

    #[test]
    fn empty_names_and_pointless_limits_are_rejected() {
        assert!(parse(&["--name", ""]).is_err());
        assert!(parse(&["--name", " () "]).is_err());
        assert!(parse(&["--name", "f()"]).is_ok());
        assert!(parse(&["--census", "-n", "1"]).is_err());
        assert!(parse(&["--hall-of-fame", "--limit", "1"]).is_err());
        assert!(parse(&["--graveyard", "-n", "1"]).is_ok());
    }

    #[test]
    fn nonsense_values_are_rejected_by_the_parser() {
        assert!(parse(&["--max-commits", "0"]).is_err());
        assert!(parse(&["--limit", "0"]).is_err());
        assert!(parse(&["--format", "xml"]).is_err());
        assert!(parse(&["--lang", "cobol"]).is_err());
    }
}
