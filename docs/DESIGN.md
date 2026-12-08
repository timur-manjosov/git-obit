# git-obit — design

`git obit` replays the first-parent history of a repository, reconstructs the life of
every function at the AST level, and writes a death notice for each function that died.
The jokes only work if the data is right, so almost all of the design below is about
getting *facts* right: who was born when, who died in which commit, and — the hard
part — telling a death from a rename.

This document is written before the code and kept in sync with it. Numbers in the
"Complexity" and "Performance" sections were measured, not guessed.

## 1. Pipeline

```mermaid
flowchart LR
    G[(git repo)] --> H[history<br/>first-parent chain,<br/>tree diffs, blobs]
    H --> P[chronicle<br/>windowed, parallel]
    P --> E[extract<br/>tree-sitter,<br/>cached per blob OID]
    E --> P
    P --> L[lifecycle<br/>identity matching,<br/>state machine]
    L --> C[(Chronicle:<br/>commits + lives)]
    C --> S[stats<br/>hall of fame, census]
    C --> O[obituary<br/>facts, cause of death,<br/>seeded prose]
    O --> R[render<br/>terminal / markdown / json,<br/>graveyard]
    S --> R
```

Module dependencies form a DAG; an arrow means "may use":

```
cli ──► render ──► obituary ──► chronicle ──► lifecycle ──► extract
 │         │            │            │                          ▲
 │         └──► stats ──┘            └──► history               │
 └─────────────────────────────────────────────────────────────┘
```

* `history` knows git and nothing else. `extract` knows tree-sitter and nothing else
  (it works on bytes). `lifecycle` knows neither: it consumes already-parsed files and
  commit *indices*. That makes the heart of the program testable without a repository
  and without a parser.
* `chronicle` is the only place where the three meet.
* `obituary` turns a life into facts and facts into prose; `stats` computes the hall of
  fame, the census and the cemetery's plots; `render` lays reports out (terminal, Markdown,
  JSON) and draws the cemetery; `cli` is `clap` arguments plus the program behind them.
* Errors: library modules use `thiserror` enums; only the binary uses `anyhow`.

## 2. `history`: why gix, not git2

Both crates can do what is needed. Current state, checked against the sources of
`gix 0.90` and `git2 0.21` (libgit2 1.9):

| Need | gix 0.90 | git2 0.21 |
|---|---|---|
| First-parent walk | `rev_walk([tip]).first_parent_only()` | `Revwalk::simplify_first_parent()` |
| Tree-to-tree diff | `Repository::diff_tree_to_tree` (docs: "exists to evoke similarity to `git2`") | `Repository::diff_tree_to_tree` |
| Shallow detection | `is_shallow()`, `shallow_commits()` | `is_shallow()` |
| Mailmap | `open_mailmap()` | `mailmap()` |
| Threads | `ThreadSafeRepository` (`Sync`), cheap per-thread handles | `Repository` is `Send` but not `Sync`: one `open()` per thread |
| Build | pure Rust | vendored C (libgit2) unless a matching system library exists |
| API stability | `0.x`, breaking releases are frequent | stable, boring, battle-tested |

**Decision: gix.** The deciding factors are the thread-safe repository (the pipeline
diffs and reads blobs on all cores, see §5) and the absence of a second C library to
build and link. The "pure Rust" argument is weaker than it looks, because tree-sitter's
grammars are C and need a compiler anyway; the thread model is the real win. The price
is API churn, which is contained by keeping every gix call inside `history` (one module,
about 300 lines) and by pinning the minor version in `Cargo.toml`. Switching to git2
would touch only that module.

Only the features that are needed are enabled (`sha1`, `mailmap`, `parallel`,
`pack-cache-lru-static`); credentials, worktree mutation, status and blame are not
compiled.

### What `history` provides

* `Repository::open(path)` — discovers the repository upwards; "not a git repository"
  becomes a typed error. Bare repositories, linked worktrees and detached `HEAD` work
  because only the object database and `HEAD` are read.
  `Repository::open_from_environment` honours `GIT_DIR` first, as every git subcommand
  must (`git --git-dir=… obit`, hooks); the CLI uses it unless `-C` names a repository.
* `Repository::first_parent_chain_from(tip, limit)` — commits from oldest to newest,
  starting at `tip` (default `HEAD`) and following `parents[0]` only. Merge commits therefore appear once and are diffed against their
  first parent, so a branch merged with `--no-ff` is one event ("merge of branch X"),
  not N events plus a double count.
