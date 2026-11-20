use std::collections::HashMap;
use std::sync::Arc;

use crate::extract::{Language, ParsedFile};
use crate::history::BlobId;

/// A parse result is a pure function of the blob's content and the language it is read as.
pub(super) type ParseKey = (BlobId, Language);

/// How many parse results one generation of the cache holds.
const GENERATION_CAPACITY: usize = 8192;

/// A bounded cache of parse results, keyed by blob id.
///
/// Two generations approximate LRU without bookkeeping per access: new entries go to
/// `young`; when it is full it becomes `old` and the previous `old` is dropped. An entry
/// therefore survives between one and two generations of inserts, which is plenty for the
/// cases that matter: a revert re-introducing a blob a few hundred commits later, or the
/// same file content copied around.
///
/// Correctness never depends on the cache: a miss only costs a re-parse.
#[derive(Debug, Default)]
pub(super) struct ParseCache {
    young: HashMap<ParseKey, Arc<ParsedFile>>,
    old: HashMap<ParseKey, Arc<ParsedFile>>,
}

impl ParseCache {
    pub(super) fn get(&self, key: &ParseKey) -> Option<Arc<ParsedFile>> {
        self.young.get(key).or_else(|| self.old.get(key)).cloned()
    }

    pub(super) fn insert(&mut self, key: ParseKey, parsed: Arc<ParsedFile>) {
        if self.young.len() >= GENERATION_CAPACITY {
            self.old = std::mem::take(&mut self.young);
        }
        self.young.insert(key, parsed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extract::SkipReason;

    fn key(n: u8) -> ParseKey {
        let hex = format!("{n:02x}").repeat(20);
        (BlobId::from_hex(&hex).unwrap(), Language::Rust)
    }

    fn parsed() -> Arc<ParsedFile> {
        Arc::new(ParsedFile::skipped(Language::Rust, SkipReason::Binary))
    }

    #[test]
    fn stored_entries_are_found() {
        let mut cache = ParseCache::default();
        assert!(cache.get(&key(1)).is_none());
        cache.insert(key(1), parsed());
        assert!(cache.get(&key(1)).is_some());
    }

    #[test]
    fn the_same_blob_read_as_another_language_is_a_different_entry() {
        let mut cache = ParseCache::default();
        cache.insert(key(1), parsed());
        let (blob, _) = key(1);
        assert!(cache.get(&(blob, Language::Python)).is_none());
    }

    #[test]
    fn old_entries_survive_one_rotation_but_not_two() {
        let mut cache = ParseCache::default();
        cache.insert(key(1), parsed());
        for n in 0..GENERATION_CAPACITY {
            // Distinct keys without allocating GENERATION_CAPACITY blob ids by hand.
            let blob = BlobId::from_hex(&format!("{:040x}", n + 1000)).unwrap();
            cache.insert((blob, Language::Go), parsed());
        }
        assert!(
            cache.get(&key(1)).is_some(),
            "one rotation: still in the old generation"
        );
        for n in 0..GENERATION_CAPACITY {
            let blob = BlobId::from_hex(&format!("{:040x}", n + 900_000)).unwrap();
            cache.insert((blob, Language::Go), parsed());
        }
        assert!(cache.get(&key(1)).is_none(), "two rotations: evicted");
    }
}
