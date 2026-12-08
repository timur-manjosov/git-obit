use std::io;

use crate::chronicle::ChronicleError;
use crate::history::HistoryError;
use crate::stats::InvalidWindow;

/// Everything that can make a `git obit` run fail.
#[derive(Debug, thiserror::Error)]
pub enum CliError {
    /// The repository could not be opened or read.
    #[error(transparent)]
    History(#[from] HistoryError),

    /// Replaying the history failed.
    #[error(transparent)]
    Chronicle(#[from] ChronicleError),

    /// `--since` or `--until` was not a date, or they were swapped.
    #[error(transparent)]
    Date(#[from] InvalidWindow),

    /// The history has files of a supported language, but `--path` / `--lang` left out
    /// every one of them.
    #[error(
        "{filters} matched no file in this history (left out {excluded} changes to files in a \
         supported language); paths are relative to the current directory, like git's"
    )]
    NothingMatched {
        /// The filters as typed, e.g. `--path nope`.
        filters: String,
        /// How many file changes the filters rejected.
        excluded: usize,
    },

    /// The only files in a supported language are build output (JavaScript or TypeScript
    /// under a `dist/` directory), which is left out unless asked for.
    #[error(
        "the only source files in this history are build output under dist/ ({excluded} \
         changes), which git-obit leaves out; pass `--path dist` to read them anyway"
    )]
    OnlyBuildOutput {
        /// How many file changes were left out.
        excluded: usize,
    },

    /// There is nothing to analyse: no file in the history has a supported extension.
    #[error("found no source files in a supported language ({languages}) in this history")]
    NoSupportedFiles {
        /// The supported languages, for the message.
        languages: String,
    },

    /// `--name` matched, but none of the matches died within `--since`/`--until`.
    #[error(
        "{matches} function(s) called `{query}` lived in this repository, but none of them died {scope}"
    )]
    NoDeathInScope {
        /// What the user asked for.
        query: String,
        /// How many functions answer to the name.
        matches: usize,
        /// The window in words.
        scope: String,
    },

    /// The report could not be written (a closed pipe, a full disk).
    #[error("could not write the report")]
    Output(#[from] io::Error),

    /// `GIT_OBIT_CACHE_MAX_MB` is not a number.
    #[error("GIT_OBIT_CACHE_MAX_MB must be a whole number of megabytes, not `{value}`")]
    InvalidCacheSize {
        /// The value found.
        value: String,
    },

    /// `--clear-cache` failed.
    #[error("could not clear the parse cache in {}", dir.display())]
    ClearCache {
        /// The cache directory.
        dir: std::path::PathBuf,
        /// What went wrong.
        #[source]
        source: io::Error,
    },

    /// `--name` matched nothing.
    #[error("no function called `{query}` has ever lived in this repository{}", did_you_mean(.suggestions))]
    NoSuchFunction {
        /// What the user asked for.
        query: String,
        /// Names that look similar.
        suggestions: Vec<String>,
    },
}

fn did_you_mean(suggestions: &[String]) -> String {
    if suggestions.is_empty() {
        return String::new();
    }
    let quoted: Vec<String> = suggestions.iter().map(|name| format!("`{name}`")).collect();
    format!(" (did you mean {}?)", quoted.join(" or "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggestions_are_offered_politely() {
        let error = CliError::NoSuchFunction {
            query: "parse_cfg".to_owned(),
            suggestions: vec!["parse_config".to_owned(), "parse_yaml".to_owned()],
        };
        assert_eq!(
            error.to_string(),
            "no function called `parse_cfg` has ever lived in this repository (did you mean `parse_config` or `parse_yaml`?)"
        );
    }

    #[test]
    fn filters_that_match_nothing_are_explained() {
        let error = CliError::NothingMatched {
            filters: "--path nope".to_owned(),
            excluded: 12,
        };
        assert!(error.to_string().starts_with("--path nope matched no file"));
    }

    #[test]
    fn no_suggestions_no_question() {
        let error = CliError::NoSuchFunction {
            query: "zzz".to_owned(),
            suggestions: Vec::new(),
        };
        assert!(!error.to_string().contains("did you mean"));
    }
}
