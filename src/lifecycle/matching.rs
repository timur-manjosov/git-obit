//! Deciding which function in the new commit is which function in the old one.
//!
//! This is a pure function of the old and new function lists of the files a commit
//! touched. It never decides *what happened* (modification, rename, move): it only pairs
//! functions up, and the events follow from comparing the two halves of each pair. That
//! keeps the heuristics in one place and the state machine free of them.
//!
//! Passes run from the strongest evidence to the weakest, and a function takes part in at
//! most one pair:
//!
//! 1. in the same file, same qualified name and signature (unchanged or edited body);
//! 2. in the same file, same qualified name (signature changed), same body first;
//! 3. across files, same qualified name and same body (moved);
//! 4. same body, different name (renamed, possibly moved too);
//! 5. across files that already exchanged functions, same qualified name (moved *and*
//!    edited).
//!
//! See `docs/DESIGN.md` §4.4 for the reasoning and the known limits.

use std::collections::{HashMap, HashSet};

use crate::extract::{BodyHash, Function};

/// Above this many candidate pairs for one body hash, pairing falls back to source order
/// instead of ranking every combination (guards against quadratic blow-up on generated code).
const MAX_RANKED_CANDIDATES: usize = 4096;

/// A function's address within one commit's input: `(file index, function index)`.
pub(super) type FuncRef = (usize, usize);

/// The old and new function lists of one touched file.
pub(super) struct FileInput<'a> {
    /// Functions before the commit, in source order. Empty for an added file.
    pub(super) old: Vec<&'a Function>,
    /// Functions after the commit, in source order. Empty for a deleted file.
    pub(super) new: Vec<&'a Function>,
    /// Whether a function missing from `new` is really gone. False for syntax-error and
    /// skipped versions: absence in an unreliable parse proves nothing.
    pub(super) trusted: bool,
}

/// An old function and the new function it turned into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Pair {
    pub(super) old: FuncRef,
    pub(super) new: FuncRef,
}

/// The result of matching one commit.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Matching {
    /// Functions that continue, sorted by their new address.
    pub(super) pairs: Vec<Pair>,
    /// Old functions of untrusted files that vanished from an unreliable parse: kept alive.
    pub(super) held: Vec<FuncRef>,
    /// Old functions that are really gone.
    pub(super) dead: Vec<FuncRef>,
    /// New functions without an ancestor.
    pub(super) born: Vec<FuncRef>,
}

/// Pairs up the functions of all files touched by one commit.
pub(super) fn match_commit(files: &[FileInput<'_>]) -> Matching {
    let mut matcher = Matcher::new(files);
    matcher.pair_in_file_by_signature();
    matcher.pair_in_file_by_name();
    let mut evidence = HashSet::new();
    matcher.pair_moved_by_name_and_body(&mut evidence);
    matcher.pair_renamed_by_body(&mut evidence);
    matcher.pair_moved_and_edited(&evidence);
    matcher.finish()
}

struct Matcher<'f, 'a> {
    files: &'f [FileInput<'a>],
    old_taken: Vec<Vec<bool>>,
    new_taken: Vec<Vec<bool>>,
    pairs: Vec<Pair>,
}

