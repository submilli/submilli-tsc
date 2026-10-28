# ts-rust → Submilli checker: removal / refactor map

Repo: `~/git/ts-rust` at HEAD `620020295` (fork of pingdotgg/ts-rust). The code is a line-by-line port of microsoft/TypeScript `tsc/` (Go), pinned to `3e9236361fa9` (2026-10-19, TypeScript 7.1.0-beta).
All counts are from read-only `wc`/`grep` passes. "Non-test" means the code outside `#[cfg(test)] mod … {}` blocks and outside comment lines, and is approximate (brace heuristic). Paths are relative to `crates/ts_goport/src/` unless they say otherwise.

---

## 0. Headline numbers

| Item | Value |
|---|---|
| Workspace Rust lines | **876,063** (src 739,024; tests 133,241; tools 2,914; ts_wasm 717; parts 132; examples 35) |
| `crates/ts_goport/src` | 739,024 lines (≈702.7k non-test, ≈35.8k in-file test modules), 33 top-level dirs plus 29 root files |
| Generated Rust in src | **≈93.0k lines** (12.6%), plus 3.9 MB of binary blobs and 5.1 MB of lib `.d.ts`/locale data |
| Subsystems that can be deleted outright (LSP/LS/API, Effect, JS emit, CLI/build/watch/incremental, port-only perf, Go-runtime emulation) | **≈395k src lines (≈53%)** and ≈110k of the 133k test lines |
| Core that must be kept and refactored (AST, scanner/parser, binder, checker, program, config, module resolution, diagnostics) | **≈300–320k lines**, almost all still Go-shaped |
| `// Go: file.go:LINE fn` markers | 19,508 non-test (19,882 in total); `// PORT` notes 6,897 |
| Panic surface (non-test) | `panic!` 641, `unreachable!` 50, `.unwrap()` 309, `.expect(` 775, `go_assert!` 118, `assert*!` 450, `debug_assert*!` 341, `go_panic*` 216, `go_nil_dereference*` 341, `borrow_mut()` 1,532, `.lock().unwrap/expect` 247 |
| Threads | every worker thread is started with a **1 GiB** stack (`gostd/stack.rs`, 30 `stack_size` sites); 36 `GoThread::new` sites |
| Mutable global state | ≈302 `static` Atomic/Mutex/OnceLock items, ≈139 thread-local cells (88 `thread_local!` blocks) |
| `unsafe` | 0 in ts_goport (workspace `unsafe_code = "forbid"`); ts_wasm has 18 mentions (only for the FFI ABI) |

---

## 1. Layout

### 1.1 Workspace (`Cargo.toml`)
Members: `crates/ts_goport`, `crates/ts_goport/parts/{goport_core,goport_lsproto,goport_util}`, `crates/ts_wasm`, `tools/ts_ast_codegen`, `tools/ts_diagnostics_codegen`. Edition 2024. There are 97 packages in `Cargo.lock`.

The three `parts/` crates have no files of their own. Each one points its `[lib] path` back into `crates/ts_goport/src` (`goport_core_root.rs`, `goport_util_root.rs`, `goport_lsproto_root.rs`). `ts_goport` (`lib.rs`) re-exports them at their old paths and holds only `api, cmd, format, ls, lsp, project` and `effect::ls`.
- `goport_util`: gostd, tspath, vfs, json, fswatch, jsonrpc, diag, locale, astdata, diagnostics, jsnum, gopanic (as `core`), gostring (as `scanner_util`), and the util part of `frontend`.
- `goport_lsproto`: `lsp/lsproto` (≈51.5k lines, of which 47.5k are generated).
- `goport_core`: everything below the language service. That includes the checker, binder, parser, emitter, transformers, `execute` (tsc/build/watch/incremental) and **`effect`**.

### 1.2 `crates/ts_goport/src` per directory (sorted)

| Dir | Lines | Files | What |
|---|---:|---:|---|
| checker/ | 125,685 | 80 | checker_p01..p35, relater_p1..5, inference_p1..2, flow_p1..3, **flow_skip** 2,514, grammarchecks 4,112, jsx 2,635, **nodebuilder*** 9,011, node_copy 1,516, symbol_accessibility 1,475, pseudo_type_node_builder 1,053, printer_impl 798, **emit_resolver** 2,571, services 1,753, exports 605, **lazy_members** 1,333, flat_map 346, types 3,055, mapper 610 |
| frontend/ | 81,462 | 90 | compiler 19,290 (files_parser 6,029, file_loader 5,320, **resolve_ahead** 1,589, project_references 1,009, verify 1,193); parser 17,443 (jsdoc 2,339, reparser 1,320, **lib_parse_snapshot** 2,004); scanner 6,341 (regexp 1,807); tsoptions 11,739; module 7,889; tspath 3,530; vfs 4,489; json 2,876+1,761; packagejson 1,391; semver 934; outputpaths 626 |
| ls/ | 66,925 | 73 | language service (completions, references, hover, codeactions, autoimport 9,184 …) |
| effect/ | 66,163 | 296 | Effect-TS diagnostics: rules 21,536, typeparser 22,923, ls 15,532, layergraph … |
| lsp/ | 59,120 | 27 | server.rs 5,755; lsproto 51,517 (lsp_generated 47,472) |
| ast/ | 48,690 | 19 | **store.rs 10,064 (global node registry)**, node.rs 7,304, synthetic.rs 4,031, update 3,106, fields 3,028, visitor 2,490, clone 2,413, factory 2,112+1,081, file_version 1,542 |
| (root files) | 40,948 | 29 | program.rs 7,593, locale.rs 7,066, core.rs 4,976, scanner_util.rs 4,677, diag.rs 2,789 (gen), spanmap 1,998, tracing 1,573, jsnum 1,255, flags 1,150, gostring 1,026, pprof 949, options 863, gopanic 851, thp_guard 775, options_json 707, transpile 635, diagnostics_loc 481, fast_mode 376, evaluator 291, jemalloc_layout 256, leak_arena 175 |
| transformers/ | 27,704 | 47 | JS emit transforms (es*, module, ts, jsx, decorators) |
| execute/ | 27,190 | 38 | tsc 5,329, build 8,181, incremental 10,214, watchmanager 1,146, watcher 1,398, execute_tsc 913 |
| api/ | 25,529 | 19 | native API server (session_p1/p2, proto, encoder 6,107) |
| gostd/ | 24,165 | 21 | Go stdlib emulation: unicode_tables 8,529 (gen), regexp 3,989, collate 2,384, slices 1,742, norm 1,205, context 1,070, url 906, local 817, errors 473, netip 450, timer 385, strconv 379, errgroup 322, backtrace 322, runtime 329, debug 166, stack 87 |
| project/ | 23,827 | 44 | LSP project service, ATA, snapshots |
| diagnostics/ | 22,014 | 3 | catalog.rs 20,068 (gen), effect_catalog 1,244 (gen), mod.rs 702 |
| printer/ | 17,416 | 17 | printer_p1..p5, factory 2,059, emit_context 1,991, utilities, writers |
| fswatch/ | 8,682 | 18 | inotify/fanotify/kqueue/FSEvents/Windows watchers |
| binder/ | 8,122 | 6 | binder_p1..p3 6,243, **lib_snapshot 1,436**, reference_resolver 431 |
| format/ | 8,110 | 16 | formatter (LS) |
| contentmapper/ | 7,775 | 6 | tsgo#4712 external content mappers (spawned processes) |
| astdata/ | 7,566 | 6 | ast_generated 4,268 + syntax_kind 1,660 (gen), flow 605, text 401 |
| declarations/ | 6,473 | 9 | .d.ts emit transform |
| modulespecifiers/ | 5,853 | 12 | import specifier generation |
| ipc/ | 5,640 | 9 | pipes and async connections (API) |
| program/ | 5,144 | 2 | go_frontend 3,068, ls_program 2,076 |
| bin/ | 3,855 | 9 | tsgo, goport, goport_emit, goport_build, goport_watch, goport_multiprog, goport_live_programs, goport_typesyms, astdump |
| emitter/ | 3,165 | 4 | program_emit 1,582, emitter 1,304 |
| core/ | 3,114 | 1 | lib_names.rs (gen: 8,731 interned lib names) |
| sourcemap/ | 2,444 | 7 | |
| pseudochecker/ | 1,717 | 3 | declaration-emit "pseudo types" |
| cmd/ | 1,381 | 7 | tsc main / lsp / api entry |
| astnav/ | 1,098 | 2 | token navigation (LS; 1 checker use in services.rs:951) |
| jsonrpc/ 770, baseline/ 709 (.types/.symbols writer), scanner_util/ 568 | | | |

