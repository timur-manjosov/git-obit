//! The cemetery: headstones in rows, the oldest graves at the back.
//!
//! The drawing is a list of lines of styled spans, so the terminal renderer can colour it
//! and the markdown renderer can print it plain. Every headstone is exactly
//! [`STONE_WIDTH`] columns wide whatever it says, which is what makes rows line up.
//!
//! What a grave looks like follows from the life it marks:
//!
//! * lived three years or were edited forty times: a **monument**;
//! * lived less than a week: a small **marker**, name underneath;
//! * everyone else: an **arch**, a **slab** or a **cross**, picked by the grave's seed;
//! * one flower per few edits, and **disturbed earth** for the ones who came back.

use crate::obituary::{Seed, thousands};
use crate::stats::{Graveyard, Plot};

use super::layout::{center, fit_centered, truncate, width_of, wrap};
use super::style::Tone;

/// Columns taken by one headstone.
pub const STONE_WIDTH: usize = 15;
/// Columns of lettering inside an arch, slab or monument.
const INNER_WIDTH: usize = 11;
/// Columns between neighbouring headstones.
const GAP: usize = 2;
/// Columns left empty at the edges.
const MARGIN: usize = 1;
/// How far odd rows are shifted, for the look of an unplanned cemetery.
const STAGGER: usize = 3;
/// The cemetery is never drawn narrower or wider than this.
const MIN_CANVAS: usize = 40;
const MAX_CANVAS: usize = 120;
/// Lives at least this long (or edited this often) get a monument.
const MONUMENT_DAYS: i64 = 3 * 365;
const MONUMENT_EDITS: u32 = 40;
/// Lives shorter than this get a marker.
const MARKER_DAYS: i64 = 7;
/// Rows of sky above the title.
const SKY_ROWS: usize = 3;
const GRASS: [char; 5] = ['"', '\'', ',', '.', '`'];

/// A run of text in one tone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    /// The text.
    pub text: String,
    /// How it should look.
    pub tone: Tone,
}

/// One line of the drawing.
pub type Line = Vec<Span>;

fn span(text: impl Into<String>, tone: Tone) -> Span {
    Span {
        text: text.into(),
        tone,
    }
}

/// The display width of a line.
#[cfg(test)]
fn line_width(line: &Line) -> usize {
    line.iter().map(|span| width_of(&span.text)).sum()
}

