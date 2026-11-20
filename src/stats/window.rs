use jiff::civil::Date;

use crate::obituary::Moment;

/// An inclusive range of calendar days, in the authors' own local dates.
///
/// ```
/// use git_obit::stats::Window;
///
/// let window = Window::parse(Some("2021-01-01"), Some("2021-12-31"))?;
/// assert!(window.contains_date("2021-06-15".parse()?));
/// assert!(!window.contains_date("2022-01-01".parse()?));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Window {
    since: Option<Date>,
    until: Option<Date>,
}

/// A `--since` or `--until` value that is not a `YYYY-MM-DD` date.
#[derive(Debug, thiserror::Error)]
#[error("`{value}` is not a date; expected YYYY-MM-DD, for example 2021-03-14")]
pub struct InvalidDate {
    value: String,
    #[source]
    source: jiff::Error,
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
    /// [`InvalidDate`] if a bound is not a valid date.
    pub fn parse(since: Option<&str>, until: Option<&str>) -> Result<Self, InvalidDate> {
        let parse = |value: &str| {
            value.trim().parse::<Date>().map_err(|source| InvalidDate {
                value: value.to_owned(),
                source,
            })
        };
        Ok(Self {
            since: since.map(parse).transpose()?,
            until: until.map(parse).transpose()?,
        })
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
        self.since.is_some() || self.until.is_some()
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
    fn nonsense_dates_are_rejected_with_a_helpful_message() {
        let error = Window::parse(Some("last tuesday"), None).unwrap_err();
        assert!(error.to_string().contains("YYYY-MM-DD"));
        assert!(Window::parse(Some("2021-13-45"), None).is_err());
    }
}
