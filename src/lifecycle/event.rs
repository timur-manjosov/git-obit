use super::{CommitIdx, LifeId};

/// Whether we know when a function was born.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Origin {
    /// The function first appeared in the commit that carries this event.
    Born,
    /// The function was already there when our records begin (the oldest commit of a
    /// shallow clone or of a `--max-commits` window): its true birth is unknown and its
    /// age is only a lower bound.
    Inherited,
}

/// A bounded view of a function's relatives in the same file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Kin {
    /// How many relatives there are in total.
    pub total: u32,
    /// Up to [`MAX_KIN_SAMPLE`](super::MAX_KIN_SAMPLE) of them, nearest in the file first.
    pub sample: Vec<LifeId>,
}

/// What the tracker saw at the moment of death, and could not reconstruct later.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Death {
    /// How many *other* functions died in the same commit.
    pub companions: u32,
    /// Whether the whole file was deleted in the death commit.
    pub file_deleted: bool,
    /// Functions still alive in the same file after the commit.
    pub survivors: Kin,
    /// Functions that had died in the same file before this one.
    pub predeceased: Kin,
}

/// One thing that happened to a function in one commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EventKind {
    /// First appearance (Unborn → Alive).
    Birth {
        /// Whether the birth is real or merely the start of the records.
        origin: Origin,
    },
    /// The body or the signature changed (Alive → Alive).
    Modification,
    /// The qualified name changed but the body did not: a rename (Alive → Alive).
    Reincarnation {
        /// The qualified name before the rename.
        former_name: String,
    },
    /// The function moved to another file (Alive → Alive).
    Emigration {
        /// The path before the move.
        former_path: String,
    },
    /// The function disappeared (Alive → Dead).
    Death(Death),
    /// A dead function returned: same name, same body (Dead → Alive).
    Resurrection {
        /// The path the function had when it died.
        died_in: String,
    },
}

impl EventKind {
    /// Whether this event moves a function between *alive* and *dead* (or unborn).
    #[must_use]
    pub fn is_vital(&self) -> bool {
        matches!(
            self,
            Self::Birth { .. } | Self::Death(_) | Self::Resurrection { .. }
        )
    }
}

/// An event together with the commit it happened in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LifeEvent {
    /// The commit in which it happened.
    pub commit: CommitIdx,
    /// What happened.
    pub kind: EventKind,
}
