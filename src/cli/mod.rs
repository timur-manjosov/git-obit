//! The command line: argument parsing and the program that runs behind it.
//!
//! [`Args`] is a `clap` derive struct; [`run`] takes the parsed arguments and an [`Output`]
//! (where to write, whether colour is wanted) and does everything else, which keeps it
//! testable in-process without spawning the binary.

mod app;
mod args;
mod error;
mod generate;
mod search;
pub mod terminal;

pub use app::{Output, run};
pub use args::{Args, ColorArg, FormatArg, GenerateArg, LanguageArg, Mode};
pub use error::CliError;
pub use search::{find as find_functions, suggestions};
