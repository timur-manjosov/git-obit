//! Deterministic randomness for choosing prose variants.
//!
//! The same death must always produce the same obituary, on every machine and with every
//! future version of every dependency. That rules out `rand`'s `StdRng` (its algorithm is
//! explicitly allowed to change between releases) and `HashMap` order. This module is a
//! hand-written `SplitMix64` over a seed that is a stable hash of the function's identity.
//!
//! Every sentence slot derives its **own** stream from `(seed, slot name)`. Adding a slot
//! or a variant somewhere else therefore never reshuffles the choices made elsewhere,
//! which keeps snapshot diffs small when the prose evolves.

use xxhash_rust::xxh3::{xxh3_64, xxh3_64_with_seed};

/// The one number an obituary's choices derive from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Seed(u64);

impl Seed {
    /// Derives a seed from identifying parts (names, hashes, commit ids).
    ///
    /// Parts are length-prefixed before hashing, so `["ab", "c"]` and `["a", "bc"]` differ.
    #[must_use]
    pub fn from_parts<'a>(parts: impl IntoIterator<Item = &'a str>) -> Self {
        let mut bytes = Vec::new();
        for part in parts {
            bytes.extend_from_slice(&(part.len() as u64).to_le_bytes());
            bytes.extend_from_slice(part.as_bytes());
        }
        Self(xxh3_64(&bytes))
    }

    /// Wraps 64 bits that were derived earlier (see [`value`](Self::value)).
    #[must_use]
    pub fn from_raw(value: u64) -> Self {
        Self(value)
    }

    /// The raw 64 bits (for display in JSON).
    #[must_use]
    pub fn value(self) -> u64 {
        self.0
    }

    /// An independent random stream for one named slot.
    #[must_use]
    pub fn slot(self, name: &str) -> Slot {
        Slot {
            state: xxh3_64_with_seed(name.as_bytes(), self.0),
        }
    }
}

/// A `SplitMix64` stream.
#[derive(Clone, Debug)]
pub struct Slot {
    state: u64,
}

impl Slot {
    /// The next 64 random bits.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number in `0..bound` (0 if `bound` is 0). Uses a multiply-shift reduction, which
    /// is unbiased enough for choosing among a few dozen sentences.
    pub fn below(&mut self, bound: usize) -> usize {
        ((u128::from(self.next_u64()) * bound as u128) >> 64) as usize
    }

    /// Picks one of `items`; the empty string for an empty slice (banks are never empty,
    /// which a unit test guarantees).
    pub fn pick(&mut self, items: &[&'static str]) -> &'static str {
        let index = self.below(items.len());
        items.get(index).copied().unwrap_or_default()
    }

    /// Picks one of `items`, or `None` if there are none.
    pub fn pick_from<'a, T>(&mut self, items: &'a [T]) -> Option<&'a T> {
        let index = self.below(items.len());
        items.get(index)
    }

    /// `true` with probability `numerator / denominator`.
    pub fn chance(&mut self, numerator: usize, denominator: usize) -> bool {
        self.below(denominator) < numerator
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_seed_and_slot_give_the_same_stream() {
        let seed = Seed::from_parts(["parse_config", "abc"]);
        let mut a = seed.slot("opening");
        let mut b = seed.slot("opening");
        let first: Vec<_> = (0..8).map(|_| a.next_u64()).collect();
        let second: Vec<_> = (0..8).map(|_| b.next_u64()).collect();
        assert_eq!(first, second);
    }

    #[test]
    fn different_slots_are_independent_streams() {
        let seed = Seed::from_parts(["x"]);
        assert_ne!(seed.slot("a").next_u64(), seed.slot("b").next_u64());
    }

    #[test]
    fn different_seeds_differ() {
        assert_ne!(
            Seed::from_parts(["x"]).slot("a").next_u64(),
            Seed::from_parts(["y"]).slot("a").next_u64()
        );
    }

    #[test]
    fn part_boundaries_matter() {
        assert_ne!(Seed::from_parts(["ab", "c"]), Seed::from_parts(["a", "bc"]));
    }

    #[test]
    fn the_stream_is_pinned() {
        // SplitMix64 from state 0: the first outputs are well known. If this fails, every
        // obituary changes: that is a deliberate, reviewed decision, not an accident.
        let mut slot = Slot { state: 0 };
        assert_eq!(slot.next_u64(), 0xE220_A839_7B1D_CDAF);
        assert_eq!(slot.next_u64(), 0x6E78_9E6A_A1B9_65F4);
    }

    #[test]
    fn below_stays_in_range_and_covers_it() {
        let mut slot = Seed::from_parts(["range"]).slot("s");
        let mut seen = [false; 7];
        for _ in 0..500 {
            let value = slot.below(7);
            assert!(value < 7);
            seen[value] = true;
        }
        assert!(
            seen.iter().all(|&hit| hit),
            "all 7 values should appear in 500 draws"
        );
        assert_eq!(slot.below(0), 0);
    }

    #[test]
    fn pick_handles_empty_and_single_banks() {
        let mut slot = Seed::from_parts(["p"]).slot("s");
        assert_eq!(slot.pick(&[]), "");
        assert_eq!(slot.pick(&["only"]), "only");
        assert_eq!(slot.pick_from::<u8>(&[]), None);
    }

    #[test]
    fn chance_extremes_are_certain() {
        let mut slot = Seed::from_parts(["c"]).slot("s");
        assert!((0..100).all(|_| slot.chance(1, 1)));
        assert!((0..100).all(|_| !slot.chance(0, 5)));
    }
}
