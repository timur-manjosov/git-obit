//! The program: what each mode does, from opened repository to written report.

use std::io::Write;
use std::path::PathBuf;

use indicatif::{ProgressBar, ProgressDrawTarget, ProgressStyle};

use crate::chronicle::{
    self, CacheSettings, Chronicle, ChronicleError, DEFAULT_CACHE_BYTES, Options, Progress,
};
use crate::extract::Language;
use crate::history::{HistoryError, Horizon, Repository, resolve_pathspec};
use crate::lifecycle::Life;
use crate::obituary::{self, Obituary, Settings};
use crate::render::{self, ObituaryReport, Renderer, Styles};
use crate::stats::{self, DEFAULT_PLOTS, Window};

use super::args::{Args, Mode};
use super::error::CliError;
use super::search;

/// How many recent deaths `git obit` shows by default.
const DEFAULT_RECENT_DEATHS: usize = 10;
/// How many matches `--name` shows by default.
const DEFAULT_NAME_MATCHES: usize = 5;

/// Where the program writes and how it should look.
pub struct Output<'a> {
    /// The report goes here.
    pub out: &'a mut dyn Write,
    /// Warnings and notes go here.
    pub diagnostics: &'a mut dyn Write,
    /// Colours, or none.
    pub styles: Styles,
    /// Terminal width in columns.
    pub width: usize,
    /// Whether to draw a progress bar on stderr during long replays.
    pub show_progress: bool,
}

/// Runs `git obit` as described by `args`.
///
/// # Errors
///
/// [`CliError`] if the repository cannot be read, a date or `--name` is invalid, or the
/// report cannot be written.
pub fn run(args: &Args, output: &mut Output<'_>) -> Result<(), CliError> {
    if args.clear_cache {
        return clear_parse_cache(output);
    }
    if let Some(what) = args.generate {
        return Ok(super::generate::write(what, output.out)?);
    }
    let mut window = Window::parse(args.since.as_deref(), args.until.as_deref())?;
    // Without `-C`, behave like any git subcommand: `GIT_DIR` first, then discovery from
    // the current directory. With `-C`, the user named the repository; that wins.
    let start = args.repo.clone().unwrap_or_else(|| PathBuf::from("."));
    let repository = match &args.repo {
        Some(path) => Repository::open(path)?,
        None => Repository::open_from_environment(&start)?,
    };
    let prefix = repository.prefix_of(&start).unwrap_or_default();
    let paths = args
        .path
        .iter()
        .map(|pattern| resolve_pathspec(pattern, &prefix, repository.workdir()))
        .collect::<Result<Vec<_>, _>>()?;
    let revisions = args
        .revisions
        .as_deref()
        .map(|spec| repository.resolve_revisions(spec))
        .transpose()?;
    let options = Options {
        tip: revisions.map(|revisions| revisions.tip),
        max_commits: args.max_commits,
        paths,
        languages: args.languages(),
        cache: cache_settings(args, output)?,
        fuzzy_renames: !args.exact_renames,
    };
    let chronicle = replay(&repository, &options, output.show_progress)?;
    for warning in chronicle.warnings() {
        writeln!(output.diagnostics, "warning: {warning}")?;
    }
    ensure_something_was_analysed(&chronicle, args)?;
    if let (Some(spec), Some(excluded)) = (
        args.revisions.as_deref(),
        revisions.and_then(|revisions| revisions.excluded),
    ) {
        let ids: Vec<_> = chronicle.commits().iter().map(|commit| commit.id).collect();
        window = window.with_range(spec, repository.range_membership(&ids, excluded)?);
    }
    announce_incomplete_history(&chronicle, output)?;

    let settings = Settings {
        anonymous: args.anonymous,
    };
    let renderer = render::renderer(args.format.into(), output.width, output.styles);
    let report = Report {
        args,
        chronicle: &chronicle,
        window,
        settings,
        renderer: renderer.as_ref(),
    };
    match args.mode() {
        Mode::RecentDeaths => report.recent_deaths(output.out),
        Mode::Name(query) => report.named(&query, output.out),
        Mode::Graveyard => report.graveyard(output.out),
        Mode::HallOfFame => report.hall_of_fame(output.out),
        Mode::Census => report.census(output.out),
    }
}

