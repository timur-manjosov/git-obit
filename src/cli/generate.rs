//! `--generate`: the man page and shell completion scripts, made from the same `clap`
//! definition as `--help`, so they cannot drift from the real options.

use std::io::{self, Write};

use clap::CommandFactory;
use clap_complete::Shell;

use super::args::{Args, GenerateArg};

/// The name the man page and the completions are written for.
const BIN_NAME: &str = "git-obit";

/// Writes what `what` asks for to `out`.
///
/// # Errors
///
/// Any error writing to `out`.
pub(super) fn write(what: GenerateArg, out: &mut dyn Write) -> io::Result<()> {
    let shell = match what {
        GenerateArg::Man => return man_page(out),
        GenerateArg::CompleteBash => Shell::Bash,
        GenerateArg::CompleteZsh => Shell::Zsh,
        GenerateArg::CompleteFish => Shell::Fish,
        GenerateArg::CompletePowerShell => Shell::PowerShell,
        GenerateArg::CompleteElvish => Shell::Elvish,
    };
    // Rendered into memory first: the generators treat a failed write as a bug and panic,
    // and `git-obit --generate complete-bash | head` must not.
    let mut script = Vec::new();
    clap_complete::generate(shell, &mut Args::command(), BIN_NAME, &mut script);
    if shell == Shell::Bash {
        script.extend_from_slice(GIT_SUBCOMMAND_BASH.as_bytes());
    }
    out.write_all(&script)
}

/// git's own bash completion completes `git obit …` by calling `_git_obit`, with the
/// command line in `words` and the cursor in `cword`; hand it to the `git-obit` completion
/// as if `git-obit …` had been typed.
const GIT_SUBCOMMAND_BASH: &str = r#"
# `git obit <Tab>`: git's completion calls _git_obit for the `obit` subcommand.
_git_obit() {
    local start=$(( ${__git_cmd_idx:-1} + 1 ))
    local COMP_WORDS=(git-obit "${words[@]:start}")
    local COMP_CWORD=$(( cword - start + 1 ))
    _git__obit git-obit "${COMP_WORDS[COMP_CWORD]}" "${COMP_WORDS[COMP_CWORD-1]}"
}
"#;

fn man_page(out: &mut dyn Write) -> io::Result<()> {
    let command = Args::command().name(BIN_NAME);
    let man = clap_mangen::Man::new(command).manual("Git Manual");
    let mut page = Vec::new();
    man.render(&mut page)?;
    page.extend_from_slice(EXTRA_SECTIONS.as_bytes());
    out.write_all(&page)
}

/// Sections `clap` knows nothing about, in roff.
const EXTRA_SECTIONS: &str = r".SH EXAMPLES
.TP
\fBgit obit\fR
The ten most recent deaths on the current branch.
.TP
\fBgit obit \-\-name parse_config\fR
The obituary of one function, or its status if it still lives.
.TP
\fBgit obit v1.0..v2.0 \-\-graveyard\fR
Statistics for the deaths between two releases.
.TP
\fBgit obit \-\-format json \-n 1000 > deaths.json\fR
Machine\-readable output (schema in docs/JSON.md).
.SH ENVIRONMENT
.TP
\fBGIT_DIR\fR
The repository to read when \fB\-C\fR is not given, as for any git command.
.TP
\fBGIT_OBIT_CACHE_DIR\fR
Where the parse cache lives. Default: the operating system's cache directory.
.TP
\fBGIT_OBIT_CACHE_MAX_MB\fR
Size limit of the parse cache in MiB (default 1024).
.TP
\fBNO_COLOR\fR, \fBCLICOLOR_FORCE\fR
Turn colour off or on when \fB\-\-color\fR is \fBauto\fR.
.SH FILES
The parse cache lives in \fBGIT_OBIT_CACHE_DIR\fR if set, otherwise in
\fI$XDG_CACHE_HOME/git\-obit\fR or \fI~/.cache/git\-obit\fR on Linux and other Unixes,
\fI~/Library/Caches/git\-obit\fR on macOS and \fI%LOCALAPPDATA%\\git\-obit\\cache\fR on Windows.
Deleting it is always safe; \fBgit obit \-\-clear\-cache\fR does so.
.SH NOTES
git\-obit only reads the repository and never uses the network.
.SH SEE ALSO
\fBgit\-log\fR(1), \fBgitrevisions\fR(7)
";

#[cfg(test)]
mod tests {
    use super::*;

    fn generated(what: GenerateArg) -> String {
        let mut out = Vec::new();
        write(what, &mut out).unwrap();
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn the_man_page_documents_every_option() {
        let page = generated(GenerateArg::Man);
        assert!(page.starts_with(".ie"), "{}", &page[..80]);
        assert!(page.contains(".TH git-obit 1"), "{page}");
        for argument in Args::command().get_arguments() {
            if let Some(long) = argument.get_long() {
                let roff = format!("\\-\\-{}", long.replace('-', "\\-"));
                assert!(page.contains(&roff), "--{long} is missing");
            }
        }
        assert!(page.contains(".SH ENVIRONMENT"));
    }

    #[test]
    fn every_shell_gets_a_script_for_git_obit() {
        for what in [
            GenerateArg::CompleteBash,
            GenerateArg::CompleteZsh,
            GenerateArg::CompleteFish,
            GenerateArg::CompletePowerShell,
            GenerateArg::CompleteElvish,
        ] {
            let script = generated(what);
            assert!(script.contains("git-obit"), "{what:?}");
            assert!(script.contains("graveyard"), "{what:?}");
        }
        assert!(generated(GenerateArg::CompleteBash).contains("_git_obit()"));
    }
}
