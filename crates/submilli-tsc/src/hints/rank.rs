//! Similarity of names (DIA-002): the runtime's near miss
//! (`did_you_mean::closest_match` at the contract pin, byte edit distance
//! within `max(2, len / 3)`) and the ranking of a candidate list, both
//! charged to the program's hint budget ([`Work`]).

use std::cmp::Ordering;

/// A name longer than this, in bytes, is compared with no other: its
/// distance is unknown, it is no near miss and ranks last. It bounds one
/// comparison's cells to its square.
pub(super) const COMPARED_BYTES: usize = 256;

/// The work of each candidate a near miss is looked for among, before
/// any comparison: read, and its length weighed.
const CONSIDERED: u64 = 1;

/// The work of each item a list ranks, before any comparison: moved, and
/// sorted (a share of the sort's comparisons of names).
const RANKED: u64 = 32;

/// `items` (a length or a count) as units of work.
pub(super) fn count(items: usize) -> u64 {
    u64::try_from(items).unwrap_or(u64::MAX)
}

/// The work the hints of one program may do (D-830): each comparison
/// charges its cells, each member or name read and each byte of a lifted
/// declaration one unit or more. A program that spends it gets no more
/// hints; the diagnostics keep the pin's message and what they had.
#[derive(Debug)]
pub(super) struct Work {
    remaining: u64,
}

impl Work {
    pub(super) const fn new(limit: u64) -> Self {
        Self { remaining: limit }
    }

    /// Charges `units`; `false` once the budget cannot hold them, which
    /// spends the rest of it (no later charge holds).
    pub(super) fn charge(&mut self, units: u64) -> bool {
        match self.remaining.checked_sub(units) {
            Some(left) => {
                self.remaining = left;
                true
            }
            None => {
                self.remaining = 0;
                false
            }
        }
    }

    /// Spends `units`, or what is left: work already done whose cost the
    /// next charge answers for (a lift's, which its cuts bound).
    pub(super) fn spend(&mut self, units: u64) {
        self.remaining = self.remaining.saturating_sub(units);
    }

    /// Charges a count of `items` at `each` units.
    pub(super) fn charge_each(&mut self, items: usize, each: u64) -> bool {
        let items = count(items);
        self.charge(items.saturating_mul(each))
    }

    /// The units that are left.
    pub(super) const fn left(&self) -> u64 {
        self.remaining
    }

    pub(super) const fn spent(&self) -> bool {
        self.remaining == 0
    }
}

/// The edit distance of `a` and `b` (insertions, deletions and
/// substitutions of bytes, or of ASCII letters folded to lower case when
/// `fold`), charged its cells; `None` when either is longer than
/// [`COMPARED_BYTES`] or the budget is spent.
fn distance(a: &str, b: &str, fold: bool, work: &mut Work) -> Option<usize> {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() > COMPARED_BYTES || b.len() > COMPARED_BYTES {
        return None;
    }
    let cells = a
        .len()
        .saturating_add(1)
        .saturating_mul(b.len().saturating_add(1));
    if !work.charge_each(cells, 1) {
        return None;
    }
    let same = |x: u8, y: u8| {
        if fold {
            x.eq_ignore_ascii_case(&y)
        } else {
            x == y
        }
    };
    // One row of the table, the shorter side's.
    let (short, long) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    let mut previous: Vec<usize> = (0..=short.len()).collect();
    let mut current: Vec<usize> = vec![0; short.len().saturating_add(1)];
    for (j, &long_byte) in long.iter().enumerate() {
        if let Some(first) = current.first_mut() {
            *first = j.saturating_add(1);
        }
        for (i, &short_byte) in short.iter().enumerate() {
            let cost = usize::from(!same(short_byte, long_byte));
            let next = i.saturating_add(1);
            let insert = current
                .get(i)
                .copied()
                .unwrap_or(usize::MAX)
                .saturating_add(1);
            let delete = previous
                .get(next)
                .copied()
                .unwrap_or(usize::MAX)
                .saturating_add(1);
            let replace = previous
                .get(i)
                .copied()
                .unwrap_or(usize::MAX)
                .saturating_add(cost);
            if let Some(cell) = current.get_mut(next) {
                *cell = insert.min(delete).min(replace);
            }
        }
        std::mem::swap(&mut previous, &mut current);
    }
    previous.last().copied()
}