### 1.3 Other trees
- `crates/ts_goport/tests` (133,241 lines, 658 files): `go_baselines/` (121,119 lines: project_lsp 42,730; tsctests 21,786; units_platform 14,980; units_emit 14,410; support 11,735; compiler_runner 6,901; tsoptions 5,756; astnav_api 2,786), 20 `tests/*.rs` integration targets, `effect_cases/` 4.9 MB, `effect_fixtures/`, `fixtures/` (8 dirs).
- `crates/ts_goport/examples/buildinfo_roundtrip.rs` (35 lines).
- `crates/ts_goport/libs/`: 117 `lib.*.d.ts` (4.0 MB), embedded with `include_str!`.
- `crates/ts_goport/data/`: `loc/` 13 locales × `.json.gz` (1.1 MB), `effect/effectDiagnosticMessages.json` (36 KB).
- `crates/ts_goport/scripts/`: build-release.sh 966, build-pgo.sh 330, build-bolt.sh 255, memfast.c/.sh, lsp-train.py, gen-lib-names.py, gen-js-case-tables.py, copy-libs.sh.
- `crates/ts_wasm` (717 lines): a cdylib for wasm32-wasip1. It runs one request per instance "because the port keeps one program per process".
- `tools/ts_ast_codegen` (2,162 lines; `spec/ast.json` from typescript-go `_scripts/ast.json` with hand edits) generates `astdata/ast_generated.rs` and `astdata/syntax_kind.rs`.
- `tools/ts_diagnostics_codegen` (752 lines) reads Go `internal/diagnostics/diagnostics_generated.go` and generates `diagnostics/catalog.rs` and `diag.rs`. `spec/removed.txt` lists the messages that Go removed but Rust still uses.

### 1.4 Generated files

