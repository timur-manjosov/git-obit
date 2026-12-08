# Changelog

All notable changes to git-obit. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/). The JSON output has its own
`schema_version` ([docs/JSON.md](docs/JSON.md)), which is still `1`.

## [0.2.0] - unreleased

### Changed behaviour (read this when upgrading)

- **`--path` is relative to the current directory**, like a git pathspec: `--path src`
  typed in `lib/` means `lib/src`. Use `:/src` (or `:(top)src`) for a path from the top of
  the repository; `..` and absolute paths inside the working tree work; a path outside it
  is an error. In 0.1.0 patterns were always relative to the top. With `-C <dir>`,
  patterns are relative to `<dir>`.
- **`GIT_DIR` is honoured** when `-C` is not given, so `git --git-dir=… obit` and git hooks
  read the repository git points at. An explicit `-C` still wins.
- **Renamed-and-edited functions live on.** A function renamed *and* edited in the same
  commit is recognized by the similarity of its body (see Added) instead of dying and
  being born again. Deaths, ages, former names and, through them, the obituary texts of
  affected functions change; obituaries of functions whose facts are unchanged are
  word-for-word the same (checked on every common death of ripgrep and hugo). The old
  behaviour, byte for byte, is `--exact-renames`.
- **Empty results are explained, not reported as "nobody died"**: a `--path` or `--lang`
  that matches nothing, a history without supported files and one with nothing but build
  output are errors with a message saying which. An empty `--since`/`--until` window says
  so instead of claiming nobody has died "yet".
- Rejected instead of silently ignored: `--since` later than `--until`, an empty `--name`
  (`''`, `()`), `-n` with `--census` or `--hall-of-fame`.
- `--name` together with `--since`/`--until` (or a revision range) only shows functions
  that died in that window.
- The census median of an even number of ages is the mean of the two middle values
  (rounded down to a whole day); 0.1.0 took the upper one.
- Library: `LanguageExtractor::classify` and `is_ignorable` take the node's kind as a
  parameter, the trait has a new `looks_generated` method (default `false`),
  `SkipReason` has a new `Generated` variant, `stats::Window` is no longer `Copy`, and
  `chronicle::Options` has new fields (`tip`, `cache`, `fuzzy_renames`); build it with
  `..Options::default()`.

### Added

- **Revision ranges**: `git obit v2.0` reports on the history up to `v2.0`;
  `git obit v1.0..v2.0` (also `A..`, `..B`, `main..HEAD`) counts only deaths in commits
  of the range, in every report, while lives are still traced from the first commit.
  Membership follows `git log A..B` on the first-parent chain, except that merging
  `A` into the branch does not count as work of the range. `A...B` is rejected.
- **Fuzzy rename detection** (matching pass 6): leftover deaths and births of one commit
  are paired when their bodies' token-trigram MinHash sketches agree on at least half and
  clearly better than any alternative, both bodies have at least 24 tokens, and the files
  are the same or already exchanged functions. Checked by hand on 60 random pairs from
  ripgrep and hugo: 59 right, one wrong (a split). `--exact-renames` turns it off.
- **TypeScript and JavaScript** (`--lang typescript`, which includes TSX, and
  `--lang javascript`): `.ts .mts .cts .tsx .js .jsx .mjs .cjs`; functions, generators,
  methods, class fields holding functions, and named arrow functions and function
  expressions bound at module level. Minified files, bundles, compiler output with a source
  map comment, `@generated` files and anything under a `dist/` directory are left out.
- **Persistent parse cache** in the operating system's cache directory: a second run on
  the same repository is many times faster (hugo: 0.69 s instead of 12 s). The output is
  identical with and without it. `--no-cache`, `--clear-cache`, `GIT_OBIT_CACHE_DIR`,
  `GIT_OBIT_CACHE_MAX_MB` (default 1024).
- **Man page and shell completions**: `git-obit --generate man` (so that `git obit --help`
  works once it is installed) and `--generate complete-bash|zsh|fish|powershell|elvish`.
  The bash script also completes `git obit …` through git's own completion.
- CI on Linux, macOS and Windows, a Rust 1.90 (MSRV) job, `cargo deny` and a release
  workflow that builds binaries when a version tag is pushed.

### Fixed

- A worker thread writing to stderr could deadlock the program: the stderr lock was held
  for the whole run.
- `--anonymous` left people's names in headlines: merge subjects ("Merge pull request #7
  from alice/x", "Merge branch 'bob/y' of github.com:bob/z"), `@mentions`, e-mail
  addresses and author names inside commit subjects are now redacted. One-word author
  names are matched as written, so an author called "Further" no longer turns "further
  work" into "a developer work".
- Markdown output neutralizes `@mentions`, so a pasted obituary notifies nobody.
- Dependencies: serde_json 1.0.157 (RUSTSEC-2026-0649, -0650, -0659), and the yanked
  pin-project-lite 0.2.18 replaced.

### Performance

Release builds on a 4-vCPU Intel Xeon cloud machine (Linux, rustc 1.97), ripgrep at
`3e85c6c` and hugo at `154f96b6d`, `scripts/bench.py` (`--format json -n 1`, the whole
history is replayed), median wall time of three runs and peak memory:

| | ripgrep (2,309 commits) | hugo (9,801 commits) |
|---|---:|---:|
| 0.1.0 | 2.84 s · 87 MiB | 11.49 s · 185 MiB |
| 0.2.0, first run (empty cache, writes it) | 2.98 s · 101 MiB | 12.11 s · 224 MiB |
| 0.2.0, later runs (warm cache) | **0.15 s** · 63 MiB | **0.69 s** · 196 MiB |
| 0.2.0, `--no-cache` | 2.69 s · 99 MiB | 11.11 s · 221 MiB |
| 0.2.0, `--no-cache --exact-renames` | 2.69 s · 100 MiB | 10.82 s · 222 MiB |

The cache for hugo takes 140 MiB (22,684 entries). Peak memory grew by about a fifth
because parse results now carry the body sketches for rename detection. With two threads
(one run each): ripgrep 5.31 s → 6.22 s, hugo 22.71 s → 23.25 s, first run with an empty
cache.

## [0.1.0] - 2026-11-20

First version: obituaries, `--name`, `--graveyard`, `--hall-of-fame`, `--census` for Rust,
Python, Go and Java, in terminal, Markdown and JSON.

[0.2.0]: https://github.com/timur-manjosov/git-obit/compare/120baa7...HEAD
[0.1.0]: https://github.com/timur-manjosov/git-obit/commit/120baa7