/// The runtime's near miss of `query` among `candidates`: the first of
/// the smallest byte edit distance within `max(2, query.len() / 3)`, as
/// upstream's `closest_match` picks it (an exact match is itself).
pub(super) fn closest_match<'c>(
    query: &str,
    candidates: impl IntoIterator<Item = &'c str>,
    work: &mut Work,
) -> Option<&'c str> {
    let threshold = (query.len() / 3).max(2);
    let mut best: Option<(usize, &'c str)> = None;
    for candidate in candidates {
        work.spend(CONSIDERED);
        // The distance is at least the difference of the lengths.
        if candidate.len().abs_diff(query.len()) > threshold {
            continue;
        }
        let Some(found) = distance(query, candidate, false, work) else {
            continue;
        };
        if found > threshold {
            continue;
        }
        if best.is_none_or(|(smallest, _)| found < smallest) {
            best = Some((found, candidate));
        }
    }
    best.map(|(_, candidate)| candidate)
}

/// `items` ranked by their similarity to `query`: the edit distance with
/// ASCII case folded, then the name; a name of no distance last. Each
/// item is named by `name`.
pub(super) fn ranked<T>(
    query: &str,
    items: Vec<T>,
    name: impl Fn(&T) -> &str,
    work: &mut Work,
) -> Vec<T> {
    let mut scored: Vec<(Option<usize>, T)> = items
        .into_iter()
        .map(|item| {
            work.spend(RANKED);
            (distance(query, name(&item), true, work), item)
        })
        .collect();
    scored.sort_by(|(a, x), (b, y)| {
        let by_distance = match (a, b) {
            (Some(a), Some(b)) => a.cmp(b),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => Ordering::Equal,
        };
        by_distance.then_with(|| name(x).cmp(name(y)))
    });
    scored.into_iter().map(|(_, item)| item).collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn work() -> Work {
        Work::new(u64::MAX)
    }

    #[test]
    fn the_runtimes_near_miss_is_within_a_third_of_the_query() {
        // Upstream's own cases (`did_you_mean.rs` at the pin).
        let mut w = work();
        assert_eq!(
            closest_match("consol", ["console", "context", "main"], &mut w),
            Some("console")
        );
        assert_eq!(
            closest_match("numbre", ["number", "string"], &mut w),
            Some("number")
        );
        assert_eq!(closest_match("xyz", ["console", "number"], &mut w), None);
        // A tie goes to the first.
        assert_eq!(closest_match("aa", ["ab", "ba"], &mut w), Some("ab"));
        assert_eq!(
            closest_match("prevDestnce", ["prevDistance", "distance"], &mut w),
            Some("prevDistance")
        );
        // Three edits of a three-byte name are past `max(2, 1)`.
        assert_eq!(closest_match("add", ["set", "has", "get"], &mut w), None);
        // Bytes, not folded: `Length` is one edit from `length`.
        assert_eq!(closest_match("Length", ["length"], &mut w), Some("length"));
    }

    #[test]
    fn a_ranking_folds_case_and_breaks_ties_by_name() {
        let mut w = work();
        let names = vec!["values", "set", "get", "has", "SIZE", "keys"];
        let ranked = ranked("size", names, |name| name, &mut w);
        // `SIZE` folds to the query; `set` is three edits, `get` and `has`
        // four (a tie, by name), `keys` four too but after them by name,
        // `values` five.
        assert_eq!(ranked, ["SIZE", "set", "get", "has", "keys", "values"]);
    }

    #[test]
    fn a_name_past_the_compared_length_is_no_match_and_ranks_last() {
        let mut w = work();
        let long = "a".repeat(COMPARED_BYTES + 1);
        assert_eq!(closest_match(&long, [long.as_str()], &mut w), None);
        let ranked = ranked("ab", vec![long.as_str(), "zz"], |name| name, &mut w);
        assert_eq!(ranked, ["zz", long.as_str()]);
    }

    #[test]
    fn spent_work_fails_the_next_charge() {
        let mut w = Work::new(10);
        w.spend(4);
        assert!(w.charge(6));
        let mut w = Work::new(10);
        w.spend(11);
        assert!(w.spent());
        assert!(!w.charge(1));
    }

    #[test]
    fn a_spent_budget_compares_nothing_more() {
        let mut w = Work::new(10);
        // `consol` against `console` needs 7 * 8 cells.
        assert_eq!(closest_match("consol", ["console"], &mut w), None);
        assert!(w.spent());
        assert!(!w.charge(1));
        // And one to consider it.
        let mut w = Work::new(57);
        assert_eq!(
            closest_match("consol", ["console"], &mut w),
            Some("console")
        );
        assert!(w.spent());
    }
}
