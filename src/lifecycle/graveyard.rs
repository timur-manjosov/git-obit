use std::cmp::Reverse;
use std::collections::HashMap;

use crate::extract::{BodyHash, Function};

use super::{Life, LifeId};

/// The dead, indexed for the two questions the tracker asks about them:
///
/// * *Has this function been here before?* (resurrection: same qualified name and the
///   same final body)
/// * *Who else died in this file?* (the "predeceased by" line of an obituary)
#[derive(Debug, Default)]
pub(super) struct Graveyard {
    by_body: HashMap<BodyHash, Vec<LifeId>>,
    by_path: HashMap<String, Vec<LifeId>>,
}

impl Graveyard {
    /// Registers a life that has just died, under its last snapshot.
    pub(super) fn bury(&mut self, life: &Life) {
        self.by_body
            .entry(life.last_seen.body_hash)
            .or_default()
            .push(life.id);
        self.by_path
            .entry(life.last_seen.path.clone())
            .or_default()
            .push(life.id);
    }

    /// The lives that died in `path`, oldest death first.
    pub(super) fn dead_in(&self, path: &str) -> &[LifeId] {
        self.by_path.get(path).map_or(&[], Vec::as_slice)
    }

    /// Whether `function`, which just appeared in `path`, is a dead function returning.
    ///
    /// It must have the same qualified name *and* the same body as the dead one: a new
    /// function that merely reuses an old name is a different function. A trivial body
    /// proves nothing on its own, so it may only come back to the file it died in.
    /// Among several candidates the same path wins, then the most recent death.
    ///
    /// On success the life is removed from the graveyard.
    pub(super) fn exhume(
        &mut self,
        function: &Function,
        path: &str,
        lives: &[Life],
    ) -> Option<LifeId> {
        let candidates = self.by_body.get_mut(&function.body_hash)?;
        let chosen = candidates
            .iter()
            .copied()
            .filter(|id| {
                let seen = &lives[id.index()].last_seen;
                seen.qualified_name == function.qualified_name
                    && (!function.is_trivial() || seen.path == path)
            })
            .max_by_key(|id| {
                let life = &lives[id.index()];
                (
                    life.last_seen.path == path,
                    life.death().map(|(commit, _)| commit),
                    Reverse(*id),
                )
            })?;

        candidates.retain(|&id| id != chosen);
        if let Some(in_file) = self.by_path.get_mut(&lives[chosen.index()].last_seen.path) {
            in_file.retain(|&id| id != chosen);
        }
        Some(chosen)
    }
}
