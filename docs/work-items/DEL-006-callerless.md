# DEL-006 — callerless items left in retained code

Items of retained modules that only DEL-006's deleted code used, or that
now serve the tests only, and that stay (D-043). Found by a token scan over
every `*.rs` file of `crates` and `tools` (2026-10-29: a name defined in the
candidate whose count fell from `6c1815f3` to three or fewer, read by hand)
and by reading the cut points.

- `ast/store.rs` detached stores (`DetachedStore`, `new_detached_file_store`,
  `take_detached_file_store`, `adopt_detached_store`, `is_detached_id`,
  `DETACHED_STORE_BASE`, `DETACHED_STORE_LIMIT`) and `frontend/parser/parser_p1.rs`
  `parse_source_file_detached`, `parse_source_file_detached_reading`,
  `adopt_detached_parse` and `DetachedParse`: the parse of a parse worker
  into a store with a provisional id, adopted by the loader. Only their
  tests (`ast/store.rs`, `ast/clone.rs`) call them now. They are part of the
  node store's id scheme, which ARC-003 replaces with per-program arenas;
  ARC-003 deletes them.
- `core.rs` `SymbolArena::prepare_file_arena` and
  `append_prepared_file_arena`: the two halves of
  `append_file_arena`, which a bind thread and the loading thread ran apart.
  `append_file_arena` still runs both, in one place; ARC-007 or CLN-003 may
  fold them.
- `ast/utilities_p1.rs` `next_ids`, `next_symbol_block_id`;
  `ast/synthetic.rs` `free_synthetic_nodes`, `synthetic_slot_count`,
  `synthetic_live_slot_count`: tests read or reset this thread's state with
  them. They stay as test support until ARC-004 makes the state
  checker-owned.
- `gopanic.rs` `go_repanic`, `go_recover`, `in_go_recover`,
  `go_after_recover`: Go panic emulation with no caller left (the work
  group tasks were the last callers of `go_repanic` and `in_go_recover`);
  SAF-002 owns them (R-17).
- `frontend/compiler/files_parser.rs` `TaskDataByPath` stays a hashbrown map
  with `FxBuildHasher`, which the parse workers' path hashes needed; a plain
  `FxHashMap` would do (ARC-007).
- `ast/file_version.rs` `PUBLISHED_PATHS` keeps its `Arc`, which shared the
  set with the parse workers (ARC-003).
- The thread-safe types of program state that one thread now reads:
  `ProgramState` and `VersionTables` behind `Mutex`/`Arc`/`OnceLock`, the
  `LINEAGE` mutex, the `Arc`s of `GoSharedState`, `ResolvedModule` maps and
  include processor flags (`diagnostics_read: Arc<AtomicBool>`), the
  `Send + Sync` file versions. ARC-002 and ARC-003 make them owned by the
  program.
- `options.rs` `CompilerOptions::{single_threaded, checkers}` and their
  tsconfig entries: parsed, with no effect (D-043); DEL-011 deletes them with
  the options of removed features (R-14).
- `gostd/rlimit.rs`: Go's open-file limit, not threading; callerless since
  DEL-004 (ARC-008).
- `frontend/bundled/{embed,noembed}.rs` `is_bundled` (Go `IsBundled`): its
  last caller was in the parse prefetch (ARC-007).
- `frontend/compiler/program_lookup.rs` `SymlinkCacheSeed` and
  `NewProgram::symlink_cache_seed`: the two steps of
  `build_symlink_cache`, split so that a worker could finish the cache; one
  caller runs both now (ARC-007).
- `ast/synthetic.rs` `open_synthetic_owner`: only tests call it;
  `open_synthetic_owner_once` (the checker and `ls_program`) calls it.
- `modulespecifiers/packagejson.rs`: the thread-safe copy of the frontend's
  package.json data that module specifier generation read on checker
  threads; one thread reads it now (ARC-003, ARC-007).
- `program.rs` `get_bind_and_check_diagnostics_with_checker`: its
  `include_deferred_globals` branch (Go's) has no `true` caller since its
  only one, `get_semantic_diagnostics_for_incremental`, went (DEL-004's
  callerless item, deleted here); the Go function keeps its parameter
  (ARC-007).
- `ast/utilities_p1.rs` `SymbolIdGenerator::next_id` keeps the base's
  unchecked additions of `at_last` (SAF-004).
- Comments that name the deleted machinery as history (PERF notes on
  checker threads in `core.rs` and `ast/store.rs`, the d.ts twin notes of
  `ast/synthetic.rs`, `PORTING.md` outside its "Threads" section): CLN-001
  and ARC-001 own the notes and `PORTING.md`.
