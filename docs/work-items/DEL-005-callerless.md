# DEL-005 — callerless items left in retained code

Items of retained modules that only DEL-005's deleted code used, or that now
have no path that reaches them, and that stay (D-033, D-042). Found by a token
scan over every `*.rs` file of `crates` and `tools` (2026-10-29: a name defined
in the candidate whose count fell from `e18c88ab`, read by hand when it fell
to three or fewer) and by reading the cut points. ARC-007 deletes the unused
ones when its crate split makes them `pub(crate)`; DEL-006 owns the thread
machinery.

- `binder/binder_p1.rs` `BoundNodes::Parts`, its arms in `BoundFile::install`
  and `BoundFile::remap`, and `ast/store.rs` `bind_store_records` with its
  test: the install of a compact bind. Only the lib bind snapshot made a
  compact bind. `BoundNodes::compact` and `NodeBindParts` stay: the binder
  tests compare binds in that form.
- `core.rs` `SymbolArena::push_table_from_entries`: the bind snapshot load
  pushed its tables with it; now only the table filter test calls it.
- `ast/file_version.rs` `set_editor_process`: its only caller is the
  `multiprog` test driver (`--free-file-versions`), as `set_watch_process`
  has none (DEL-004-callerless). Without them `free_file_versions` and owned
  nodes are off, so the freeable file version machinery runs only in that
  driver; ARC-003 owns it.
- `checker/printer_impl.rs` `PrintScope`: its `Option` is always `Some` now
  that print scopes cannot be turned off.
- `frontend/compiler/files_parser.rs`: the test-only knobs of the parse
  workers (`set_load_prep`, `set_load_names`, `set_load_commit`,
  `set_job_map`, `set_move_up`) and the `LOAD_*` thread-locals they set
  stay for the loader tests that compare both settings; the defaults are on.
- `frontend/vfs/cachedvfs.rs` `CachedFs::cached_file_exists`: callerless at
  the base already (the language server's resolve ahead read it).
- `program.rs` `ThreadBudget::{one_program, install, glibc_tunables}`:
  callerless since DEL-004; DEL-005 removed their jemalloc branches only.
- PERF notes that name jemalloc size classes or PGO inlining
  (`ast/synthetic.rs`, `ast/store.rs`, `core.rs`, `checker/mapper.rs`,
  `checker/types.rs`, `leak_arena.rs`, the `SIZE (inlineout1)` notes): they
  explain why a constant or an `#[inline(never)]` was chosen and stay as
  history; CLN-001 owns the notes.
