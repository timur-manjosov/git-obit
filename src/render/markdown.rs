//! Markdown output, for pasting into READMEs, issues and wikis.

use std::io::{self, Write};

use crate::obituary::Obituary;
use crate::stats::{Census, Graveyard, HallOfFame, Holder};

use super::graveyard;
use super::{ObituaryReport, Renderer};

/// Width at which the cemetery is drawn inside a code block.
const GRAVEYARD_WIDTH: usize = 80;

/// Writes Markdown.
#[derive(Clone, Copy, Debug, Default)]
pub struct MarkdownRenderer;

/// Escapes characters that Markdown would otherwise interpret: function names are full of
/// underscores and asterisks.
///
/// `@mentions` are neutralized with a zero-width space after the `@` (`@&#8203;name`), the
/// same trick release-note bots use: pasted into a GitHub issue, an obituary quoting
/// "thanks @octocat" must not notify octocat. A backslash does not help here, because
/// GitHub links mentions after Markdown has been rendered.
fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len() + 8);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if matches!(c, '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '|') {
            escaped.push('\\');
        }
        escaped.push(c);
        if c == '@' && chars.peek().is_some_and(|next| next.is_alphanumeric()) {
            escaped.push_str("&#8203;");
        }
    }
    escaped
}

/// `IN LOVING MEMORY OF` → `In loving memory of`.
fn sentence_case(text: &str) -> String {
    let lower = text.to_lowercase();
    let mut chars = lower.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

fn code(text: &str) -> String {
    if text.contains('`') {
        format!("`` {text} ``")
    } else {
        format!("`{text}`")
    }
}

fn obituary(out: &mut dyn Write, obituary: &Obituary) -> io::Result<()> {
    writeln!(
        out,
        "### {} {}\n",
        escape(&sentence_case(&obituary.banner)),
        code(&obituary.title)
    )?;
    writeln!(out, "*{}*\n", escape(&obituary.subtitle))?;
    for paragraph in &obituary.lead {
        writeln!(out, "{}\n", escape(paragraph))?;
    }
    writeln!(out, "| | |\n|---|---|")?;
    for entry in &obituary.ledger {
        writeln!(out, "| **{}** | {} |", entry.label, escape(&entry.value))?;
    }
    writeln!(out)?;
    for paragraph in &obituary.kin {
        writeln!(out, "{}\n", escape(paragraph))?;
    }
    writeln!(out, "> *{}*", escape(&obituary.valediction))?;
    if let Some(epigram) = &obituary.epigram {
        writeln!(out, ">\n> {}", escape(epigram))?;
    }
    Ok(())
}

impl Renderer for MarkdownRenderer {
    fn obituaries(&self, report: &ObituaryReport<'_>, out: &mut dyn Write) -> io::Result<()> {
        if report.query.is_none() {
            writeln!(out, "## Recent deaths in {}\n", escape(report.repository))?;
        }
        if report.obituaries.is_empty() {
            match &report.scope {
                Some(scope) => writeln!(
                    out,
                    "*Nobody died here {}. The undertaker took the time off.*",
                    escape(scope)
                )?,
                None => writeln!(out, "*Nobody has died here yet. The undertaker is bored.*")?,
            }
        }
        for (index, entry) in report.obituaries.iter().enumerate() {
            if index > 0 {
                writeln!(out, "\n---\n")?;
            }
            obituary(out, entry)?;
        }
        if report.query.is_none() && report.total_deaths > report.obituaries.len() {
            writeln!(
                out,
                "\n*{} of {} deaths shown.*",
                report.obituaries.len(),
                report.total_deaths
            )?;
        }
        Ok(())
    }

    fn hall_of_fame(
        &self,
        repository: &str,
        hall: &HallOfFame,
        out: &mut dyn Write,
    ) -> io::Result<()> {
        writeln!(out, "## Hall of fame: {}\n", escape(repository))?;
        for honour in &hall.honours {
            writeln!(out, "### ★ {}\n", honour.title.heading())?;
            writeln!(out, "*{}*\n", honour.title.criterion())?;
            match &honour.holder {
                Holder::Function { card, measure } => writeln!(
                    out,
                    "**{}** · {} · {} · born {}\n",
                    code(&format!("{}()", card.name)),
                    escape(measure),
                    code(&card.path),
                    card.born
                )?,
                Holder::Person { name, burials } => {
                    writeln!(out, "**{}** · {burials} burials\n", escape(name))?;
                }
                Holder::Commit {
                    short_id,
                    headline,
                    author,
                    date,
                    casualties,
                } => writeln!(
                    out,
                    "**commit {}** · {casualties} casualties · {date} · {} · \"{}\"\n",
                    code(short_id),
                    escape(author),
                    escape(headline)
                )?,
            }
            writeln!(out, "> {}\n", escape(&honour.citation))?;
        }
        if hall.history_is_partial {
            writeln!(
                out,
                "*The records begin mid-history: ages are lower bounds.*"
            )?;
        }
        Ok(())
    }

    fn census(&self, census: &Census, out: &mut dyn Write) -> io::Result<()> {
        writeln!(out, "## Census of {}\n", escape(&census.repository))?;
        if let Some(date) = &census.as_of {
            writeln!(out, "*As of {date}.*\n")?;
        }
        writeln!(out, "| | |\n|---|---|")?;
        writeln!(out, "| **Living** | {} |", census.living)?;
        writeln!(out, "| **Deceased** | {} |", census.dead)?;
        writeln!(
            out,
            "| **Files with residents** | {} |",
            census.files_inhabited
        )?;
        writeln!(
            out,
            "| **Mean age of the living** | {:.0} days |",
            census.average_age_days
        )?;
        writeln!(
            out,
            "| **Median age of the living** | {} days |",
            census.median_age_days
        )?;
        if let Some(expectancy) = census.life_expectancy_days {
            writeln!(out, "| **Life expectancy** | {expectancy:.0} days |")?;
        }
        if let Some(infant) = census.infant_mortality_percent {
            writeln!(out, "| **Infant mortality** | {infant:.1}% |")?;
        }
        if !census.causes.is_empty() {
            writeln!(
                out,
                "\n### Causes of death\n\n| Cause | Deaths |\n|---|---|"
            )?;
            for cause in &census.causes {
                writeln!(out, "| {} | {} |", escape(cause.label), cause.deaths)?;
            }
        }
        if !census.monthly.is_empty() {
            writeln!(
                out,
                "\n### Births and deaths per month\n\n| Month | Births | Deaths |\n|---|---|---|"
            )?;
            for month in &census.monthly {
                writeln!(
                    out,
                    "| {} | {} | {} |",
                    month.month, month.births, month.deaths
                )?;
            }
        }
        Ok(())
    }

    fn graveyard(&self, graveyard: &Graveyard, out: &mut dyn Write) -> io::Result<()> {
        let drawing = graveyard::plain(&graveyard::draw(graveyard, GRAVEYARD_WIDTH));
        writeln!(out, "```text\n{drawing}\n```")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_metacharacters_are_escaped() {
        assert_eq!(
            escape("parse_legacy_config() | *x*"),
            "parse\\_legacy\\_config() \\| \\*x\\*"
        );
    }

    #[test]
    fn mentions_are_neutralized() {
        assert_eq!(escape("thanks @octocat"), "thanks @&#8203;octocat");
        assert_eq!(escape("@org/team"), "@&#8203;org/team");
        assert_eq!(escape("a @ b"), "a @ b");
    }

    #[test]
    fn banners_become_sentences() {
        assert_eq!(sentence_case("IN LOVING MEMORY OF"), "In loving memory of");
        assert_eq!(sentence_case(""), "");
    }

    #[test]
    fn code_spans_survive_backticks_in_the_text() {
        assert_eq!(code("fn a()"), "`fn a()`");
        assert_eq!(code("a`b"), "`` a`b ``");
    }
}
