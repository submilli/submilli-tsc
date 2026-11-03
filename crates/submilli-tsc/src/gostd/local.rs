//! The per-thread garbage queue. No Go source: this is the port's model for
//! the frees that Go's garbage collector does in the background (a released
//! program, the parse tasks of a load).
//!
//! On a thread whose dispatch loop called `keep_garbage`, the values of
//! `drop_later` wait until the loop calls `drop_garbage` after a message, so
//! the free is not in the answer time. On other threads `drop_later` drops
//! at once.
//!
//! PORT: the dispatch-thread model of Go goroutines and `time.AfterFunc`
//! callbacks (`go`, `post_later`, `go_idle`, `after_func`, `run_pending`
//! and their timer thread) went with the threads (DEL-006).

use crate::prelude::*;

use std::any::Any;
use std::collections::VecDeque;

/// The garbage queue of one thread.
struct LocalState {
    /// Values from `drop_later`, oldest first. None until `keep_garbage`.
    garbage: RefCell<Option<VecDeque<Box<dyn Any>>>>,
}

thread_local! {
    static LOCAL: LocalState = LocalState {
        garbage: RefCell::new(None),
    };
}

/// The most values that `drop_garbage` keeps while a message waits. More
/// are dropped at once, so a stream of messages with no gap between them
/// does not keep old programs.
const GARBAGE_LIMIT: usize = 16;

/// Makes `drop_later` on this thread keep its values until `drop_garbage`.
/// The dispatch loop calls it once, before its first message.
pub fn keep_garbage() {
    LOCAL.with(|l| {
        l.garbage.borrow_mut().get_or_insert_with(VecDeque::new);
    });
}

/// Drops `value` in a later `drop_garbage` on this thread, or now when this
/// thread did not call `keep_garbage`. No Go counterpart: Go's garbage
/// collector frees old data in the background, never in a request.
pub fn drop_later(value: Box<dyn Any>) {
    let value = LOCAL.with(|l| match l.garbage.borrow_mut().as_mut() {
        Some(garbage) => {
            garbage.push_back(value);
            None
        }
        None => Some(value),
    });
    drop(value);
}

/// The number of values that wait for `drop_garbage` on this thread (for
/// tests).
pub fn garbage_len() -> usize {
    LOCAL.with(|l| l.garbage.borrow().as_ref().map_or(0, VecDeque::len))
}

/// Drops the values of `drop_later`, oldest first, until none is left or
/// `busy()` is true (a message waits). While more than `GARBAGE_LIMIT`
/// values wait, it drops them even when busy.
pub fn drop_garbage(busy: impl Fn() -> bool) {
    loop {
        // The borrow ends before the drop: a drop can call `drop_later`.
        let value = LOCAL.with(|l| {
            let mut garbage = l.garbage.borrow_mut();
            let garbage = garbage.as_mut()?;
            if garbage.is_empty() || (garbage.len() <= GARBAGE_LIMIT && busy()) {
                return None;
            }
            garbage.pop_front()
        });
        let Some(value) = value else {
            return;
        };
        drop(value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A value waits for `drop_garbage` on a thread that keeps its garbage, and
    // a busy `drop_garbage` leaves it, up to `GARBAGE_LIMIT` values.
    #[test]
    fn dropped_values_wait_for_drop_garbage() {
        std::thread::spawn(|| {
            drop_later(Box::new(1));
            assert_eq!(garbage_len(), 0, "this thread keeps no garbage yet");
            keep_garbage();
            for value in 0..=GARBAGE_LIMIT {
                drop_later(Box::new(value));
            }
            assert_eq!(garbage_len(), GARBAGE_LIMIT + 1);
            drop_garbage(|| true);
            assert_eq!(garbage_len(), GARBAGE_LIMIT, "over the limit while busy");
            drop_garbage(|| false);
            assert_eq!(garbage_len(), 0);
        })
        .join()
        .expect("drop_later test thread");
    }
}
