use crate::extract::{BodyHash, Function, Language, LineSpan};

use super::{CommitIdx, Death, EventKind, LifeEvent, LifeId, Origin};

/// What a function looked like the last time something happened to it.
///
/// For a dead function that is its state at death. For a living one it is the state at its
/// most recent event, so `lines` may be slightly stale; only events refresh it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    /// Simple identifier.
    pub name: String,
    /// Scope-qualified name.
    pub qualified_name: String,
    /// Repository-relative path of the file.
    pub path: String,
    /// Declaration text.
    pub signature: String,
    /// Where it was in its file.
    pub lines: LineSpan,
    /// Hash of its body.
    pub body_hash: BodyHash,
    /// Token count of its body.
    pub body_tokens: u32,
}

impl Snapshot {
    pub(super) fn of(function: &Function, path: &str) -> Self {
        Self {
            name: function.name.clone(),
            qualified_name: function.qualified_name.clone(),
            path: path.to_owned(),
            signature: function.signature.clone(),
            lines: function.lines,
            body_hash: function.body_hash,
            body_tokens: function.body_tokens,
        }
    }
}

/// One stretch of being alive: from a birth or resurrection to the next death (or to
/// the end of the records).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Incarnation {
    /// The commit that started it.
    pub start: CommitIdx,
    /// Whether it started with a resurrection rather than the original birth.
    pub resurrected: bool,
    /// The commit that ended it, if it ended.
    pub end: Option<CommitIdx>,
}

/// The complete life of one function: an ordered list of events plus a snapshot.
///
/// Whether the function is alive is *derived* from the events (it is alive unless the
/// last event is a death), never stored separately, so the two can not disagree.
///
/// ```
/// use git_obit::lifecycle::{Life, Tracker, CommitIdx, Origin, FileUpdate, FileState};
/// use git_obit::extract::{extract, Language};
/// use std::sync::Arc;
///
/// let mut tracker = Tracker::new();
/// let file = extract(Language::Rust, b"fn f() { work(); }")?;
/// tracker.apply(
///     CommitIdx::new(0),
///     Origin::Born,
///     vec![FileUpdate { path: "a.rs".into(), state: FileState::Present(Arc::new(file)) }],
/// );
/// let life: &Life = &tracker.lives()[0];
/// assert!(life.is_alive());
/// assert_eq!(life.last_seen.qualified_name, "f");
/// # Ok::<(), git_obit::extract::ExtractError>(())
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Life {
    /// Identity.
    pub id: LifeId,
    /// The language of the file it lives in.
    pub language: Language,
    /// What happened, oldest first. Never empty: the first event is the birth.
    pub events: Vec<LifeEvent>,
    /// Its latest known appearance.
    pub last_seen: Snapshot,
    /// The most lines it ever spanned.
    pub peak_lines: u32,
}

impl Life {
    /// Whether the function is alive at the end of the records.
    #[must_use]
    pub fn is_alive(&self) -> bool {
        !matches!(
            self.events.last().map(|event| &event.kind),
            Some(EventKind::Death(_))
        )
    }

    /// The commit of the first appearance.
    #[must_use]
    pub fn born_at(&self) -> CommitIdx {
        self.events.first().map_or(CommitIdx::new(0), |e| e.commit)
    }

    /// Whether the birth is known or merely the start of the records.
    #[must_use]
    pub fn origin(&self) -> Origin {
        match self.events.first().map(|event| &event.kind) {
            Some(EventKind::Birth { origin }) => *origin,
            _ => Origin::Born,
        }
    }

    /// The commit and circumstances of the *most recent* death, if the function is dead.
    #[must_use]
    pub fn death(&self) -> Option<(CommitIdx, &Death)> {
        match self.events.last() {
            Some(LifeEvent {
                commit,
                kind: EventKind::Death(death),
            }) => Some((*commit, death)),
            _ => None,
        }
    }

    /// All stretches of being alive, oldest first.
    #[must_use]
    pub fn incarnations(&self) -> Vec<Incarnation> {
        let mut incarnations: Vec<Incarnation> = Vec::new();
        for event in &self.events {
            match &event.kind {
                EventKind::Birth { .. } => incarnations.push(Incarnation {
                    start: event.commit,
                    resurrected: false,
                    end: None,
                }),
                EventKind::Resurrection { .. } => incarnations.push(Incarnation {
                    start: event.commit,
                    resurrected: true,
                    end: None,
                }),
                EventKind::Death(_) => {
                    if let Some(open) = incarnations.last_mut() {
                        open.end = Some(event.commit);
                    }
                }
                _ => {}
            }
        }
        incarnations
    }

    /// How many times the body or signature changed.
    #[must_use]
    pub fn modifications(&self) -> u32 {
        self.count(|kind| matches!(kind, EventKind::Modification))
    }

    /// How many times the function came back from the dead.
    #[must_use]
    pub fn resurrections(&self) -> u32 {
        self.count(|kind| matches!(kind, EventKind::Resurrection { .. }))
    }

    /// How many times the function was renamed.
    #[must_use]
    pub fn renames(&self) -> u32 {
        self.count(|kind| matches!(kind, EventKind::Reincarnation { .. }))
    }

    /// How many times the function moved to another file.
    #[must_use]
    pub fn moves(&self) -> u32 {
        self.count(|kind| matches!(kind, EventKind::Emigration { .. }))
    }

    /// How many commits the function lived through, summed over all incarnations.
    ///
    /// The commit of birth does not count, and neither does the commit of death: the
    /// function did not "survive" the commit that killed it. A function that is still
    /// alive survived every commit up to and including `head`.
    #[must_use]
    pub fn commits_survived(&self, head: CommitIdx) -> u32 {
        self.incarnations()
            .iter()
            .map(|incarnation| match incarnation.end {
                Some(death) => death.distance_from(incarnation.start).saturating_sub(1),
                None => head.distance_from(incarnation.start),
            })
            .sum()
    }

    fn count(&self, matches: impl Fn(&EventKind) -> bool) -> u32 {
        let count = self.events.iter().filter(|e| matches(&e.kind)).count();
        u32::try_from(count).unwrap_or(u32::MAX)
    }
}
