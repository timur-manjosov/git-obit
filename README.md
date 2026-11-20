# git-obit

[![CI](https://github.com/timur-manjosov/git-obit/actions/workflows/ci.yml/badge.svg)](https://github.com/timur-manjosov/git-obit/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue)](#license)

**Every codebase is a graveyard. `git obit` writes the obituaries.**

`git obit` walks your repository's history, follows every function from birth to death at the
AST level, and writes a dignified, slightly absurd obituary for each one that died. The
parsing is real ([tree-sitter](https://tree-sitter.github.io/)), the tracking is real
(a function that was renamed or moved is *not* dead), and the jokes only work because the data
is right. Written in Rust, no language model involved: the same death always gets the same
obituary.

```
────────────────────────────────────────────────────────────
                    IN LOVING MEMORY OF
                func Formats.FromFilename()
      output/outputFormat.go · 2017-03-27 – 2026-02-15
────────────────────────────────────────────────────────────
Formats.FromFilename() passed away late on a Sunday night.
It was eight years and 11 months old, having outlasted 6,088
commits. Authored into existence by a developer (commit
5c5efa0), it spent its life bringing new values into the
world.

It underwent a single modification, and was understandably
reluctant to discuss it. Nobody was surprised when it came
back after less than a minute; nobody is surprised that
it died again. #3614 (commit c43b512) was its brush with
greatness, back in 2017. A fixture of the public API, its
departure will be noted by people who never knew its name.

Cause of death:  Died of loneliness, never called
Laid to rest by: a developer, in commit 8d19f5a
Last words:      "output: Remove unused method"

Its passing was shared with one other, who fell in the same
commit. Its older sibling BaseFilename() survives it, along
with the rest of the family in output/outputFormat.go: ten
siblings in all. Waiting for it on the other side: four
siblings, among them DecodeFormats().
        The wake will be held in the issue tracker.
────────────────────────────────────────────────────────────
```

*A real obituary, written for `Formats.FromFilename` in [gohugoio/hugo](https://github.com/gohugoio/hugo): born in
[`5c5efa0`](https://github.com/gohugoio/hugo/commit/5c5efa03d2512749950b0d05a7d4bde35ecbdc37), buried in
[`8d19f5a`](https://github.com/gohugoio/hugo/commit/8d19f5a78b88db795cfc5e406eaec19816e8c65e). Authors are redacted with `--anonymous`.*

## Install

```sh
git clone https://github.com/timur-manjosov/git-obit && cd git-obit
cargo install --path .          # installs the `git-obit` binary into ~/.cargo/bin
```

You need Rust 1.90 or newer and a C compiler (the tree-sitter grammars are C). There is no
libgit2: the repository is read with [gitoxide](https://github.com/GitoxideLabs/gitoxide).

## Usage

Git runs any executable called `git-<name>` on your `PATH` as `git <name>`, so once
`~/.cargo/bin` is on your `PATH`:

```sh
git obit                          # the 10 most recent deaths
git obit --name parse_config      # one function (finds it under former names too);
                                  # a function that is still alive gets a status report
git obit --graveyard              # a cemetery sized to your terminal
git obit --hall-of-fame           # records: the Elder, the Mayfly, Lazarus, ...
git obit --census                 # demographics of the living and the dead
```

| Option | |
|---|---|
| `--name <NAME>` | Obituary of a specific function (simple, qualified or former name, case-sensitive; if nothing matches, a case-insensitive substring match) |
| `--graveyard` / `--hall-of-fame` / `--census` | Other reports (mutually exclusive with each other and with `--name`) |
| `--since <DATE>` `--until <DATE>` | Only count deaths in this inclusive range (`YYYY-MM-DD`). Lives are always reconstructed from the full history, so ages stay right |
| `--path <GLOB>` | Only look at files under this path prefix or matching this glob (repeatable) |
| `--lang <rust\|python\|go\|java>` | Only look at these languages (comma-separated or repeated) |
| `--max-commits <N>` | Only replay the newest N first-parent commits; older functions are recorded as *inherited* |
| `--format <terminal\|markdown\|json>` | Output format; JSON has a [documented, versioned schema](docs/JSON.md) |
| `--anonymous` | Replace every author name by "a developer". The humour is aimed at code, never at people |
| `-n, --limit <N>` | How many obituaries or graves to show (default 10 and 24) |
| `--color <auto\|always\|never>` | Colour follows `NO_COLOR`, `CLICOLOR_FORCE` and whether stdout is a terminal |
| `-C, --repo <PATH>` | The repository to read (default: the current directory) |

`git obit --help` is intercepted by git, which looks for a man page called `git-obit`. Use
`git obit -h` or `git-obit --help`.

Shallow clones are detected: functions that already existed at the shallow boundary are
recorded as *inherited*, their ages become lower bounds, and a warning on stderr says so
(`git fetch --unshallow` brings the full story).

## What counts as a death

Every function is followed through the commits of the first-parent history (merges are
counted once) as a small state machine:

```mermaid
stateDiagram-v2
    [*] --> Alive: Birth
    Alive --> Alive: Modification
    Alive --> Alive: Reincarnation (renamed)
    Alive --> Alive: Emigration (moved to another file)
    Alive --> Dead: Death
    Dead --> Alive: Resurrection ("Lazarus")
```

* **Reincarnation**: in one commit a function disappears and one with the *same normalized
  body* appears under a new name. A rename, not a death.
* **Emigration**: same name and same body, different file. A move, not a death.
* **Resurrection**: a dead function returns with the same name and the same body (a `git
  revert`, or a file deleted and recreated). It keeps its identity; its Lazarus count goes up.
* **Normalized body** means whitespace, comments and docstrings do not matter; tree shape and
  tokens do. Bodies of nested functions are not part of their parent's.

The cause of death is read from the commit message that killed the function:

| Commit says | Cause of death |
|---|---|
| `refactor` | Refactoring (natural causes) |
| `remove dead code`, `unused` | Died of loneliness, never called |
| `fix` | Fell in the line of duty |
| `revert` | Unborn by revert |
| `perf`, `optimize` | Replaced by a faster model |
| `wip`, `tmp` | Tragic workplace accident |
| (nothing useful) | Undisclosed circumstances |

...and a dozen more (rewrites, migrations, deprecations, cleanups, formatting runs, whole
files demolished, extinction events). The rules are an ordered table, easy to extend; see
[CONTRIBUTING.md](CONTRIBUTING.md).

## Real runs

Everything below is real output, produced on 2026-11-20 with `git obit` (release build) and
`--anonymous` against fresh clones of well-known projects: ripgrep @ `48242a714b`, requests @ `3c7baaa05a`,
hugo @ `68434ddaf4`. History moves on, so a run today will differ.

### ripgrep (Rust): the clap era ends

`git obit --name try_main` finds the function that ran ripgrep for seven years, killed together with 260 others by the commit that replaced clap with lexopt
([`082245d`](https://github.com/BurntSushi/ripgrep/commit/082245dadb3854238e62b91aa95a46018cf16ef1)):

```
────────────────────────────────────────────────────────────
                    IN LOVING MEMORY OF
                       fn try_main()
       crates/core/main.rs · 2016-08-28 – 2023-10-16
────────────────────────────────────────────────────────────
We are sorry to report that try_main() went to its rest on
a Monday evening, with dinner going cold, aged seven years
and one month, having lived through 1,790 commits and two
refactorings. A developer brought it into the world in
commit c809679; it dedicated its days to trying main.

It endured 27 modifications: a survivor, if not exactly a
winner. It survived two refactorings, each billed as "just
a small cleanup". Friends from the early days still called
it run(). It briefly graced a commit message in 2016: #4.
It never recovered from the attention. It was not a murder;
it was a landscaping decision. It was private by nature
and quiet by habit; nobody outside its file knew it well. A
rewrite claimed it, as rewrites will.

Cause of death:  Overwritten by its successor
Laid to rest by: a developer, in commit 082245d
Last words:      "cli: replace clap with lexopt and
                 supporting code"

A mass casualty event: 261 functions went down together. Its
older brother main() survives it, along with the rest of the
family in crates/core/main.rs: 12 siblings in all.
    In lieu of flowers, please update the documentation.
────────────────────────────────────────────────────────────
```

And the records of the whole repository, `git obit --hall-of-fame`; the Great Extinction is the
[`bb110c1`](https://github.com/BurntSushi/ripgrep/commit/bb110c1) libripgrep migration:

```
════════════════════════════════════════════════════════════
                   HALL OF FAME · ripgrep
════════════════════════════════════════════════════════════

★ The Elder · oldest function still alive
  main()  ·  ten years and eight months
  crates/core/main.rs  ·  born 2016-02-27
  main() has given ten years and eight months of faithful
  service and has not once asked for a raise.

★ The Mayfly · shortest life on record
  unmatched()  ·  less than a minute
  ignore/src/types.rs  ·  born 2018-01-08
  Here and gone within less than a minute, unmatched() is
  the shortest-lived function on record, and a brilliant
  one.

★ Lazarus · most often risen from the dead
  has_uppercase_literal()  ·  1 resurrection
  crates/pcre2/src/matcher.rs  ·  born 2016-09-24
  has_uppercase_literal() has risen from the dead, 1
  resurrection in all, and has never learned its lesson.

★ The Survivor · most edited function still alive
  main()  ·  17 modifications
  crates/core/main.rs  ·  born 2016-02-27
  Through 17 modifications, main() has persevered, mostly
  out of stubbornness.

★ Serial Undertaker · most functions laid to rest
  a developer  ·  1,571 burials
  A developer has seen 1,571 functions out and not once
  forgotten the flowers.

★ The Nomad · most moves between files
  Parser::parse()  ·  4 moves
  crates/globset/src/glob.rs  ·  born 2016-08-25
  4 moves: Parser::parse() has never met a file it could
  not outgrow.

★ The Chameleon · most names
  Dir::link_dir()  ·  2 renames
  tests/util.rs  ·  born 2016-09-09
  Dir::link_dir() went through 2 renames and still could not
  decide what it wanted to be called.

★ The Great Extinction · deadliest single commit
  commit bb110c1  ·  313 casualties
  2018-08-03  ·  a developer  ·  "ripgrep: migrate to
  libripgrep"
  313 functions fell in a single commit; the repository has
  not been the same since.
```

### requests (Python): a cemetery

`git obit --graveyard -n 12` draws the twelve most recent graves, oldest at the back. Long-lived
functions get monuments, mayflies a small marker, flowers lie on much-edited graves, and the
disturbed earth with the little hand marks a function that rose from the dead:

```
 + .*   * +          * .                     +              .*           .-.
      .+    .                                      .                    ( o )
 +    *        .        .        .      .    .      *           .        `-'   .
                †  †  †   THE REQUESTS MEMORIAL GARDEN   †  †  †

                         ^                ^
                        /|\              /|\
                       / | \            / | \
    .-------.         |  |  |          |  |  |
   / R.I.P.  \      __|_____|__      __|_____|__
  |test_json_…|    |     u     |    |response_h…|         .-.
  | 2019-2020 |    | 2014-2022 |    | 2018-2022 |        | † |
  | Reverted  |    |  Unknown  |    |Reformatted|   test_different…
  |___________|   _|___________|_  _|___________|_     2024 (3d)
 '``"""..`,.,'.."`,`"'.'`'``,..".,,'",`'".`..'.`.`",."",,".",,''",'
           ^                ^                ^                ^
          /|\              /|\              /|\              /|\
         / | \            / | \            / | \            / | \
        |  |  |          |  |  |          |  |  |          |  |  |
      __|_____|__      __|_____|__      __|_____|__      __|_____|__
     |initialize…|    |finalize_o…|    | run_tests |    |_encode_pa…|
     | 2016-2024 |    | 2016-2024 |    | 2016-2024 |    | 2011-2026 |
     |  Removed  |    |  Removed  |    |  Removed  |    |Refactored |
    _|___________|_  _|___________|_  _|___________|_  _|___________|_
    ,`''.,`..."'..``.'"`"''.,."',.'```,'""'.,'`,`.'.,,'.'``.'`"`".*""'
        ^                ^                ^
       /|\              /|\              /|\
      / | \            / | \            / | \
     |  |  |          |  |  |          |  |  |         .-------.
   __|_____|__      __|_____|__      __|_____|__      / R.I.P.  \
  |iter_conte…|    |iter_lines |    |to_key_val…|    |test_reque…|
  | 2011-2026 |    | 2011-2026 |    | 2012-2026 |    | 2024-2026 |
  |Refactored |    |Refactored |    |Refactored |    |  Unknown  |
 _|___________|_  _|___________|_  _|___________|_   |___________|
 ,.``,.",*",,'``"`,`"*,,`...`."'","','`'`'``'`.``".`.`.',`",'.`''"`
-|-|-|-|-|-|-|-|-|-|-|-|-|-|-|-|-|-|-|-|-|-|-|-|-|-|-|-|-|-|-|-|-|-|-|-|-|-|-|-|

 1,548 souls rest here · 711 still walk among the living
 The 12 most recent graves are drawn; the other 1,536 lie in the catacombs
 below.
```

### hugo (Go): the census

`git obit --census` on a repository with almost ten thousand commits:

```
════════════════════════════════════════════════════════════
             CENSUS OF HUGO · as of 2026-11-19
════════════════════════════════════════════════════════════

Population               8,211 living, 5,263 deceased
Residences               873 files with at least one resident
Age of the living        1750 days on average, 1427 at the median
Life expectancy          1029 days
Infant mortality         5.0% die within a week
Most populous file       resources/page/page_nop.go (133 residents)
Deadliest file           hugolib/site.go (280 casualties)


Causes of death
  Crowded out by a new feature                1139 ██████████████████
  Extinction event                             644 ███████████       
  Spring cleaning                              592 ██████████        
  Refactoring (natural causes)                 509 █████████         
  Undisclosed circumstances                    464 ████████          
  Demolished along with its home               324 ██████            
  Overwritten by its successor                 305 █████             
  Deliberate removal, no questions asked       299 █████             
```

Its Great Extinction, [`7285e74`](https://github.com/gohugoio/hugo/commit/7285e74), killed
575 functions at once ("Rework page store, add a dynacache").

### gson (Java): the living

Ask about a function that is still alive and `git obit` answers accordingly
(`git obit --name JsonParser.parseString`):

```
────────────────────────────────────────────────────────────
        REPORTS OF ITS DEATH ARE GREATLY EXAGGERATED
                  JsonParser.parseString()
     gson/src/main/java/com/google/gson/JsonParser.java
                      born 2019-04-15
────────────────────────────────────────────────────────────
JsonParser.parseString() is, at the time of writing, still
among us, aged seven years and seven months, after 779
commits on the main line. Born to a developer in commit
c5a3f21, it devoted itself to parsing string.

Untouched since birth, it watched seven years and seven
months go by without a single modification. It lived in
public, which is no way to live, and died there too.

Status:    Alive and well
Born:      2019-04-15 to a developer, in commit c5a3f21
Residence: gson/src/main/java/com/google/gson/
           JsonParser.java
     No obituary will be written until further notice.
────────────────────────────────────────────────────────────
```

## Output formats

* **terminal** (default): obituary cards 60 columns wide, the cemetery, tables and bar charts.
  Layout is by display width, so CJK identifiers do not break it. Colour is automatic and
  honours `NO_COLOR`, `CLICOLOR_FORCE`, `--color` and non-TTY output.
* **markdown**: for READMEs, issues and wikis.
* **json**: [stable schema](docs/JSON.md), no e-mail addresses, nothing machine-hostile.

## Performance

Measured with a release build on an AMD Ryzen 7 PRO 8840U (8 cores, 16 threads), warm file
cache, `git obit --format json -n 1` (the whole history is replayed whatever is printed):

| Repository | Language | First-parent commits | Wall time | Peak memory |
|---|---|---:|---:|---:|
| [gohugoio/hugo](https://github.com/gohugoio/hugo) | Go | 9,748 | 5.3 s | 203 MiB |
| [BurntSushi/ripgrep](https://github.com/BurntSushi/ripgrep) | Rust | 2,245 | 1.3 s | 169 MiB |
| [psf/requests](https://github.com/psf/requests) | Python | 2,670 | 1.1 s | 123 MiB |
| [google/gson](https://github.com/google/gson) | Java | 2,082 | 1.0 s | 95 MiB |

The same hugo run with `RAYON_NUM_THREADS=1` takes about 32 seconds. Tree diffs and parsing run on
all cores; only the cheap identity matching is sequential, and every unique blob is parsed
once. The result does not depend on thread scheduling.

## Languages

Rust, Python, Go and Java, through an extractor trait; adding a language is one `classify`
function plus tests ([CONTRIBUTING.md](CONTRIBUTING.md)). Files in other encodings (UTF-16
with BOM, Latin-1) are transcoded, binary files and files over 4 MiB are skipped, and syntax
errors are tolerated: errors inside a function body do not hide functions, while damage
*between* functions defers deaths in that file until it parses cleanly again.

## Honest limits

Obituaries are only as good as the matching. [DESIGN.md](docs/DESIGN.md) lists the rules and the
cases they cannot see; the short version:

* A function that is **renamed and edited in the same commit** looks like a death plus a birth.
  The same goes for a function moved between files *and* edited when nothing else moved with it.
* **Copy-and-modify** is a birth. **Swapped names** look like modifications.
* A feature branch merged with a merge commit is **one event by whoever merged it**: births and
  deaths inside it are attributed to the merge (for GitHub merge commits, the pull request
  title is used as the last words).
* Functions generated by macros, and methods of anonymous classes and lambdas, are invisible.
* `--path` and `--lang` filter what is analysed, so a function that moves from an analysed
  file to a filtered one looks dead.

## Documentation

* [docs/DESIGN.md](docs/DESIGN.md): architecture, the lifecycle state machine, the rename and
  move heuristics, complexity, why gitoxide.
* [docs/JSON.md](docs/JSON.md): the JSON schema.
* [CONTRIBUTING.md](CONTRIBUTING.md): adding a language, a cause of death or a few more
  sentences.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT) at your option.
