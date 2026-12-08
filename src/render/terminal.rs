//! Output for people at a terminal: obituary cards, the hall of fame, the census and the
//! cemetery, with colour when the caller asks for it.

use std::io::{self, Write};

use crate::history::Horizon;
use crate::obituary::{LedgerEntry, Obituary, thousands};
use crate::stats::{Census, Graveyard, HallOfFame, Holder, Honour};

use super::graveyard::{self, Line};
use super::layout::{center, hang, truncate, truncate_left, width_of, wrap};
use super::style::{Styles, Tone};
use super::{ObituaryReport, Renderer};

/// The width of an obituary card: that of a newspaper column.
pub const CARD_WIDTH: usize = 60;
/// Obituary cards never get narrower than this, even on a tiny terminal.
const MIN_CARD_WIDTH: usize = 36;
/// How many months the census chart shows.
const CHART_MONTHS: usize = 24;
/// Width of one bar of the census chart.
const BAR_WIDTH: usize = 18;
/// How many causes of death the census lists.
const CAUSES_SHOWN: usize = 8;

/// Writes human-friendly, optionally coloured output.
#[derive(Clone, Copy, Debug)]
pub struct TerminalRenderer {
    width: usize,
    styles: Styles,
}

impl TerminalRenderer {
    /// A renderer for a terminal `width` columns wide.
    #[must_use]
    pub fn new(width: usize, styles: Styles) -> Self {
        Self { width, styles }
    }

    fn card_width(self) -> usize {
        self.width.clamp(MIN_CARD_WIDTH, CARD_WIDTH)
    }

    fn rule(self, character: char, width: usize) -> String {
        self.styles
            .paint(Tone::Rule, &character.to_string().repeat(width))
    }

    fn centered(self, tone: Tone, text: &str, width: usize) -> Vec<String> {
        wrap(text, width)
            .iter()
            .map(|line| self.styles.paint(tone, &center(line, width)))
            .collect()
    }

    fn paragraphs(paragraphs: &[String], width: usize) -> Vec<String> {
        let mut lines = Vec::new();
        for (index, paragraph) in paragraphs.iter().enumerate() {
            if index > 0 {
                lines.push(String::new());
            }
            lines.extend(wrap(paragraph, width));
        }
        lines
    }

    fn ledger(self, entries: &[LedgerEntry], width: usize) -> Vec<String> {
        let label_column = entries
            .iter()
            .map(|entry| width_of(entry.label) + 2)
            .max()
            .unwrap_or(0);
        entries
            .iter()
            .flat_map(|entry| {
                let label = format!("{}:", entry.label);
                hang(&label, &entry.value, label_column, width)
            })
            .map(|(head, text)| format!("{}{text}", self.styles.paint(Tone::Label, &head)))
            .collect()
    }

    /// One obituary as a newspaper-style card.
    fn card(self, obituary: &Obituary) -> Vec<String> {
        let width = self.card_width();
        let mut lines = vec![self.rule('─', width)];
        lines.extend(self.centered(Tone::Banner, &obituary.banner, width));
        let title = fit_title(
            &obituary.title,
            obituary.facts.keyword,
            &obituary.facts.qualified_name,
            width,
        );
        lines.push(self.styles.paint(Tone::Title, &center(&title, width)));
        if width_of(&obituary.subtitle) <= width {
            lines.extend(self.centered(Tone::Subtitle, &obituary.subtitle, width));
        } else {
            let location = truncate_left(&obituary.location, width);
            lines.push(self.styles.paint(Tone::Subtitle, &center(&location, width)));
            lines.extend(self.centered(Tone::Subtitle, &obituary.lifetime, width));
        }
        lines.push(self.rule('─', width));

        lines.extend(Self::paragraphs(&obituary.lead, width));
        lines.push(String::new());
        lines.extend(self.ledger(&obituary.ledger, width));
        if !obituary.kin.is_empty() {
            lines.push(String::new());
            lines.extend(Self::paragraphs(&obituary.kin, width));
        }
        lines.extend(self.centered(Tone::Emphasis, &obituary.valediction, width));
        if let Some(epigram) = &obituary.epigram {
            lines.push(String::new());
            lines.extend(self.centered(Tone::Dim, epigram, width));
        }
        lines.push(self.rule('─', width));
        lines
    }

    fn banner(self, text: &str, width: usize) -> Vec<String> {
        vec![
            self.rule('═', width),
            self.styles.paint(Tone::Title, &center(text, width)),
            self.rule('═', width),
        ]
    }

