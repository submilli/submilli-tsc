//! The per-thread garbage queue. No Go source: this is the port's model for
//! the frees that Go's garbage collector does in the background (a released
//! program, the parse tasks of a load).
//!
//! On a thread whose dispatch loop called `keep_garbage`, the values of
//! `drop_later` wait until the loop calls `drop_garbage` after a message, so
//! the free is not in the answer time. On other threads `drop_later` drops
//! at once. `drop_after_pause` uses this queue only for the first release
//! after a client pause (`note_message_gap`), and only when the client has
//! not sent its next edit yet (`set_stream_check`). It drops at once
//! otherwise, so only the releases of one message wait.
//!
//! PORT: the dispatch-thread model of Go goroutines and `time.AfterFunc`
//! callbacks (`go`, `post_later`, `go_idle`, `after_func`, `run_pending`
//! and their timer thread) went with the threads (DEL-006).

use crate::prelude::*;

use std::any::Any;
use std::cell::Cell;
use std::collections::VecDeque;
use std::time::Duration;

/// The garbage queue of one thread.
struct LocalState {
    /// Values from `drop_later`, oldest first. None until `keep_garbage`.
    garbage: RefCell<Option<VecDeque<Box<dyn Any>>>>,
    /// What `drop_after_pause` does (`note_message_gap`).
    pause: Cell<Pause>,
    /// Whether the client sent more than its burst (`set_stream_check`).
    stream: RefCell<Option<Box<dyn Fn() -> bool>>>,
}

/// The state of `drop_after_pause` on one thread.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pause {
    /// It drops at once.
    None,
    /// The client paused before the current burst of messages, and nothing
    /// was released since. The next release decides.
    Paused,
    /// The release after the pause waits for `drop_garbage`, and so do the
    /// other values of its message, until `drop_garbage` starts.
    Kept,
}

