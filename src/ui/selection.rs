//! Which rows of a list are selected. A row may stand for several items, such as
//! a group of mouse moves.

use std::collections::BTreeSet;

#[derive(Debug, Default, Clone)]
pub struct Selection {
    /// First item of the row touched last.
    cursor: Option<usize>,
    /// Row a range selection starts from: first item and length.
    anchor: (usize, usize),
    items: BTreeSet<usize>,
}

impl Selection {
    pub fn cursor(&self) -> Option<usize> {
        self.cursor
    }

    pub fn contains(&self, item: usize) -> bool {
        self.items.contains(&item)
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn items(&self) -> Vec<usize> {
        self.items.iter().copied().collect()
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// True if exactly this row is selected.
    pub fn is_only(&self, start: usize, len: usize) -> bool {
        self.items.len() == len && (start..start + len).all(|i| self.items.contains(&i))
    }

    pub fn set(&mut self, start: usize, len: usize) {
        self.cursor = Some(start);
        self.anchor = (start, len);
        self.items = (start..start + len).collect();
    }

    /// Adds or removes one row (Ctrl+click).
    pub fn toggle(&mut self, start: usize, len: usize) {
        let row = start..start + len;
        if row.clone().all(|i| self.items.contains(&i)) {
            self.items.retain(|i| !row.contains(i));
        } else {
            self.items.extend(row);
        }
        self.cursor = (!self.items.is_empty()).then_some(start);
        self.anchor = (start, len);
    }

    /// Selects everything from the anchor row to this one (Shift+click).
    pub fn extend(&mut self, start: usize, len: usize) {
        if self.cursor.is_none() {
            return self.set(start, len);
        }
        let from = self.anchor.0.min(start);
        let to = (self.anchor.0 + self.anchor.1).max(start + len);
        self.items = (from..to).collect();
        self.cursor = Some(start);
    }

    pub fn all(&mut self, count: usize) {
        self.items = (0..count).collect();
        self.cursor = (count > 0).then(|| self.cursor.unwrap_or(0).min(count - 1));
    }

    /// First item and length, if the selection has no gaps.
    pub fn block(&self) -> Option<(usize, usize)> {
        let (first, last) = (*self.items.first()?, *self.items.last()?);
        (last - first + 1 == self.items.len()).then_some((first, self.items.len()))
    }
}

/// Removes the listed items. `indices` must be sorted.
pub fn remove<T>(list: &mut Vec<T>, indices: &[usize]) {
    let mut index = 0;
    list.retain(|_| {
        let keep = indices.binary_search(&index).is_err();
        index += 1;
        keep
    });
}

/// Inserts copies of the listed items behind the last of them and returns where.
pub fn duplicate<T: Clone>(list: &mut Vec<T>, indices: &[usize]) -> usize {
    let copies: Vec<T> = indices
        .iter()
        .filter_map(|&i| list.get(i).cloned())
        .collect();
    let at = indices
        .last()
        .map_or(list.len(), |&i| (i + 1).min(list.len()));
    list.splice(at..at, copies);
    at
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ctrl_toggles_and_shift_ranges_from_the_anchor() {
        let mut s = Selection::default();
        s.set(1, 1);
        s.toggle(4, 1);
        assert_eq!(s.items(), [1, 4]);
        assert_eq!(s.block(), None);
        s.toggle(1, 1);
        assert_eq!(s.items(), [4]);
        s.set(2, 1);
        // A group row of three items.
        s.extend(5, 3);
        assert_eq!(s.items(), [2, 3, 4, 5, 6, 7]);
        assert_eq!(s.block(), Some((2, 6)));
        s.extend(0, 1);
        assert_eq!(s.items(), [0, 1, 2]);
        assert_eq!(s.cursor(), Some(0));
    }

    #[test]
    fn removes_and_duplicates_gaps() {
        let mut list = vec![0, 1, 2, 3, 4];
        remove(&mut list, &[1, 3]);
        assert_eq!(list, [0, 2, 4]);
        assert_eq!(duplicate(&mut list, &[0, 1]), 2);
        assert_eq!(list, [0, 2, 0, 2, 4]);
    }
}
