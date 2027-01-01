//! The committed numbers and ceilings,
//! `conformance/performance/front-ends.tsv`: a row for each group of programs,
//! of all of them and of those both front ends accept.
//!
//! The ratio is what is held: both times are of one process on one machine,
//! so it says the same on another, where neither time does. A ceiling is
//! written by hand but for a new row's, and an update never raises one.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::time::Duration;

/// What a new row's ceiling is beside its ratio, in hundredths.
const SLACK: u128 = 130;

const HEADER: &str = "\
# The time of this compiler's front end beside the runtime's current one
# (scripts/benchmark.sh, HRD-005): the sum over a group's programs of the
# fastest ask of each, in milliseconds, and the ratio of the two sums. A
# ratio past its ceiling fails `scripts/benchmark.sh check`; `update` writes
# the numbers and lowers or raises no ceiling.
# group\tprograms\tcount\tours_ms\tupstream_ms\tratio\tceiling
";

/// The times of a group's programs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    group: String,
    /// `all`, or `accepted`: those both front ends accept.
    programs: String,
    count: usize,
    ours: Duration,
    upstream: Duration,
}

impl Row {
    pub fn new(group: &str, programs: &str) -> Self {
        Self {
            group: group.to_string(),
            programs: programs.to_string(),
            count: 0,
            ours: Duration::ZERO,
            upstream: Duration::ZERO,
        }
    }

    /// Adds a program's times.
    pub fn add(&mut self, ours: Duration, upstream: Duration) {
        self.count += 1;
        self.ours += ours;
        self.upstream += upstream;
    }

    /// Ours beside upstream's, in hundredths, rounded up.
    fn ratio(&self) -> u128 {
        (self.ours.as_nanos() * 100).div_ceil(self.upstream.as_nanos().max(1))
    }
}

/// `hundredths` as a decimal number.
fn decimal(hundredths: u128) -> String {
    format!("{}.{:02}", hundredths / 100, hundredths % 100)
}

/// The hundredths of a number with two decimals.
fn hundredths(text: &str) -> Option<u128> {
    let (whole, part) = text.split_once('.')?;
    (part.len() == 2).then_some(())?;
    Some(whole.parse::<u128>().ok()? * 100 + part.parse::<u128>().ok()?)
}

/// The count and the ceiling of each row of `committed`, by its group and its
/// programs.
type Committed = BTreeMap<(String, String), (String, u128)>;

/// The rows of `committed`, or the line that is none.
fn read(committed: &str) -> Result<Committed, String> {
    let mut rows = BTreeMap::new();
    for line in committed.lines().filter(|line| !line.starts_with('#')) {
        let fields: Vec<&str> = line.split('\t').collect();
        let [group, programs, count, _, _, _, ceiling] = fields.as_slice() else {
            return Err(format!("a line of seven fields: {line}"));
        };
        let ceiling = hundredths(ceiling).ok_or_else(|| format!("no ceiling: {line}"))?;
        rows.insert(
            ((*group).to_string(), (*programs).to_string()),
            ((*count).to_string(), ceiling),
        );
    }
    Ok(rows)
}