/// An empty repository is not an error: nobody has lived there, so nobody has died.
fn replay(
    repository: &Repository,
    options: &Options,
    show_progress: bool,
) -> Result<Chronicle, CliError> {
    let mut bar = ProgressReporter::new(show_progress);
    match chronicle::build(repository, options, &mut |progress| bar.update(progress)) {
        Ok(chronicle) => {
            bar.finish();
            Ok(chronicle)
        }
        Err(ChronicleError::History(HistoryError::EmptyRepository)) => {
            bar.finish();
            Ok(Chronicle::new(
                repository.name(),
                Vec::new(),
                Vec::new(),
                Horizon::Root,
            ))
        }
        Err(error) => {
            bar.finish();
            Err(error.into())
        }
    }
}

/// Where the parse cache lives and how large it may grow, unless `--no-cache`.
fn cache_settings(args: &Args, output: &mut Output<'_>) -> Result<Option<CacheSettings>, CliError> {
    if args.no_cache {
        return Ok(None);
    }
    let Some(dir) = chronicle::default_cache_dir() else {
        writeln!(
            output.diagnostics,
            "note: no cache directory found (set GIT_OBIT_CACHE_DIR to choose one); parsing everything"
        )?;
        return Ok(None);
    };
    let max_bytes = match std::env::var("GIT_OBIT_CACHE_MAX_MB") {
        Ok(text) => text
            .trim()
            .parse::<u64>()
            .map(|megabytes| megabytes.saturating_mul(1 << 20))
            .map_err(|_| CliError::InvalidCacheSize { value: text })?,
        Err(_) => DEFAULT_CACHE_BYTES,
    };
    Ok(Some(CacheSettings { dir, max_bytes }))
}

fn clear_parse_cache(output: &mut Output<'_>) -> Result<(), CliError> {
    let Some(dir) = chronicle::default_cache_dir() else {
        writeln!(
            output.out,
            "There is no cache directory, so there is nothing to clear."
        )?;
        return Ok(());
    };
    let freed = chronicle::clear_cache(&dir).map_err(|source| CliError::ClearCache {
        dir: dir.clone(),
        source,
    })?;
    writeln!(
        output.out,
        "Cleared the parse cache in {} ({:.1} MiB freed).",
        dir.display(),
        freed as f64 / f64::from(1 << 20)
    )?;
    Ok(())
}

/// An empty result must not read as "nobody died" when the truth is "there was nothing to
/// look at" or "your filter matched nothing".
fn ensure_something_was_analysed(chronicle: &Chronicle, args: &Args) -> Result<(), CliError> {
    let stats = chronicle.stats();
    if chronicle.commits().is_empty() || stats.analysed_file_changes > 0 {
        return Ok(());
    }
    if stats.excluded_file_versions > 0 {
        let mut filters: Vec<String> = args.path.iter().map(|p| format!("--path {p}")).collect();
        if !args.lang.is_empty() {
            let languages: Vec<&str> = args.languages().iter().map(|l| l.slug()).collect();
            filters.push(format!("--lang {}", languages.join(",")));
        }
        if filters.is_empty() {
            return Err(CliError::OnlyBuildOutput {
                excluded: stats.excluded_file_versions,
            });
        }
        return Err(CliError::NothingMatched {
            filters: filters.join(" "),
            excluded: stats.excluded_file_versions,
        });
    }
    let languages: Vec<&str> = Language::ALL.iter().map(|l| l.name()).collect();
    Err(CliError::NoSupportedFiles {
        languages: languages.join(", "),
    })
}

fn announce_incomplete_history(
    chronicle: &Chronicle,
    output: &mut Output<'_>,
) -> Result<(), CliError> {
    let Some(oldest) = chronicle.commits().first() else {
        return Ok(());
    };
    match chronicle.horizon() {
        Horizon::Root => {}
        Horizon::Shallow => writeln!(
            output.diagnostics,
            "warning: this is a shallow clone, so history is incomplete. Functions that already \
             existed in the oldest commit available ({}) are recorded as present when the records \
             begin, and their ages are lower bounds. `git fetch --unshallow` brings the full story.",
            oldest.id.short()
        )?,
        Horizon::Truncated => writeln!(
            output.diagnostics,
            "note: only the newest {} commits were replayed (--max-commits). Functions that already \
             existed at the start of that window are recorded as inherited.",
            chronicle.commits().len()
        )?,
    }
    Ok(())
}

