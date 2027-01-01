//! What an input may take, and the look at the process that exercises it.

use std::process::Command;
use std::time::{Duration, Instant};

/// How many times the time of an input may pass by the clock, for a process
/// that waits for what never comes: one that other programs keep from the
/// processor is none that hangs.
const WAITED: u32 = 10;

/// What one input may take.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// The processor's time.
    pub time: Duration,
    /// The memory of the process.
    pub memory_kib: u64,
}

/// The watch over a process at one input.
#[derive(Debug)]
pub struct Watch {
    since: Instant,
    /// The processor's time that the process had taken at the first look.
    taken_before: Option<Duration>,
}

impl Watch {
    pub fn new() -> Self {
        Self {
            since: Instant::now(),
            taken_before: None,
        }
    }

    /// How long the process `id` has run at the input, since the first look:
    /// by the processor's time, or by the clock where the system does not
    /// tell it.
    pub fn taken(&mut self, id: u32) -> Duration {
        let Some(taken) = processor_time(id) else {
            return self.since.elapsed();
        };
        taken.saturating_sub(*self.taken_before.get_or_insert(taken))
    }

    /// The limit that the process `id` passes at the input, as a defect's
    /// message.
    pub fn passed(&mut self, id: u32, limits: Limits) -> Option<String> {
        let waited = self.since.elapsed() > limits.time.saturating_mul(WAITED);
        if waited || self.taken(id) > limits.time {
            return Some(format!("hang: more than {} s", limits.time.as_secs()));
        }
        (resident_kib(id)? > limits.memory_kib)
            .then(|| format!("memory: more than {} MiB", limits.memory_kib / 1024))
    }
}

/// The processor's time that the process `id` has taken; `None` of one that
/// ended, and where the system has no `/proc`.
fn processor_time(id: u32) -> Option<Duration> {
    processor_time_of(&std::fs::read_to_string(format!("/proc/{id}/stat")).ok()?)
}

/// The processor's time in the text of a `/proc/<id>/stat`: its 14th and
/// 15th fields, in the hundredths of a second that Linux counts. (The second
/// is the program's name in parentheses, which may hold some itself.)
fn processor_time_of(status: &str) -> Option<Duration> {
    let (_, after_name) = status.rsplit_once(')')?;
    let mut fields = after_name.split_whitespace().skip(11);
    let user: u64 = fields.next()?.parse().ok()?;
    let system: u64 = fields.next()?.parse().ok()?;
    Some(Duration::from_millis((user + system) * 10))
}

/// The resident memory of the process `id`, as `ps` has it; `None` of one
/// that ended.
fn resident_kib(id: u32) -> Option<u64> {
    let of_proc = std::fs::read_to_string(format!("/proc/{id}/status")).ok();
    if let Some(status) = of_proc {
        let line = status.lines().find(|line| line.starts_with("VmRSS:"))?;
        return line.split_whitespace().nth(1)?.parse().ok();
    }
    let output = Command::new("ps")
        .args(["-o", "rss=", "-p", &id.to_string()])
        .output()
        .ok()?;
    String::from_utf8_lossy(&output.stdout).trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_processor_s_time_is_read_past_the_program_s_name() {
        let status = "7 (a b) c) R 1 7 7 0 -1 4194304 100 0 0 0 250 50 0 0 20 0 3 0 9 1 2";
        assert_eq!(processor_time_of(status), Some(Duration::from_secs(3)));
        assert_eq!(processor_time_of("7 (ended"), None);
    }
}