/// The table of `rows` with the ceilings of `committed`, then a line for each row
/// whose count is not the committed one (the two front ends accept more or fewer
/// programs, so the ratio is of others), or what is wrong: a ratio past its
/// ceiling, or a row of one table alone. An update gives a new row a ceiling, and
/// its text is the table alone. Where not `is_whole` (a filter's programs), the
/// ratios are only shown: a ceiling is of its whole group.
pub fn settle(
    committed: &str,
    rows: Vec<Row>,
    is_update: bool,
    is_whole: bool,
) -> Result<String, String> {
    if is_update && !is_whole {
        return Err("BENCHMARK_FILTER: an update is of every program".to_string());
    }
    let mut committed = read(committed)?;
    let mut text = HEADER.to_string();
    let mut problems = Vec::new();
    let mut changed = String::new();
    for row in rows {
        let ratio = row.ratio();
        let key = (row.group.clone(), row.programs.clone());
        let ceiling = match committed.remove(&key) {
            Some((count, ceiling)) => {
                if is_whole && !is_update && count != row.count.to_string() {
                    let _ = writeln!(
                        changed,
                        "{} {}: {} programs, where the table has {count}",
                        row.group, row.programs, row.count
                    );
                }
                ceiling
            }
            None if is_update => (ratio * SLACK).div_ceil(100),
            None => {
                problems.push(format!("{} {}: no committed row", row.group, row.programs));
                continue;
            }
        };
        if is_whole && ratio > ceiling {
            problems.push(format!(
                "{} {}: {} times upstream's time, past the ceiling {}",
                row.group,
                row.programs,
                decimal(ratio),
                decimal(ceiling)
            ));
        }
        let _ = writeln!(
            text,
            "{}\t{}\t{}\t{}\t{}\t{}\t{}",
            row.group,
            row.programs,
            row.count,
            row.ours.as_millis(),
            row.upstream.as_millis(),
            decimal(ratio),
            decimal(ceiling)
        );
    }
    if is_whole {
        for (group, programs) in committed.into_keys() {
            problems.push(format!("{group} {programs}: a committed row of no program"));
        }
    }
    if problems.is_empty() {
        Ok(text + &changed)
    } else {
        Err(format!("{text}{changed}\n{}", problems.join("\n")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(ours: u64, upstream: u64) -> Row {
        let mut row = Row::new("corpus", "all");
        row.add(Duration::from_millis(ours), Duration::from_millis(upstream));
        row
    }

    fn committed(ceiling: &str) -> String {
        format!("# a comment\ncorpus\tall\t1\t8\t7\t1.14\t{ceiling}\n")
    }

    #[test]
    fn a_ratio_at_its_ceiling_passes_and_one_past_it_fails() {
        let passes = settle(&committed("1.50"), vec![row(150, 100)], false, true);
        assert!(passes.is_ok_and(|text| text.ends_with("corpus\tall\t1\t150\t100\t1.50\t1.50\n")));
        let fails = settle(&committed("1.50"), vec![row(151, 100)], false, true);
        assert!(fails.is_err_and(|text| {
            text.ends_with("1.51 times upstream's time, past the ceiling 1.50")
        }));
    }

    #[test]
    fn an_update_keeps_a_ceiling_and_gives_a_new_row_one() {
        let kept = settle(&committed("9.00"), vec![row(100, 100)], true, true);
        assert!(kept.is_ok_and(|text| text.ends_with("1.00\t9.00\n")));
        let new = settle("", vec![row(200, 100)], true, true);
        assert!(new.is_ok_and(|text| text.ends_with("2.00\t2.60\n")));
        let past = settle(&committed("1.50"), vec![row(200, 100)], true, true);
        assert!(past.is_err());
    }

    #[test]
    fn a_row_of_one_table_alone_fails() {
        assert!(settle("", vec![row(1, 1)], false, true).is_err());
        assert!(settle(&committed("1.50"), Vec::new(), false, true).is_err());
        // (A filter leaves groups out.)
        assert!(settle(&committed("1.50"), Vec::new(), false, false).is_ok());
        assert!(settle(&committed("1.50"), vec![row(1, 1)], true, false).is_err());
    }

    #[test]
    fn a_filter_s_programs_are_held_to_no_ceiling() {
        let shown = settle(&committed("1.50"), vec![row(900, 100)], false, false);
        assert!(shown.is_ok_and(|text| text.ends_with("\t9.00\t1.50\n")));
    }

    #[test]
    fn a_changed_count_is_told() {
        let mut two = row(50, 50);
        two.add(Duration::ZERO, Duration::ZERO);
        let told = settle(&committed("1.50"), vec![two.clone()], false, true);
        assert!(told.is_ok_and(|text| {
            text.ends_with("1.50\ncorpus all: 2 programs, where the table has 1\n")
        }));
        let updated = settle(&committed("1.50"), vec![two], true, true);
        assert!(updated.is_ok_and(|text| text.ends_with("1.50\n")));
    }

    #[test]
    fn a_line_of_no_ceiling_fails() {
        assert!(settle(&committed("high"), Vec::new(), false, false).is_err());
        assert!(settle("corpus\tall\n", Vec::new(), false, false).is_err());
    }
}