    fn honour(self, honour: &Honour, width: usize) -> Vec<String> {
        let heading = format!(
            "{} {}",
            self.styles.paint(Tone::Flower, "★"),
            self.styles.paint(Tone::Title, honour.title.heading())
        );
        let criterion = self
            .styles
            .paint(Tone::Dim, &format!("· {}", honour.title.criterion()));
        let mut lines = vec![format!("{heading} {criterion}")];
        let (holder, detail) = match &honour.holder {
            Holder::Function { card, measure } => (
                format!("{}()  ·  {measure}", card.name),
                format!("{}  ·  born {}", card.path, card.born),
            ),
            Holder::Person { name, burials } => (
                format!("{name}  ·  {} burials", thousands(u64::from(*burials))),
                String::new(),
            ),
            Holder::Commit {
                short_id,
                headline,
                author,
                date,
                casualties,
            } => (
                format!("commit {short_id}  ·  {casualties} casualties"),
                format!("{date}  ·  {author}  ·  \"{}\"", truncate(headline, 60)),
            ),
        };
        for line in wrap(&holder, width.saturating_sub(2)) {
            lines.push(format!("  {}", self.styles.paint(Tone::Plain, &line)));
        }
        for line in wrap(&detail, width.saturating_sub(2))
            .into_iter()
            .filter(|l| !l.is_empty())
        {
            lines.push(format!("  {}", self.styles.paint(Tone::Dim, &line)));
        }
        for line in wrap(&honour.citation, width.saturating_sub(2)) {
            lines.push(format!("  {}", self.styles.paint(Tone::Emphasis, &line)));
        }
        lines
    }

    fn bar(self, value: u32, max: u32, tone: Tone) -> String {
        let filled = if value == 0 || max == 0 {
            0
        } else {
            ((u64::from(value) * BAR_WIDTH as u64).div_ceil(u64::from(max)) as usize)
                .clamp(1, BAR_WIDTH)
        };
        let bar = "█".repeat(filled);
        format!(
            "{}{}",
            self.styles.paint(tone, &bar),
            " ".repeat(BAR_WIDTH - filled)
        )
    }

    fn paint_drawing(self, lines: &[Line]) -> Vec<String> {
        lines
            .iter()
            .map(|line| {
                let text: String = line
                    .iter()
                    .map(|span| self.styles.paint(span.tone, &span.text))
                    .collect();
                // Plain output must not end in invisible spaces.
                if self.styles.is_colored() {
                    text
                } else {
                    text.trim_end().to_owned()
                }
            })
            .collect()
    }
}

impl Renderer for TerminalRenderer {
    fn obituaries(&self, report: &ObituaryReport<'_>, out: &mut dyn Write) -> io::Result<()> {
        for (index, obituary) in report.obituaries.iter().enumerate() {
            if index > 0 {
                writeln!(out)?;
            }
            for line in self.card(obituary) {
                writeln!(out, "{line}")?;
            }
        }
        let note = obituary_footer(report);
        if report.obituaries.is_empty() || report.query.is_none() {
            writeln!(out)?;
            writeln!(out, "{}", self.styles.paint(Tone::Dim, &note))?;
        }
        Ok(())
    }

    fn hall_of_fame(
        &self,
        repository: &str,
        hall: &HallOfFame,
        out: &mut dyn Write,
    ) -> io::Result<()> {
        let width = self.card_width();
        for line in self.banner(&format!("HALL OF FAME · {repository}"), width) {
            writeln!(out, "{line}")?;
        }
        if hall.honours.is_empty() {
            writeln!(
                out,
                "\nNobody has earned a record yet. Give them time, and commits."
            )?;
        }
        for honour in &hall.honours {
            writeln!(out)?;
            for line in self.honour(honour, width) {
                writeln!(out, "{line}")?;
            }
        }
        if hall.history_is_partial {
            writeln!(out)?;
            writeln!(
                out,
                "{}",
                self.styles.paint(
                    Tone::Dim,
                    "The records begin mid-history: ages are lower bounds."
                )
            )?;
        }
        Ok(())
    }

