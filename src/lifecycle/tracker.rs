use std::collections::HashMap;
use std::sync::Arc;

use crate::extract::{Function, ParsedFile};

use super::graveyard::Graveyard;
use super::kin::{self, sorted_by_line};
use super::matching::{FileInput, FuncRef, Matching, Pair, match_commit};
use super::{
    CommitIdx, Death, EventKind, Life, LifeEvent, LifeId, MAX_KIN_SAMPLE, Origin, Snapshot,
};

/// What a commit did to one file, after parsing.
#[derive(Clone, Debug)]
pub struct FileUpdate {
    /// Repository-relative path.
    pub path: String,
    /// The file's state after the commit.
    pub state: FileState,
}

/// The state of a touched file after a commit.
#[derive(Clone, Debug)]
pub enum FileState {
    /// The file exists, with these functions (shared with the parse cache).
    Present(Arc<ParsedFile>),
    /// The file no longer exists.
    Deleted,
}

/// A function that is alive in some file right now.
///
/// It points into the parse result it came from instead of copying the function, so a
/// commit that touches a file does not clone every name and signature in it.
#[derive(Clone, Debug)]
pub(super) struct Tracked {
    pub(super) life: LifeId,
    file: Arc<ParsedFile>,
    index: usize,
}

impl Tracked {
    fn new(life: LifeId, file: &Arc<ParsedFile>, index: usize) -> Self {
        Self {
            life,
            file: Arc::clone(file),
            index,
        }
    }

    /// The function this entry stands for. `index` is only ever taken from
    /// `file.functions.iter().enumerate()`, so it is always in range.
    pub(super) fn function(&self) -> &Function {
        &self.file.functions[self.index]
    }

    pub(super) fn is_in_range(&self) -> bool {
        self.index < self.file.functions.len()
    }
}

/// A file touched by the current commit: its new state and what it held before.
struct Touched {
    update: FileUpdate,
    old: Vec<Tracked>,
}

impl Touched {
    fn parsed(&self) -> Option<&Arc<ParsedFile>> {
        match &self.update.state {
            FileState::Present(parsed) => Some(parsed),
            FileState::Deleted => None,
        }
    }

    fn is_deleted(&self) -> bool {
        matches!(self.update.state, FileState::Deleted)
    }

    fn new_function(&self, index: usize) -> Option<&Function> {
        self.parsed()?.functions.get(index)
    }

    /// Whether a function missing from the new state is really gone: yes if the file was
    /// deleted or parsed cleanly, no if the parse is unreliable.
    fn is_trustworthy(&self) -> bool {
        self.parsed()
            .is_none_or(|parsed| parsed.quality.is_trustworthy())
    }

    fn as_input(&self) -> FileInput<'_> {
        FileInput {
            old: self.old.iter().map(Tracked::function).collect(),
            new: self
                .parsed()
                .map_or_else(Vec::new, |parsed| parsed.functions.iter().collect()),
            trusted: self.is_trustworthy(),
        }
    }
}

/// The new state of every touched file, one slot per function of the new parse.
type Slots = Vec<Vec<Option<Tracked>>>;

/// Replays commits and keeps score of who is alive.
///
/// Feed it one [`apply`](Self::apply) call per commit, oldest first, passing the files that
/// commit touched. Everything else about the repository is the caller's business: the
/// tracker sees only parsed files and commit indices. See the module documentation for the
/// state machine and the matching rules.
#[derive(Debug, Default)]
pub struct Tracker {
    lives: Vec<Life>,
    files: HashMap<String, Vec<Tracked>>,
    graveyard: Graveyard,
    fuzzy_renames: bool,
}

impl Tracker {
    /// An empty tracker: nobody has been born yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether to recognize functions that were renamed *and* edited in the same commit
    /// by the similarity of their bodies (matching pass 6). Off by default.
    #[must_use]
    pub fn with_fuzzy_renames(mut self, enabled: bool) -> Self {
        self.fuzzy_renames = enabled;
        self
    }

    /// Every life seen so far, indexed by [`LifeId`].
    #[must_use]
    pub fn lives(&self) -> &[Life] {
        &self.lives
    }