thread_local! {
    static LOCAL: LocalState = LocalState {
        garbage: RefCell::new(None),
        pause: Cell::new(Pause::None),
        stream: RefCell::new(None),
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

/// A gap between two messages that is this long or longer starts a new
/// burst of messages. Shorter gaps are one burst (a client that sends a
/// didChange and its requests together).
const BURST_GAP: Duration = Duration::from_millis(1);

/// A gap before a burst that is this long or longer is a client pause
/// (`drop_after_pause`). It is longer than every gap of a client that sends
/// its messages with no pause (0.6 to 9 ms in ls_edit_bench) and shorter
/// than the gaps of a person who types.
const CLIENT_PAUSE: Duration = Duration::from_millis(20);

/// The dispatch loop calls it when it takes a message: `gap` is the time
/// since it finished the last message. A gap of `BURST_GAP` or more starts
/// a new burst. The burst is paused when the gap is `CLIENT_PAUSE` or more
/// and nothing waits for `drop_garbage` (no release that `drop_after_pause`
/// kept still waits).
pub fn note_message_gap(gap: Duration) {
    if gap >= BURST_GAP {
        LOCAL.with(|l| {
            let idle = l.garbage.borrow().as_ref().is_none_or(VecDeque::is_empty);
            l.pause.set(if gap >= CLIENT_PAUSE && idle {
                Pause::Paused
            } else {
                Pause::None
            });
        });
    }
}

/// Installs the function that tells whether the client already sent more
/// than the requests of the current burst: a notification (its next edit)
/// waits for the dispatch loop. `drop_after_pause` then drops at once. The
/// dispatch loop calls it once.
pub fn set_stream_check(f: Box<dyn Fn() -> bool>) {
    LOCAL.with(|l| *l.stream.borrow_mut() = Some(f));
}

/// Drops `value` now, except for the first release after a client pause
/// (`note_message_gap`) when the client has not sent its next edit yet
/// (`set_stream_check`): then `value` and the other values of that message
/// wait for `drop_garbage` (`drop_later`). So only the releases of one
/// message wait. An API connection of the LSP server reads its messages
/// from its inbox and runs the dispatch loop, and with it `drop_garbage`,
/// only when the inbox is empty (lsp/server.rs `ApiConnProtocol`). Its
/// messages do not call `note_message_gap`, and the stream check sees only
/// LSP notifications. So when the pause state lets an API message keep its
/// release, the releases of the rest of a pipelined API burst wait too,
/// until the inbox is empty. No Go counterpart: Go's garbage collector
/// frees old data in the background.
// PERF (freecheck1): use it for a large free on the answer path that the
// next check would otherwise reuse (the checkers of a released program).
// In a stream of messages, a free now is cheap (hot memory) and the next
// check reuses its memory from the thread cache; a free after the answer
// made those runs slower (+1% to +6%) and kept more memory. After a pause,
// the free is cold (hono 6.5 ms, 12.7% of the edit) and the client waits
// for it, so it goes after the answers of the burst (also after a
// codeAction that comes with the diagnostics). When the client already
// sent its next edit (pipelined, or typing faster than the server), the
// values would wait until the stream ends (freecheck2: hono HWM x2.3 when
// every release of a stream after a pause waited), so they drop now. A
// check for any waiting request, not only a notification, also dropped
// them in the errfix rounds (hono errfix-paced 0.946 instead of 0.902).
pub fn drop_after_pause(value: Box<dyn Any>) {
    // The thread may be ending, after its queue (a checker that another
    // thread-local holds): then `value` drops now.
    let keep = LOCAL
        .try_with(|l| match l.pause.get() {
            Pause::None => false,
            Pause::Kept => true,
            Pause::Paused => {
                let keep = !l.stream.borrow().as_ref().is_some_and(|stream| stream());
                l.pause.set(if keep { Pause::Kept } else { Pause::None });
                keep
            }
        })
        .unwrap_or(false);
    if keep {
        drop_later(value);
    } else {
        drop(value);
    }
}

/// The number of values that wait for `drop_garbage` on this thread (for
/// tests).
pub fn garbage_len() -> usize {
    LOCAL.with(|l| l.garbage.borrow().as_ref().map_or(0, VecDeque::len))
}

/// Drops the values of `drop_later`, oldest first, until none is left or
/// `busy()` is true (a message waits). While more than `GARBAGE_LIMIT`
/// values wait, it drops them even when busy. It ends the message of a
/// release that `drop_after_pause` kept: later releases drop at once.
pub fn drop_garbage(busy: impl Fn() -> bool) {
    LOCAL.with(|l| {
        if l.pause.get() == Pause::Kept {
            l.pause.set(Pause::None);
        }
    });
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

    // Only the first release after a client pause waits for
    // `drop_garbage`, with the other values of its message, and only when the
    // client has not sent its next edit and no kept release waits.
    #[test]
    fn drop_after_pause_keeps_one_release_after_a_client_pause() {
        std::thread::spawn(|| {
            keep_garbage();
            let stream = Rc::new(Cell::new(false));
            {
                let stream = stream.clone();
                set_stream_check(Box::new(move || stream.get()));
            }
            // A release of two values. Returns how many wait.
            let release = || {
                let values = [Rc::new(()), Rc::new(())];
                for value in &values {
                    drop_after_pause(Box::new(value.clone()));
                }
                values.iter().filter(|v| Rc::strong_count(v) == 2).count()
            };
            // One message after `gap_ms` with a release, as the dispatch
            // loop runs it.
            let message = |gap_ms: u64| {
                drop_garbage(|| stream.get());
                note_message_gap(Duration::from_millis(gap_ms));
                release()
            };
            assert_eq!(message(0), 0, "no pause before the first message");
            assert_eq!(message(20), 2, "the first release after a pause of 20 ms");
            assert_eq!(message(0), 0, "the next release of the burst");
            assert_eq!(garbage_len(), 0, "drop_garbage after the answer");
            assert_eq!(message(5), 0, "a new burst with no pause");

            stream.set(true);
            assert_eq!(message(500), 0, "the next edit waits at the release");
            stream.set(false);

            // A message came while the kept release was freed.
            assert_eq!(message(500), 2);
            drop_garbage(|| true);
            note_message_gap(Duration::from_millis(500));
            assert_eq!(release(), 0, "a kept release waits");

            // A message with no release after the pause.
            drop_garbage(|| false);
            note_message_gap(Duration::from_millis(500));
            assert_eq!(message(0), 2, "the first release of the burst");
            drop_garbage(|| false);
            assert_eq!(garbage_len(), 0);
        })
        .join()
        .expect("drop_after_pause test thread");
    }
}