* `Reader::changes(commit)` — added / modified / deleted blobs of that commit versus
  its first parent (versus the empty tree for a root), pre-filtered by a `PathFilter`:
  language (by extension) and `--path` patterns, which follow git's pathspec rules
  (relative to the current directory, `:/` for the top, `*` crossing directories; see
  `resolve_pathspec`). JavaScript and TypeScript under a `dist/` directory are left out as
  build output, as GitHub Linguist does, unless a `--path` pattern names `dist`. Symlinks and submodules are skipped; pure mode changes are dropped.
  Rename detection is deliberately **off** at this level, see §4.
* `Reader::read_blob(id)` — raw bytes.

### The horizon

History does not always reach a real root: shallow clones stop at the shallow boundary
and `--max-commits` cuts the chain on purpose. In both cases the oldest commit we see
is a *horizon*. Its whole tree is imported as if it were a root commit, but every
function born there is marked `Origin::Inherited`: we know it existed at that point, not
when it was born. Obituaries say so ("already present when the records begin"), ages
are reported as lower bounds, and the CLI prints a warning for shallow clones.

Only one first-parent chain is walked, `HEAD`'s or the one of the revision given on the
command line; other branches and tags are ignored.

### Revisions and ranges

`git obit v2.0` replays the chain up to `v2.0`. `git obit A..B` (also `A..`, `..B`)
replays the chain of `B` in full and then marks which of its commits are *in the range*;
only deaths in those commits are reported, in every report kind. Lives are still traced
from the first commit, so births, ages and obituary texts are the same as in a full run.
This is a property of the reports (`stats::Window`), not of the replay.

Membership follows `git log A..B` on `B`'s first-parent chain: a commit is in the range
unless it is reachable from `A`. One deliberate exception: a merge commit whose merged-in
parents are all reachable from `A` (main merged into a feature branch, asked about with
`main..feature`) brings only work from outside the range and is not counted. `A` need not
be on the chain nor an ancestor of `B`. `A...B` and other multi-tip forms are rejected
with an explanation instead of being approximated.

## 3. `extract`

```rust
pub trait LanguageExtractor: Sync {
    fn language(&self) -> Language;
    fn grammar(&self) -> tree_sitter::Language;
    fn separator(&self) -> &'static str;                    // "::" or "."
    fn function_kinds(&self) -> &'static [&'static str];
    fn classify<'tree>(&self, node: Node<'tree>, kind: &str, source: &[u8]) -> NodeRole<'tree>;
    fn tracks_nested_functions(&self) -> bool { true }
    fn looks_generated(&self, _text: &str) -> bool { false }
    fn is_ignorable(&self, node: Node<'_>, kind: &str, _source: &[u8]) -> bool { … }
}
```

Supported: Rust, Python, Go, Java, JavaScript (`.js .jsx .mjs .cjs`), TypeScript
(`.ts .mts .cts`) and TSX (`.tsx`), each on its official tree-sitter grammar crate.

A shared, **iterative** walker (an explicit `TreeCursor` loop, no recursion, so
pathologically deep generated code cannot overflow the stack) calls `classify` for every
node. It passes the node's kind as a string looked up once per grammar in a table indexed
by `kind_id` (0.2.0; `Node::kind()` measures a C string on every call, and the walker used
to call it several times per node). That is why `classify` and `is_ignorable` take `kind`. The extractor answers one of: *this is a function* (with name, signature and body),
*this opens a scope* (`impl Foo`, `class Bar`, `mod baz`, an enclosing function), or
*nothing special*. Adding a language means writing one `classify` plus tests.

Per function the extractor records:

| Field | Meaning |
|---|---|
| `name` | simple identifier, e.g. `parse_config` |
| `qualified_name` | scope-qualified, e.g. `Config::parse_config`, `<Config as Display>::fmt`, `Config.parse` |
| `signature` | text up to the body, whitespace collapsed |
| `lines` | 1-based, inclusive |
| `body_hash` | 128-bit (xxh3) hash of the **normalized token stream** of the body |
| `body_tokens` | token count of the body (used to gate rename detection) |
| `body_sketch` | bottom-k MinHash of the body's token trigrams: 32 `u32`, empty below 24 tokens (fuzzy renames, §4.4 pass 6) |

