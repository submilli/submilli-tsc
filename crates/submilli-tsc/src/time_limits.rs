//! The limits of the tests that measure time, on a machine that is slower
//! than the one they were set on.

use std::time::Duration;

/// `limit`, times `SUBMILLI_TSC_TIME_FACTOR` where the environment sets it:
/// GitHub's CI does, whose runners take up to three times as long (D-870 runs
/// a test that failed again alone, which does not help there).
pub(crate) fn time_limit(limit: Duration) -> Duration {
    let factor = std::env::var("SUBMILLI_TSC_TIME_FACTOR")
        .ok()
        .and_then(|factor| factor.parse::<u32>().ok())
        .unwrap_or(1);
    limit.saturating_mul(factor.max(1))
}
