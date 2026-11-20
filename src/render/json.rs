//! Machine-readable output with a versioned schema, documented in `docs/JSON.md`.
//!
//! Compatibility promise: within a `schema_version`, fields are only ever **added**.
//! E-mail addresses never appear. With `--anonymous`, every author name is "a developer".

use std::io::{self, Write};

use serde::Serialize;

use crate::history::Horizon;
use crate::obituary::{Cause, Facts, Obituary, Relation, Status, Visibility};
use crate::stats::{Census, Graveyard, HallOfFame, Honour};

use super::{ObituaryReport, Renderer};

/// The schema version of every JSON document this program writes.
pub const SCHEMA_VERSION: u32 = 1;

/// Writes JSON.
#[derive(Clone, Copy, Debug, Default)]
pub struct JsonRenderer;

#[derive(Serialize)]
struct Envelope<T: Serialize> {
    schema_version: u32,
    tool: &'static str,
    tool_version: &'static str,
    command: &'static str,
    #[serde(flatten)]
    body: T,
}

fn write_document<T: Serialize>(
    out: &mut dyn Write,
    command: &'static str,
    body: T,
) -> io::Result<()> {
    let envelope = Envelope {
        schema_version: SCHEMA_VERSION,
        tool: "git-obit",
        tool_version: env!("CARGO_PKG_VERSION"),
        command,
        body,
    };
    serde_json::to_writer_pretty(&mut *out, &envelope).map_err(io::Error::from)?;
    writeln!(out)
}

#[derive(Serialize)]
struct RepositoryJson<'a> {
    name: &'a str,
    /// `complete`, `shallow` or `truncated`.
    history: &'static str,
    commits_analyzed: usize,
}

fn history_name(horizon: Horizon) -> &'static str {
    match horizon {
        Horizon::Root => "complete",
        Horizon::Shallow => "shallow",
        Horizon::Truncated => "truncated",
    }
}

#[derive(Serialize)]
struct ObituariesBody<'a> {
    repository: RepositoryJson<'a>,
    total_deaths: usize,
    obituaries: Vec<ObituaryJson<'a>>,
}

#[derive(Serialize)]
struct ObituaryJson<'a> {
    status: Status,
    function: FunctionJson<'a>,
    born: BirthJson<'a>,
    died: Option<DeathJson<'a>>,
    age: AgeJson,
    life: LifeJson<'a>,
    family: FamilyJson<'a>,
    text: TextJson<'a>,
}

#[derive(Serialize)]
struct FunctionJson<'a> {
    name: &'a str,
    qualified_name: &'a str,
    language: crate::extract::Language,
    path: &'a str,
    signature: &'a str,
    visibility: Visibility,
    is_test: bool,
}

#[derive(Serialize)]
struct BirthJson<'a> {
    commit: &'a str,
    short_commit: &'a str,
    author: &'a str,
    date: String,
    /// `true` if the function predates the records (shallow clone or `--max-commits`).
    inherited: bool,
}

#[derive(Serialize)]
struct DeathJson<'a> {
    commit: &'a str,
    short_commit: &'a str,
    author: &'a str,
    date: String,
    headline: &'a str,
    cause: CauseJson,
    companions: u32,
    file_deleted: bool,
}

#[derive(Serialize)]
struct CauseJson {
    slug: Cause,
    label: &'static str,
}

#[derive(Serialize)]
struct AgeJson {
    days: i64,
    seconds: i64,
    commits_survived: u32,
}

#[derive(Serialize)]
struct LifeJson<'a> {
    modifications: u32,
    refactorings: u32,
    bug_fixes: u32,
    optimizations: u32,
    former_names: &'a [String],
    former_paths: &'a [String],
    resurrections: u32,
    peak_lines: u32,
    final_lines: u32,
}

#[derive(Serialize)]
struct FamilyJson<'a> {
    survivors: KinJson<'a>,
    predeceased: KinJson<'a>,
}

#[derive(Serialize)]
struct KinJson<'a> {
    total: u32,
    featured: Vec<RelativeJson<'a>>,
}

#[derive(Serialize)]
struct RelativeJson<'a> {
    name: &'a str,
    relation: Relation,
}

#[derive(Serialize)]
struct TextJson<'a> {
    banner: &'a str,
    title: &'a str,
    subtitle: &'a str,
    paragraphs: Vec<&'a str>,
    ledger: Vec<LedgerJson<'a>>,
    valediction: &'a str,
    epigram: Option<&'a str>,
}

#[derive(Serialize)]
struct LedgerJson<'a> {
    label: &'a str,
    value: &'a str,
}

fn kin(kin: &crate::obituary::Kinfolk) -> KinJson<'_> {
    KinJson {
        total: kin.total,
        featured: kin
            .featured
            .iter()
            .map(|relative| RelativeJson {
                name: &relative.name,
                relation: relative.relation,
            })
            .collect(),
    }
}