/// Everything a mode needs, so the modes themselves stay short.
struct Report<'a> {
    args: &'a Args,
    chronicle: &'a Chronicle,
    window: Window,
    settings: Settings,
    renderer: &'a dyn Renderer,
}

impl Report<'_> {
    fn write_obituaries(
        &self,
        lives: &[&Life],
        total: usize,
        query: Option<&str>,
        out: &mut dyn Write,
    ) -> Result<(), CliError> {
        let obituaries: Vec<Obituary> = lives
            .iter()
            .map(|life| obituary::write(self.chronicle, life, self.settings))
            .collect();
        let report = ObituaryReport {
            repository: self.chronicle.repository_name(),
            horizon: self.chronicle.horizon(),
            commits_analyzed: self.chronicle.commits().len(),
            total_deaths: total,
            obituaries: &obituaries,
            query,
            scope: self.window.describe(),
        };
        Ok(self.renderer.obituaries(&report, out)?)
    }

    fn recent_deaths(&self, out: &mut dyn Write) -> Result<(), CliError> {
        let deaths = stats::recent_deaths(self.chronicle, &self.window);
        let shown: Vec<&Life> = deaths
            .iter()
            .copied()
            .take(self.args.limit.unwrap_or(DEFAULT_RECENT_DEATHS))
            .collect();
        self.write_obituaries(&shown, deaths.len(), None, out)
    }

    fn named(&self, query: &str, out: &mut dyn Write) -> Result<(), CliError> {
        let mut matches = search::find(self.chronicle, query);
        if matches.is_empty() {
            return Err(CliError::NoSuchFunction {
                query: query.to_owned(),
                suggestions: search::suggestions(self.chronicle, query),
            });
        }
        // A window selects deaths, so with one only the functions that died in it remain;
        // the living have no death to fall inside it.
        if let Some(scope) = self.window.describe() {
            let found = matches.len();
            matches.retain(|life| stats::died_within(self.chronicle, life, &self.window));
            if matches.is_empty() {
                return Err(CliError::NoDeathInScope {
                    query: query.to_owned(),
                    matches: found,
                    scope,
                });
            }
        }
        let shown: Vec<&Life> = matches
            .iter()
            .copied()
            .take(self.args.limit.unwrap_or(DEFAULT_NAME_MATCHES))
            .collect();
        self.write_obituaries(&shown, matches.len(), Some(query), out)
    }

    fn graveyard(&self, out: &mut dyn Write) -> Result<(), CliError> {
        let plan = stats::graveyard(
            self.chronicle,
            &self.window,
            self.args.limit.unwrap_or(DEFAULT_PLOTS),
        );
        Ok(self.renderer.graveyard(&plan, out)?)
    }

    fn hall_of_fame(&self, out: &mut dyn Write) -> Result<(), CliError> {
        let hall = stats::hall_of_fame(self.chronicle, &self.window, self.settings);
        Ok(self
            .renderer
            .hall_of_fame(self.chronicle.repository_name(), &hall, out)?)
    }

    fn census(&self, out: &mut dyn Write) -> Result<(), CliError> {
        let census = stats::census(self.chronicle, &self.window);
        Ok(self.renderer.census(&census, out)?)
    }
}

/// A progress bar that appears only once the replay is long enough to need one.
struct ProgressReporter {
    enabled: bool,
    bar: Option<ProgressBar>,
}

impl ProgressReporter {
    fn new(enabled: bool) -> Self {
        Self { enabled, bar: None }
    }

    fn update(&mut self, progress: Progress) {
        if !self.enabled || progress.commits_done >= progress.commits_total {
            return;
        }
        let bar = self.bar.get_or_insert_with(|| {
            let bar = ProgressBar::with_draw_target(
                Some(progress.commits_total as u64),
                ProgressDrawTarget::stderr(),
            );
            let style = ProgressStyle::with_template("{spinner:.green} replaying history [{bar:30.cyan/blue}] {pos}/{len} commits ({eta})")
                .unwrap_or_else(|_| ProgressStyle::default_bar());
            bar.set_style(style.progress_chars("█▉▊▋▌▍▎▏ "));
            bar
        });
        bar.set_position(progress.commits_done as u64);
    }

    fn finish(&mut self) {
        if let Some(bar) = self.bar.take() {
            bar.finish_and_clear();
        }
    }
}
