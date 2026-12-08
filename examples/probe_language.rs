//! Probes the extractors on the files of a repository's `HEAD` (step 6 of "Adding a
//! language" in CONTRIBUTING.md): per language, how many files and functions, how many
//! files parse with errors or are skipped, and a sample of qualified names.
//!
//! ```sh
//! cargo run --release --example probe_language -- /path/to/repo [language-slug]
//! ```

#![allow(clippy::print_stdout, clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;
use std::process::Command;

use git_obit::extract::{Language, ParseQuality, extract};
use git_obit::history::{BlobId, Repository};

#[derive(Default)]
struct Tally {
    files: usize,
    functions: usize,
    qualities: BTreeMap<String, usize>,
    damaged: Vec<String>,
    samples: Vec<String>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let path = args.next().unwrap_or_else(|| ".".to_owned());
    let only = args.next();
    let listing = Command::new("git")
        .args(["-C", &path, "ls-tree", "-r", "HEAD"])
        .output()?;
    let reader = Repository::open(&path)?.reader();
    let mut tallies: BTreeMap<Language, Tally> = BTreeMap::new();
    for line in String::from_utf8(listing.stdout)?.lines() {
        let Some((meta, file)) = line.split_once('\t') else {
            continue;
        };
        let Some(language) = Language::from_path(file) else {
            continue;
        };
        if only.as_deref().is_some_and(|slug| slug != language.slug()) {
            continue;
        }
        let oid = meta.split_whitespace().nth(2).expect("ls-tree object id");
        let Some(blob) = BlobId::from_hex(oid) else {
            continue;
        };
        let parsed = extract(language, &reader.read_blob(blob)?)?;
        let tally = tallies.entry(language).or_default();
        tally.files += 1;
        tally.functions += parsed.functions.len();
        *tally
            .qualities
            .entry(format!("{:?}", parsed.quality))
            .or_default() += 1;
        if parsed.quality != ParseQuality::Clean {
            tally.damaged.push(format!("{file} ({:?})", parsed.quality));
        }
        if tally.samples.len() < 12
            && let Some(function) = parsed.functions.get(parsed.functions.len() / 2)
        {
            tally
                .samples
                .push(format!("{file}: {}", function.qualified_name));
        }
    }
    for (language, tally) in tallies {
        println!(
            "== {language}: {} files, {} functions, {:?}",
            tally.files, tally.functions, tally.qualities
        );
        for file in tally.damaged.iter().take(15) {
            println!("   not clean: {file}");
        }
        for sample in &tally.samples {
            println!("   sample: {sample}");
        }
    }
    Ok(())
}