    /// Ends the replay and hands over all lives, indexed by [`LifeId`].
    #[must_use]
    pub fn into_lives(self) -> Vec<Life> {
        self.lives
    }

    /// The functions currently alive in `path`, in source order (functions held over from
    /// an unreliable parse come last).
    pub fn alive_in(&self, path: &str) -> impl Iterator<Item = (LifeId, &Function)> {
        self.files
            .get(path)
            .into_iter()
            .flatten()
            .map(|tracked| (tracked.life, tracked.function()))
    }

    pub(super) fn tracked_files(&self) -> impl Iterator<Item = (&str, &[Tracked])> {
        self.files
            .iter()
            .map(|(path, tracked)| (path.as_str(), tracked.as_slice()))
    }

    /// Applies one commit.
    ///
    /// `updates` lists the files the commit touched (added, modified or deleted); files
    /// it did not touch keep their state. Functions that appear without an ancestor are
    /// born with `origin`: pass [`Origin::Inherited`] for the first commit of a
    /// shallow or truncated history, [`Origin::Born`] otherwise.
    pub fn apply(&mut self, commit: CommitIdx, origin: Origin, mut updates: Vec<FileUpdate>) {
        updates.sort_by(|a, b| a.path.cmp(&b.path));
        let touched: Vec<Touched> = updates
            .into_iter()
            .map(|update| Touched {
                old: self.files.remove(&update.path).unwrap_or_default(),
                update,
            })
            .collect();

        let inputs: Vec<FileInput<'_>> = touched.iter().map(Touched::as_input).collect();
        let matching = match_commit(&inputs, self.fuzzy_renames);
        drop(inputs);

        let mut slots: Slots = touched
            .iter()
            .map(|file| vec![None; file.parsed().map_or(0, |parsed| parsed.functions.len())])
            .collect();
        self.continue_lives(commit, &touched, &matching.pairs, &mut slots);
        self.admit_newcomers(commit, origin, &touched, &matching.born, &mut slots);
        let states = assemble_states(&touched, slots, &matching);
        self.bury(commit, &touched, &matching.dead, &states);

        for (file, state) in touched.into_iter().zip(states) {
            if !state.is_empty() {
                self.files.insert(file.update.path, state);
            }
        }
    }

    /// Records what happened to functions that are still alive after the commit.
    fn continue_lives(
        &mut self,
        commit: CommitIdx,
        touched: &[Touched],
        pairs: &[Pair],
        slots: &mut Slots,
    ) {
        for pair in pairs {
            let old = &touched[pair.old.0].old[pair.old.1];
            let new_file = &touched[pair.new.0];
            let (Some(parsed), Some(new)) = (new_file.parsed(), new_file.new_function(pair.new.1))
            else {
                continue;
            };

            let kinds = changes_between(
                old.function(),
                &touched[pair.old.0].update.path,
                new,
                &new_file.update.path,
            );
            let life = &mut self.lives[old.life.index()];
            life.peak_lines = life.peak_lines.max(new.lines.len());
            if !kinds.is_empty() {
                life.last_seen = Snapshot::of(new, &new_file.update.path);
            }
            life.events
                .extend(kinds.into_iter().map(|kind| LifeEvent { commit, kind }));
            slots[pair.new.0][pair.new.1] = Some(Tracked::new(old.life, parsed, pair.new.1));
        }
    }

    /// Gives functions without an ancestor a life: a resurrection if a dead function
    /// matches, a birth otherwise.
    fn admit_newcomers(
        &mut self,
        commit: CommitIdx,
        origin: Origin,
        touched: &[Touched],
        born: &[FuncRef],
        slots: &mut Slots,
    ) {
        for &(file, index) in born {
            let (Some(parsed), Some(function)) =
                (touched[file].parsed(), touched[file].new_function(index))
            else {
                continue;
            };
            let path = &touched[file].update.path;
            let life = match self.graveyard.exhume(function, path, &self.lives) {
                Some(returning) => self.resurrect(returning, commit, function, path),
                None => self.give_birth(commit, origin, parsed, function, path),
            };
            slots[file][index] = Some(Tracked::new(life, parsed, index));
        }
    }

