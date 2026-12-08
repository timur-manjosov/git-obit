//! Lists the functions that matching pass 6 ("renamed and edited") pairs up in a
//! repository's history: replays the history with and without the pass and prints every
//! rename the fuzzy replay found where the exact replay saw a death and a birth.
//!
//! ```sh
//! cargo run --release --example fuzzy_pairs -- /path/to/repo > pairs.tsv
//! ```
//!
//! Columns: commit, old path, old name, new path, new name.

#![allow(clippy::print_stdout, clippy::print_stderr, clippy::unwrap_used)]

use std::collections::HashMap;

use git_obit::chronicle::{self, CacheSettings, DEFAULT_CACHE_BYTES, Options, default_cache_dir};
use git_obit::history::Repository;
use git_obit::lifecycle::{EventKind, Origin};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args().nth(1).unwrap_or_else(|| ".".to_owned());
    let repository = Repository::open(&path)?;
    let cache = default_cache_dir().map(|dir| CacheSettings {
        dir,
        max_bytes: DEFAULT_CACHE_BYTES,
    });
    let exact = chronicle::build(
        &repository,
        &Options {
            cache: cache.clone(),
            fuzzy_renames: false,
            ..Options::default()
        },
        &mut |_| {},
    )?;
    let fuzzy = chronicle::build(
        &repository,
        &Options {
            cache,
            fuzzy_renames: true,
            ..Options::default()
        },
        &mut |_| {},
    )?;

    // (commit, qualified name) → paths, for the exact replay's deaths and births.
    let mut deaths: HashMap<(usize, &str), Vec<&str>> = HashMap::new();
    let mut births: HashMap<(usize, &str), Vec<&str>> = HashMap::new();
    for life in exact.lives() {
        for event in &life.events {
            match event.kind {
                EventKind::Death(_) => deaths
                    .entry((event.commit.index(), &life.last_seen.qualified_name))
                    .or_default()
                    .push(&life.last_seen.path),
                EventKind::Birth {
                    origin: Origin::Born,
                } => {
                    // The name and path at birth: what the first rename or move replaced.
                    let name = life
                        .events
                        .iter()
                        .find_map(|event| match &event.kind {
                            EventKind::Reincarnation { former_name } => Some(former_name),
                            _ => None,
                        })
                        .unwrap_or(&life.last_seen.qualified_name);
                    let path = life
                        .events
                        .iter()
                        .find_map(|event| match &event.kind {
                            EventKind::Emigration { former_path } => Some(former_path),
                            _ => None,
                        })
                        .unwrap_or(&life.last_seen.path);
                    births
                        .entry((event.commit.index(), name.as_str()))
                        .or_default()
                        .push(path.as_str());
                }
                _ => {}
            }
        }
    }

    let mut found = 0;
    for life in fuzzy.lives() {
        let renames: Vec<(usize, &str)> = life
            .events
            .iter()
            .filter_map(|event| match &event.kind {
                EventKind::Reincarnation { former_name } => {
                    Some((event.commit.index(), former_name.as_str()))
                }
                _ => None,
            })
            .collect();
        for (n, &(commit, old_name)) in renames.iter().enumerate() {
            let new_name = renames
                .get(n + 1)
                .map_or(life.last_seen.qualified_name.as_str(), |next| next.1);
            let (Some(old_paths), Some(new_paths)) = (
                deaths.get(&(commit, old_name)),
                births.get(&(commit, new_name)),
            ) else {
                continue;
            };
            found += 1;
            println!(
                "{}\t{}\t{}\t{}\t{}",
                fuzzy.commits()[commit].id,
                old_paths.join(","),
                old_name,
                new_paths.join(","),
                new_name
            );
        }
    }
    let dead = |c: &chronicle::Chronicle| c.dead().len();
    eprintln!(
        "pairs found by pass 6: {found}; deaths exact {} fuzzy {}",
        dead(&exact),
        dead(&fuzzy)
    );
    Ok(())
}