fn obituary_json(obituary: &Obituary) -> ObituaryJson<'_> {
    let facts: &Facts = &obituary.facts;
    ObituaryJson {
        status: obituary.status,
        function: FunctionJson {
            name: &facts.name,
            qualified_name: &facts.qualified_name,
            language: facts.language,
            path: &facts.path,
            signature: &facts.signature,
            visibility: facts.visibility,
            is_test: facts.is_test,
        },
        born: BirthJson {
            commit: &facts.birth.id,
            short_commit: &facts.birth.short_id,
            author: facts.birth.person.as_str(),
            date: facts.birth.moment.iso_date(),
            inherited: facts.origin == crate::lifecycle::Origin::Inherited,
        },
        died: facts.burial.as_ref().map(|burial| DeathJson {
            commit: &burial.commit.id,
            short_commit: &burial.commit.short_id,
            author: burial.commit.person.as_str(),
            date: burial.commit.moment.iso_date(),
            headline: &burial.commit.headline,
            cause: CauseJson {
                slug: burial.cause,
                label: burial.cause.label(),
            },
            companions: burial.companions,
            file_deleted: burial.file_deleted,
        }),
        age: AgeJson {
            days: facts.age_days(),
            seconds: facts.seconds_alive,
            commits_survived: facts.commits_survived,
        },
        life: LifeJson {
            modifications: facts.modifications,
            refactorings: facts.refactorings,
            bug_fixes: facts.fixes,
            optimizations: facts.optimizations,
            former_names: &facts.former_names,
            former_paths: &facts.former_paths,
            resurrections: facts.resurrections,
            peak_lines: facts.peak_lines,
            final_lines: facts.final_lines,
        },
        family: FamilyJson {
            survivors: kin(&facts.survivors),
            predeceased: kin(&facts.predeceased),
        },
        text: TextJson {
            banner: &obituary.banner,
            title: &obituary.title,
            subtitle: &obituary.subtitle,
            paragraphs: obituary.paragraphs().collect(),
            ledger: obituary
                .ledger
                .iter()
                .map(|entry| LedgerJson {
                    label: entry.label,
                    value: &entry.value,
                })
                .collect(),
            valediction: &obituary.valediction,
            epigram: obituary.epigram.as_deref(),
        },
    }
}

#[derive(Serialize)]
struct HallOfFameBody<'a> {
    repository: &'a str,
    history_is_partial: bool,
    honours: &'a [Honour],
}

#[derive(Serialize)]
struct CensusBody<'a> {
    census: &'a Census,
}

#[derive(Serialize)]
struct GraveyardBody<'a> {
    repository: &'a str,
    total_graves: usize,
    living: usize,
    history_is_partial: bool,
    graves: Vec<GraveJson<'a>>,
}

#[derive(Serialize)]
struct GraveJson<'a> {
    name: &'a str,
    born_year: i16,
    died_year: i16,
    died: &'a str,
    age_days: i64,
    modifications: u32,
    resurrections: u32,
    cause: CauseJson,
}

impl Renderer for JsonRenderer {
    fn obituaries(&self, report: &ObituaryReport<'_>, out: &mut dyn Write) -> io::Result<()> {
        write_document(
            out,
            "obituaries",
            ObituariesBody {
                repository: RepositoryJson {
                    name: report.repository,
                    history: history_name(report.horizon),
                    commits_analyzed: report.commits_analyzed,
                },
                total_deaths: report.total_deaths,
                obituaries: report.obituaries.iter().map(obituary_json).collect(),
            },
        )
    }

    fn hall_of_fame(
        &self,
        repository: &str,
        hall: &HallOfFame,
        out: &mut dyn Write,
    ) -> io::Result<()> {
        write_document(
            out,
            "hall-of-fame",
            HallOfFameBody {
                repository,
                history_is_partial: hall.history_is_partial,
                honours: &hall.honours,
            },
        )
    }

    fn census(&self, census: &Census, out: &mut dyn Write) -> io::Result<()> {
        write_document(out, "census", CensusBody { census })
    }

    fn graveyard(&self, graveyard: &Graveyard, out: &mut dyn Write) -> io::Result<()> {
        write_document(
            out,
            "graveyard",
            GraveyardBody {
                repository: &graveyard.repository,
                total_graves: graveyard.total_graves,
                living: graveyard.living,
                history_is_partial: graveyard.history_is_partial,
                graves: graveyard
                    .plots
                    .iter()
                    .map(|plot| GraveJson {
                        name: &plot.name,
                        born_year: plot.born_year,
                        died_year: plot.died_year,
                        died: &plot.died,
                        age_days: plot.age_days,
                        modifications: plot.modifications,
                        resurrections: plot.resurrections,
                        cause: CauseJson {
                            slug: plot.cause,
                            label: plot.cause.label(),
                        },
                    })
                    .collect(),
            },
        )
    }
}
