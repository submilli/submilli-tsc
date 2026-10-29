//! The jemalloc layout (`src/jemalloc_layout.rs`).
//!
//! `layout_from_inside` runs again in a process with the jemalloc settings
//! of the bins and jemalloc as its allocator, calls `jemalloc_layout` and
//! checks what that process can see: 4 arenas, the holder thread, and
//! arena grows at 2 MiB boundaries in every arena.
//!
//! `layout_stops_at_4_arenas` does the same without `narenas:4` (4 arenas
//! per CPU): the layout makes no arena after the fourth.
//!
//! `claims_move_off_held_arenas` and `claims_keep_own_arenas`: the arena
//! claims of a checker pool (`ArenaClaims`) with `narenas:4` and without
//! it.
//!
//! `tsgo_exits_with_the_holder` (tsgo exits with the holder thread in each
//! mode) went with the bins (DEL-004).
#![cfg(all(target_os = "linux", feature = "jemalloc"))]

use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Barrier, mpsc};
use std::time::{Duration, Instant};

use tikv_jemalloc_ctl::{Access, AsName};
use ts_goport::jemalloc_layout::{ArenaClaims, HOLDER_NAME, jemalloc_layout};

#[global_allocator]
static GLOBAL: tikv_jemallocator::Jemalloc = tikv_jemallocator::Jemalloc;

/// Set in the process that `inner` starts.
const INNER: &str = "JEMALLOC_LAYOUT_TEST_INNER";

const MIB: usize = 1 << 20;

/// The size and number of the blocks that `layout_from_inside` makes in
/// each arena.
const BLOCK: usize = 5 * MIB / 2;
const BLOCKS: usize = 8;

/// The longest time the holder thread may take to start.
const RUN_LIMIT: Duration = Duration::from_mins(1);

/// The `JEMALLOC_CONF` that the bins set (`bin/tsgo.rs` until DEL-004 kept
/// one binary). No retained binary sets it: `submilli-tsc` applies no
/// tunables (D-040), so the layout tests pin the configuration the layout
/// was made for; DEL-005 deletes the layout.
const BINS_JEMALLOC_CONF: &str = "narenas:4,thp:always,metadata_thp:disabled,cache_oblivious:false";