impl<'f, 'a> Matcher<'f, 'a> {
    fn new(files: &'f [FileInput<'a>]) -> Self {
        Self {
            files,
            old_taken: files.iter().map(|f| vec![false; f.old.len()]).collect(),
            new_taken: files.iter().map(|f| vec![false; f.new.len()]).collect(),
            pairs: Vec::new(),
        }
    }

    fn old_fn(&self, at: FuncRef) -> &'a Function {
        self.files[at.0].old[at.1]
    }

    fn new_fn(&self, at: FuncRef) -> &'a Function {
        self.files[at.0].new[at.1]
    }

    fn pair(&mut self, old: FuncRef, new: FuncRef) {
        self.old_taken[old.0][old.1] = true;
        self.new_taken[new.0][new.1] = true;
        self.pairs.push(Pair { old, new });
    }

    fn free_old(&self, file: usize) -> impl Iterator<Item = usize> + '_ {
        (0..self.old_taken[file].len()).filter(move |&i| !self.old_taken[file][i])
    }

    fn free_new(&self, file: usize) -> impl Iterator<Item = usize> + '_ {
        (0..self.new_taken[file].len()).filter(move |&j| !self.new_taken[file][j])
    }

    /// Old functions that may legitimately die: not taken, in a file whose new state is
    /// trustworthy (or gone altogether).
    fn eligible_old(&self) -> Vec<FuncRef> {
        (0..self.files.len())
            .filter(|&file| self.files[file].trusted)
            .flat_map(|file| self.free_old(file).map(move |i| (file, i)))
            .collect()
    }

    fn free_new_everywhere(&self) -> Vec<FuncRef> {
        (0..self.files.len())
            .flat_map(|file| self.free_new(file).map(move |j| (file, j)))
            .collect()
    }

    /// Pass 1: same file, same qualified name and signature.
    ///
    /// Among duplicates (conditionally compiled twins, repeated `init` functions) a twin
    /// with an identical body wins, otherwise source order decides.
    fn pair_in_file_by_signature(&mut self) {
        for file in 0..self.files.len() {
            let input = &self.files[file];
            if input.old.is_empty() || input.new.is_empty() {
                continue;
            }
            let mut candidates: HashMap<(&str, &str), Vec<usize>> = HashMap::new();
            for (i, old) in input.old.iter().enumerate() {
                candidates
                    .entry((&old.qualified_name, &old.signature))
                    .or_default()
                    .push(i);
            }
            for (j, new) in input.new.iter().enumerate() {
                let key = (new.qualified_name.as_str(), new.signature.as_str());
                let Some(list) = candidates.get_mut(&key).filter(|list| !list.is_empty()) else {
                    continue;
                };
                let pick = list
                    .iter()
                    .position(|&i| input.old[i].body_hash == new.body_hash)
                    .unwrap_or(0);
                let i = list.remove(pick);
                self.pair((file, i), (file, j));
            }
        }
    }

    fn free_old_by_name(&self, file: usize) -> HashMap<&'a str, Vec<usize>> {
        let mut by_name: HashMap<&'a str, Vec<usize>> = HashMap::new();
        for i in self.free_old(file) {
            by_name
                .entry(&self.files[file].old[i].qualified_name)
                .or_default()
                .push(i);
        }
        by_name
    }

    fn free_new_by_name(&self, file: usize) -> HashMap<&'a str, Vec<usize>> {
        let mut by_name: HashMap<&'a str, Vec<usize>> = HashMap::new();
        for j in self.free_new(file) {
            by_name
                .entry(&self.files[file].new[j].qualified_name)
                .or_default()
                .push(j);
        }
        by_name
    }

    /// Pass 2: same file, same qualified name, different signature.
    ///
    /// Within one name, equal bodies pair first (a parameter was renamed or retyped);
    /// if exactly one function remains on each side, they are the same function edited.
    fn pair_in_file_by_name(&mut self) {
        for file in 0..self.files.len() {
            let mut olds_by_name = self.free_old_by_name(file);
            let mut decided = Vec::new();
            for (name, mut news) in self.free_new_by_name(file) {
                let Some(olds) = olds_by_name.get_mut(name) else {
                    continue;
                };
                news.retain(|&j| {
                    let hash = self.files[file].new[j].body_hash;
                    let same_body = olds
                        .iter()
                        .position(|&i| self.files[file].old[i].body_hash == hash);
                    match same_body {
                        Some(position) => {
                            decided.push((olds.remove(position), j));
                            false
                        }
                        None => true,
                    }
                });
                if let ([i], [j]) = (olds.as_slice(), news.as_slice()) {
                    decided.push((*i, *j));
                }
            }
            for (i, j) in decided {
                self.pair((file, i), (file, j));
            }
        }
    }

    /// Pass 3: another file now holds a function with the same name and body.
    fn pair_moved_by_name_and_body(&mut self, evidence: &mut HashSet<(usize, usize)>) {
        type Key<'k> = (&'k str, BodyHash);
        let mut groups: HashMap<Key<'a>, (Vec<FuncRef>, Vec<FuncRef>)> = HashMap::new();
        for at in self.eligible_old() {
            let function = self.old_fn(at);
            groups
                .entry((&function.qualified_name, function.body_hash))
                .or_default()
                .0
                .push(at);
        }
        for at in self.free_new_everywhere() {
            let function = self.new_fn(at);
            groups
                .entry((&function.qualified_name, function.body_hash))
                .or_default()
                .1
                .push(at);
        }

        for (_, (olds, news)) in groups {
            let (Some(&first_old), false) = (olds.first(), news.is_empty()) else {
                continue;
            };
            if self.old_fn(first_old).is_trivial() && (olds.len() != 1 || news.len() != 1) {
                continue; // Generic body: only an unambiguous pairing is believable.
            }
            for (old, new) in olds.into_iter().zip(news) {
                if old.0 != new.0 {
                    evidence.insert((old.0, new.0));
                }
                self.pair(old, new);
            }
        }
    }

    /// Pass 4: the body survived under a new name (and maybe in a new file).
    fn pair_renamed_by_body(&mut self, evidence: &mut HashSet<(usize, usize)>) {
        let mut groups: HashMap<BodyHash, (Vec<FuncRef>, Vec<FuncRef>)> = HashMap::new();
        for at in self.eligible_old() {
            groups
                .entry(self.old_fn(at).body_hash)
                .or_default()
                .0
                .push(at);
        }
        for at in self.free_new_everywhere() {
            groups
                .entry(self.new_fn(at).body_hash)
                .or_default()
                .1
                .push(at);
        }

        for (_, (olds, news)) in groups {
            let Some(&first_old) = olds.first() else {
                continue;
            };
            if news.is_empty() {
                continue;
            }
            let ranked = if self.old_fn(first_old).is_trivial() {
                // Tiny bodies are not fingerprints. Only one-to-one, same-file renames count.
                match (olds.as_slice(), news.as_slice()) {
                    ([old], [new]) if old.0 == new.0 => vec![(*old, *new)],
                    _ => continue,
                }
            } else {
                self.rank_rename_candidates(&olds, &news)
            };
            for (old, new) in ranked {
                if old.0 != new.0 {
                    evidence.insert((old.0, new.0));
                }
                self.pair(old, new);
            }
        }
    }

    /// Chooses a one-to-one pairing among functions sharing a body: same file first, then
    /// the most similar names, then source order.
    fn rank_rename_candidates(
        &self,
        olds: &[FuncRef],
        news: &[FuncRef],
    ) -> Vec<(FuncRef, FuncRef)> {
        if olds.len().saturating_mul(news.len()) > MAX_RANKED_CANDIDATES {
            return olds.iter().copied().zip(news.iter().copied()).collect();
        }
        let mut candidates: Vec<(FuncRef, FuncRef)> = olds
            .iter()
            .flat_map(|&old| news.iter().map(move |&new| (old, new)))
            .collect();
        candidates.sort_by_key(|&(old, new)| {
            let same_file = old.0 == new.0;
            let affinity = name_affinity(
                &self.old_fn(old).qualified_name,
                &self.new_fn(new).qualified_name,
            );
            (
                std::cmp::Reverse(same_file),
                std::cmp::Reverse(affinity),
                old,
                new,
            )
        });

        let mut used_old = HashSet::new();
        let mut used_new = HashSet::new();
        let mut chosen = Vec::new();
        for (old, new) in candidates {
            if !used_old.contains(&old) && !used_new.contains(&new) {
                used_old.insert(old);
                used_new.insert(new);
                chosen.push((old, new));
            }
        }
        chosen
    }

    /// Pass 5: a file that exchanged functions with another file in passes 3 and 4 was
    /// probably moved as a whole; its remaining functions of the same name moved with it,
    /// edited. Names must be unique on both sides, otherwise nothing is guessed.
    fn pair_moved_and_edited(&mut self, evidence: &HashSet<(usize, usize)>) {
        let mut file_pairs: Vec<(usize, usize)> = evidence.iter().copied().collect();
        file_pairs.sort_unstable();
        for (old_file, new_file) in file_pairs {
            let olds = self.free_old_by_name(old_file);
            let decided: Vec<(usize, usize)> = self
                .free_new_by_name(new_file)
                .into_iter()
                .filter_map(
                    |(name, news)| match (olds.get(name)?.as_slice(), news.as_slice()) {
                        ([i], [j]) => Some((*i, *j)),
                        _ => None,
                    },
                )
                .collect();
            for (i, j) in decided {
                self.pair((old_file, i), (new_file, j));
            }
        }
    }

    fn finish(mut self) -> Matching {
        self.pairs.sort_by_key(|pair| pair.new);
        let held = (0..self.files.len())
            .filter(|&file| !self.files[file].trusted)
            .flat_map(|file| self.free_old(file).map(move |i| (file, i)))
            .collect();
        Matching {
            dead: self.eligible_old(),
            born: self.free_new_everywhere(),
            held,
            pairs: self.pairs,
        }
    }
}