| File | Lines | Generator |
|---|---:|---|
| diagnostics/catalog.rs | 20,068 | tools/ts_diagnostics_codegen (2,229 messages) |
| diag.rs | 2,789 | same (`--names-output`, 2,230 `pub static` Go names) |
| lsp/lsproto/lsp_generated/*.rs (11 files) | 47,472 | `lsp/lsproto/_generate/generate.mts` from LSP `metaModel.json` |
| gostd/unicode_tables.rs, strconv_isprint.rs | 8,529 + 142 | `scripts/goport/gen/unicode/gen…` |
| astdata/ast_generated.rs, syntax_kind.rs | 4,268 + 1,660 | tools/ts_ast_codegen |
| core/lib_names.rs | 3,114 | crates/ts_goport/scripts/gen-lib-names.py |
| ast/fields.rs | 3,028 | one-off script (not in repo), now edited by hand |
| diagnostics/effect_catalog.rs, effect/diag.rs | 1,244 + 160 | scripts/effect/gen-effect-messages.mjs |
| scanner_util/js_case_tables.rs | 444 | crates/ts_goport/scripts/gen-js-case-tables.py |
| api/stringer_generated.rs, project/project_stringer_generated.rs | 79 | Go `stringer` output, ported |
| checker/fnfields.rs | 365 | "Generated" (method wrappers for Go function-valued fields) |
| flags.rs | 1,150 | first copy from scripts/goport/genflags.py, now kept by hand |
| binder/lib_bind.bin (1.19 MB), frontend/parser/lib_parse.bin (1.44 MB) | binary | ignored tests, run by `scripts/goport/lib-blobs.sh write` (`.gitattributes` merge driver) |
| gostd/data/*.bin (1.3 MB) | binary | collate/norm tables from x/text |

---

## 2. Subsystems and how far each can be cut away

Method: line counts per path, and grep counts of references from the checker, binder, parser, scanner, ast and program. Every port file starts with `use crate::prelude::*`, and `prelude.rs` glob-exports `ast, binder, checker, core, printer, program, pseudochecker, scanner_util, …`. So `crate::x::` counts understate the coupling, and the real boundary appears only when a module is removed.

### 2.1 Summary table

| Subsystem | Paths (lines) | Coupling into checker/binder/parser | Verdict |
|---|---|---|---|
| **JS emit**: emitter, transformers, declaration emit, source maps, transpile | emitter 3,165; transformers 27,704; declarations 6,473; sourcemap 2,444; transpile.rs 635; frontend/outputpaths.rs 626; checker/emit_resolver_p1+p2 2,571; pseudochecker 1,717 + checker/pseudo_type_node_builder.rs 1,053 → **≈46.4k** | checker: EmitResolver 157 refs in 6 files. Outside the emit_resolver files there are only 14, all the `emit_resolver`/`emit_resolver_links` fields and mod lines in checker_p01.rs:849-913. transformers 2 refs in 1 checker file, 1 in binder. declarations/sourcemap/emitter: 0 from the checker. program.rs: emit 392 mentions (emit pool, `dts_twin` 24, `new_emit_host`, EmitResolver 28); frontend/compiler: emit 250 | **Delete outright.** Remove the emit pool, dts twin and emit-host code from program.rs, and the `emit_resolver` fields from Checker |
| **Printer** | printer/ 17,416 | The checker's `type_to_string` (187 calls), `symbol_to_string` (112), `signature_to_string` (6) and `type_predicate_to_string` (11) go through `checker/printer_impl.rs` → NodeBuilder → `printer::{Printer, EmitContext, EmitTextWriter, new_printer, get_single_line_string_writer}` | **Keep for now**: every diagnostic message with a type name needs it. name_generator, helpers, change_tracker_writer, semicolon_writer and syntheticfile (≈1.9k) can go now. Later, replace NodeBuilder + printer with a direct type formatter (§2.3) |
| **NodeBuilder** (type → AST) | nodebuilder.rs, impl_p1..p4, scopes, types (9,011) + node_copy 1,516 + symbol_accessibility 1,475 + symbol_tracker 174 + printer_impl 798 + nodebuilder_hover 1,040 → ≈14k | 605 NodeBuilder refs in 17 files, but only 6 outside the group (the `type_to_string_nodebuilder` field in checker_p01.rs:1249). 130 of the checker's 186 `borrow_mut()` are in this group. Uses modulespecifiers for `import("…")` names (nodebuilder_impl_p2.rs:496) | **Keep and refactor**, or replace with a Submilli type printer. hover (1,040) can be deleted |
| **LSP / LS / project / format** | ls 66,925; lsp 59,120; format 8,110; project 23,827; astnav 1,098; program/ls_program.rs 2,076; ast/file_version.rs 1,542 (freeable file versions); ast/source_file_ls.rs 223; frontend/core_ls_ext.rs 350; stringutil_ls 276; frontend/compiler/resolve_ahead.rs 1,589; checker/nodebuilder_hover.rs 1,040 | **0** refs to `crate::ls`, `lsp`, `project`, `format` or `api` from checker/binder/parser/ast/program. All of it is in the top crate `ts_goport` | **Delete outright** (drop the `ts_goport` top crate and keep `goport_core`/`goport_util`). Keep checker/services.rs (1,753) and exports.rs (605) as a trimmed host API |
| **API server / IPC** | api 25,529; ipc 5,640; jsonrpc 770; contentmapper 7,775 + spanmap.rs 1,998 | contentmapper: 21 refs in program.rs + frontend/compiler (content-mapper extensions) | **Delete outright**, including the content-mapper hooks in the loader |
| **Effect diagnostics** | effect/ 66,163 (rules 21,536, typeparser 22,923, ls 15,532, rest 6,172); diagnostics/effect_catalog.rs 1,244; data/effect; tests/effect_cases (4.9 MB) + effect_fixtures + tests/effect_cases.rs; scripts/effect (24 files, 7,907 lines); docs/effect-diagnostics.md | ≈25 files outside effect/: checker_p01.rs:1307-1313 (`effect_links`, `effect_relation_errors`), checker_p03.rs:270-292 (`after_check_source_file` hook), relater_p5.rs:1785 (captures RelationError), options.rs:210 (`CompilerOptions.effect`), tsoptions (decls, parsing_helpers, tsconfig_p2), program.rs:6043/6369, diagnostics/mod.rs, execute ×6, ls ×6, api ×1, lib.rs | **Delete outright.** Cut the 3 checker hooks and the option field |
| **tsc CLI, build mode (-b), incremental, watch** | execute 27,190 (tsc 5,329, build 8,181, incremental 10,214, watchmanager 1,146, watcher 1,398, execute_tsc 913); bin 3,855; cmd 1,381; fswatch 8,682; frontend/compiler/project_references.rs 1,009; tsoptions/show_config.rs 692; execute/tsc/help.rs 793 + init.rs 389; pprof.rs 949; tracing.rs 1,573 (`--generateTrace`) | program.rs:19 uses `execute::tsc::compile::CompileTimes`; ast/file_version.rs:1437,1476 and files_parser.rs:648,2246,5335 call `execute::build::build_task::drop_in_background`; emitter uses `incremental::BuildInfo`; `Checker::tracer` (checker_p01.rs:1305; 24 files use tracing) | **Delete outright.** Move `drop_in_background` and `CompileTimes` first (5 call sites). Keep one thin host entry point |
| **Project references** | frontend/compiler/project_references.rs 1,009; 342 mentions in frontend/compiler, 88 in program/ | loader only | Delete, or put behind a flag |
| **Module resolution** (node_modules, package.json exports/imports, typesVersions) | frontend/module 7,889 (resolver_p1/p2 4,334, cache 2,078); frontend/packagejson.rs 1,391; semver 934; modulespecifiers 5,853 | The checker reads resolutions through `program::get_resolved_module*`, not the module code. modulespecifiers is used by NodeBuilder, declarations, LS autoimport, effect | **Keep and refactor** (or swap in Submilli's resolver behind the program API). modulespecifiers goes with emit/LS once type printing stops printing `import("…")` |
| **tsconfig parsing / options** | frontend/tsoptions 11,739 (decls.rs 1,964 declares every option); json 2,876 + json_ext 1,761 + json_indexmap 68; options.rs 863 (`CompilerOptions`, 134 pub fields, Go `Tristate`); options_json.rs 707 | Checker reads options at construction (checker_p01.rs:1430ff: strict flags, `legacy_decorators`, target, module kind); options are interned and leaked as `&'static CompilerOptions` (35 sites) | **Replace** the tsconfig parser with Submilli's config. **Keep** a trimmed `CompilerOptions` (owned, not leaked), with the removed features hard-wired off |
| **Port-only optimizations** | fast_mode.rs 376 (`--fast`, GOPORT_FAST); checker/lazy_members.rs 1,333 (port of an *open* upstream PR, fast mode only); checker/flow_skip.rs 2,514 (Bun-derived flow-walk skip index); checker/flat_map.rs 346; thp_guard.rs 775; jemalloc_layout.rs 256; leak_arena.rs 175; binder/lib_snapshot.rs 1,436 + lib_bind.bin; parser/lib_parse_snapshot.rs 2,004 + lib_parse.bin; core/lib_names.rs 3,114; resolve_ahead.rs 1,589; memo shortcuts listed in UPSTREAM.md "Pin bump checks" (identmatch1 in inference_p1/p2, `is_distribution_dependent` memo in relater_p5, `Type::member_mask` in types.rs and checker_p30, `UnionCalls` in checker_p28); crates/ts_goport/scripts memfast.c, build-pgo.sh, build-bolt.sh, lsp-train.py; jemalloc feature; **53 distinct `GOPORT_*` env switches** | fast_mode/flow_skip: 158 refs in 8 checker files | **Delete** fast_mode, lazy_members, thp_guard, jemalloc_layout, memfast/PGO/BOLT and the env switches. **Decide** on flow_skip and the memos: they are exact only under conditions checked by hand at each pin bump. Lib snapshots can stay if the blobs are regenerated in the build, else delete them |
| **JS / JSDoc / CommonJS** | parser jsdoc.rs 2,339 + reparser.rs 1,320 (turns JSDoc types into TS nodes); jsdoc mentions: parser 1,014, ast 1,319, checker 208, ls 556; CommonJS/require mentions: checker 358, binder 42, ast 126; js/jsdoc-named fns: checker 30, binder 10, parser 46, ast 226; `is_in_js_file`-style checks in the checker: 64 outside the node builder; checker/jsdoc.rs 164 | Woven into the binder (expando and CommonJS export binding, `common_js_module_indicator`, `js_global_augmentations` in `FileBindData`) and the checker | **Flag first**: no `allowJs`/`checkJs`, `.js` never enters the program. Then delete the reparser and the JS-only binder/checker branches. Keep JSDoc *parsing* for TS-file tags (`@deprecated` drives suggestion diagnostics) |
| **JSX** | checker jsx_p1+p2 2,635 (61 fns) and 1,029 jsx mentions over 35 checker files; parser 224 mentions/20 fns; scanner 42; ast 72 fns; transformers/jsxtransforms 1,641 (goes with emit) | spread through the checker (contextual typing, intrinsic elements, `get_jsx_*`) | **Flag**: reject `.tsx` and the `jsx` option, and error on any JSX node. Then delete the checker's jsx files and the parser branches |
| **Decorators** | checker 494 mentions, 42 decorator fns (`legacy_decorators` from `experimentalDecorators`); parser 76; transforms es_decorator 3,728 + legacy_decorators 1,282 + metadata 563 + type_serializer 617 (go with emit) | checker only | **Flag**: a grammar error on any decorator. Then delete the checker paths |
| **Localization** | locale.rs 7,066 (x/text language matcher); diagnostics_loc.rs 481 + data/loc 1.1 MB; gostd/collate 2,384 + gostd/data 1.3 MB (comment: "No port code calls `gostd::collate` now"); gostd/norm 1,205 (only LS organizeimports) | `ast/misc.rs:399 localize`, `--locale` | **Delete outright** (English only) |

### 2.2 Dependency direction (verified)
- checker/binder/parser/scanner/ast have **zero** references to `crate::ls`, `crate::lsp`, `crate::project`, `crate::api`, `crate::format`, `crate::emitter`, `crate::declarations` or `crate::sourcemap`.
- What the core does reference: printer (via printer_impl and the prelude), `crate::effect` (3 checker sites), tracing, pseudochecker (NodeBuilder only), modulespecifiers (NodeBuilder only), astnav (services.rs only), execute (5 small call sites in ast, program and files_parser).
- So the crate split already sits on the right line: delete the `ts_goport` top crate (api, cmd, format, ls, lsp, project, effect::ls), then remove effect, emit and execute from `goport_core`.

### 2.3 Printer used by typeToString (must keep or replace)
`checker/printer_impl.rs` creates printers with 5 option presets (lines 57-120). Each to-string entry opens a `PrintScope` (frees synthetic nodes, `GOPORT_N1`) and wraps the work in `catch_unwind` (it uses `catch_unwind`/`resume_unwind`). The flow is: Type → NodeBuilder → synthetic AST (ast/synthetic.rs thread arena) → Printer → string.

Diagnostic text therefore depends on about 14k lines of NodeBuilder, plus the printer (≈15k after trimming), plus the synthetic node arena and node factory. For Submilli this is the largest "keep but replace" item: a direct `TypeFormatter` over `TypeId` would remove NodeBuilder, the synthetic owners, print scopes, `node_copy` and most of the `RefCell` traffic. The cost is that diagnostics text would no longer be byte-equal with tsc, which matters for the oracle (§7).

---

## 3. Go-isms (quantified)

| Go-ism | Where | Count |
|---|---|---|
| Go panic model | `gopanic.rs` (851 lines): `GoPanic`, `go_panic`, `go_panic_typed`, `go_repanic`, `go_recover`, `go_after_recover`, `go_wait_group_task/goroutine`, `go_work_group_task`, `go_fatal_newosproc`, `GoThread`, `go_nil_dereference[_at]`, `EXIT_GO_PANIC = 2`, `unported!` | `go_panic*(` 216 non-test; `go_recover/resume_go_panic/go_after_recover` 67; `GoPanic` 78. The bins exit 2 on a Go panic and 70 (`EXIT_UNPORTED`) on any other panic. `go_wait_group_goroutine` calls `process::exit` (gopanic.rs:216, 294) |
| `go_assert!` (Go `debug.Assert`, **live in release**) | `gostd/debug.rs` macro → `assert_failed` → `go_panic("Debug failure. False expression…")` | 118 non-test sites (checker 8, ls 35, transformers 37, api 11, format 9, gostd 7, ast 6); `debug::fail/assert_never/fail_bad_syntax_kind` 32 more |
| Emulated Go nil dereference | `go_nil_dereference()` / `go_nil_dereference_at(addr)` with Go's compiled fault addresses (checked against `go tool objdump`) | 341 non-test: project 140, ls 102, lsp 52, **checker 20** (8 `_at` sites in checker_p18 ×3, p22, p23, p26, p27, inference_p2; 12 in the `types.rs` `as_*` accessors), transformers 7, execute 4 |
| Nil handles as sentinel values | `Node::NIL`, `TypeId::NIL`, … (`Option<Handle>` is banned by PORTING.md) | `::NIL` 5,462, `.is_nil()` 4,023 (non-test). **A nil `TypeId` reads arena slot 0** (`Checker::ty` has only a `debug_assert!`; checker_p01.rs:1337-1346; "Index 0 of each is a dummy entry") |
| Leaked program | `core::GoProgram` (core.rs:4813, holds `options: &'static CompilerOptions` and a `OnceLock` state); `prog()` thread-current program (core.rs:4840ff `CURRENT`, `DEFAULT`, `MULTI`) | `GoProgram` 138 mentions, `&'static GoProgram` 101, `prog()` 55 call sites, `&'static CompilerOptions` 35, `'static` 1,628. Checker holds `program: &'static GoProgram`; `NodeBuilder::new(host: &'static GoProgram)` |
| Global AST registry | `Node(pub u64)` = (file id << 32) \| (slot + 1) (core.rs:128); `ast/store.rs` (10,064 lines): `static FILE_BLOCKS: [BlockEntry; 2^16]` + `HIGH_BLOCKS` chunks (store.rs:1750-1795), atomic `NodeRecord` columns, pooled blocks with owner checks; `ast/synthetic.rs` (4,031): thread-local synthetic node arena and owners; `ast/file_version.rs` (1,542): freeable versions with `VERSIONS`/`DEAD_FILES`/`PIN_EPOCH` statics | every `n.kind()`, `n.parent()` and field read goes through process globals; reads of a released version **panic** ("file version N is released") |
| Leaked arenas | `leak_arena.rs` (per-thread leaked `bumpalo` chunks for the AST and checker arenas); `Box::leak`/`mem::forget`-style patterns 70 non-test; a one-program process "forgets its checkers and synthetic nodes" | memory grows for the life of the process (only LSP/watch use freeable versions) |
| `// Go:` markers | above every ported function | 19,508 non-test; `// PORT` 6,897 |
| Go stdlib emulation | gostd/ 24,165 lines; used 793 times outside gostd: `slices` 203, `local` 107, `context` 99, `errors` 82 (+ `GoError` type, **1,309 mentions**), `strconv` 60, `debug` 58, `stack` 34, `unicode` 12, `backtrace` 10, `collate` 7, `runtime` 6, `rlimit` 4, `url` 3, `norm` 3, `regexp` 2 (modulespecifiers/util.rs), `errgroup` 2; gostring.rs 1,026 (`GoUnit` 71: Go byte-offset string semantics); locale.rs 7,066 | |
| Goroutine/WaitGroup emulation | `GoThread` builder (gopanic.rs:305, retries EAGAIN like `newosproc`), `gostd/errgroup.rs`, `gostd/context.rs`, `gostd/timer.rs`, checker pool (4 checker threads, file i → checker i % 4) | WaitGroup/errgroup/work_group 153 mentions in 23 files; "goroutine" 394 comment mentions; `GoThread::new` 36 sites; 30 `stack_size(max_stack_size())` sites |
| Huge stacks | `gostd/stack.rs`: each thread reserves the Go max of **1 GiB** (`MAX_STACK_SIZE = 1 << 30`), or 1/64 of RLIMIT_AS/DATA with an 8 MiB floor | only the binary-expression recursion moved to explicit work stacks: `Binder::binary_frames` (binder_p1.rs:90) and `Checker::binary_frames` (checker_p01.rs:1314, "issue #99"). The parser, the rest of the binder and the checker are still recursive, and the parser has **no** nesting limit |
| Go-shaped data | `Checker` has **340 pub fields** (checker_p01.rs:860), 27 `LinkStore`s; `Rc<…>` 3,459, `RefCell` 1,605, `borrow_mut()` 1,532, `borrow()` 1,648 (non-test); stored Go closures as `Rc<dyn Fn(&mut Checker,…)>`; Go `int`→`i32` positions; file split by Go line range (`checker_p01..p35`, `relater_p1..5`, `parser_p1..5`) | |
| `go_`/`Go` naming | `go_*` functions defined 126, `go_*` identifiers used 2,616; `Go*` types: GoError 1,309, GoProgram 138, GoFile 94, GoPanic 78, GoUnit 71, GoThread 49, GoSharedState 29, GoMap 23 | |
| "goport" naming | crates `ts_goport`, `goport_core/util/lsproto`; bins `goport*`; 714 "goport" occurrences in src; 53 `GOPORT_*` env switches; `scripts/goport` (94 files, 27.5k lines) | |
| Byte-exact Go behavior | `go_site_file`, Go panic text and exit codes, Go `fmt.Sprint` spacing, Go's signal mask at start (bin/tsgo.rs `unblock_go_signals`), Go's `--checkers` split, 15-digit symbol ids in late-bound names (`__@k@<id>`) | |

---

## 4. Panic surface

### 4.1 Per directory (non-test, comment lines skipped)

| Dir | Lines | panic! | unreach! | .unwrap() | .expect( | go_assert! | assert*! | debug_assert*! | borrow_mut | go_panic* | go_nil_deref | catch_unwind | stack_size | index `[i]` (approx) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| checker | 121,692 | 120 | 6 | 39 | 55 | 8 | 54 | 96 | 186 | 3 | 20 | 2 | 0 | 859 (+165 range) |
| frontend | 74,942 | 100 | 11 | 36 | 82 | 2 | 22 | 33 | 158 | 7 | 1 | 9 | 2 | 419 |
| ls | 65,718 | 16 | 4 | 16 | 28 | 35 | 0 | 12 | 198 | 103 | 102 | 6 | 1 | 264 |
| effect | 64,027 | 2 | 0 | 0 | 10 | 0 | 0 | 0 | 14 | 1 | 1 | 0 | 0 | 474 |
| lsp | 56,924 | 56 | 0 | 0 | 11 | 0 | 1 | 0 | 45 | 12 | 52 | 4 | 2 | 86 |
| ast | 44,766 | 75 | 7 | 0 | 56 | 6 | 80 | 114 | 69 | 2 | 2 | 0 | 0 | 292 |
| root files | 36,354 | 28 | 13 | 2 | 67 | 3 | 26 | 28 | 31 | 23 | 9 | 11 | 8 | 2,584* |
| transformers | 27,704 | 14 | 0 | 0 | 14 | 37 | 1 | 2 | 46 | 1 | 7 | 0 | 0 | 42 |
| execute | 25,219 | 19 | 1 | 23 | 80 | 0 | 32 | 7 | 132 | 7 | 4 | 5 | 1 | 108 |
| api | 24,355 | 20 | 1 | 0 | 21 | 11 | 12 | 1 | 119 | 12 | 1 | 3 | 0 | 97 |
| project | 23,395 | 5 | 2 | 0 | 48 | 1 | 5 | 2 | 261 | 36 | 140 | 1 | 0 | 83 |
| gostd | 23,217 | 11 | 2 | 4 | 15 | 0 | 0 | 0 | 16 | 2 | 0 | 2 | 3 | 550 |
| printer | 17,164 | 62 | 1 | 0 | 25 | 2 | 1 | 10 | 90 | 0 | 0 | 0 | 0 | 96 |
| binder | 7,604 | 6 | 0 | 0 | 4 | 0 | 11 | 21 | 2 | 0 | 0 | 0 | 0 | 26 |
| others (fswatch, format, astdata, declarations, modulespecifiers, contentmapper, program, ipc, bin, emitter, sourcemap, pseudochecker, cmd, astnav, jsonrpc, baseline, …) | ≈68k | 78 | 2 | 189 | 252 | 13 | 205 | 17 | 165 | 9 | 2 | 44 | 15 | ≈390 |
| **Total** | **702,734** | **641** | **50** | **309** | **775** | **118** | **450** | **341** | **1,532** | **216** | **341** | **87** | **30** | **≈6,386 (+1,366 range)** |

`todo!` 0, `unimplemented!` 0. `unported!` has 14 live sites, none in the checker (json_ext, effect/graph ×2, project/logging, api ×4, execute ×6).
\* The root-files index count is inflated by static tables (locale.rs, core.rs interner).
Other counts: `.lock()/.read()/.write()` + `.unwrap()/.expect()` 247 (there are also 197 `PoisonError`/`into_inner` recoveries); `process::exit` 31 (5 outside bin/: gopanic.rs ×2, diagnostics_loc.rs:143, execute/tsc/compile.rs:262/269, cmd/tsgo/main.rs:721/723); `panic::set_hook/take_hook` 8.

In the checker, `panic!` text is mostly Go `panic("Unhandled case in …")` (≈20 distinct) and Go "interface conversion" type-assertion failures (≈19). `ast/fields.rs` adds about 90 `field_panic` arms: Go `AsX()` on the wrong kind. `types.rs` `as_*` accessors panic or go through `go_nil_dereference` on the wrong variant.

### 4.2 Lints in force
- Workspace: `unsafe_code = "forbid"`, `clippy::all` + `clippy::pedantic` = warn, `redundant_clone` = warn.
- **All four crate roots** (`lib.rs:12`, `goport_core_root.rs:10`, `goport_util_root.rs:15`, `goport_lsproto_root.rs:7`) carry `#![allow(dead_code, unused_imports, unused_variables, unused_mut, clippy::pedantic, clippy::all, non_snake_case)]`. In effect, no clippy lint and no dead-code lint applies to ts_goport. tests/go_baselines/main.rs allows pedantic and dead_code too.
- 117 item-level `#[allow]` (66 `clippy::too_many_arguments`, 22 `dead_code`).
- No `clippy.toml`, no `rust-toolchain` file. Scripts and CI set `RUSTUP_TOOLCHAIN=1.95.0`; dev builds use nightly `-Zthreads=8`.
- Profiles: `release` keeps `panic = "unwind"`; `goport` = release + fat LTO; `wasm` = `panic = "abort"`, opt-level z.
- No fuzzing anywhere (Go's fuzz targets were not ported, per tests/go_baselines/units_emit/scanner_parser.rs:11).

### 4.3 How malformed input can crash it today
1. **Stack overflow (not catchable, aborts the process).** The parser has no depth limit (deep `((((…`, `[[[[…`, nested arrow functions, nested type literals and conditional types, nested JSX). The binder walk and the checker's `check_expression`/`get_type_of_*` recursion are also unbounded; only binary operator chains use explicit frames. A 1 GiB stack per thread only delays the overflow. Under `ulimit -v` the stack shrinks to 1/64 of the limit (8 MiB floor), and `gostd/stack.rs` says "a deep input can then overflow the stack sooner than in Go". Type printing and relation checks rely on Go's own limits (instantiation depth 100 and count 5M at checker_p24.rs:2079; tail recursion 1000 at checker_p27.rs:270; union 100k at checker_p28.rs:1783; conditional constraint depth 100 at checker_p30.rs:1110). Constructs those limits don't cover still recurse natively.
2. **Deliberate Go panics.** 216 `go_panic` sites, 118 `go_assert!` (live in release), 32 `debug::fail*` and 341 emulated nil dereferences reproduce every input on which upstream tsgo panics. Examples: an i32 offset wrap for offsets near 2^31 in odd UTF-8 (PORTING.md "Go `int` past the int32 range"), a bad diagnostic category from `.tsbuildinfo` (diagnostics/mod.rs `Category::name`), and known upstream crash sites in the checker (checker_p18.rs:1001/1054/1147, etc.).
3. **Port panics.** 641 `panic!`, 775 `.expect`, 309 `.unwrap`, about 6.4k unchecked `[i]` indexes (859 in the checker), and AST field accessors on a wrong kind. A RefCell double-borrow (1,532 `borrow_mut`, mostly NodeBuilder) panics; so do reads of released file or program versions, and poisoned mutexes (247 `.lock().unwrap()`).
4. **Silent wrongness instead of a panic.** A nil `TypeId`, `SymbolId` or mapper reads the dummy slot 0 in release builds.
5. **Resource exhaustion.** There is no memory or time budget. The checker keeps every type, mapper and inference context (PORTING notes 21.4M mappers on typebox), and the one-program arenas are leaked. The CLI has no cancellation; only LS/API requests have a context.
6. **Process-level exits from library code.** `process::exit` in gopanic.rs (Go panic in a wait-group goroutine), diagnostics_loc.rs:143, execute/tsc/compile.rs. Thread-spawn failure goes to `go_fatal_newosproc` and ends the process.
7. **catch_unwind is not a containment strategy.** It is used 87 times. After an unwind, global state (file registry, thread-local synthetic arenas, the interner, `prog()` CURRENT, leaked arenas, mutexes) can be inconsistent. The CLI's answer is to exit with 70. The LS answer is Go's `recover` emulation.

---

## 5. Diagnostics

- **Catalog.** `tools/ts_diagnostics_codegen` reads Go `diagnostics_generated.go` at the pin. It writes `diagnostics/catalog.rs` (`CATALOG`, exactly 2,229 messages) and `diag.rs` (2,230 `pub static` items named as in Go, e.g. `diag::Type_0_is_not_assignable_to_type_1`, plus `spec/removed.txt` leftovers). Effect messages are separate (`EFFECT_CATALOG`, scripts/effect/gen-effect-messages.mjs). To regenerate, see `tools/ts_diagnostics_codegen/spec/PROVENANCE.md`.
- **`Message`** (`diagnostics/mod.rs:~70`): `code: u32`, `category: u8` (Warning/Error/Suggestion/Message as the `Category(i32)` newtype), optional `key`, `text: &'static str` (empty in wasm, unpacked from the build.rs blob), `reports_unnecessary`, `elided_in_compatibility_pyramid`, `reports_deprecated`. `Message::format(&[String])` (mod.rs:225) fills `{0}` placeholders.
- **Two diagnostic structs.**
  - `core::Diagnostic` (core.rs:3912; Go `ast.Diagnostic`): `file: Node`, `pos/end: i32` (UTF-8 byte offsets), `code`, `category`, `source` (custom prefix), `message: &'static Message`, `message_text`, `message_args: Vec<String>`, **`message_chain: Vec<Diagnostic>`**, **`related_information: Vec<Diagnostic>`**, `reports_unnecessary/deprecated`, `skipped_on_no_emit`, `repopulate_info: Option<Arc<…>>`.
  - `diagnostics::Diagnostic` (mod.rs:263): message, arguments and details, used by config parsing.
  - Arguments are built with `args![…]`, which stringifies at creation time. For type names that means `type_to_string`, so messages carry *strings*, not `TypeId`s.
- **Construction.** `ast/misc.rs`: `new_diagnostic` (663), `new_diagnostic_chain` (690), `add_related_info` (377), `new_diagnostic_from_text` (602), `format_message` (519), `localize` (399). Checker: `utilities_p1.rs:15 new_diagnostic_for_node`, `:30 new_diagnostic_chain_for_node`, `Checker::error` (checker_p15.rs:1825), `add_related_info_to_reported_diagnostic` (checker_p07.rs:1109).
- **Relation errors.** The relater keeps `error_chain: Option<Rc<ErrorChain>>` (relater_p3.rs:1257). `create_diagnostic_chain_from_error_chain` (relater_p1.rs:1072) turns it into chains, and `elaborate_error` (relater_p1.rs:1181) handles per-property elaboration.
- **Rendering.**
  - Non-pretty: `program.rs:6501 format_diagnostic`, `:6637 flatten_diagnostic_message_chain`.
  - Pretty (`--pretty`): `execute/tsc/diagnostics.rs` with `write_code_snippet` (850), `flatten_diagnostic_message_chain` (991) and `get_error_summary` (1150).
  - LSP: `ls/lsconv/converters.rs:1290`.
  - Localized: `diagnostics_loc.rs` + `data/loc` (delete).
- **"Did you mean" / suggestions** (all present and ported): 63 `Did_you_mean` messages in the catalog.
  - `checker_p02.rs`: `get_suggested_symbol_for_nonexistent_symbol` (1420) → TS2552 `Cannot_find_name_0_Did_you_mean_1` (1096-1100); `get_spelling_suggestion_for_name` (1577); `get_suggested_lib_for_non_existent_name` (1411); static/instance member hints (996/1010).
  - `checker_p13.rs`: `get_suggested_symbol_for_nonexistent_property` (915) → TS2551 `Property_0_does_not_exist_on_type_1_Did_you_mean_2` (844-846); `get_suggested_lib_for_non_existent_property` (894).
  - `checker_p05.rs:1776 get_suggested_symbol_for_nonexistent_class_member` (override hints); `checker_p14.rs:1340 get_suggested_boolean_operator`; `checker_p15.rs:1722` (await-in-non-async hint).
  - Levenshtein core: `scanner_util.rs:571 get_spelling_suggestion`, `:583 …_with_max_candidate_count`, `:663 get_spelling_suggestion_for_strings`. Option-name suggestions: `frontend/tsoptions/tsconfig_p1.rs:1108`. Regex unicode-property suggestions: `frontend/scanner/regexp.rs:1538-1560`.
  - Suggestion diagnostics (unused, deprecated): `program::get_suggestion_diagnostics`.

---

## 6. Public checker API and host integration

- **Load.** `program::load(config_path)` / `try_load` / `try_load_with` (program.rs:1622-1637) return `&'static GoProgram` and **install it for the process** (`core::set_prog`). The loader is `program/go_frontend.rs` + `frontend/compiler` (files_parser, file_loader), reading through `vfs::Fs` (frontend/vfs/mod_impl.rs:19). The file system can be replaced once per process with `vfs::install_os_override(OsOverride{ fs: Arc<dyn Fn() -> Rc<dyn Fs>> })` (osvfs.rs:138-158; ts_wasm uses this).
- **Multi-program.** `try_load_version`, `update_program_version`, `new_program_version` (program.rs:3373), `core::enter_program`, `release_program`; `ls_program::new_program` (program/ls_program.rs:474). The program shell stays leaked even here.
- **Bind and check.** `bind_all()` binds files in parallel into per-file arenas, joined in file order. `Checker::new(checker_index)` (checker_p01.rs:1426) copies the bound symbol arena (`bound_symbols().for_checker()`) and reads `prog()`. Checkers live on **their own worker threads** (pool of 4, file i → i % 4). Access is by closure: `with_type_checker_for_file(file, FnOnce(&mut Checker) -> R + Send)` (program.rs:4918), `send_type_checker_job_for_file`, `with_checker_at`, `for_each_checker_parallel`. `Checker` is `!Send` (Rc/RefCell).
- **Diagnostics.** `get_syntactic_diagnostics`, `get_bind_diagnostics`, `get_semantic_diagnostics`, `get_global_diagnostics`, `get_suggestion_diagnostics`, `sort_and_deduplicate_diagnostics` (program.rs); `Checker::check_source_file` (checker_p03.rs:229), `Checker::get_diagnostics` (checker_p15.rs:1753).
- **Queries.**
  - `get_type_at_location` (checker_p35.rs:566, via `get_type_of_node` at :268 on `get_reparsed_node_for_node`)
  - `get_symbol_at_location` / `_exported` (checker_p34.rs:1266/1243)
  - `get_resolved_signature` (checker_p09.rs:1538)
  - `get_type_of_expression` (checker_p08.rs:1317)
  - `get_type_of_symbol_exported`, `get_signatures_of_type_exported`, `get_properties_of_type_exported`, `get_return_type_of_signature_exported`, `get_contextual_type_exported`, … about 100 `_exported` methods in `checker/services.rs` (1,753) and `checker/exports.rs` (605)
  - `type_to_string` and friends (printer_impl.rs)
- **Recording expression types for a typed-AST lowering.** `baseline/type_symbol.rs` (the `.types`/`.symbols` writer) is the template. It walks each node (`visit_node` at :238) and, inside `with_type_checker_for_file`, calls `get_type_at_location` / `get_symbol_at_location_exported` (:377-453). Caveats:
  - `TypeId`s are indexes into a **per-checker** arena. With 4 checkers there are 4 id spaces, so the lowering must run with one checker (`--singleThreaded`/`--checkers 1`) or key types by checker.
  - Lowering must run inside the closure on the checker thread and copy results out.
  - Checking is lazy, so query after `check_source_file`; otherwise queries drive more checking.
  - A cleaner design is a hook in `check_expression` that records `(Node, TypeId)` into a side table, or Submilli-owned output types interned outside the checker.
- **Options.** `CompilerOptions` (options.rs:137; 134 fields, Go `Tristate`) is parsed by `frontend/tsoptions` and interned and leaked (`program::intern_compiler_options`). The Checker caches strict flags, target and module kind at construction.
- **Lib files.**
  - The 117 `libs/lib.*.d.ts` are embedded with `include_str!` (`frontend/bundled/embed.rs`, path `bundled:///libs/…`). The `noembed` feature reads them from next to the binary; wasm packs them as LZMA in `parts/goport_util/build.rs`.
  - Libs of 200 KB or more (`SNAPSHOT_TEXT_MIN`: lib.dom, lib.es5; lib.webworker skipped) load from serialized snapshots: `frontend/parser/lib_parse_snapshot.rs` + `lib_parse.bin` (1.44 MB) and `binder/lib_snapshot.rs` + `lib_bind.bin` (1.19 MB).
  - The snapshots are keyed by a compile-time hash of the lib text **and of the parser/binder source files** (`include_bytes!` of parser_p1..5, jsdoc, reparser, scanner, factory; lib_parse_snapshot.rs:134-148). Any parser or binder edit invalidates the blobs; `snapshot_matches_live_*` tests and `scripts/goport/lib-blobs.sh` maintain them. Env switches: `GOPORT_LIB_SNAPSHOT`, `GOPORT_LIB_PARSE_SNAPSHOT`.
  - `core/lib_names.rs` pre-seeds the global interner with 8,731 lib identifiers.

---

## 7. Tests

- **"7 test binaries" (the R131 protected set).** `ts_goport` lib, `goport_util` lib, `goport_lsproto` lib, `go_baselines`, `multi_program`, `emit_pool`, `early_emit` (docs/typechecker-accountability.md:47). Today `build-goport-tests.sh` picks up every lib and `[[test]]` target through `cargo metadata`: 4 lib test binaries (with goport_core; 923 in-src `#[test]`), 20 `tests/*.rs` targets (103 `#[test]`: tsgo_stdio_end 25, multi_program 22, early_emit 19, tsgo_launch 13, …), and `go_baselines` (`test = false`, 1,241 `#[test]`: project_lsp 303, units_platform 303, units_emit 289, tsctests 202, tsoptions 50, astnav_api 48, support 35, compiler_runner 10).
- **R131 suite sizes** (`docs/goport-protected/README.md`): 169,555 names in total. `go_baselines_submodule` has 116,095 subtests (113,969 ok, 2,126 Go-runner skips), `go_baselines_local` 2,933, `go_baselines_reference` 49,316 reference files, `go_baselines` 897. At the current pin (merged layout) `TestLocal` runs about 12,700 cases in 4 shards.
- **The corpus is not vendored.** Cases (`testdata/tests/cases`) and expected baselines (`testdata/baselines/reference`: `.errors.txt`, `.types`, `.symbols`, `.js`, `.d.ts`, `.map`, tsc/tsbuild/watch baselines) are read from an external Go checkout (`TS_GO_REPO`, `tests/go_baselines/support/baseline.rs:44`; the default path is Theo's `/home/theo/...`).
- **Harness.**
  - `tests/go_baselines/compiler_runner/`: harness.rs 1,717, runner.rs 1,243, tsbaseline.rs 1,345, test_case_parser.rs (the `// @option` directives), child.rs (each configuration runs in a **child process**, "because a program and the OS override are process state"), `known_failures.txt`, transpile_runner.rs.
  - `src/baseline/type_symbol.rs`: `.types`/`.symbols` writer.
  - `scripts/goport/`: `build-goport-tests.sh`, `goport-tests.sh` (bwrap + `env -i`, results.json), `compare-tests.py` (per-name compare), `gate.sh` + `gate-allow.txt` + `gate-compare.py`, `lsp_oracle.py`, `api_oracle.py`, `np-suite.sh`, `sweep*.sh`, `compare-build.sh`, `compare-emit.sh`, `bound.sh`, `oracle-compare.py`.
  - `scripts/tsgo-oracle.sh`; `scripts/upstream/{pin.py, corpus.py, record.py, drift.py, rerecord.sh}`; `UPSTREAM.json` (pins and oracle binaries `~/.local/bin/tsgo-oracle-<pin>`).
- **Reusable as a conformance oracle for a stricter checker:**
  1. compiler_runner + tsbaseline over the TS conformance corpus, filtered to Submilli's language subset by the case directives (`@allowJs`, `@jsx`, `@experimentalDecorators`, `.tsx`/`.js` units). Use `.errors.txt` as the **floor**: every TS error must still be reported, and extra Submilli errors are allowed and listed. Use `.types`/`.symbols` to check the typed-AST lowering.
  2. The pinned `tsgo-oracle` for differential runs on real projects.
  3. `compare-tests.py`'s per-name "no lost passes" model.

  Most other tests (project_lsp, tsctests, units_platform/emit, LSP/API oracles, effect_cases) cover deleted subsystems. Missing entirely: fuzzing and adversarial inputs (no cargo-fuzz or proptest; Go's fuzz targets were not ported).

---

## 8. Architecture as the repo describes it, and infrastructure to delete

### 8.1 Architecture (crates/ts_goport/PORTING.md 2,093 lines; docs/PORTING.md; UPSTREAM.md; recommendations.md)
- **Contract.** A "line-by-line port" written by about 70 parallel agents, each owning one file of a Go line range. Rules: "Do not simplify, merge, or 'improve'"; output must match Go byte for byte, including diagnostic order and type-id creation order (type ids decide union order); each function carries `// Go: file.go:LINE`; Go names are mapped mechanically to snake_case. "Lints are relaxed crate-wide." Missing pieces are `unported!()`, never a guess.
- **Data model.** Every Go pointer is a Copy handle (`Node`, `TypeId`, `SymbolId`, …) with a `NIL` value. Arenas live in `Checker` with a dummy index 0 (`ChunkedArena` with 8,192-entry chunks). Links are kept in paged `LinkStore`s. Go embedding becomes struct nesting (`TupleType{interface:InterfaceType{reference:TypeReference{object:…}}}`) with `as_x()` accessors that panic on a mismatch. Shared mutable Go structs become `Rc<RefCell<…>>`. Go closures become `Rc<dyn Fn(&mut Checker…)>`.
- **AST.**
  - Global and context-free, as in Go: `prog()` gives the thread's `&'static GoProgram`. Node reads go to a process-wide file registry (`FILE_BLOCKS`) of atomic node records (24-byte `NodeRecord` + 16-byte `NodeKids`).
  - Synthetic nodes go in thread-local arenas with "owners" freed per program version. Print scopes free NodeBuilder nodes. Freeable file versions (with pins and epochs) exist only for the LSP, API and watch.
  - A read after release panics.
- **Program.**
  - Go's `Program` methods are free functions in program.rs. `GoProgram` and `GoFile` are leaked.
  - `VersionTables` sit behind an `Arc`.
  - Binding is parallel into per-file arenas, then joined in file order.
  - Checking uses Go's checker pool (4 checkers, each on its own thread, with `WorkerSeed` copies of thread-local state).
  - A one-program process leaks everything.
- **Panics as a feature.** Go panic sites use `go_panic` (exit 2, `panic: <msg>` text). Nil dereferences print Go's SIGSEGV line with Go's fault address. Go's `recover` and `WaitGroup` repanic semantics are emulated. Any other panic exits 70.
- **Dependency spine** (docs/PORTING.md): core → AST (schema-generated) → scanner/parser → binder → config/module resolution/program → checker → transforms/printer/emit → incremental/build/watch → LS/LSP/API.
- **Pin tracking** (UPSTREAM.md). Behavior must be byte-equal to the pinned `tsc`. Port-only shortcuts (identmatch1, `is_distribution_dependent` memo, `member_mask`, `UnionCalls`, flags.rs by hand) must be re-proved by hand at every pin bump.
- **recommendations.md** is about the dev loop only (agents, builds, remote hosts, worktree pruning, crate split for build speed), not architecture.

### 8.2 Upstream-project infrastructure this fork should delete
- **Top level:** `AGENTS.md` (Theo's accountability, Blacksmith/zbook/dbook process; replace with Submilli's own), `recommendations.md`, `ts-rust-recovery-plan.html`, `UPSTREAM.json`/`UPSTREAM.md` (pin machinery; keep a one-line provenance note), most of `README.md` (benchmarks, npm install, Effect marketing).
- **docs/** (338 files): `typechecker-state/` (14 MB: `current.json`, `history.jsonl`), `typechecker-batches/` (73 MB), `goport-protected/` (1.1 MB R131 baseline), `typechecker-*.md/json/tsv` (≈60 wave/status/goal/plan/reset/accountability files), `goport-next.md`, `goport-agent-brief.md`, `history.md`, `benchmarks/`, `probes/` (Go probe tests), `reviews/`, `project-inputs/`, `parser-*-wave*.{md,json}`, `query-core-*.md`, `t3-code-dropin.md`, `fixture-scorecard-schema.md`, `go-phase-correct-oracle.md`, `effect-diagnostics.md`, `project-graph-limitations.md`. Keep `docs/PORTING.md` (41 lines) only as history.
- **scripts/** (≈140 files, ≈40k lines):
  - `goport/` (94 files, 27.5k lines): candidate.sh, remote.sh, testbox*.sh, boatbox.sh, wfstatus, accept_revision.py, open_revision.py, gate*, bound*.sh, sweep*.sh, perf*.sh, measure*.sh, pgo-train.sh, buildbench*, npm-*.sh, gh-inbox.py, prune-worktrees.py, oldsha.py, purge-foreign-fingerprints.py, run-when-quiet*.sh, xbuild.sh, xtest-arm64.sh, win-go-compare.sh, macos-like-test.sh, facts, gen/, tests/.
  - Possibly worth salvaging first: `build-goport-tests.sh`/`goport-tests.sh`/`compare-tests.py` (ideas), `lib-blobs.sh` (if the lib snapshots stay), `genflags.py`/`gomarkers.py` (one-off).
  - Also delete: `state`, `state.mjs`, `check-typechecker-batch.mjs` (+ tests), `audit/`, `bench-apps/`, `effect/` (24 files), `upstream/` (pin.py, drift.py, record.py, corpus.py, rerecord.sh; keep only if upstream tracking continues), `wasm/` (keep only if a wasm build is wanted), `prepare-*-inputs.mjs` (8, plus tests), `project-inputs.sh`, `prove-effect-input-safety.mjs`, `zod-input-archive.py`, `tsgo-oracle.sh` (keep if the differential oracle is kept), `run-cargo-capped.sh` (zbook slot and sccache policy), `verify.sh`, `git-hooks/` (pre-push guard for the rewritten history).
- **crates/ts_goport/scripts:** build-release.sh, build-pgo.sh, build-bolt.sh, memfast.c/.sh, lsp-train.py, copy-libs.sh (noembed), gen-js-case-tables.py and gen-lib-names.py (keep only if those tables stay).
- **npm/:** all of it (`pack.mjs`, `install.js`, `getExePath.js`, `trust-setup.sh`, the tsc-rs and @tsc-rs/typescript readmes, `wasm/` package).
- **.github/workflows:** `release.yml` (610 lines: npm publish, PGO/BOLT, memfast), `bench-apps.yml` (262), `testbox.yml` (150, Blacksmith). Trim `ci.yml` (225) to fmt, clippy and test on Submilli's targets.
- **crates/ts_wasm** and the `wasm` profile, unless Submilli needs wasm.
- **Crate and test data:** `tests/effect_cases` (4.9 MB), `tests/effect_fixtures`, `data/effect`, `data/loc`, `gostd/data` (collate/norm), and the protected-test baselines.

---

## 9. Proposed order of work (risk-ranked)

| Step | Work | Risk |
|---|---|---|
| 1 | Delete the `ts_goport` top crate (api, cmd, format, ls, lsp, project, effect::ls), `goport_lsproto`, ts_wasm, npm, infra docs and scripts | low (no inbound refs) |
| 2 | Delete effect/ (cut 3 checker hooks, options field, tsoptions plugin parsing) | low |
| 3 | Delete emit (transformers, declarations, sourcemap, emitter, transpile, emit_resolver, pseudochecker, emit pool and dts twin in program.rs, outputpaths) | low to medium (program.rs is 7.6k lines and tangled with the emit pool) |
| 4 | Delete execute/ (build, incremental, watch), fswatch, project refs, pprof/tracing, fast_mode, lazy_members, thp_guard, jemalloc, GOPORT_* switches, locale/loc, unused gostd | low to medium |
| 5 | Flag off JS/JSX/decorators at program and grammar level, then delete reparser, JSX checker files and JS binder paths | medium (JS paths run through binder and checker) |
| 6 | Replace tsconfig/tsoptions with Submilli config; own `CompilerOptions`; keep or replace module resolution behind `get_resolved_module` | medium |
| 7 | **Panic-free core:** explicit depth limits in parser, binder and checker (diagnostic instead of recursion), or a heap work stack; replace `go_panic`/`go_assert!`/`go_nil_dereference`/`panic!`/`.expect`/indexing with `Result` or "error type" recovery; `Option<Id>` instead of NIL + dummy slot 0; memory and time budgets; no `process::exit` | **high**: ≈3k panic sites in the kept core, plus pervasive NIL handles (5.4k) |
| 8 | **De-globalize:** replace `prog()`/`&'static GoProgram`/`&'static CompilerOptions`, the `FILE_BLOCKS` registry, thread-local synthetic arenas, interner and leaked arenas with an owned `Program`/`Session` context passed explicitly (lifetimes or `Arc`), so one process can host many independent checks and can recover after a failure | **highest**: `Node` methods read globals at every call (thousands of sites); needed for embedding and for true panic containment |
| 9 | Replace NodeBuilder + printer `type_to_string` with a direct type formatter; drop synthetic nodes, print scopes, node_copy, most RefCell | high (changes diagnostic text; loses byte-equality with the tsc oracle) |
| 10 | Idiomatic restructuring: merge `checker_pNN` range files into semantic modules, drop `// Go:` markers, rename go_/Go*/goport, replace gostd slices/errors/context with std, typed `TypeData` enums without `as_x()` panics, Typed AST output (Submilli) from a check-time side table | medium, large volume |