    fn give_birth(
        &mut self,
        commit: CommitIdx,
        origin: Origin,
        parsed: &ParsedFile,
        function: &Function,
        path: &str,
    ) -> LifeId {
        let id = LifeId::new(self.lives.len());
        self.lives.push(Life {
            id,
            language: parsed.language,
            events: vec![LifeEvent {
                commit,
                kind: EventKind::Birth { origin },
            }],
            last_seen: Snapshot::of(function, path),
            peak_lines: function.lines.len(),
        });
        id
    }

    fn resurrect(
        &mut self,
        id: LifeId,
        commit: CommitIdx,
        function: &Function,
        path: &str,
    ) -> LifeId {
        let life = &mut self.lives[id.index()];
        life.events.push(LifeEvent {
            commit,
            kind: EventKind::Resurrection {
                died_in: life.last_seen.path.clone(),
            },
        });
        life.peak_lines = life.peak_lines.max(function.lines.len());
        life.last_seen = Snapshot::of(function, path);
        id
    }

    /// Records the deaths of the commit, with the facts only this moment can supply, and
    /// only then moves them into the graveyard, so that functions dying together are not
    /// each other's "predeceased".
    fn bury(
        &mut self,
        commit: CommitIdx,
        touched: &[Touched],
        dead: &[FuncRef],
        states: &[Vec<Tracked>],
    ) {
        let companions = u32::try_from(dead.len().saturating_sub(1)).unwrap_or(u32::MAX);
        let mut survivors: HashMap<usize, Vec<kin::Placed>> = HashMap::new();
        let mut predeceased: HashMap<usize, Vec<kin::Placed>> = HashMap::new();

        for &(file, index) in dead {
            let old = &touched[file].old[index];
            let function = old.function();
            let path = &touched[file].update.path;
            let anchor = function.lines.start;

            let survivors = survivors.entry(file).or_insert_with(|| {
                sorted_by_line(
                    states[file]
                        .iter()
                        .map(|t| (t.function().lines.start, t.life)),
                )
            });
            let predeceased = predeceased.entry(file).or_insert_with(|| {
                sorted_by_line(
                    self.graveyard
                        .dead_in(path)
                        .iter()
                        .map(|&id| (self.lives[id.index()].last_seen.lines.start, id)),
                )
            });
            let death = Death {
                companions,
                file_deleted: touched[file].is_deleted(),
                survivors: kin::around(survivors, anchor, MAX_KIN_SAMPLE),
                predeceased: kin::around(predeceased, anchor, MAX_KIN_SAMPLE),
            };

            let life = &mut self.lives[old.life.index()];
            life.last_seen = Snapshot::of(function, path);
            life.events.push(LifeEvent {
                commit,
                kind: EventKind::Death(death),
            });
        }

        for &(file, index) in dead {
            let life = &self.lives[touched[file].old[index].life.index()];
            self.graveyard.bury(life);
        }
    }
}

/// The new function list of every touched file: the new parse in source order, followed by
/// the functions held over from an unreliable parse.
fn assemble_states(touched: &[Touched], slots: Slots, matching: &Matching) -> Vec<Vec<Tracked>> {
    let mut states: Vec<Vec<Tracked>> = slots
        .into_iter()
        .map(|file| file.into_iter().flatten().collect())
        .collect();
    for &(file, index) in &matching.held {
        states[file].push(touched[file].old[index].clone());
    }
    states
}

/// The events that turn `old` into `new`, in a fixed order: moved, renamed, edited.
fn changes_between(
    old: &Function,
    old_path: &str,
    new: &Function,
    new_path: &str,
) -> Vec<EventKind> {
    let mut kinds = Vec::new();
    if old_path != new_path {
        kinds.push(EventKind::Emigration {
            former_path: old_path.to_owned(),
        });
    }
    if old.qualified_name != new.qualified_name {
        kinds.push(EventKind::Reincarnation {
            former_name: old.qualified_name.clone(),
        });
    }
    // A rename changes the signature text by definition; only compare what is left of it.
    let signature_edited = if old.name == new.name {
        old.signature != new.signature
    } else {
        old.signature_shape() != new.signature_shape()
    };
    if old.body_hash != new.body_hash || signature_edited {
        kinds.push(EventKind::Modification);
    }
    kinds
}