/// How alike two qualified names look: the length of their common prefix plus common
/// suffix. A tie-breaker among functions that already share a body, nothing more.
fn name_affinity(a: &str, b: &str) -> usize {
    let prefix = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count();
    let suffix = a
        .chars()
        .rev()
        .zip(b.chars().rev())
        .take_while(|(x, y)| x == y)
        .count();
    prefix + suffix
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extract::LineSpan;

    /// A body long enough to count as a fingerprint.
    const LONG: &str = "a b c d e f g h i j k l m n";

    fn function(qualified_name: &str, body: &str) -> Function {
        function_with_signature(qualified_name, body, &format!("fn {qualified_name}()"))
    }

    fn function_with_signature(qualified_name: &str, body: &str, signature: &str) -> Function {
        Function {
            name: qualified_name.rsplit("::").next().unwrap().to_owned(),
            qualified_name: qualified_name.to_owned(),
            signature: signature.to_owned(),
            lines: LineSpan { start: 1, end: 1 },
            body_hash: BodyHash::of(body),
            body_tokens: u32::try_from(body.split_whitespace().count()).unwrap(),
        }
    }

    /// `_name` only documents which file a test means; matching works on positions.
    fn input<'a>(
        _name: &str,
        old: &'a [Function],
        new: &'a [Function],
        trusted: bool,
    ) -> FileInput<'a> {
        FileInput {
            old: old.iter().collect(),
            new: new.iter().collect(),
            trusted,
        }
    }

    fn unchanged_file_means_all_pairs() -> Vec<Function> {
        vec![function("a", LONG), function("b", "x y z")]
    }

    #[test]
    fn identical_files_pair_everything_in_place() {
        let functions = unchanged_file_means_all_pairs();
        let matching = match_commit(&[input("f.rs", &functions, &functions, true)]);
        assert_eq!(matching.pairs.len(), 2);
        assert!(matching.dead.is_empty() && matching.born.is_empty() && matching.held.is_empty());
    }

    #[test]
    fn edited_body_keeps_identity() {
        let old = [function("a", LONG)];
        let new = [function("a", "something else entirely")];
        let matching = match_commit(&[input("f.rs", &old, &new, true)]);
        assert_eq!(
            matching.pairs,
            [Pair {
                old: (0, 0),
                new: (0, 0)
            }]
        );
    }

    #[test]
    fn changed_signature_with_unique_name_keeps_identity() {
        let old = [function_with_signature("a", LONG, "fn a()")];
        let new = [function_with_signature("a", "new body", "fn a(x: u8)")];
        let matching = match_commit(&[input("f.rs", &old, &new, true)]);
        assert_eq!(matching.pairs.len(), 1);
    }

    #[test]
    fn duplicate_names_pair_by_equal_body_before_source_order() {
        // Two `cfg` twins; the second one is unchanged, the first was edited.
        let old = [
            function("sep", "unix body"),
            function("sep", "windows body"),
        ];
        let new = [
            function("sep", "edited unix body"),
            function("sep", "windows body"),
        ];
        let matching = match_commit(&[input("f.rs", &old, &new, true)]);
        assert_eq!(
            matching.pairs,
            [
                Pair {
                    old: (0, 0),
                    new: (0, 0)
                },
                Pair {
                    old: (0, 1),
                    new: (0, 1)
                },
            ]
        );
    }

    #[test]
    fn overload_whose_signature_changed_pairs_by_body() {
        let old = [
            function_with_signature("put", "int body", "void put(int x)"),
            function_with_signature("put", "string body", "void put(String x)"),
        ];
        let new = [
            function_with_signature("put", "int body", "void put(long x)"),
            function_with_signature("put", "string body", "void put(String x)"),
        ];
        let matching = match_commit(&[input("A.java", &old, &new, true)]);
        assert_eq!(matching.pairs.len(), 2);
        assert!(matching.dead.is_empty() && matching.born.is_empty());
    }

    #[test]
    fn ambiguous_edits_are_not_guessed() {
        // Two overloads vanish, two different ones appear: no pairing by name alone.
        let old = [
            function_with_signature("put", "one", "void put(int x)"),
            function_with_signature("put", "two", "void put(String x)"),
        ];
        let new = [
            function_with_signature("put", "three", "void put(long x)"),
            function_with_signature("put", "four", "void put(char x)"),
        ];
        let matching = match_commit(&[input("A.java", &old, &new, true)]);
        assert!(matching.pairs.is_empty());
        assert_eq!(matching.dead.len(), 2);
        assert_eq!(matching.born.len(), 2);
    }

    #[test]
    fn rename_in_the_same_file_is_found_by_body() {
        let old = [function("parse", LONG)];
        let new = [function("parse_config", LONG)];
        let matching = match_commit(&[input("f.rs", &old, &new, true)]);
        assert_eq!(
            matching.pairs,
            [Pair {
                old: (0, 0),
                new: (0, 0)
            }]
        );
    }

    #[test]
    fn trivial_bodies_rename_only_when_unambiguous_and_in_the_same_file() {
        // One-to-one in the same file: believable.
        let old = [function("get_x", "self.x")];
        let new = [function("x", "self.x")];
        assert_eq!(
            match_commit(&[input("f.rs", &old, &new, true)]).pairs.len(),
            1
        );

        // Two identical trivial functions disappear, one appears: not believable.
        let old = [function("get_x", "self.x"), function("get_y", "self.x")];
        let new = [function("x", "self.x")];
        let matching = match_commit(&[input("f.rs", &old, &new, true)]);
        assert!(matching.pairs.is_empty());

        // Same trivial body in another file: not believable either.
        let old = [function("get_x", "self.x")];
        let new = [function("x", "self.x")];
        let matching = match_commit(&[
            input("a.rs", &old, &[], true),
            input("b.rs", &[], &new, true),
        ]);
        assert!(matching.pairs.is_empty());
    }

    #[test]
    fn move_to_another_file_is_found_by_name_and_body() {
        let old = [function("helper", LONG)];
        let new = [function("helper", LONG)];
        let matching = match_commit(&[
            input("a.rs", &old, &[], true),
            input("b.rs", &[], &new, true),
        ]);
        assert_eq!(
            matching.pairs,
            [Pair {
                old: (0, 0),
                new: (1, 0)
            }]
        );
    }

    #[test]
    fn trivial_function_moves_only_when_unique() {
        let old = [function("main", "run")];
        let new = [function("main", "run")];
        let unique = match_commit(&[
            input("a.rs", &old, &[], true),
            input("b.rs", &[], &new, true),
        ]);
        assert_eq!(unique.pairs.len(), 1);

        let two_old = [function("main", "run")];
        let two_new = [function("main", "run")];
        let ambiguous = match_commit(&[
            input("a.rs", &old, &[], true),
            input("b.rs", &two_old, &[], true),
            input("c.rs", &[], &new, true),
            input("d.rs", &[], &two_new, true),
        ]);
        assert!(ambiguous.pairs.is_empty());
    }

    #[test]
    fn move_and_rename_together() {
        let old = [function("old_name", LONG)];
        let new = [function("new_name", LONG)];
        let matching = match_commit(&[
            input("a.rs", &old, &[], true),
            input("b.rs", &[], &new, true),
        ]);
        assert_eq!(
            matching.pairs,
            [Pair {
                old: (0, 0),
                new: (1, 0)
            }]
        );
    }

    #[test]
    fn rename_prefers_the_same_file_and_similar_names() {
        // Two identical bodies disappear in different files; one rename target in a.rs.
        let a_old = [function("parse_cfg", LONG)];
        let b_old = [function("render", LONG)];
        let a_new = [function("parse_config", LONG)];
        let matching = match_commit(&[
            input("a.rs", &a_old, &a_new, true),
            input("b.rs", &b_old, &[], true),
        ]);
        assert_eq!(
            matching.pairs,
            [Pair {
                old: (0, 0),
                new: (0, 0)
            }]
        );
        assert_eq!(matching.dead, [(1, 0)]);
    }

    #[test]
    fn moved_and_edited_functions_follow_their_file_when_there_is_evidence() {
        // `kept` moves unchanged (evidence), `edited` moves and changes.
        let old = [function("kept", LONG), function("edited", "old body here")];
        let new = [function("kept", LONG), function("edited", "new body there")];
        let matching = match_commit(&[
            input("old.rs", &old, &[], true),
            input("new.rs", &[], &new, true),
        ]);
        assert_eq!(matching.pairs.len(), 2);
        assert!(matching.dead.is_empty() && matching.born.is_empty());
    }

    #[test]
    fn without_evidence_an_edited_function_in_another_file_is_a_death_and_a_birth() {
        let old = [function("edited", "old body here")];
        let new = [function("edited", "new body there")];
        let matching = match_commit(&[
            input("old.rs", &old, &[], true),
            input("new.rs", &[], &new, true),
        ]);
        assert!(matching.pairs.is_empty());
        assert_eq!((matching.dead.len(), matching.born.len()), (1, 1));
    }

    #[test]
    fn vanished_functions_of_untrusted_files_are_held_not_killed() {
        let old = [function("a", LONG), function("b", "other body here")];
        let new = [function("a", LONG)];
        let matching = match_commit(&[input("f.rs", &old, &new, false)]);
        assert_eq!(matching.held, [(0, 1)]);
        assert!(matching.dead.is_empty());
    }

    #[test]
    fn held_functions_do_not_feed_cross_file_pairing() {
        let old = [function("helper", LONG)];
        let new = [function("helper", LONG)];
        let matching = match_commit(&[
            input("a.rs", &old, &[], false),
            input("b.rs", &[], &new, true),
        ]);
        assert!(matching.pairs.is_empty());
        assert_eq!(matching.held, [(0, 0)]);
        assert_eq!(matching.born, [(1, 0)]);
    }

    #[test]
    fn everything_unmatched_is_classified_exactly_once() {
        let old = [function("gone", "x y z"), function("stays", LONG)];
        let new = [function("stays", LONG), function("fresh", "p q r")];
        let matching = match_commit(&[input("f.rs", &old, &new, true)]);
        assert_eq!(matching.pairs.len(), 1);
        assert_eq!(matching.dead, [(0, 0)]);
        assert_eq!(matching.born, [(0, 1)]);
    }

    #[test]
    fn name_affinity_counts_shared_prefix_and_suffix() {
        assert_eq!(
            name_affinity("parse_cfg", "parse_config"),
            "parse_c".len() + "g".len()
        );
        assert_eq!(name_affinity("abc", "xyz"), 0);
    }
}
