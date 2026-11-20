use super::{Kin, LifeId};

/// A function's position in its file, paired with who it is.
pub(super) type Placed = (u32, LifeId);

/// Sorts relatives by their line in the file.
pub(super) fn sorted_by_line(relatives: impl Iterator<Item = Placed>) -> Vec<Placed> {
    let mut relatives: Vec<Placed> = relatives.collect();
    relatives.sort_unstable();
    relatives
}

/// Summarizes `sorted` (see [`sorted_by_line`]) as seen from `anchor_line`: the exact
/// total plus at most `cap` of the relatives living nearest to that line.
///
/// Sorting happens once per file and commit; each death then costs `O(log n + cap)`,
/// so a commit that kills thousands of functions in one giant generated file stays cheap.
pub(super) fn around(sorted: &[Placed], anchor_line: u32, cap: usize) -> Kin {
    let split = sorted.partition_point(|&(line, _)| line < anchor_line);
    // `earlier` counts down over smaller line numbers, `later` up over larger ones.
    let (mut earlier, mut later) = (split, split);
    let mut sample = Vec::with_capacity(cap.min(sorted.len()));

    while sample.len() < cap {
        let nearest_earlier = earlier
            .checked_sub(1)
            .and_then(|index| sorted.get(index))
            .map(|&(line, id)| (anchor_line.saturating_sub(line), id));
        let nearest_later = sorted
            .get(later)
            .map(|&(line, id)| (line.saturating_sub(anchor_line), id));
        match (nearest_earlier, nearest_later) {
            (None, None) => break,
            (Some((_, id)), None) => {
                sample.push(id);
                earlier -= 1;
            }
            (None, Some((_, id))) => {
                sample.push(id);
                later += 1;
            }
            (Some((distance_earlier, earlier_id)), Some((distance_later, later_id))) => {
                if distance_earlier <= distance_later {
                    sample.push(earlier_id);
                    earlier -= 1;
                } else {
                    sample.push(later_id);
                    later += 1;
                }
            }
        }
    }
    Kin {
        total: u32::try_from(sorted.len()).unwrap_or(u32::MAX),
        sample,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placed(lines: &[u32]) -> Vec<Placed> {
        // The id doubles as the line, which keeps assertions readable.
        sorted_by_line(lines.iter().map(|&line| (line, LifeId::new(line as usize))))
    }

    fn ids(kin: &Kin) -> Vec<usize> {
        kin.sample.iter().map(|id| id.index()).collect()
    }

    #[test]
    fn nearest_relatives_come_first() {
        let kin = around(&placed(&[1, 5, 9, 20, 40]), 10, 3);
        assert_eq!(kin.total, 5);
        assert_eq!(ids(&kin), [9, 5, 1]);
    }

    #[test]
    fn ties_prefer_the_earlier_line() {
        let kin = around(&placed(&[5, 15]), 10, 1);
        assert_eq!(ids(&kin), [5]);
    }

    #[test]
    fn the_sample_is_capped_but_the_total_is_exact() {
        let lines: Vec<u32> = (1..=100).collect();
        let kin = around(&placed(&lines), 50, 4);
        assert_eq!(kin.total, 100);
        assert_eq!(kin.sample.len(), 4);
    }

    #[test]
    fn no_relatives_is_an_empty_kin() {
        assert_eq!(around(&[], 7, 10), Kin::default());
    }

    #[test]
    fn anchors_beyond_either_end_still_work() {
        assert_eq!(ids(&around(&placed(&[1, 2, 3]), 99, 2)), [3, 2]);
        assert_eq!(ids(&around(&placed(&[10, 20, 30]), 1, 2)), [10, 20]);
    }
}