#[test]
fn layout_from_inside() {
    if !inner("layout_from_inside", bins_jemalloc_conf()) {
        return;
    }
    if ts_goport::gostd::stack::memory_limit().is_some() {
        eprintln!("skipped: the layout does nothing under a memory limit");
        return;
    }
    let arenas = Access::<u32>::read(b"opt.narenas\0".name()).unwrap();
    assert_eq!(arenas, 4, "narenas of the bins' jemalloc settings");
    jemalloc_layout();
    // The holder names itself when it first runs, which can take a while
    // under load. It ends at once when it cannot bind the last arena, so it
    // must still be there a little later.
    let start = Instant::now();
    while !has_thread(Path::new("/proc/self"), HOLDER_NAME) {
        assert!(
            start.elapsed() < RUN_LIMIT,
            "no {HOLDER_NAME} thread in {RUN_LIMIT:?}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    std::thread::sleep(Duration::from_millis(50));
    assert!(
        has_thread(Path::new("/proc/self"), HOLDER_NAME),
        "the {HOLDER_NAME} thread ended"
    );
    // A block of 8 MiB or more goes to jemalloc's huge arena, which maps
    // its first 16 MiB as one piece. When that is not at a 2 MiB boundary,
    // this kernel does not align anonymous mappings (before Linux 6.7, THP
    // not built in, or THP off for this process).
    let probe = Vec::<u8>::with_capacity(16 * MIB);
    if !on_2mib(probe.as_ptr()) {
        eprintln!("skipped the grow check: this kernel does not align a 16 MiB mapping");
        return;
    }
    // In each arena, blocks of 2.5 MiB fill its 8 MiB grow and then make it
    // grow by 10 and 12 MiB. A block that does not follow the one before it
    // starts a new grow, and must be at a 2 MiB boundary. Without the
    // layout, the arena grows by 2.5, 3 and 3.5 MiB here, at unaligned
    // addresses. Block 0 can follow small blocks of another thread.
    let own = Access::<u32>::read(b"thread.arena\0".name()).unwrap();
    // Made here, so that no other allocation goes into the arena under test.
    let mut blocks: Vec<Vec<u8>> = Vec::with_capacity(BLOCKS * arenas as usize);
    for arena in 0..arenas {
        b"thread.arena\0".name().write(arena).unwrap();
        let mut grows = 0;
        for n in 0..BLOCKS {
            let block = Vec::<u8>::with_capacity(BLOCK);
            let follows = blocks
                .last()
                .is_some_and(|last| last.as_ptr().wrapping_add(BLOCK) == block.as_ptr());
            if n > 0 && !follows {
                grows += 1;
                assert!(on_2mib(block.as_ptr()), "arena {arena}, block {n}");
            }
            blocks.push(block);
        }
        assert!(grows >= 2, "arena {arena}: {grows} grows");
    }
    b"thread.arena\0".name().write(own).unwrap();
}

#[test]
fn layout_stops_at_4_arenas() {
    if !inner("layout_stops_at_4_arenas", &conf_without_narenas()) {
        return;
    }
    if ts_goport::gostd::stack::memory_limit().is_some() {
        eprintln!("skipped: the layout does nothing under a memory limit");
        return;
    }
    let arenas = Access::<u32>::read(b"opt.narenas\0".name()).unwrap();
    if arenas <= 4 {
        eprintln!("skipped: jemalloc has {arenas} arenas here");
        return;
    }
    // This process has at most 2 threads (libtest's), so only the layout
    // can make arenas 2 to 4.
    jemalloc_layout();
    assert!(arena_made(3), "arena 3");
    assert!(!arena_made(4), "the layout made arena 4 of {arenas}");
}

#[test]
fn claims_move_off_held_arenas() {
    if !inner("claims_move_off_held_arenas", bins_jemalloc_conf()) {
        return;
    }
    // The first thread in arena 2 keeps it, though arenas 0 and 1 have no
    // claim. The others move off a claimed arena to the lowest arena with
    // none, so the arena they leave keeps the thread that claimed it: arena
    // 2 keeps the first, arena 0 the second. The fifth finds all 4 claimed
    // and keeps its arena.
    let arenas = claim_on_threads(&[Some(2), Some(2), Some(0), Some(0), Some(0)]);
    let after: Vec<u32> = arenas.iter().map(|&(_, after)| after).collect();
    assert_eq!(after, [2, 0, 1, 3, 0], "{arenas:?}");
}

#[test]
fn claims_keep_own_arenas() {
    if !inner("claims_keep_own_arenas", &conf_without_narenas()) {
        return;
    }
    let arenas = Access::<u32>::read(b"opt.narenas\0".name()).unwrap();
    if arenas <= 4 {
        eprintln!("skipped: jemalloc has {arenas} arenas here");
        return;
    }
    // Each new thread gets an arena with no thread (4 per CPU): no claim
    // moves one.
    let threads = claim_on_threads(&[None; 4]);
    let mut after: Vec<u32> = threads.iter().map(|&(_, after)| after).collect();
    assert!(
        threads.iter().all(|(before, after)| before == after),
        "{threads:?}"
    );
    after.sort_unstable();
    after.dedup();
    assert_eq!(after.len(), 4, "{threads:?}");
    // Arena 64 and later have no claim.
    if arenas > 64 {
        let threads = claim_on_threads(&[Some(64), Some(64)]);
        assert_eq!(threads, [(64, 64), (64, 64)]);
    }
}

/// True in the process that `name` (this test) starts again, with
/// `_RJEM_MALLOC_CONF` `conf` and jemalloc as its allocator. In the test
/// process it starts that process, checks that it passes and returns false.
fn inner(name: &str, conf: &str) -> bool {
    if std::env::var_os(INNER).is_some() {
        return true;
    }
    let status = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture"])
        .args(["--test-threads", "1"])
        .env(INNER, "1")
        .env("_RJEM_MALLOC_CONF", conf)
        .env_remove("GOPORT_JEMALLOC_LAYOUT")
        .status()
        .unwrap();
    assert!(status.success(), "{status}");
    false
}

/// True when jemalloc has made arena `arena`.
fn arena_made(arena: u32) -> bool {
    // `arena.<i>.initialized` reads what the last epoch saw.
    tikv_jemalloc_ctl::epoch::advance().unwrap();
    let name = format!("arena.{arena}.initialized\0");
    Access::<bool>::read(name.as_bytes().name()).unwrap()
}

/// Starts one thread for each of `starts`, one after the other, which
/// moves to that arena (None: jemalloc's choice) and claims an arena of one
/// `ArenaClaims`. Returns each thread's arena before its claim, and after
/// every thread has claimed, while all of them still run.
fn claim_on_threads(starts: &[Option<u32>]) -> Vec<(u32, u32)> {
    let claims = Arc::new(ArenaClaims::default());
    let claimed = Arc::new(Barrier::new(starts.len() + 1));
    let (sender, receiver) = mpsc::channel();
    let threads: Vec<_> = starts
        .iter()
        .map(|&start| {
            let (claims, claimed, sender) = (claims.clone(), claimed.clone(), sender.clone());
            let thread = std::thread::spawn(move || {
                let arena = || Access::<u32>::read(b"thread.arena\0".name()).unwrap();
                if let Some(start) = start {
                    b"thread.arena\0".name().write(start).unwrap();
                }
                let before = arena();
                claims.claim();
                sender.send(()).unwrap();
                claimed.wait();
                (before, arena())
            });
            receiver.recv().unwrap();
            thread
        })
        .collect();
    claimed.wait();
    threads.into_iter().map(|t| t.join().unwrap()).collect()
}

/// `BINS_JEMALLOC_CONF` without `narenas:4`: jemalloc then has 4 arenas per
/// CPU.
fn conf_without_narenas() -> String {
    let conf: Vec<&str> = bins_jemalloc_conf()
        .split(',')
        .filter(|option| !option.starts_with("narenas:"))
        .collect();
    conf.join(",")
}

/// The `JEMALLOC_CONF` of the bins.
fn bins_jemalloc_conf() -> &'static str {
    BINS_JEMALLOC_CONF
}

/// True when `ptr` is at a 2 MiB boundary.
fn on_2mib(ptr: *const u8) -> bool {
    (ptr as usize).is_multiple_of(2 * MIB)
}

/// True when the process at `proc_dir` (/proc/<pid>) has a thread whose
/// name starts with `name`.
fn has_thread(proc_dir: &Path, name: &str) -> bool {
    let Ok(tasks) = std::fs::read_dir(proc_dir.join("task")) else {
        return false;
    };
    tasks
        .filter_map(|task| std::fs::read_to_string(task.ok()?.path().join("comm")).ok())
        .any(|comm| comm.starts_with(name))
}
