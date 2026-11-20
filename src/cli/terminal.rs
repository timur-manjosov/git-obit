//! What the program may assume about the terminal it writes to.

use std::io::{self, IsTerminal};

use anstream::ColorChoice;

use crate::render::Styles;

use super::args::ColorArg;

/// The width used when stdout is not a terminal (pipes, files, CI logs).
const DEFAULT_WIDTH: usize = 80;

/// The terminal's width in columns, or [`DEFAULT_WIDTH`] if stdout is not a terminal.
#[must_use]
pub fn width() -> usize {
    terminal_size::terminal_size_of(io::stdout())
        .map_or(DEFAULT_WIDTH, |(columns, _)| usize::from(columns.0))
}

/// Resolves `--color`: `auto` honours `NO_COLOR`, `CLICOLOR`, `CLICOLOR_FORCE`, `TERM=dumb`
/// and whether stdout is a terminal, exactly like the rest of the Rust CLI ecosystem.
#[must_use]
pub fn color_choice(arg: ColorArg) -> ColorChoice {
    match arg {
        ColorArg::Always => ColorChoice::Always,
        ColorArg::Never => ColorChoice::Never,
        ColorArg::Auto => anstream::AutoStream::choice(&io::stdout()),
    }
}

/// The palette for a colour choice.
#[must_use]
pub fn styles_for(choice: ColorChoice) -> Styles {
    if choice == ColorChoice::Never {
        Styles::plain()
    } else {
        Styles::colored()
    }
}

/// Whether progress may be drawn on stderr.
#[must_use]
pub fn stderr_is_terminal() -> bool {
    io::stderr().is_terminal()
}