/// Joins a drawing into plain text, one line per row, trailing spaces removed.
#[must_use]
pub fn plain(lines: &[Line]) -> String {
    lines
        .iter()
        .map(|line| {
            let text: String = line.iter().map(|span| span.text.as_str()).collect();
            text.trim_end().to_owned()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Whether a row is far from the viewer (dimmed) or near.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Depth {
    Back,
    Front,
}

impl Depth {
    fn tone(self, near: Tone) -> Tone {
        match self {
            Self::Front => near,
            Self::Back => Tone::Dim,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Shape {
    Arch,
    Slab,
    Cross,
    Marker,
    Monument,
}

fn shape_of(plot: &Plot) -> Shape {
    if plot.age_days >= MONUMENT_DAYS || plot.modifications >= MONUMENT_EDITS {
        Shape::Monument
    } else if plot.age_days < MARKER_DAYS {
        Shape::Marker
    } else {
        match plot.seed % 3 {
            0 => Shape::Arch,
            1 => Shape::Slab,
            _ => Shape::Cross,
        }
    }
}

/// `2021-2023`, or `2021 (12d)` for a life within one year.
fn dates(plot: &Plot) -> String {
    if plot.born_year == plot.died_year {
        format!("{} ({})", plot.died_year, short_age(plot.age_days))
    } else {
        format!("{}-{}", plot.born_year, plot.died_year)
    }
}

fn short_age(days: i64) -> String {
    match days {
        ..=0 => "<1d".to_owned(),
        1..=364 => format!("{days}d"),
        _ => format!("{}y", days / 365),
    }
}

/// Everything a headstone says, as `(text, tone)` lines.
struct Lettering {
    name: String,
    dates: String,
    epitaph: String,
}

impl Lettering {
    fn of(plot: &Plot) -> Self {
        Self {
            name: plot
                .name
                .rsplit([':', '.'])
                .next()
                .unwrap_or(&plot.name)
                .to_owned(),
            dates: dates(plot),
            epitaph: plot.cause.epitaph().to_owned(),
        }
    }
}

fn stone_lines(plot: &Plot, depth: Depth) -> Vec<Line> {
    let lettering = Lettering::of(plot);
    let stone = |text: &str| span(text, depth.tone(Tone::Stone));
    let letters = |text: String| span(text, depth.tone(Tone::StoneText));
    let body = |inner: String| vec![stone(" |"), letters(inner), stone("| ")];
    let inner = |text: &str| fit_centered(text, INNER_WIDTH);
    let free =
        |text: &str, tone: Tone| vec![span(fit_centered(text, STONE_WIDTH), depth.tone(tone))];

    match shape_of(plot) {
        Shape::Arch => vec![
            vec![stone("   .-------.   ")],
            vec![
                stone("  /"),
                letters(fit_centered("R.I.P.", 9)),
                stone("\\  "),
            ],
            body(inner(&lettering.name)),
            body(inner(&lettering.dates)),
            body(inner(&lettering.epitaph)),
            vec![stone(" |___________| ")],
        ],
        Shape::Slab => vec![
            vec![stone(" +-----------+ ")],
            body(inner(&lettering.name)),
            body(inner(&lettering.dates)),
            body(inner(&lettering.epitaph)),
            vec![stone("_|___________|_")],
        ],
        Shape::Cross => vec![
            vec![stone("       +       ")],
            vec![stone("    ---+---    ")],
            vec![stone("       |       ")],
            free(&lettering.name, Tone::StoneText),
            free(&lettering.dates, Tone::Stone),
            free(&lettering.epitaph, Tone::Stone),
        ],
        Shape::Marker => vec![
            vec![stone("      .-.      ")],
            vec![stone("     | † |     ")],
            free(&lettering.name, Tone::StoneText),
            free(&lettering.dates, Tone::Stone),
        ],
        Shape::Monument => vec![
            vec![stone("       ^       ")],
            vec![stone("      /|\\      ")],
            vec![stone("     / | \\     ")],
            vec![stone("    |  |  |    ")],
            vec![stone("  __|_____|__  ")],
            body(inner(&lettering.name)),
            body(inner(&lettering.dates)),
            body(inner(&lettering.epitaph)),
            vec![stone("_|___________|_")],
        ],
    }
}

/// The earth in front of a headstone: grass, a flower per few edits, and a hand reaching
/// out for those who came back.
fn mound(plot: &Plot, depth: Depth) -> Line {
    if plot.resurrections > 0 {
        return vec![span("~~~~~~\\o/~~~~~~", Tone::Hand)];
    }
    let mut luck = Seed::from_raw(plot.seed).slot("mound");
    let flowers = match plot.modifications {
        0..=4 => 0,
        5..=19 => 1,
        20..=49 => 2,
        _ => 3,
    };
    let mut flower_columns: Vec<usize> = (0..flowers)
        .map(|_| 1 + luck.below(STONE_WIDTH - 2))
        .collect();
    flower_columns.sort_unstable();
    let cells = (0..STONE_WIDTH)
        .map(|column| {
            if flower_columns.contains(&column) {
                ('*', Tone::Flower)
            } else {
                (GRASS[luck.below(GRASS.len())], depth.tone(Tone::Grass))
            }
        })
        .collect();
    compress(cells)
}

/// Merges neighbouring cells of the same tone into spans.
fn compress(cells: Vec<(char, Tone)>) -> Line {
    let mut line: Line = Vec::new();
    for (c, tone) in cells {
        match line.last_mut() {
            Some(last) if last.tone == tone => last.text.push(c),
            _ => line.push(span(c.to_string(), tone)),
        }
    }
    line
}

fn row_lines(plots: &[&Plot], depth: Depth, indent: usize, seed: Seed, row: usize) -> Vec<Line> {
    let stones: Vec<Vec<Line>> = plots.iter().map(|plot| stone_lines(plot, depth)).collect();
    let height = stones.iter().map(Vec::len).max().unwrap_or(0);
    let lead = " ".repeat(MARGIN + indent);
    let blank = " ".repeat(STONE_WIDTH);
    let spacer = " ".repeat(GAP);

    let mut lines: Vec<Line> = (0..height)
        .map(|y| {
            let mut line = vec![span(lead.clone(), Tone::Plain)];
            for (index, stone) in stones.iter().enumerate() {
                if index > 0 {
                    line.push(span(spacer.clone(), Tone::Plain));
                }
                // Headstones stand on the ground line: shorter ones are pushed down.
                let top = height - stone.len();
                match y.checked_sub(top).and_then(|k| stone.get(k)) {
                    Some(part) => line.extend(part.iter().cloned()),
                    None => line.push(span(blank.clone(), Tone::Plain)),
                }
            }
            line
        })
        .collect();

    let mut ground = vec![span(lead, Tone::Grass)];
    let mut chatter = seed.slot(&format!("ground {row}"));
    for (index, plot) in plots.iter().enumerate() {
        if index > 0 {
            let gap: String = (0..GAP)
                .map(|_| GRASS[chatter.below(GRASS.len())])
                .collect();
            ground.push(span(gap, depth.tone(Tone::Grass)));
        }
        ground.extend(mound(plot, depth));
    }
    lines.push(ground);
    lines
}

fn sky(width: usize, seed: Seed) -> Vec<Line> {
    const MOON: [&str; 3] = [" .-. ", "( o )", " `-' "];
    let moon_column = width.saturating_sub(MOON[0].len() + 3);
    let mut luck = seed.slot("sky");
    (0..SKY_ROWS)
        .map(|row| {
            let cells: Vec<(char, Tone)> = (0..width)
                .map(|column| {
                    let in_moon = (moon_column..moon_column + MOON[0].len()).contains(&column);
                    if in_moon {
                        let c = MOON[row].chars().nth(column - moon_column).unwrap_or(' ');
                        (c, Tone::Moon)
                    } else if luck.chance(1, 14) {
                        (['.', '*', '+'][luck.below(3)], Tone::Star)
                    } else {
                        (' ', Tone::Plain)
                    }
                })
                .collect();
            compress(cells)
        })
        .collect()
}

fn title(repository: &str, width: usize) -> Line {
    let name = repository.to_uppercase();
    // The grandest title that fits; a narrow terminal gets a plainer one.
    let candidates = [
        format!("†  †  †   THE {name} MEMORIAL GARDEN   †  †  †"),
        format!("THE {name} MEMORIAL GARDEN"),
        format!("{name} MEMORIAL GARDEN"),
    ];
    let text = candidates
        .into_iter()
        .find(|candidate| width_of(candidate) <= width)
        .unwrap_or_else(|| truncate(&name, width));
    vec![span(center(&text, width), Tone::Title)]
}

fn plural_souls(count: usize) -> String {
    if count == 1 {
        "1 soul rests".to_owned()
    } else {
        format!("{} souls rest", thousands(count as u64))
    }
}

/// The notes under the cemetery, wrapped to the canvas.
fn footer(graveyard: &Graveyard, width: usize) -> Vec<Line> {
    let shown = graveyard.plots.len();
    let mut notes: Vec<(String, Tone)> = Vec::new();
    if graveyard.total_graves == 0 {
        notes.push((
            "Not a single grave. Nobody has died here yet, or nobody has been caught.".to_owned(),
            Tone::Dim,
        ));
    } else {
        notes.push((
            format!(
                "{} here · {} still walk among the living",
                plural_souls(graveyard.total_graves),
                thousands(graveyard.living as u64)
            ),
            Tone::Plain,
        ));
    }
    if graveyard.total_graves > shown {
        notes.push((
            format!(
                "The {shown} most recent graves are drawn; the other {} lie in the catacombs below.",
                thousands((graveyard.total_graves - shown) as u64)
            ),
            Tone::Dim,
        ));
    }
    if graveyard.history_is_partial {
        notes.push((
            "The records begin mid-history, so some residents are older than they look.".to_owned(),
            Tone::Dim,
        ));
    }
    notes
        .into_iter()
        .flat_map(|(text, tone)| {
            wrap(&text, width.saturating_sub(2 * MARGIN))
                .into_iter()
                .map(move |line| vec![span(format!("{}{line}", " ".repeat(MARGIN)), tone)])
        })
        .collect()
}

/// Draws the cemetery for a terminal `width` columns wide.
#[must_use]
pub fn draw(graveyard: &Graveyard, width: usize) -> Vec<Line> {
    let width = width.clamp(MIN_CANVAS, MAX_CANVAS);
    let seed = Seed::from_parts([
        graveyard.repository.as_str(),
        &graveyard.total_graves.to_string(),
    ]);
    let columns = ((width.saturating_sub(2 * MARGIN + STAGGER) + GAP) / (STONE_WIDTH + GAP)).max(1);

    let mut lines = sky(width, seed);
    lines.push(title(&graveyard.repository, width));
    lines.push(vec![span(" ", Tone::Plain)]);

    // Oldest graves go to the top (back); the newest graves end up in the front row.
    let rows: Vec<Vec<&Plot>> = graveyard
        .plots
        .chunks(columns)
        .map(|row| row.iter().collect())
        .collect();
    let row_count = rows.len();
    for (index, row) in rows.iter().enumerate() {
        let depth = if index + 1 == row_count {
            Depth::Front
        } else {
            Depth::Back
        };
        let indent = if index % 2 == 1 { STAGGER } else { 0 };
        lines.extend(row_lines(row, depth, indent, seed, index));
    }

    lines.push(vec![span("-|".repeat(width / 2), Tone::Dim)]);
    lines.push(vec![span(" ", Tone::Plain)]);
    lines.extend(footer(graveyard, width));
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::obituary::Cause;

    fn plot(
        name: &str,
        born: i16,
        died: i16,
        days: i64,
        edits: u32,
        resurrections: u32,
        seed: u64,
    ) -> Plot {
        Plot {
            name: name.to_owned(),
            born_year: born,
            died_year: died,
            died: format!("{died}-06-15"),
            age_days: days,
            modifications: edits,
            resurrections,
            peak_lines: 20,
            cause: Cause::Refactoring,
            seed,
        }
    }

    fn sample_plots() -> Vec<Plot> {
        vec![
            plot("parse_legacy_config", 2014, 2019, 1900, 12, 0, 0),
            plot("Config::new", 2015, 2016, 300, 3, 0, 1),
            plot("render_page", 2016, 2023, 2600, 63, 1, 2),
            plot("tmp_hack", 2020, 2020, 2, 0, 0, 3),
            plot("日本語の関数名がとても長い場合", 2018, 2021, 900, 25, 0, 4),
            plot("Stack::is_empty", 2019, 2022, 700, 6, 0, 5),
            plot(
                "a_very_long_function_name_indeed_so_long",
                2021,
                2022,
                400,
                1,
                0,
                6,
            ),
            plot("main", 2012, 2024, 4300, 90, 0, 7),
            plot("fmt", 2017, 2017, 40, 55, 0, 8),
        ]
    }

    fn graveyard_of(plots: Vec<Plot>) -> Graveyard {
        Graveyard {
            repository: "ripgrep".to_owned(),
            total_graves: plots.len() + 5,
            plots,
            living: 2918,
            history_is_partial: false,
        }
    }

    #[test]
    fn every_headstone_is_exactly_as_wide_as_the_others_whatever_it_says() {
        for seed in 0..9 {
            for plot in sample_plots() {
                let mut plot = plot;
                plot.seed = seed;
                for depth in [Depth::Back, Depth::Front] {
                    for (index, line) in stone_lines(&plot, depth).iter().enumerate() {
                        assert_eq!(
                            line_width(line),
                            STONE_WIDTH,
                            "{:?} line {index} of {}",
                            shape_of(&plot),
                            plot.name
                        );
                    }
                    assert_eq!(line_width(&mound(&plot, depth)), STONE_WIDTH);
                }
            }
        }
    }

    #[test]
    fn all_five_shapes_occur() {
        let shapes: std::collections::BTreeSet<String> = (0..12)
            .flat_map(|seed| {
                sample_plots().into_iter().map(move |mut plot| {
                    plot.seed = seed;
                    format!("{:?}", shape_of(&plot))
                })
            })
            .collect();
        assert_eq!(shapes.len(), 5, "{shapes:?}");
    }

    #[test]
    fn the_life_decides_the_monument_and_the_marker() {
        assert_eq!(
            shape_of(&plot("x", 2010, 2020, 4000, 1, 0, 0)),
            Shape::Monument
        );
        assert_eq!(
            shape_of(&plot("x", 2020, 2020, 100, 80, 0, 0)),
            Shape::Monument
        );
        assert_eq!(shape_of(&plot("x", 2020, 2020, 3, 0, 0, 0)), Shape::Marker);
    }

    #[test]
    fn the_resurrected_get_disturbed_earth() {
        let line = mound(&plot("x", 2020, 2021, 100, 0, 1, 0), Depth::Front);
        assert_eq!(plain(&[line]), "~~~~~~\\o/~~~~~~");
    }

    #[test]
    fn flowers_grow_with_the_number_of_edits() {
        let flowers = |edits| {
            let text = plain(&[mound(
                &plot("x", 2020, 2021, 100, edits, 0, 7),
                Depth::Front,
            )]);
            text.matches('*').count()
        };
        assert_eq!(flowers(0), 0);
        assert!(flowers(10) >= 1);
        assert!(flowers(100) >= flowers(10));
    }

    #[test]
    fn the_same_graveyard_is_always_drawn_the_same_way() {
        let graveyard = graveyard_of(sample_plots());
        assert_eq!(plain(&draw(&graveyard, 80)), plain(&draw(&graveyard, 80)));
    }

    #[test]
    fn no_line_is_wider_than_the_canvas() {
        for width in [40, 60, 80, 120] {
            for line in draw(&graveyard_of(sample_plots()), width) {
                assert!(
                    line_width(&line) <= width,
                    "width {width}: {}",
                    plain(std::slice::from_ref(&line))
                );
            }
        }
    }

    #[test]
    fn wider_terminals_get_more_stones_per_row() {
        let rows = |width| {
            draw(&graveyard_of(sample_plots()), width)
                .iter()
                .filter(|line| {
                    plain(&[(*line).clone()]).chars().all(|c| {
                        matches!(
                            c,
                            '"' | '\'' | ',' | '.' | '`' | '*' | ' ' | '~' | '\\' | 'o' | '/'
                        )
                    }) && !line.is_empty()
                })
                .count()
        };
        assert!(rows(120) < rows(40), "{} vs {}", rows(120), rows(40));
    }

    #[test]
    fn an_empty_cemetery_is_still_a_cemetery() {
        let mut empty = graveyard_of(Vec::new());
        empty.total_graves = 0;
        let text = plain(&draw(&empty, 80));
        assert!(text.contains("MEMORIAL GARDEN"));
        assert!(text.contains("Not a single grave"));
    }

    #[test]
    fn a_single_grave_is_singular() {
        let mut one = graveyard_of(vec![plot("only", 2020, 2021, 100, 1, 0, 1)]);
        one.total_graves = 1;
        assert!(plain(&draw(&one, 80)).contains("1 soul rests here"));
    }

    #[test]
    fn graves_that_are_not_drawn_are_accounted_for() {
        let text = plain(&draw(&graveyard_of(sample_plots()), 80));
        assert!(
            text.contains("the other 5 lie in the catacombs below"),
            "{text}"
        );
    }

    #[test]
    fn snapshot_the_cemetery_at_three_widths() {
        let graveyard = graveyard_of(sample_plots());
        for width in [40, 80, 120] {
            insta::assert_snapshot!(
                format!("graveyard_{width}"),
                plain(&draw(&graveyard, width))
            );
        }
    }
}
