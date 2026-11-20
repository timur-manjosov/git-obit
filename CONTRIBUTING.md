# Contributing

Thanks for helping `git-obit` write better obituaries. The bar is simple: **the facts must be
right, and the jokes must be aimed at code, never at people.**

## Before you push

```sh
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo test
```

`unwrap`, `expect` and `panic!` are denied outside tests, the library never prints (it
writes to the `Write` it is given), and `clippy::pedantic` is on. If you must silence a
lint, do it at the narrowest scope with a `reason = "…"`.

Snapshot tests use [`insta`](https://insta.rs). When prose or layout changes on purpose,
review and accept the new snapshots:

```sh
INSTA_UPDATE=always cargo test        # rewrites the *.snap files; read the diff before committing
```

Commits follow [Conventional Commits](https://www.conventionalcommits.org/)
(`feat(extract): …`, `fix(lifecycle): …`, `docs: …`). Small commits, please. And, as a point
of honour for this particular repository: no function dies without a good reason.

## Where things live

| Module | Knows about | Does not know about |
|---|---|---|
| `history` | git (`gix`) | functions, prose |
| `extract` | tree-sitter, bytes | git, history |
| `lifecycle` | parsed files, commit *indices* | git, tree-sitter, prose |
| `chronicle` | all three above; replays a repository | prose |
| `obituary` | facts, cause of death, prose | rendering, git |
| `stats`, `render`, `cli` | reports, output, arguments | |

`docs/DESIGN.md` explains the architecture, the lifecycle state machine and the heuristics.

## Adding a language

1. **Grammar.** Add the `tree-sitter-<lang>` crate to `Cargo.toml` (check it supports the
   `tree-sitter` version in use).
2. **`Language`.** Add a variant to `extract::Language` with its `name`, `slug`,
   `extensions` and `definition_keyword` (or `None`), and keep `Language::ALL` complete.
3. **Extractor.** Copy `src/extract/go.rs` (the smallest) to `src/extract/<lang>.rs` and
   implement [`LanguageExtractor`](src/extract/walker.rs):
   * `classify(node)` answers one question per syntax node: a **function** (name, optional
     qualifier such as a receiver type, body node), a **scope** that qualifies the names
     inside it (`impl`, `class`, `mod`), something to **skip**, or **other**;
   * `function_kinds()` lists the function node kinds (they are kept out of their parent's
     body hash);
   * `separator()` is `::` or `.`;
   * `is_ignorable()` adds language-specific noise (docstrings, statement terminators);
   * `tracks_nested_functions()` says whether to look inside function bodies.
   Look up node and field names in the grammar's `node-types.json`
   (`~/.cargo/registry/src/*/tree-sitter-<lang>-*/src/node-types.json`).
4. **Register.** Add it to `extractor_for` in `src/extract/mod.rs`, to the `samples` test in
   the same file, and to `LanguageArg` in `src/cli/args.rs`.
5. **Tests.** At least: free functions, methods, nested and generic functions, overloads or
   duplicates, comments not changing the body hash, a rename keeping the hash, syntax errors,
   and the signature and line span of one function.
6. **Probe real code.** Run the extractor over a well-known project in that language and
   check the number of functions, that no file is flagged as damaged, and a few qualified
   names by eye.

## Adding a cause of death

Causes are an ordered rule table in `src/obituary/cause.rs`; **the first matching pattern
wins**, so order encodes specificity.

1. Add a `Cause` variant, its `label()` (the line printed after "Cause of death:") and a
   short `epitaph()` (at most eleven characters, for headstones).
2. Add a `Rule` to `RULES` at the right position, with case-insensitive regular expressions
   (`\b` word boundaries help).
3. Add examples to `the_examples_from_the_brief` or `keyword_rules_work_without_conventional_commits`.
4. Write a bank of `VERDICT_*` sentences in `src/obituary/prose/banks.rs` and map it in
   `verdict_bank` (`compose.rs`). Optionally add `DIED_*` and `VALEDICTION_*` banks.
5. Add the slug to `docs/JSON.md`.

## Adding prose

All sentences live in `src/obituary/prose/banks.rs` as banks of interchangeable variants
(`banks! { NAME = [ "…", "…" ]; }`).

* Placeholders are `{like_this}` and must be listed in `KNOWN_KEYS`
  (`src/obituary/prose/vars.rs`); tests render every variant of every bank.
* Sentence banks start with a capital and end with punctuation; banks that slot into a frame
  (`DIED_*`, `SPECIAL_*`) have **no commas** of their own, because the frame adds them.
* Aim for five to eight variants per bank, and make conditional banks conditional in
  `compose.rs`, not in the text.
* Adding a variant changes which variant the *same* death gets (the choice is
  `hash % len`), so snapshots will ask for review. Adding a new bank does not disturb any
  other bank: every slot has its own random stream.
* Facts first: prose never computes anything. If a sentence needs a new fact, gather it in
  `Facts` (`src/obituary/facts.rs`) so it can be tested.
* Humour is aimed at code. Authors appear as the people who wrote and deleted things, with
  affection, and `--anonymous` must keep working: take names from `Facts`, never from commits.

## Reporting a wrong obituary

The most valuable bug report is a *wrong fact*: a function declared dead that was only moved,
an age that does not match `git log`, a cause that contradicts the commit message. Please
include the repository (or a minimal reproduction), the command, and what you expected.