    fn census(&self, census: &Census, out: &mut dyn Write) -> io::Result<()> {
        let width = self.card_width().max(48);
        let heading = format!(
            "CENSUS OF {}{}",
            census.repository.to_uppercase(),
            census
                .as_of
                .as_ref()
                .map_or_else(String::new, |date| format!(" · as of {date}"))
        );
        for line in self.banner(&heading, width) {
            writeln!(out, "{line}")?;
        }
        self.census_summary(census, out)?;
        self.census_languages(census, out)?;
        self.census_months(census, out)?;
        self.census_causes(census, out)?;
        if census.history_is_partial {
            writeln!(out)?;
            writeln!(
                out,
                "{}",
                self.styles.paint(
                    Tone::Dim,
                    "The records begin mid-history: births before then are not counted."
                )
            )?;
        }
        Ok(())
    }

    fn graveyard(&self, graveyard: &Graveyard, out: &mut dyn Write) -> io::Result<()> {
        let drawing = graveyard::draw(graveyard, self.width);
        for line in self.paint_drawing(&drawing) {
            writeln!(out, "{line}")?;
        }
        Ok(())
    }
}

impl TerminalRenderer {
    fn census_summary(self, census: &Census, out: &mut dyn Write) -> io::Result<()> {
        let row = |label: &str, value: String| {
            format!(
                "{} {value}",
                self.styles.paint(Tone::Label, &format!("{label:<24}"))
            )
        };
        writeln!(out)?;
        writeln!(
            out,
            "{}",
            row(
                "Population",
                format!(
                    "{} living, {} deceased",
                    thousands(census.living),
                    thousands(census.dead)
                )
            )
        )?;
        writeln!(
            out,
            "{}",
            row(
                "Residences",
                format!(
                    "{} files with at least one resident",
                    thousands(census.files_inhabited)
                )
            )
        )?;
        writeln!(
            out,
            "{}",
            row(
                "Age of the living",
                format!(
                    "{:.0} days on average, {} at the median",
                    census.average_age_days, census.median_age_days
                )
            )
        )?;
        if let Some(expectancy) = census.life_expectancy_days {
            writeln!(
                out,
                "{}",
                row("Life expectancy", format!("{expectancy:.0} days"))
            )?;
        }
        if let Some(infant) = census.infant_mortality_percent {
            writeln!(
                out,
                "{}",
                row(
                    "Infant mortality",
                    format!("{infant:.1}% die within a week")
                )
            )?;
        }
        if let Some(file) = &census.busiest_file {
            writeln!(
                out,
                "{}",
                row(
                    "Most populous file",
                    format!("{} ({} residents)", file.path, file.functions)
                )
            )?;
        }
        if let Some(file) = &census.deadliest_file {
            writeln!(
                out,
                "{}",
                row(
                    "Deadliest file",
                    format!("{} ({} casualties)", file.path, file.functions)
                )
            )?;
        }
        Ok(())
    }

    fn census_languages(self, census: &Census, out: &mut dyn Write) -> io::Result<()> {
        if census.by_language.len() < 2 {
            return Ok(());
        }
        writeln!(out)?;
        writeln!(out, "{}", self.styles.paint(Tone::Label, "By language"))?;
        for count in &census.by_language {
            writeln!(
                out,
                "  {:<8} {:>6} living {:>8} deceased",
                count.language.name(),
                count.living,
                count.dead
            )?;
        }
        Ok(())
    }

    fn census_months(self, census: &Census, out: &mut dyn Write) -> io::Result<()> {
        if census.monthly.is_empty() {
            return Ok(());
        }
        let shown = &census.monthly[census.monthly.len().saturating_sub(CHART_MONTHS)..];
        let max = shown
            .iter()
            .map(|m| m.births.max(m.deaths))
            .max()
            .unwrap_or(0);
        writeln!(out)?;
        writeln!(
            out,
            "{}",
            self.styles.paint(
                Tone::Label,
                &format!(
                    "Births and deaths per month (latest {} of {})",
                    shown.len(),
                    census.monthly.len()
                )
            )
        )?;
        for month in shown {
            writeln!(
                out,
                "  {}  {:>5} {}  {:>5} {}",
                month.month,
                month.births,
                self.bar(month.births, max, Tone::Good),
                month.deaths,
                self.bar(month.deaths, max, Tone::Bad),
            )?;
        }
        Ok(())
    }

