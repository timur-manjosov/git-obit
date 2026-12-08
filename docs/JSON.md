# JSON output

`git obit --format json` writes one JSON document to stdout. The schema is versioned and
**additive within a version**: fields may be added, never renamed, removed or repurposed.
A breaking change bumps `schema_version`.

* E-mail addresses never appear. With `--anonymous`, every author is `"a developer"`.
* Dates are `YYYY-MM-DD` in the *author's own* local time (the offset recorded in the
  commit), like `git log`.
* Ids are full 40-hex commit ids; `short_commit` is the 7-character abbreviation.
* Treat unknown enum values (a new language, a new cause of death) as you would an unknown
  field: later versions may add them.

### Changes in 0.2.0

All additive or clarifications; `schema_version` stays `1`.

* `function.language` can also be `"javascript"`, `"typescript"` or `"tsx"`.
* A revision range (`git obit v1.0..v2.0`) limits which deaths are in scope, like
  `--since`/`--until`: `total_deaths`, the census, the graveyard and the hall of fame count
  only deaths in commits of the range. Lives are still traced from the first commit, so
  ages and births do not change. The range itself is not echoed in the document.
* `life.former_names` now also lists names a function had before a rename that edited it
  in the same commit (recognized by body similarity); `--exact-renames` turns that off.
* `census.median_age_days`: for an even number of living functions, the mean of the two
  middle ages, rounded down to a whole day (0.1.0 took the upper middle value).

## Envelope

Every document starts with:

| Field | Type | Meaning |
|---|---|---|
| `schema_version` | integer | Currently `1`. |
| `tool` | string | Always `"git-obit"`. |
| `tool_version` | string | The crate version that wrote the document. |
| `command` | string | `"obituaries"`, `"hall-of-fame"`, `"census"` or `"graveyard"`. |

followed by the fields of the command, described below.

## `command: "obituaries"`

Written for the default mode (most recent deaths) and for `--name`.

| Field | Type | Meaning |
|---|---|---|
| `repository.name` | string | The repository's directory name. |
| `repository.history` | `"complete"` \| `"shallow"` \| `"truncated"` | Whether the records reach back to the first commit. Shallow clones and `--max-commits` make ages lower bounds. |
| `repository.commits_analyzed` | integer | Commits replayed. |
| `total_deaths` | integer | Deaths in scope (for `--name`: the number of matching functions, living ones included, or with a range or a date window only those that died in it); `obituaries` may hold fewer (`-n`). In scope means: in the revision range and the `--since`/`--until` window, if given. |
| `obituaries` | array | Newest death first. |

Each element of `obituaries`:

| Field | Type | Meaning |
|---|---|---|
| `status` | `"deceased"` \| `"living"` | `--name` on a living function yields a status report. |
| `function.name` | string | Simple name, e.g. `parse_config`. |
| `function.qualified_name` | string | Scope-qualified: `Config::parse_config`, `<Config as Display>::fmt`, `Config.parse`, `Outer.Inner.method`. |
| `function.language` | `"rust"` \| `"python"` \| `"go"` \| `"java"` \| `"javascript"` \| `"typescript"` \| `"tsx"` | The last three since 0.2.0. |
| `function.path` | string | The file it lived in at the end. |
| `function.signature` | string | Declaration text, whitespace collapsed. |
| `function.visibility` | `"public"` \| `"private"` \| `"unknown"` | Heuristic, per language. |
| `function.is_test` | boolean | Heuristic: test-like name, path or module. |
| `born.commit`, `born.short_commit` | string | The commit that gave birth to it. |
| `born.author` | string | |
| `born.date` | string | |
| `born.inherited` | boolean | `true` if the function already existed when the records begin, so the birth is unknown. |
| `died` | object \| `null` | `null` for living functions. |
| `died.commit`, `died.short_commit`, `died.author`, `died.date` | string | The commit that killed it. |
| `died.headline` | string | Its subject line (for GitHub merge commits: the pull request title). |
| `died.cause.slug` | string | See [causes of death](#causes-of-death). |
| `died.cause.label` | string | The label printed in obituaries. |
| `died.companions` | integer | How many *other* functions died in the same commit. |
| `died.file_deleted` | boolean | Whether the whole file was deleted. |
| `age.days` | integer | Whole days alive, summed over all incarnations. |
| `age.seconds` | integer | The same in seconds. |
| `age.commits_survived` | integer | Commits lived through (not counting the birth commit and the death commit). |
| `life.modifications` | integer | Body or signature changes. |
| `life.refactorings`, `life.bug_fixes`, `life.optimizations` | integer | Of those, by commit message. |
| `life.former_names` | array of strings | Earlier qualified names, oldest first. |
| `life.former_paths` | array of strings | Earlier paths, oldest first. |
| `life.resurrections` | integer | How often it came back from the dead. |
| `life.peak_lines`, `life.final_lines` | integer | Largest and last size in lines. |
| `family.survivors`, `family.predeceased` | object | `total` (exact count of relatives in the same file) and `featured` (up to two, `{name, relation}` with `relation` one of `older`, `younger`, `twin`). |
| `text.banner`, `text.title`, `text.subtitle` | string | The masthead of the card. |
| `text.paragraphs` | array of strings | The prose, in reading order. |
| `text.ledger` | array of `{label, value}` | The facts block (cause of death, undertaker, last words). |
| `text.valediction` | string | The closing line. |
| `text.epigram` | string \| `null` | A rare parenthetical remark. |

The `text` object is deterministic: the same death always yields the same words.

## `command: "hall-of-fame"`

| Field | Type | Meaning |
|---|---|---|
| `repository` | string | |
| `history_is_partial` | boolean | Ages are lower bounds. |
| `honours` | array | Categories nobody qualifies for are omitted. |

Each honour has `title` (`elder`, `mayfly`, `lazarus`, `survivor`, `serial-undertaker`,
`nomad`, `chameleon`, `great-extinction`), a `citation`, and a `holder` whose `kind` selects
its shape: `function` (a `card` with name, path, language, dates, age, edit counts, plus a
`measure`), `person` (`name`, `burials`) or `commit` (`short_id`, `headline`, `author`,
`date`, `casualties`).

## `command: "census"`

`census` holds: `repository`, `as_of`, `living`, `dead`, `files_inhabited`,
`average_age_days`, `median_age_days`, `life_expectancy_days`, `infant_mortality_percent`,
`by_language`, `monthly` (`month`, `births`, `deaths`), `causes`, `busiest_file`,
`deadliest_file` and `history_is_partial`.

## `command: "graveyard"`

`repository`, `total_graves`, `living`, `history_is_partial` and `graves`: one per
headstone drawn, oldest first, each with `name`, `born_year`, `died_year`, `died`,
`age_days`, `modifications`, `resurrections` and `cause`.

## Causes of death

`cause.slug` is one of: `revert`, `wip`, `dead-code`, `security`, `perf`, `refactoring`,
`fix`, `rewrite`, `migration`, `deprecation`, `cleanup`, `rename`, `formatting`, `removal`,
`merge`, `feature`, `docs`, `tests`, `chore`, `demolition`, `mass-extinction`, `unknown`.
New slugs may appear in later versions: treat unknown values as `unknown`.

## Example

A real, abridged document: the death of `Formats.FromFilename` in
[gohugoio/hugo](https://github.com/gohugoio/hugo/commit/8d19f5a78b88db795cfc5e406eaec19816e8c65e),
produced by git-obit 0.2.0 with `git obit 68434ddaf4 --name Formats.FromFilename --format json --anonymous`
(`text` shortened; the real output contains the full prose).

```json
{
  "schema_version": 1,
  "tool": "git-obit",
  "tool_version": "0.2.0",
  "command": "obituaries",
  "repository": {
    "name": "hugo",
    "history": "complete",
    "commits_analyzed": 9748
  },
  "total_deaths": 1,
  "obituaries": [
    {
      "status": "deceased",
      "function": {
        "name": "FromFilename",
        "qualified_name": "Formats.FromFilename",
        "language": "go",
        "path": "output/outputFormat.go",
        "signature": "func (formats Formats) FromFilename(filename string) (f Format, found bool)",
        "visibility": "public",
        "is_test": false
      },
      "born": {
        "commit": "5c5efa03d2512749950b0d05a7d4bde35ecbdc37",
        "short_commit": "5c5efa0",
        "author": "a developer",
        "date": "2017-03-27",
        "inherited": false
      },
      "died": {
        "commit": "8d19f5a78b88db795cfc5e406eaec19816e8c65e",
        "short_commit": "8d19f5a",
        "author": "a developer",
        "date": "2026-02-15",
        "headline": "output: Remove unused method",
        "cause": {
          "slug": "dead-code",
          "label": "Died of loneliness, never called"
        },
        "companions": 1,
        "file_deleted": false
      },
      "age": {
        "days": 3252,
        "seconds": 281049467,
        "commits_survived": 6088
      },
      "life": {
        "modifications": 1,
        "refactorings": 0,
        "bug_fixes": 0,
        "optimizations": 0,
        "former_names": [],
        "former_paths": [],
        "resurrections": 1,
        "peak_lines": 28,
        "final_lines": 28
      },
      "family": {
        "survivors": {
          "total": 10,
          "featured": [
            {
              "name": "Format.BaseFilename",
              "relation": "older"
            },
            {
              "name": "Format.IsZero",
              "relation": "younger"
            }
          ]
        },
        "predeceased": {
          "total": 2,
          "featured": [
            {
              "name": "DecodeFormats",
              "relation": "younger"
            },
            {
              "name": "GetFormat",
              "relation": "older"
            }
          ]
        }
      },
      "text": {
        "banner": "IN LOVING MEMORY OF",
        "title": "func Formats.FromFilename()",
        "subtitle": "output/outputFormat.go · 2017-03-27 – 2026-02-15",
        "paragraphs": [
          "…"
        ],
        "ledger": [
          {
            "label": "Cause of death",
            "value": "Died of loneliness, never called"
          },
          {
            "label": "Laid to rest by",
            "value": "a developer, in commit 8d19f5a"
          },
          {
            "label": "Last words",
            "value": "\"output: Remove unused method\""
          }
        ],
        "valediction": "…",
        "epigram": null
      }
    }
  ]
}
```
