//! A worker of the fuzzer: a process that exercises its share of the inputs
//! one after another, and says of each on its output that it starts it, and
//! how it ended. The supervisor (`supervise`) reads what it says, so an
//! input that takes the process with it is known.

use std::io::Write as _;

use std::path::Path;

use crate::exercise::{Depth, Exerciser, Reach, keep_panics};
use crate::input::Seeds;

/// The inputs of a worker: `first`, and each `stride` after it, below `end`.
#[derive(Clone, Copy, Debug)]
pub struct Share {
    pub seed: u64,
    pub first: u64,
    pub stride: u64,
    pub end: u64,
}

impl Share {
    fn inputs(self) -> impl Iterator<Item = u64> {
        let next = move |input: &u64| input.checked_add(self.stride);
        std::iter::successors(Some(self.first), next).take_while(move |&input| input < self.end)
    }
}

/// One in so many inputs is exercised whole (`Depth::Whole`).
const WHOLE_EVERY: u64 = 5;

/// What a worker says of an input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Started(u64),
    Ended(Reach),
    /// It shows a defect, as `<kind>: <message>`.
    Failed(String),
}

impl Event {
    fn to_line(&self) -> String {
        match self {
            Self::Started(input) => format!("start {input}"),
            Self::Ended(reach) => format!("end {}", reach.name()),
            Self::Failed(defect) => format!("fail {}", defect.replace(['\n', '\r'], " ")),
        }
    }

    pub fn of_line(line: &str) -> Option<Self> {
        let (kind, rest) = line.split_once(' ')?;
        match kind {
            "start" => rest.parse().ok().map(Self::Started),
            "end" => Reach::of_name(rest).map(Self::Ended),
            "fail" => Some(Self::Failed(rest.to_string())),
            _ => None,
        }
    }
}

/// Exercises `share` of the inputs of `seeds`, with its files in `directory`.
///
/// # Errors
///
/// The runtime's declarations cannot be read.
pub fn work(seeds: &Seeds, share: Share, directory: &Path) -> Result<(), String> {
    let exerciser = Exerciser::new(directory)?;
    keep_panics(true);
    say_each(share, |iteration| {
        let depth = if iteration.is_multiple_of(WHOLE_EVERY) {
            Depth::Whole
        } else {
            Depth::Once
        };
        let input = seeds.input(share.seed, iteration);
        match exerciser.exercise(&input, depth) {
            Ok(reach) => Event::Ended(reach),
            Err(defect) => Event::Failed(defect.to_string()),
        }
    });
    Ok(())
}

/// Says what `exercise` makes of each input of `share`, until no one
/// listens.
pub fn say_each(share: Share, exercise: impl Fn(u64) -> Event) {
    for iteration in share.inputs() {
        if !say(&Event::Started(iteration)) || !say(&exercise(iteration)) {
            return;
        }
    }
}

/// Whether the supervisor is there to hear `event`.
fn say(event: &Event) -> bool {
    let mut output = std::io::stdout().lock();
    writeln!(output, "{}", event.to_line())
        .and_then(|()| output.flush())
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_event_is_read_as_it_is_said() {
        for event in [
            Event::Started(7),
            Event::Ended(Reach::Limit),
            Event::Failed("panic: at a b".to_string()),
        ] {
            assert_eq!(Event::of_line(&event.to_line()), Some(event));
        }
        assert_eq!(
            Event::Failed("a\nb".to_string()).to_line(),
            "fail a b".to_string()
        );
        assert_eq!(Event::of_line("other 1"), None);
    }

    #[test]
    fn a_share_is_each_stride_th_input() {
        let share = Share {
            seed: 1,
            first: 2,
            stride: 3,
            end: 10,
        };
        assert_eq!(share.inputs().collect::<Vec<_>>(), [2, 5, 8]);
    }
}
