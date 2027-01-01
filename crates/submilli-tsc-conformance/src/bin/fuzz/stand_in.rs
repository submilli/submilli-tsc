//! A worker that exercises nothing and fails in each way an input may, for
//! the self-test of the supervisor.

use std::path::PathBuf;
use std::time::Duration;

use crate::exercise::Reach;
use crate::limits::Limits;
use crate::supervise::{Plan, supervise};
use crate::work::{Event, Share, say_each};

pub fn work(share: Share) {
    say_each(share, |iteration| match iteration {
        3 => Event::Failed("internal: node 3".to_string()),
        4 => Event::Failed("internal: node 4".to_string()),
        5 => {
            eprintln!("the last words");
            std::process::abort()
        }
        6 => loop {
            std::hint::spin_loop();
        },
        7 => {
            let taken = std::hint::black_box(vec![1_u8; 300 << 20]);
            std::thread::sleep(Duration::from_secs(20));
            Event::Failed(format!("{} bytes were let be", taken.len()))
        }
        _ => Event::Ended(Reach::Compiled),
    });
}

const LIMITS: Limits = Limits {
    time: Duration::from_secs(4),
    memory_kib: 200 * 1024,
};

fn is_hang_seen_at_the_end() -> Result<(), String> {
    let plan = Plan {
        seed: 1,
        jobs: 1,
        first: 6,
        end: 7,
        time: Duration::from_secs(2),
        limits: LIMITS,
        kept_in: kept_in(),
        worker: vec!["stand-in".to_string()],
    };
    let report = supervise(&plan, |_| String::new());
    let _ = std::fs::remove_dir_all(&plan.kept_in);
    let report = report?;
    if report.failures.len() == 1 && report.exercised == 1 {
        Ok(())
    } else {
        Err(format!("a run that ends at a hang saw {report:?}"))
    }
}

/// Where the self-test's replay files go.
fn kept_in() -> PathBuf {
    std::env::temp_dir().join(format!("submilli-tsc-fuzz-self-{}", std::process::id()))
}

/// Whether the supervisor sees each failure of the stand-in, goes on past
/// it, and keeps a replay file of it; and whether it waits for an input that
/// hangs at the end of its run.
///
/// # Errors
///
/// What it did otherwise.
pub fn selftest() -> Result<bool, String> {
    is_hang_seen_at_the_end()?;
    let kept_in = kept_in();
    let plan = Plan {
        seed: 1,
        jobs: 2,
        first: 0,
        end: 40,
        time: Duration::from_secs(60),
        limits: LIMITS,
        kept_in: kept_in.clone(),
        worker: vec!["stand-in".to_string()],
    };
    let report = supervise(&plan, |input| format!("replay of {input}"))?;
    let seen: Vec<(&str, Vec<u64>)> = report
        .failures
        .values()
        .map(|failure| {
            (
                failure.message.as_str(),
                failure.inputs.iter().copied().collect(),
            )
        })
        .collect();
    let replays = std::fs::read_dir(&kept_in).map_or(0, Iterator::count);
    let _ = std::fs::remove_dir_all(&kept_in);
    let is_seen = |message: &str, inputs: &[u64]| {
        seen.iter()
            .any(|(seen, of)| seen.starts_with(message) && *of == inputs)
    };
    let is_right = seen.len() == 4
        && is_seen("internal: node", &[3, 4])
        && seen.iter().any(|(seen, of)| {
            seen.starts_with("death: ") && seen.ends_with("the last words") && *of == [5]
        })
        && is_seen("hang: more than 4 s", &[6])
        && is_seen("memory: more than 200 MiB", &[7])
        && report.exercised == 40
        && replays == 5;
    if is_right {
        println!("fuzz: the self-test passed");
        Ok(true)
    } else {
        Err(format!(
            "the self-test saw {report:?} and {replays} replay files"
        ))
    }
}
