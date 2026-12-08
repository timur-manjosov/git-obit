//! Where does extraction spend its time? Parses every distinct file version of a
//! repository's first-parent history on one thread and splits the cost into
//!
//! * reading blobs,
//! * tree-sitter parsing alone,
//! * a bare walk over every node of the tree (what any traversal costs),
//! * full extraction (`extract`: decode + parse + walk + classify + hash).
//!
//! Extraction minus parsing minus the bare walk is classification, hashing and building
//! the function records.
//!
//! ```sh
//! cargo run --release --example profile_extract -- /path/to/repo
//! ```

#![allow(clippy::print_stdout, clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashSet;
use std::time::{Duration, Instant};

use git_obit::extract::{Language, extract, extractor_for};
use git_obit::history::{DiffBase, PathFilter, Repository};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args().nth(1).unwrap_or_else(|| ".".to_owned());
    let repository = Repository::open(&path)?;
    let chain = repository.first_parent_chain(None)?;
    let extensions = Language::ALL.iter().flat_map(|l| l.extensions()).copied();
    let filter = PathFilter::new(extensions, &[])?;
    let reader = repository.reader();

    let mut seen = HashSet::new();
    let mut keys = Vec::new();
    for &commit in &chain.commits {
        for change in reader.changes(commit, DiffBase::FirstParent, &filter)? {
            let (Some(blob), Some(language)) =
                (change.new_blob(), Language::from_path(&change.path))
            else {
                continue;
            };
            if seen.insert((blob, language)) {
                keys.push((blob, language));
            }
        }
    }

    let mut read = Duration::ZERO;
    let mut parse = Duration::ZERO;
    let mut walk = Duration::ZERO;
    let mut full = Duration::ZERO;
    let mut bytes = 0_usize;
    let mut nodes = 0_usize;
    let mut functions = 0_usize;
    let mut parser = tree_sitter::Parser::new();
    for &(blob, language) in &keys {
        let start = Instant::now();
        let content = reader.read_blob(blob)?;
        read += start.elapsed();
        bytes += content.len();

        parser.set_language(&extractor_for(language).grammar())?;
        let start = Instant::now();
        let tree = parser.parse(&content, None);
        parse += start.elapsed();

        if let Some(tree) = tree {
            let start = Instant::now();
            let mut cursor = tree.walk();
            'walk: loop {
                nodes += 1;
                if cursor.goto_first_child() {
                    continue;
                }
                loop {
                    if cursor.goto_next_sibling() {
                        continue 'walk;
                    }
                    if !cursor.goto_parent() {
                        break 'walk;
                    }
                }
            }
            walk += start.elapsed();
        }

        let start = Instant::now();
        functions += extract(language, &content)?.functions.len();
        full += start.elapsed();
    }

    let rest = full.saturating_sub(parse).saturating_sub(walk);
    println!(
        "file versions: {}  bytes: {}  nodes: {nodes}  functions: {functions}",
        keys.len(),
        bytes
    );
    println!("read blobs        {:>8.2} s", read.as_secs_f64());
    println!("parse only        {:>8.2} s", parse.as_secs_f64());
    println!("bare tree walk    {:>8.2} s", walk.as_secs_f64());
    println!("full extract      {:>8.2} s", full.as_secs_f64());
    println!(
        "  = parse + walk + {:.2} s (classify, hash, records)",
        rest.as_secs_f64()
    );
    Ok(())
}