**Normalization.** The body hash covers the tree *shape* and the text of every leaf
token, skipping comments (and Python docstrings). Whitespace never reaches the hash
because only tokens do. Node kinds are hashed as strings, not numeric ids, so hashes do
not depend on grammar-internal numbering. Structure is included on purpose: in Python
`if x:\n a()\nb()` and `if x:\n a()\n b()` have the same leaves but different meaning.
Nested named functions are *excluded* from the enclosing function's hash, so editing an
inner function modifies the inner function only. The hashed byte stream is unchanged since
0.1.0 (a golden test pins the hashes), and the tokens are buffered and hashed with one
`xxh3_128` call.

**Robustness.**

* Binary blobs (NUL byte in the first 8000 bytes, after a BOM check) are skipped.
* Encodings: UTF-8 (BOM stripped), UTF-16 with BOM, and — if the bytes are not valid
  UTF-8 — Windows-1252 as the fallback for legacy Latin-1 sources.
* Blobs above 4 MiB are skipped; each parse has a wall-clock deadline (tree-sitter
  progress callback).
* Generated JavaScript and TypeScript is skipped (`SkipReason::Generated`): an
  `@generated` or `webpackBootstrap` marker in the first KiB, a `sourceMappingURL`
  comment in the last KiB (compiler output), or an average line longer than 300 bytes
  (minified). The longest line alone is not a criterion: test files with one huge
  fixture line are real code.
* A tree with syntax errors is *usable*: functions whose own nodes are intact are still
  extracted. The extractor then asks where the damage is. Errors **inside the body of an
  extracted function** (`ParseQuality::LocalErrors`) cannot have swallowed a declaration,
  so the function list is believed complete. Old Rust's `try!` macro is the classic: in
  ripgrep's history 462 of 2,471 parsed file versions carry such local errors and exactly one has structural damage. Errors
  **between** functions (`ParseQuality::SyntaxErrors`) may have swallowed one, and the
  lifecycle layer treats such a version conservatively (§4, "untrusted versions").
* Parse results are pure functions of `(language, bytes)`, so they are cached by blob
  OID: the same blob is never parsed twice within the cache budget (§5).

## 4. `lifecycle` — the heart

### 4.1 Identity

A function's identity is a `LifeId` assigned at its first appearance and kept through
modifications, renames and moves. Identity is established by *matching consecutive
states of the repository*, not by a global key. A key like `path + name` would break on
overloads (Java), `cfg`-twins (Rust) and any rename.

### 4.2 State machine

```mermaid
stateDiagram-v2
    [*] --> Alive: Birth
    Alive --> Alive: Modification
    Alive --> Alive: Reincarnation (renamed)
    Alive --> Alive: Emigration (moved to another file)
    Alive --> Dead: Death
    Dead --> Alive: Resurrection ("Lazarus")
    Alive --> [*]: end of history, still alive
    Dead --> [*]: end of history, stays dead
```

| Event | Meaning | Detected by |
|---|---|---|
| **Birth** | first appearance (or `Inherited` at the horizon) | new function, no match, not in the graveyard |
| **Modification** | body hash or signature changed | matched pair with different hash/signature |
| **Death** | disappeared | old function without a match |
| **Reincarnation** | renamed (qualified name changed) | same commit, same body hash, new name |
| **Emigration** | moved (path changed) | same commit, other file |
| **Resurrection** | dead identity returns | later birth with same qualified name and same final body hash |

`Reincarnation` and `Emigration` may fire together in one commit (moved *and* renamed).

### 4.3 Invariants

Written down so they can be tested (`Tracker::check_invariants`, built on
`lifecycle::invariants::check_lives`, runs after every commit of the scripted scenarios and
of a seeded randomized replay, which also checks that the tracker's view of every trusted file
equals the parse of that file):

1. **Alive xor dead.** At every commit an identity is exactly one of unborn, alive or
   dead; never two. (Enforced by the type: `Life::events` alternates, and "alive" is
   derived from the last lifecycle event, never stored twice.)
2. **Alternation.** Lifecycle events alternate `Birth, (Death, Resurrection)*`; a
   `Death` is only valid while alive, a `Resurrection` only while dead.
   `Modification`, `Reincarnation` and `Emigration` are only valid while alive.
3. **One transition per commit.** An identity has at most one `Birth`/`Death`/
   `Resurrection` per commit.
4. **Bijection.** After each commit, every function in a trusted file version is owned
   by exactly one alive identity, and no alive identity owns two functions.
