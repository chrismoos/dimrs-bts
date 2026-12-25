//! Majority vote. Ties go to the value seen first.

use std::collections::HashMap;
use std::hash::Hash;

pub(crate) fn most_common<T: Eq + Hash + Copy>(
    values: impl IntoIterator<Item = T>,
) -> Option<(T, usize)> {
    let mut index: HashMap<T, usize> = HashMap::new();
    let mut counts: Vec<(T, usize)> = Vec::new();
    for v in values {
        let i = *index.entry(v).or_insert_with(|| {
            counts.push((v, 0));
            counts.len() - 1
        });
        counts[i].1 += 1;
    }
    let mut best: Option<(T, usize)> = None;
    for (v, n) in counts {
        if best.is_none_or(|(_, b)| n > b) {
            best = Some((v, n));
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ties_go_to_the_first_value_seen() {
        assert_eq!(most_common([3, 1, 1, 3, 2]), Some((3, 2)));
        assert_eq!(most_common([2, 1, 1]), Some((1, 2)));
        assert_eq!(most_common(std::iter::empty::<u8>()), None);
    }
}
