//! What the program may assume about the terminal it writes to.

use std::io::{self, IsTerminal};

use anstream::ColorChoice;

use crate::render::Styles;

use super::args::ColorArg;

/// Where warnings, notes and the progress bar go: standard error, with colour decided by
/// `anstream` for that stream.
///
/// The stream is deliberately *not* locked. `Stderr` takes its lock per write; holding
/// `stderr().lock()` for the whole run (as 0.1.0 did) blocks every other thread that writes
/// to stderr (an `eprintln!` in a rayon worker, a progress bar) until the program ends,
/// because the lock is reentrant only for the thread that holds it.
#[must_use]
pub fn diagnostics() -> anstream::AutoStream<io::Stderr> {
    anstream::AutoStream::auto(io::stderr())
}

/// The width used when stdout is not a terminal (pipes, files, CI logs).
const DEFAULT_WIDTH: usize = 80;

/// The terminal's width in columns, or 80 if stdout is not a terminal.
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

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn the_diagnostics_stream_leaves_stderr_to_other_threads() {
        let _diagnostics = super::diagnostics();
        let (done, finished) = mpsc::channel();
        std::thread::spawn(move || {
            drop(std::io::stderr().lock());
            let _ = done.send(());
        });
        assert!(
            finished.recv_timeout(Duration::from_secs(30)).is_ok(),
            "another thread could not lock stderr while the diagnostics stream was alive"
        );
    }
}
