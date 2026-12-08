//! The `git-obit` binary. With the executable on `PATH`, `git obit` just works:
//! git runs any `git-<name>` executable as the subcommand `<name>`.

use std::io::{self, Write};
use std::process::ExitCode;

use anyhow::Context as _;
use clap::Parser;

use git_obit::cli::{self, Args, Output};

fn main() -> ExitCode {
    match try_main() {
        Ok(()) => ExitCode::SUCCESS,
        // `git obit | head` closes the pipe early; that is not a failure.
        Err(error) if is_broken_pipe(&error) => ExitCode::SUCCESS,
        Err(error) => {
            // If stderr itself is gone there is nobody left to tell.
            let _ = writeln!(io::stderr(), "error: {error:#}");
            ExitCode::FAILURE
        }
    }
}

fn try_main() -> anyhow::Result<()> {
    let args = Args::parse();
    let choice = cli::terminal::color_choice(args.color);
    let styles = cli::terminal::styles_for(choice);
    let width = cli::terminal::width();

    let stdout = io::stdout();
    let mut out = anstream::AutoStream::new(stdout.lock(), choice);
    // Not locked for the whole run: see `diagnostics`.
    let mut diagnostics = cli::terminal::diagnostics();
    let mut output = Output {
        out: &mut out,
        diagnostics: &mut diagnostics,
        styles,
        width,
        show_progress: cli::terminal::stderr_is_terminal(),
    };
    cli::run(&args, &mut output).context("git obit failed")?;
    out.flush().context("could not flush the report")
}

fn is_broken_pipe(error: &anyhow::Error) -> bool {
    error
        .chain()
        .filter_map(|cause| cause.downcast_ref::<io::Error>())
        .any(|cause| cause.kind() == io::ErrorKind::BrokenPipe)
}
