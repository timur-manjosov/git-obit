use std::sync::Arc;

use jiff::civil::Date;

use crate::chronicle::Chronicle;
use crate::lifecycle::CommitIdx;
use crate::obituary::Moment;

/// Which commits' events a report counts: an inclusive range of calendar days, in the
/// authors' own local dates, and optionally a revision range (`v1.0..v2.0`).
///
/// ```
/// use git_obit::stats::Window;
///
/// let window = Window::parse(Some("2021-01-01"), Some("2021-12-31"))?;
/// assert!(window.contains_date("2021-06-15".parse()?));
/// assert!(!window.contains_date("2022-01-01".parse()?));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Window {
    since: Option<Date>,
    until: Option<Date>,
    range: Option<Range>,
}

/// A revision range as membership of the analysed commits.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Range {
    /// The range as the user wrote it.
    spec: String,
    /// Indexed by [`CommitIdx`]: whether the commit belongs to the range.
    commits: Arc<[bool]>,
}

/// A `--since` / `--until` pair that does not describe a window.
#[derive(Debug, thiserror::Error)]
pub enum InvalidWindow {
    /// A value is not a `YYYY-MM-DD` date.
    #[error("`{value}` is not a date; expected YYYY-MM-DD, for example 2021-03-14")]
    Date {
        /// The value as given.
        value: String,
        /// Why it is not a date.
        #[source]
        source: jiff::Error,
    },
    /// The window ends before it begins.
    #[error("--since {since} is after --until {until}; did you swap them?")]
    Reversed {
        /// The first day.
        since: Date,
        /// The last day.
        until: Date,
    },
}

impl Window {
    /// A window that contains every day.
    #[must_use]
    pub fn unbounded() -> Self {
        Self::default()
    }

    /// Builds a window from optional `YYYY-MM-DD` bounds (both inclusive).
    ///
    /// # Errors
    ///
    /// [`InvalidWindow`] if a bound is not a valid date or the window ends before it
    /// begins.
    pub fn parse(since: Option<&str>, until: Option<&str>) -> Result<Self, InvalidWindow> {
        let parse = |value: &str| {
            value
                .trim()
                .parse::<Date>()
                .map_err(|source| InvalidWindow::Date {
                    value: value.to_owned(),
                    source,
                })
        };
        let window = Self {
            since: since.map(parse).transpose()?,
            until: until.map(parse).transpose()?,
            range: None,
        };
        if let (Some(since), Some(until)) = (window.since, window.until)
            && since > until
        {
            return Err(InvalidWindow::Reversed { since, until });
        }
        Ok(window)
    }

    /// Narrows the window to a revision range: `spec` as the user wrote it, `commits`
    /// indexed by [`CommitIdx`] (see
    /// [`Repository::range_membership`](crate::history::Repository::range_membership)).
    /// Commits past the end of `commits` are outside the range.
    #[must_use]
    pub fn with_range(mut self, spec: &str, commits: Vec<bool>) -> Self {
        self.range = Some(Range {
            spec: spec.to_owned(),
            commits: commits.into(),
        });
        self
    }

    /// The window in words, for messages: `between 2021-01-01 and 2021-12-31`,
    /// `since 2021-01-01`, `until 2021-12-31`, `in v1.0..v2.0`; `None` if unbounded.
    #[must_use]
    pub fn describe(&self) -> Option<String> {
        let days = match (self.since, self.until) {
            (Some(since), Some(until)) if since == until => Some(format!("on {since}")),
            (Some(since), Some(until)) => Some(format!("between {since} and {until}")),
            (Some(since), None) => Some(format!("since {since}")),
            (None, Some(until)) => Some(format!("until {until}")),
            (None, None) => None,
        };
        let range = self
            .range
            .as_ref()
            .map(|range| format!("in {}", range.spec));
        match (range, days) {
            (Some(range), Some(days)) => Some(format!("{range} {days}")),
            (range, days) => range.or(days),
        }
    }

    /// Whether the events of an analysed commit count: its date is inside the window and,
    /// with a revision range, the commit belongs to it.
    #[must_use]
    pub fn contains_commit(&self, chronicle: &Chronicle, commit: CommitIdx) -> bool {
        self.range
            .as_ref()
            .is_none_or(|range| range.commits.get(commit.index()).copied().unwrap_or(false))
            && self.contains(Moment::from_commit_time(chronicle.commit(commit).time))
    }

    /// Whether a calendar day lies inside the window.
    #[must_use]
    pub fn contains_date(&self, day: Date) -> bool {
        self.since.is_none_or(|since| day >= since) && self.until.is_none_or(|until| day <= until)
    }

    /// Whether a moment lies inside the window.
    #[must_use]
    pub fn contains(&self, moment: Moment) -> bool {
        self.contains_date(moment.date())
    }

    /// Whether the window restricts anything at all.
    #[must_use]
    pub fn is_bounded(&self) -> bool {
        self.since.is_some() || self.until.is_some() || self.range.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> Date {
        text.parse().unwrap()
    }

    #[test]
    fn unbounded_windows_contain_everything() {
        let window = Window::unbounded();
        assert!(window.contains_date(day("1999-01-01")));
        assert!(!window.is_bounded());
    }

    #[test]
    fn bounds_are_inclusive() {
        let window = Window::parse(Some("2021-03-14"), Some("2021-03-16")).unwrap();
        assert!(!window.contains_date(day("2021-03-13")));
        assert!(window.contains_date(day("2021-03-14")));
        assert!(window.contains_date(day("2021-03-16")));
        assert!(!window.contains_date(day("2021-03-17")));
    }

    #[test]
    fn one_sided_windows_work() {
        assert!(
            Window::parse(Some("2021-01-01"), None)
                .unwrap()
                .contains_date(day("2030-01-01"))
        );
        assert!(
            Window::parse(None, Some("2021-01-01"))
                .unwrap()
                .contains_date(day("2000-01-01"))
        );
    }

    #[test]
    fn reversed_windows_are_rejected() {
        let error = Window::parse(Some("2030-01-01"), Some("2000-01-01")).unwrap_err();
        assert!(matches!(error, InvalidWindow::Reversed { .. }));
        assert!(error.to_string().contains("swap"));
        assert!(Window::parse(Some("2021-01-01"), Some("2021-01-01")).is_ok());
    }

    #[test]
    fn windows_describe_themselves() {
        let describe = |since, until| Window::parse(since, until).unwrap().describe();
        assert_eq!(describe(None, None), None);
        assert_eq!(
            describe(Some("2021-01-01"), None).unwrap(),
            "since 2021-01-01"
        );
        assert_eq!(
            describe(None, Some("2021-01-01")).unwrap(),
            "until 2021-01-01"
        );
        assert_eq!(
            describe(Some("2021-01-01"), Some("2021-02-01")).unwrap(),
            "between 2021-01-01 and 2021-02-01"
        );
        assert_eq!(
            describe(Some("2021-01-01"), Some("2021-01-01")).unwrap(),
            "on 2021-01-01"
        );
    }

    #[test]
    fn nonsense_dates_are_rejected_with_a_helpful_message() {
        let error = Window::parse(Some("last tuesday"), None).unwrap_err();
        assert!(error.to_string().contains("YYYY-MM-DD"));
        assert!(Window::parse(Some("2021-13-45"), None).is_err());
    }
}