5. **Monotonic time.** Event commit indices strictly increase per life; durations are
   computed with saturating subtraction so clock skew can never yield a negative age.

### 4.4 Matching a commit

For every commit the tracker receives, per changed path, the new parse (or "deleted").
It holds the previous function set per path itself, so it never needs the old blob.
Matching runs in passes, **strongest evidence first**; every function takes part in at
most one pair.

1. **In file, same qualified name and signature.** Unchanged or body-modified.
   Duplicates (`cfg` twins, Python property setters) pair by equal hash first, then in
   source order.
2. **In file, same qualified name, signature changed** — only if unique on both sides.
   (A Java overload that is *replaced* by another signature is a Modification; if both
   overloads exist, pass 1 already paired them.)
3. **Across files, same qualified name and same body hash** → `Emigration`.
4. **Same body hash, different name** → `Reincarnation` (plus `Emigration` if the file
   differs). Same-file pairs win over cross-file pairs, then closer names, then source
   order.
5. **Across files, same qualified name, different hash**, but only between a pair of
   files that already exchanged functions in pass 3/4 → `Emigration` + `Modification`
   ("file moved *and* edited").
6. **Renamed and edited** (0.2.0, off with `--exact-renames`) → `Reincarnation` +
   `Modification`. Leftover dead and born functions of the commit pair up by the
   estimated Jaccard similarity of their body sketches, when
   * both bodies have at least 24 tokens and neither is more than twice the other,
   * they are in the same file, or in files that already exchanged functions,
   * the names differ (same-name cases are passes 2 and 5),
   * the similarity is at least 0.5 and beats every alternative of *both* partners by
     0.15 (no guessing between look-alikes),
   * the commit needs at most 4096 comparisons (mass changes are left alone).

   The thresholds were fixed before evaluation. Checked by hand against the diffs on 30
   random pairs each from ripgrep and hugo: 59 correct, one wrong (a function split in
   two, its larger half paired with the original). The pass adds 72 pairs in ripgrep's
   history and 599 in hugo's. With `--exact-renames` the output is byte-identical to
   0.1.0's on both.

Everything left over is a **death** (old side) or a **birth** (new side). A birth that
matches a dead identity (below) is a **resurrection** instead.

**Triviality gate.** Bodies shorter than 12 tokens (getters, `Default::default`,
`fn main() {}`) are too generic to be fingerprints. For passes 3 and 4 they only pair if
the pairing is *unique* in the commit (exactly one candidate on each side, same file for
pass 4). Otherwise two unrelated getters would "reincarnate" each other.

**Resurrection.** A graveyard index maps `(qualified name, final body hash)` to dead
identities. A newborn with the same key resurrects the identity, preferring the same
path, then the most recently deceased. Cross-path resurrection of trivial bodies is not
allowed. The key deliberately requires the *same body*: a new function that merely
reuses a dead name is a different function ("namesake"), and calling it Lazarus would
poison the hall of fame. Delete-and-recreate of a *file* is covered: its functions die at
the deletion and come back at the recreation.

**Untrusted versions.** If the new parse of a file has structural syntax errors (or was
skipped: binary, too large), it may legitimately *add* and *modify* functions but may not *kill*:
functions that merely vanished from an unreliable parse stay alive until a clean version
or a file deletion settles the question. Otherwise one transient broken commit would
produce a wave of deaths followed by a wave of fake resurrections. Cost: in a file the
grammar can never parse cleanly (Python 2 code under a Python 3 grammar), deaths are
deferred until the file is deleted.

### 4.5 Facts recorded at death

At the moment of death the tracker records what the obituary will need and cannot
reconstruct later: how many functions died in the same commit (`companions`), how many
siblings survive in the same file, how many died there earlier (predeceased), and a
bounded sample of their ids (nearest by line position, at most 256) from which the
obituary picks the most name-similar relative.

### 4.6 Limits of the heuristics

* **Rename + edit in one commit** is recognized only when pass 6's conditions hold:
  bodies under 24 tokens, edits that change more than about half of the token trigrams,
  renames into a different file that nothing else moved to, and commits with too many
  candidates still read as death plus birth. (Git has the same blind spot below its
  similarity threshold.) A split can be read as a rename of the larger half.
* **Copy-and-modify** (`foo` copied to another file, original edited) is a birth, not a
  move.
