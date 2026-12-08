//! Turning reports into output: a terminal card, Markdown, or JSON.
//!
//! Renderers are pure functions into an `impl Write`, which is what makes snapshot testing
//! trivial: tests render into a `Vec<u8>` with plain styles and compare text.

mod graveyard;
mod json;
mod layout;
mod markdown;
mod style;
mod terminal;

use std::io::{self, Write};

use crate::history::Horizon;
use crate::obituary::Obituary;
use crate::stats::{Census, Graveyard, HallOfFame};

pub use graveyard::{Line, STONE_WIDTH, Span, draw as draw_graveyard, plain as plain_drawing};
pub use json::{JsonRenderer, SCHEMA_VERSION};
pub use layout::{center, fit_centered, truncate, width_of, wrap};
pub use markdown::MarkdownRenderer;
pub use style::{Styles, Tone};
pub use terminal::{CARD_WIDTH, TerminalRenderer};

/// The output formats of `--format`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// Cards, tables and a cemetery, coloured if the terminal can take it.
    Terminal,
    /// Markdown.
    Markdown,
    /// JSON with a versioned schema.
    Json,
}

/// A list of obituaries and what the reader needs to know about where they come from.
#[derive(Clone, Debug)]
pub struct ObituaryReport<'a> {
    /// The repository's name.
    pub repository: &'a str,
    /// Whether the records reach back to the beginning.
    pub horizon: Horizon,
    /// How many commits were replayed.
    pub commits_analyzed: usize,
    /// All deaths in scope, of which `obituaries` shows some.
    pub total_deaths: usize,
    /// The obituaries (or status reports) to print.
    pub obituaries: &'a [Obituary],
    /// The `--name` the user asked for, if any.
    pub query: Option<&'a str>,
    /// Which deaths count, in words (`between 2021-01-01 and 2021-12-31`), if not all.
    pub scope: Option<String>,
}

/// One output format, for every kind of report.
pub trait Renderer {
    /// Obituaries, newest death first.
    ///
    /// # Errors
    ///
    /// Whatever the writer returns.
    fn obituaries(&self, report: &ObituaryReport<'_>, out: &mut dyn Write) -> io::Result<()>;

    /// The records.
    ///
    /// # Errors
    ///
    /// Whatever the writer returns.
    fn hall_of_fame(
        &self,
        repository: &str,
        hall: &HallOfFame,
        out: &mut dyn Write,
    ) -> io::Result<()>;

    /// The demographics.
    ///
    /// # Errors
    ///
    /// Whatever the writer returns.
    fn census(&self, census: &Census, out: &mut dyn Write) -> io::Result<()>;

    /// The cemetery.
    ///
    /// # Errors
    ///
    /// Whatever the writer returns.
    fn graveyard(&self, graveyard: &Graveyard, out: &mut dyn Write) -> io::Result<()>;
}

/// The renderer for `format`. `width` and `styles` matter only to [`Format::Terminal`].
#[must_use]
pub fn renderer(format: Format, width: usize, styles: Styles) -> Box<dyn Renderer> {
    match format {
        Format::Terminal => Box::new(TerminalRenderer::new(width, styles)),
        Format::Markdown => Box::new(MarkdownRenderer),
        Format::Json => Box::new(JsonRenderer),
    }
}