    fn census_causes(self, census: &Census, out: &mut dyn Write) -> io::Result<()> {
        if census.causes.is_empty() {
            return Ok(());
        }
        let max = census.causes.iter().map(|c| c.deaths).max().unwrap_or(0);
        writeln!(out)?;
        writeln!(out, "{}", self.styles.paint(Tone::Label, "Causes of death"))?;
        for cause in census.causes.iter().take(CAUSES_SHOWN) {
            writeln!(
                out,
                "  {:<42} {:>5} {}",
                cause.label,
                cause.deaths,
                self.bar(cause.deaths, max, Tone::Bad)
            )?;
        }
        Ok(())
    }
}

/// The name line of a card. A title that is too wide for the card first loses its scope
/// (`fn …::name()`), and if even that does not fit it is left on one line to overflow:
/// a name is never broken in the middle.
fn fit_title(title: &str, keyword: Option<&str>, qualified_name: &str, width: usize) -> String {
    if width_of(title) <= width {
        return title.to_owned();
    }
    let (scope, name) = match qualified_name.rfind(['.', ':']) {
        Some(split) => (&qualified_name[..=split], &qualified_name[split + 1..]),
        None => ("", qualified_name),
    };
    let separator = if scope.ends_with("::") {
        "::"
    } else if scope.is_empty() {
        ""
    } else {
        "."
    };
    let elided = if scope.is_empty() {
        String::new()
    } else {
        format!("…{separator}")
    };
    match keyword {
        Some(keyword) => format!("{keyword} {elided}{name}()"),
        None => format!("{elided}{name}()"),
    }
}

fn obituary_footer(report: &ObituaryReport<'_>) -> String {
    let history = match report.horizon {
        Horizon::Root => String::new(),
        Horizon::Shallow => {
            " History is incomplete (shallow clone): some ages are lower bounds.".to_owned()
        }
        Horizon::Truncated => {
            " History was truncated (--max-commits): some ages are lower bounds.".to_owned()
        }
    };
    if report.total_deaths == 0 && report.query.is_none() {
        return match &report.scope {
            Some(scope) => format!(
                "Nobody died in {} {scope}. The undertaker took the time off.{history}",
                report.repository
            ),
            None => format!(
                "Nobody has died in {} yet. The undertaker is bored.{history}",
                report.repository
            ),
        };
    }
    match report.query {
        Some(query) => format!(
            "Obituaries matching \"{query}\" in {}.{history}",
            report.repository
        ),
        None => format!(
            "Showing {} of {} deaths in {}. Try --graveyard, --hall-of-fame or --census.{history}",
            thousands(report.obituaries.len() as u64),
            thousands(report.total_deaths as u64),
            report.repository
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bars_scale_and_never_vanish_for_nonzero_values() {
        let renderer = TerminalRenderer::new(80, Styles::plain());
        assert_eq!(renderer.bar(0, 10, Tone::Good).trim(), "");
        assert_eq!(
            renderer.bar(1, 1000, Tone::Good).trim_end().chars().count(),
            1
        );
        assert_eq!(renderer.bar(10, 10, Tone::Good).chars().count(), BAR_WIDTH);
        assert!(
            renderer
                .bar(5, 10, Tone::Good)
                .chars()
                .filter(|&c| c == '█')
                .count()
                >= BAR_WIDTH / 2
        );
    }

    #[test]
    fn titles_that_fit_are_left_alone() {
        assert_eq!(
            fit_title("fn parse()", Some("fn"), "parse", 60),
            "fn parse()"
        );
    }

    #[test]
    fn titles_that_do_not_fit_lose_their_scope_before_anything_else() {
        let qualified = "tests::syntax_errors_are_flagged_but_both_functions_survive";
        let title = format!("fn {qualified}()");
        assert_eq!(
            fit_title(&title, Some("fn"), qualified, 60),
            "fn …::syntax_errors_are_flagged_but_both_functions_survive()"
        );
        assert_eq!(
            fit_title("def Config.parse()", Some("def"), "Config.parse", 8),
            "def ….parse()"
        );
        assert_eq!(
            fit_title("Outer.inner()", None, "Outer.inner", 5),
            "….inner()"
        );
    }

    #[test]
    fn cards_shrink_on_narrow_terminals_but_not_below_a_floor() {
        assert_eq!(
            TerminalRenderer::new(200, Styles::plain()).card_width(),
            CARD_WIDTH
        );
        assert_eq!(TerminalRenderer::new(50, Styles::plain()).card_width(), 50);
        assert_eq!(
            TerminalRenderer::new(10, Styles::plain()).card_width(),
            MIN_CARD_WIDTH
        );
    }
}