* **Swaps** (two functions exchanging names) are read as modifications.
* **Split / merge** of functions is read as death + birth.
* **Rename across commits** (delete in one commit, re-add under a new name in the next)
  is a death and a birth; only the same *name and body* is recognized as resurrection.
* **First-parent attribution.** A feature branch merged with a merge commit is one
  commit by whoever merged it, so births and deaths inside it are attributed to the merge
  commit. For GitHub-style merge commits the headline is taken from the PR title in the
  body.
* **Macro-generated functions** are invisible to tree-sitter, and so are functions
  inside Java anonymous classes and lambdas, and JavaScript callbacks and other anonymous
  functions (only functions with a name, or bound to a name at module or class level,
  are tracked).
* **Build output that is not recognizable as such**: non-minified copies of sources
  committed outside `dist/` (lodash's `npm-package/lodash.js`, for example) are analysed
  like any source, and their functions die again with every rebuild. Vendored libraries
  (a checked-in `jquery.js`) are analysed too.
* **TypeScript variance annotations** (`in`/`out` on type parameters, TypeScript 4.7) are
  not supported by tree-sitter-typescript 0.23.2, the newest official release; files
  using them parse with structural errors and their deaths are deferred (§4.4
  "untrusted versions").

## 5. `chronicle`: the replay

The chain is processed in windows of 512 commits:

1. *parallel* — diff each commit against its first parent (rayon, one gix handle per
   worker);
2. *parallel* — read and parse every blob of the window that is not yet cached
   (deduplicated by OID);
3. *sequential* — feed the commits, in order, to the lifecycle tracker.

Only step 3 is inherently sequential, and it is cheap hash-map matching. The in-memory
parse cache is a two-generation map (`young`/`old`, 8192 entries each, swapped when
`young` is full), a classic approximation of LRU without a dependency.

### The persistent parse cache (0.2.0)

Parsing is most of the work (on hugo, 29.6 of 35.5 seconds of single-threaded
extraction), and the parse of a blob never changes, so it is kept on disk between runs:
one file per `(blob id, language)` under the operating system's cache directory
(`$XDG_CACHE_HOME/git-obit`, `~/Library/Caches/git-obit`, `%LOCALAPPDATA%\git-obit\cache`;
`GIT_OBIT_CACHE_DIR` overrides). Entries are written atomically (temporary file, rename),
readable by the user only, checksummed, and stored under a directory named after a
**fingerprint** of everything extraction depends on: the extract sources (embedded at
compile time; `extract::fingerprint::SOURCES` must list every file of `src/extract/`, a
test checks it), the crate version, the tree-sitter ABI and the structure of every
grammar. A change to any of them makes old entries unreachable, so a stale cache cannot
change results; damaged or foreign entries are discarded and parsed again; failures only
warn. Parses that hit the time limit are not stored. When a run wrote entries, the
oldest are deleted beyond `GIT_OBIT_CACHE_MAX_MB` (default 1024).

The invariant "the cache never changes the output" is tested: the same report with an
empty cache, a warm cache, a cache with damaged entries and `--no-cache` must be
byte-identical. Reading the repository is the only use of it: the cache lives outside
the repository and nothing is ever written into it. Output is **deterministic** regardless of
thread scheduling: parallel steps only produce data that is consumed in chain order.

## 6. `obituary`

No LLM. Determinism and variety come from three ideas:

* **Facts first.** `Facts` collects everything the prose may talk about (age in days and
  in commits, modification count, refactoring count, authors, siblings, weekday and time
  of day, calendar easter eggs, name traits…). Prose never computes; it only phrases.
* **Bricks with variants and conditions.** Each sentence slot has at least five to eight
  variants. Slots are conditional (a mayfly gets a different eulogy than a veteran; the
  "famous for issue #88" sentence only exists if a commit really mentioned `#88`).
  Templates use `{placeholders}`; a unit test renders every variant against a rich fact
  set and fails on any leftover brace.
* **Seeded, per-slot randomness.** The seed is a stable hash of the function's final
  qualified name, final body hash and its birth and death commits. Each slot derives its
  *own* stream from `(seed, slot name)`, so adding a slot or a variant elsewhere does not
  reshuffle unrelated choices. The generator is a hand-written SplitMix64: `rand`'s
  `StdRng` explicitly reserves the right to change algorithms between releases, which
  would break "same death, same obituary".

**Cause of death** is classified from the death commit's headline by an ordered rule
table (`regex::RegexSet`, first match wins): `refactor` → "Refactoring (natural causes)",
`unused`/`dead code` → "Died of loneliness, never called", `fix` → "Fell in the line of
duty", `revert` → "Unborn by revert", `perf`/`optimize` → "Replaced by a faster model",
`wip`/`tmp` → "Tragic workplace accident", and more. When the message says nothing, the
context may (the file was deleted; the commit killed many functions); otherwise
"Undisclosed circumstances". New rules are one table row plus one test
(see `CONTRIBUTING.md`).

`--anonymous` replaces author names by "a developer" at fact-gathering time, so no
renderer can leak a name by accident. Since 0.2.0 it also redacts commit subjects used as
last words: merge subjects name their source branch or fork ("Merge pull request #7 from
alice/x"), and any subject can contain an `@mention`, an e-mail address or the name of
an author of the history. Matching is textual: a one-word author name is replaced only as
written (an author called "Further" must not turn "further work" into "a developer
work"), full names ignoring case. A name spelled differently in a subject than in the
author field, or a handle that is nobody's author name, is not caught. E-mail addresses are used for identity only
(grouping, mailmap) and never printed.

## 7. `render`

Three formats over the same data: `terminal` (colour via `anstyle`/`anstream`, which
honours `NO_COLOR`, `CLICOLOR_FORCE` and non-TTY output), `markdown`, and `json` with a
versioned schema (`docs/JSON.md`). Renderers are pure functions into `impl Write`, which
is what makes snapshot testing trivial.

The **graveyard** is laid out from the terminal width: stones of fixed width are placed
in rows, the oldest graves in the back (top), the newest in the front. Stone shape,
size and decoration derive from each function's life (long-lived → monument,
mayfly → tiny marker, resurrected → disturbed earth), with a seeded jitter so rows do
not look stamped.

## 8. Complexity

N = commits on the first-parent chain, U = unique changed blobs, S = their total size,
F = functions in a changed file, L = lives (functions ever seen).

| Step | Time | Memory |
|---|---|---|
| Chain walk | O(N) | O(N) commit infos |
| Tree diffs | O(Σ changed entries + tree depth) per commit; unchanged subtrees are skipped by OID | O(window) |
| Parsing | O(S), each unique blob once (tree-sitter is linear in practice) | parse cache, bounded |
| Matching one commit | O(Σ F) expected (hash maps); cross-file passes use hash-keyed pools | O(Σ F) |
| Whole replay | O(S + Σ F + N) | O(L + current functions) |
| Family facts at death | O(F) per death | ≤ 256 ids per death |
| Obituaries | O(1) per rendered obituary after the replay | — |

### Measured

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

Single-threaded extraction of hugo's whole history (`examples/profile_extract.rs`) takes
35.5 s, of which tree-sitter parsing is 29.6 s and a bare walk over every node 2.9 s:
parsing dominates, which is why the cache, not the walker, is the big lever. The
first run is slower than `--no-cache` by the time it takes to write the cache. Matching
pass 6 costs about 0.3 s on hugo. Peak memory grew by about a fifth over 0.1.0 because
parse results now carry the body sketches. On a JavaScript history that commits its
build (lodash: 2.5 GB of JavaScript in 12,195 distinct file versions) parsing takes
minutes; only the parse cache helps there.

Within one run the in-memory blob cache saves little, because nearly every changed blob
is unique (hugo's history at `154f96b6d` has 22,684 distinct ones in supported languages);
parallelism is the win there, and across runs the persistent cache is.

## 9. Testing strategy

* **Unit**: every extractor (free, methods, nested, generic, overloaded), the cause
  classifier, the picker, text helpers.
* **Lifecycle**: hand-built `ParsedFile`s drive the tracker through birth, death, rename,
  move, resurrection and combinations *within one commit*; a seeded randomized replay
  checks the invariants of §4.3 after every commit.
* **Integration**: a helper builds real repositories with the `git` CLI (fixed authors
  and dates), then asserts exact lives — including merges, shallow clones, empty
  repositories, binary files, syntax errors and Latin-1 sources.
* **Snapshots** (`insta`): obituary prose, graveyard at several widths, hall of fame,
  census and the JSON output, so the prose stays deterministic.

## 10. Ideas for later

`--lang de` (German obituaries), SVG condolence cards, a "today in history" mode,
more languages (C, C#, Ruby), `.git-obit.toml` for custom causes of death, splits and
merges of functions as events of their own.
