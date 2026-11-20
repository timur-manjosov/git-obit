use std::io;

use crate::chronicle::ChronicleError;
use crate::history::HistoryError;
use crate::stats::InvalidDate;

/// Everything that can make a `git obit` run fail.
#[derive(Debug, thiserror::Error)]
pub enum CliError {
    /// The repository could not be opened or read.
    #[error(transparent)]
    History(#[from] HistoryError),

    /// Replaying the history failed.
    #[error(transparent)]
    Chronicle(#[from] ChronicleError),

    /// `--since` or `--until` was not a date.
    #[error(transparent)]
    Date(#[from] InvalidDate),

    /// The report could not be written (a closed pipe, a full disk).
    #[error("could not write the report")]
    Output(#[from] io::Error),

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
    fn no_suggestions_no_question() {
        let error = CliError::NoSuchFunction {
            query: "zzz".to_owned(),
            suggestions: Vec::new(),
        };
        assert!(!error.to_string().contains("did you mean"));
    }
}
