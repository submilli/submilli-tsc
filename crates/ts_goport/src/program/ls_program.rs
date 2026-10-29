//! Go `*compiler.Program` checker and diagnostics methods for the language
//! service, plus the Go compiler checker pool (`compiler/checkerpool.go`)
//! with one checker (D-005). The tests use it; ARC-002 owns the module.
//!
//! Everything here runs on the LSP dispatch thread. Go `*compiler.Program`
//! is `Rc<NewProgram>` where it is stored and `&NewProgram` where code only
//! reads it. A holder of the `Rc` keeps the program alive, as a Go pointer
//! does. A Go program method `p.X(..)` that the language service needs is
//! `ls_program::x(p, ..)`.
//!
//! Programs: each `NewProgram` made by `new_program` or `update_program` is
//! also a program version of the process (`program::new_program_version`),
//! as Go makes a new `Program` for each snapshot change. Versions share the
//! file versions they have in common. The checkers of every version are
//! made here, on the dispatch thread.
//!
//! Current program: the checker and the `program.rs` functions that it
//! calls read `prog()`. `enter` makes a program current while a
//! `ProgramGuard` lives. A language service holds a guard for its program,
//! a checker from `get_type_checker*` holds one until its release, and the
//! functions here enter the program they are given. Guards can drop in any
//! order: the current program is the one of the last guard that is still
//! alive.
//!
//! Release: Go frees a program when no snapshot and no request uses it.
//! `release_program` is the snapshot part (Go `programCounter.Deref`); the
//! release waits until no guard and no hold (`hold_program`) of the program
//! is alive. It frees the version's program tables, and the registry drops
//! its `Rc`, so the `NewProgram` is freed with its last holder. On the
//! dispatch thread of the LSP server both frees wait until the answer is
//! sent (`gostd::local::drop_later`). The `GoProgram` shell and the
//! file versions stay leaked (see `program::release_program`). A compiler
//! host whose last live program is released drops its data
//! (`CompilerHost::release`), even when a stale holder keeps the program.
//!
//! PORT: Go keeps the checker pool in a `Program` field. `NewProgram` does
//! not have it, so it lives in a thread-local registry keyed by the
//! program address (`ProgramCheckers`).
//!
//! The compile path (`program::with_type_checker_for_file`) has its own
//! checker of each program version.

use super::*;
use crate::frontend::compiler::{CompilerHost, NewProgram, ProgramOptions};
use crate::frontend::module;
use crate::frontend::parser::ParsedSourceFile;
use crate::frontend::tspath;
use std::cell::{Cell, OnceCell};

// ---------------------------------------------------------------------------
// Release, CheckerPool
// ---------------------------------------------------------------------------

/// Go `func()` that releases a checker (the `done` of
/// `GetTypeCheckerForFile`). It runs once: on `call` or on drop, whichever
/// comes first.
// PORT: Go wraps release functions in `sync.OnceFunc`.
pub struct Release(Option<Box<dyn FnOnce()>>);

impl Release {
    pub fn new(f: impl FnOnce() + 'static) -> Release {
        Release(Some(Box::new(f)))
    }

    // Go: compiler/checkerpool.go:495 noop
    pub fn noop() -> Release {
        Release(None)
    }

    pub fn call(mut self) {
        if let Some(f) = self.0.take() {
            f();
        }
    }
}

impl Drop for Release {
    fn drop(&mut self) {
        if let Some(f) = self.0.take() {
            f();
        }
    }
}

// PORT: Go's `CheckerPool` interface (checkerpool.go:24) and
// `ProgramOptions.CreateCheckerPool` let the project system give a program
// its own pool; they went with the language server (DEL-001) and the
// threads (DEL-006). Every program has the compiler pool of one checker.

// ---------------------------------------------------------------------------
// Program registry
// ---------------------------------------------------------------------------

/// The Go `Program` fields that `NewProgram` does not hold.
struct ProgramCheckers {
    /// The frontend program.
    program: Rc<NewProgram>,
    /// Its program version.
    version: &'static GoProgram,
    /// Go `Program.checkerPool` (the compiler pool).
    checker_pool: CompilerCheckerPool,
    /// The host of the load that made the files of `program`: its own host
    /// after `new_program` or an update that loads again, and the old
    /// program's load host after an update that clones. The processed
    /// files keep the resolver of the load, which reads that host's file
    /// system after the load too (`GetPackageScopeForPath`).
    // PORT: since ts#64519 Go keeps no resolver: `Program.newResolver`
    // reads the program's own host. The module part of ts#64519
    // (`module.ResolutionData`) is not ported yet, so the port keeps the
    // load host until then.
    load_host: Rc<dyn CompilerHost>,
}

thread_local! {
    // Go: checker/checker.go:586 nextCheckerID
    // PORT: every language-service checker is made on the dispatch thread,
    // so the Go atomic is a thread-local counter.
    static NEXT_CHECKER_ID: Cell<u32> = const { Cell::new(0) };

    /// The checker pool of each program made by `new_program` or
    /// `update_program`, by program address. `release_program` removes an
    /// entry. An entry holds its program, so its address is not reused
    /// while the entry exists.
    static PROGRAM_CHECKERS: RefCell<FxHashMap<usize, Rc<ProgramCheckers>>> =
        RefCell::new(FxHashMap::default());

    /// The live guards of this thread, oldest first: the guard token and
    /// its program version.
    static GUARDS: RefCell<Vec<(u64, &'static GoProgram)>> = const { RefCell::new(Vec::new()) };

    /// The token of the next guard.
    static NEXT_GUARD: Cell<u64> = const { Cell::new(0) };

    /// The current program of this thread before its first live guard; it
    /// is current again when the last guard drops.
    static BEFORE_GUARDS: Cell<Option<&'static GoProgram>> = const { Cell::new(None) };

    /// Programs that `release_program` released while a guard or a hold of
    /// theirs was alive: the registry key, by program version id. The last
    /// such guard or hold releases them.
    static RELEASE_PENDING: RefCell<FxHashMap<u32, usize>> =
        RefCell::new(FxHashMap::default());

    /// The number of programs in `PROGRAM_CHECKERS` that use each compiler
    /// host, by host address (`host_key`). A program uses its own host and
    /// its load host (`ProgramCheckers::load_host`).
    // PORT: not in Go. Go's GC frees a host when no program references it.
    // Here a stale holder (a pool or a request) can keep a released program
    // and its host, so the live users are counted.
    static HOST_USERS: RefCell<FxHashMap<usize, u32>> = RefCell::new(FxHashMap::default());
}

/// Registry key of `p`.
fn program_key(p: &NewProgram) -> usize {
    std::ptr::from_ref(p).addr()
}

/// `HOST_USERS` key of `host`.
fn host_key(host: &Rc<dyn CompilerHost>) -> usize {
    Rc::as_ptr(host).cast::<()>().addr()
}

/// The hosts that a registered program uses: its own host, then its load
/// host when that is another host.
fn used_hosts(checkers: &ProgramCheckers) -> Vec<Rc<dyn CompilerHost>> {
    let own = checkers.program.host();
    let mut hosts = vec![own.clone()];
    if !Rc::ptr_eq(own, &checkers.load_host) {
        hosts.push(checkers.load_host.clone());
    }
    hosts
}

/// Counts the live programs that use each host of `checkers`.
fn hold_hosts(checkers: &ProgramCheckers) {
    HOST_USERS.with(|users| {
        let mut users = users.borrow_mut();
        for host in used_hosts(checkers) {
            *users.entry(host_key(&host)).or_insert(0) += 1;
        }
    });
}

/// Undoes `hold_hosts`, then releases each host that no live program uses
/// now (Go: the GC frees the host with its last program). When that is the
/// load host, no live program shares the processed files of the load
/// either, so their resolver caches go too.
fn release_hosts(checkers: &ProgramCheckers) {
    let unused: Vec<Rc<dyn CompilerHost>> = HOST_USERS.with(|users| {
        let mut users = users.borrow_mut();
        used_hosts(checkers)
            .into_iter()
            .filter(|host| {
                let key = host_key(host);
                let count = users
                    .get_mut(&key)
                    .expect("a registered program holds its hosts");
                *count -= 1;
                if *count == 0 {
                    users.remove(&key);
                    return true;
                }
                false
            })
            .collect()
    });
    for host in unused {
        if Rc::ptr_eq(&host, &checkers.load_host) {
            checkers.program.release_resolver_caches();
        }
        host.release();
    }
}

/// The registry entry of `p`. Panics for a program that `new_program` or
/// `update_program` did not make, or that is released.
fn program_checkers(p: &NewProgram) -> Rc<ProgramCheckers> {
    PROGRAM_CHECKERS
        .with(|programs| programs.borrow().get(&program_key(p)).cloned())
        .expect("program was not made by ls_program::new_program, or it is released")
}

/// The program version of `p`.
pub fn program_version(p: &NewProgram) -> &'static GoProgram {
    program_checkers(p).version
}

/// Not in Go: true when the tables of `version` started from those of the
/// version it was updated from, because its frontend program replaced files
/// of that one in place (Go `ReuseProgram`, editfast1); false when they were
/// built from its files alone. Tests pin the path with it.
pub fn version_tables_reused(version: &'static GoProgram) -> bool {
    held_tables(version)
        .go
        .as_ref()
        .is_some_and(|go| go.from_old_tables)
}

/// The parsed file whose root is `file`, from any program made here that
/// is not released, or None. Go `*ast.SourceFile` is one object in every
/// program that has it; here the programs hold the `ParsedSourceFile`.
/// A file that is not published yet (Go `parser.ParseSourceFile` outside a
/// program) has the parse that `program::note_parsed_source_file` recorded
/// on this thread, and so does such a file after a publish that gave it no
/// program.
pub fn parsed_source_file(file: Node) -> Option<Rc<ParsedSourceFile>> {
    if !crate::ast::is_published(file.file_index()) {
        return super::go_frontend::unpublished_parsed_source_file(file.file_index())
            .filter(|parsed| parsed.root == file);
    }
    program_parsed_source_file(file)
        // PORT: bump B 2c config hand-off (api ext battery,
        // `getConfigSourceFile` event 3): the root config that the project
        // system parsed (Go `tsoptions.NewTsconfigSourceFileFromFilePath`).
        .or_else(|| {
            super::go_frontend::published_outside_parsed_source_file(file.file_index())
                .filter(|parsed| parsed.root == file)
        })
}

/// `parsed_source_file` for a file of a program made here that is not
/// released: None for a file that no such program has, also when this
/// thread has its parse from outside a program.
// PORT: Go sets `SourceFile.Hash` only for the files of the language
// server programs (project/parsecache.go `NewParseCache`,
// project/compilerhost.go `GetContentMappedSourceFiles`). The api encoder
// (`source_file_content_hash`) uses this to write Hash 0 for other parses.
pub fn program_parsed_source_file(file: Node) -> Option<Rc<ParsedSourceFile>> {
    let go_file = crate::ast::try_go_file(file.file_index())?;
    let path = tspath::Path(go_file.info.path.clone());
    let programs: Vec<Rc<NewProgram>> = PROGRAM_CHECKERS.with(|programs| {
        programs
            .borrow()
            .values()
            .map(|checkers| Rc::clone(&checkers.program))
            .collect()
    });
    programs.into_iter().find_map(|p| {
        p.get_source_file_by_path(&path)
            .filter(|parsed| parsed.root == file)
    })
}

// ---------------------------------------------------------------------------
// Current program
// ---------------------------------------------------------------------------

/// From `enter`: `p` is current on this thread while the guard lives, unless
/// a later guard that is still alive made another program current. It is
/// `!Send`, so it drops on the thread that made it.
#[must_use = "the program is current only while the guard lives"]
pub struct ProgramGuard {
    token: u64,
    version: &'static GoProgram,
    _not_send: std::marker::PhantomData<*const ()>,
}

/// Makes `p` the current program of this thread while the guard lives.
pub fn enter(p: &NewProgram) -> ProgramGuard {
    enter_version(program_version(p))
}

/// `enter` for a program version, also one that no `NewProgram` makes.
pub fn enter_version(version: &'static GoProgram) -> ProgramGuard {
    let token = NEXT_GUARD.with(|next| {
        let token = next.get();
        next.set(token + 1);
        token
    });
    GUARDS.with(|guards| {
        let mut guards = guards.borrow_mut();
        if guards.is_empty() {
            BEFORE_GUARDS.with(|before| before.set(try_prog()));
        }
        guards.push((token, version));
    });
    crate::core::set_thread_program(Some(version));
    ProgramGuard {
        token,
        version,
        _not_send: std::marker::PhantomData,
    }
}

impl ProgramGuard {
    /// A `Release` that drops this guard after `release` runs: the checker
    /// that `release` gives back runs with the program current until then.
    pub fn with_release(self, release: Release) -> Release {
        Release::new(move || {
            release.call();
            drop(self);
        })
    }
}

impl Drop for ProgramGuard {
    fn drop(&mut self) {
        let (current, still_entered) = GUARDS.with(|guards| {
            let mut guards = guards.borrow_mut();
            if let Some(i) = guards.iter().position(|&(token, _)| token == self.token) {
                guards.remove(i);
            }
            let current = match guards.last() {
                Some(&(_, version)) => Some(version),
                None => BEFORE_GUARDS.with(Cell::get),
            };
            let still_entered = guards
                .iter()
                .any(|&(_, version)| std::ptr::eq(version, self.version));
            (current, still_entered)
        });
        crate::core::set_thread_program(current);
        if !still_entered {
            release_if_pending(self.version);
        }
    }
}

// PORT: the project service's `ProgramHold` (`hold_program`), which kept a
// released program readable for a snapshot task, went with the project
// service (DEL-001).

/// True while a guard of `version` is alive on this thread.
fn is_entered(version: &'static GoProgram) -> bool {
    GUARDS.with(|guards| {
        guards
            .borrow()
            .iter()
            .any(|&(_, entered)| std::ptr::eq(entered, version))
    })
}

/// Releases `version` now when `release_program` released it while a
/// guard or a hold of it was alive. The caller dropped the last of them.
fn release_if_pending(version: &'static GoProgram) {
    let pending = RELEASE_PENDING.with(|pending| pending.borrow_mut().remove(&version.id));
    if let Some(key) = pending {
        release_now(key);
    }
}

// ---------------------------------------------------------------------------
// Program construction and release
// ---------------------------------------------------------------------------

// Go: compiler/program.go:314 NewProgram
// PORT: Go `opts.CreateCheckerPool` is the `create_checker_pool` argument.
// The program does not keep it (ts#64519).
// The frontend program parses with no current program, then becomes a
// program version of the process (`program::new_program_version`).
// PORT: Go runs `initCheckerPool` before `verifyCompilerOptions`. Here the
// pool is set up after the program is built. Neither step reads the other.
// #4712: Go `collectContentMapperOptionDiagnostics` runs when the program
// version is built (`go_frontend::content_mapper_option_diagnostics_of`).
pub fn new_program(opts: ProgramOptions) -> Rc<NewProgram> {
    let p = {
        let _scope = crate::core::enter_program(None);
        Rc::new(crate::frontend::compiler::new_program(opts))
    };
    let version = new_program_version(&p, None);
    init_checker_pool(&p, version, p.host().clone());
    p
}

// Go: compiler/program.go:336 UpdateProgram
// PORT: `NewProgram::update_program` builds the new program. It
// becomes a program version that shares the unchanged file versions of
// `p`, and gets its checker pool here. `create_module_resolver` goes to
// `NewProgram::update_program`; a
// Go nil `createModuleResolver` is `None` (ts#64299).
pub fn update_program(
    p: &NewProgram,
    changed_file_path: &tspath::Path,
    new_host: Rc<dyn CompilerHost>,
    create_module_resolver: Option<Rc<dyn Fn(module::ResolverOptions) -> Rc<dyn module::Resolver>>>,
) -> (Rc<NewProgram>, Option<Rc<ParsedSourceFile>>, bool) {
    let old = PROGRAM_CHECKERS.with(|programs| programs.borrow().get(&program_key(p)).cloned());
    let (result, new_file, reused) = {
        let _scope = crate::core::enter_program(None);
        p.update_program(changed_file_path, new_host, create_module_resolver)
    };
    let result = Rc::new(result);
    // A clone shares the old program's processed files (Go `UpdateProgram`),
    // so it uses the old load host too.
    let load_host = if reused {
        old.as_ref()
            .map_or_else(|| p.host().clone(), |old| old.load_host.clone())
    } else {
        result.host().clone()
    };
    let version = new_program_version(&result, old.map(|old| old.version));
    init_checker_pool(&result, version, load_host);
    (result, new_file, reused)
}

/// Go drops a program when no snapshot uses it (`programCounter.Deref`
/// returns true) and no request holds it. This is the snapshot part: the
/// checker pool of `p` and its program version are freed now, or when the
/// last guard or hold of `p` drops (a request that still runs on it, a
/// queued snapshot change task).
pub fn release_program(p: &NewProgram) {
    let Some(checkers) =
        PROGRAM_CHECKERS.with(|programs| programs.borrow().get(&program_key(p)).cloned())
    else {
        return;
    };
    if is_entered(checkers.version) {
        RELEASE_PENDING.with(|pending| {
            pending
                .borrow_mut()
                .insert(checkers.version.id, program_key(p))
        });
    } else {
        release_now(program_key(p));
    }
}

/// Removes the program with registry key `key` from the registry: the
/// registry's `Rc` of the program goes, and its checker pool goes once no
/// project holds it. It releases the program version and each host of
/// the program that no live program uses now, and frees the synthetic
/// nodes that this thread made while the version was current. The program
/// tables and the frontend program are freed after the answer
/// (`gostd::local::drop_later`), as Go's garbage collector frees them in
/// the background.
fn release_now(key: usize) {
    let Some(checkers) = PROGRAM_CHECKERS.with(|programs| programs.borrow_mut().remove(&key))
    else {
        return;
    };
    release_hosts(&checkers);
    let version = checkers.version;
    // The pool's checker goes before the release frees the synthetic nodes
    // that this thread made while the version was current.
    drop(checkers);
    crate::gostd::local::drop_later(Box::new(crate::program::release_program_later(version)));
}

// Go: compiler/program.go:456 initCheckerPool
// PORT: `load_host` is not in Go (`ProgramCheckers::load_host`).
fn init_checker_pool(
    p: &Rc<NewProgram>,
    version: &'static GoProgram,
    load_host: Rc<dyn CompilerHost>,
) {
    if !p.finished_processing {
        panic!("Program must finish processing files before initializing checker pool");
    }
    // PORT: the synthetic nodes and synthetic flow nodes that this thread
    // makes while `version` is current belong to it; the release frees them
    // (`program::release_program_later`).
    crate::ast::open_synthetic_owner_once(version.id);
    crate::checker::open_synthetic_flow_owner(version.id);
    let checkers = Rc::new(ProgramCheckers {
        program: Rc::clone(p),
        version,
        checker_pool: new_checker_pool(p),
        load_host,
    });
    hold_hosts(&checkers);
    PROGRAM_CHECKERS.with(|programs| {
        programs.borrow_mut().insert(program_key(p), checkers);
    });
}

// Go: checker/checker.go:936 NewChecker (the checker id)
// PORT: Go `NewChecker(program, tracer)` also returns the checker mutex; a
// pool here holds `Rc<RefCell<Checker>>` and the borrow is the lock. The
// tracer is dropped. Go `program.BindSourceFiles()` runs inside
// `Checker::new` (`bind_all`), with the program of `p` current.
// PORT: Go `c.id = nextCheckerID.Add(1)`. `Checker::new(index)` sets
// `id = index + 1`, so the index is the counter value before the add.
pub fn new_checker(p: &NewProgram) -> Checker {
    new_checker_for_version(program_version(p))
}

/// `new_checker` for a program version. Go `checker.NewChecker(program)`
/// takes any `checker.Program`, also one with no `NewProgram`.
pub fn new_checker_for_version(version: &'static GoProgram) -> Checker {
    let _program = enter_version(version);
    Checker::new(next_checker_index())
}

/// The next checker index (`Checker::new`): Go `nextCheckerID.Add(1) - 1`.
fn next_checker_index() -> usize {
    NEXT_CHECKER_ID.with(|next| {
        let id = next.get() + 1;
        next.set(id);
        (id - 1) as usize
    })
}

// ---------------------------------------------------------------------------
// Compiler checker pool (Go compiler/checkerpool.go)
// ---------------------------------------------------------------------------

// Go: compiler/checkerpool.go:28 checkerPool
// PORT: the pool of a `--singleThreaded` program: one checker (D-005), on
// the dispatch thread. Go's lock is the `RefCell` of the checker: a caller
// holds `borrow_mut` where Go holds the lock, and a second borrow panics
// where Go would block. Every file is associated with the one checker (Go
// `fileAssociations`). `tracing` is dropped.
pub struct CompilerCheckerPool {
    program: Rc<NewProgram>,
    checker: OnceCell<Rc<RefCell<Checker>>>,
}

// Go: compiler/checkerpool.go:305 newCheckerPool
// PORT: Go newCheckerPoolWithTracing (checkerpool.go:309) with one checker;
// tracing is dropped.
fn new_checker_pool(program: &Rc<NewProgram>) -> CompilerCheckerPool {
    CompilerCheckerPool {
        program: Rc::clone(program),
        checker: OnceCell::new(),
    }
}

impl CompilerCheckerPool {
    // Go: compiler/checkerpool.go:331 (*checkerPool).GetChecker, and
    // getCheckerForFileNonExclusive (:346), getCheckerForFileExclusive
    // (:351) and getCheckerNonExclusive (:362): the one checker, made by
    // `createCheckers` (:367) on first use.
    // PORT: Go locks the checker and returns the unlock. The lock is the
    // caller's borrow, so the release does nothing.
    fn get_checker(&self) -> (Rc<RefCell<Checker>>, Release) {
        let checker = self
            .checker
            .get_or_init(|| Rc::new(RefCell::new(new_checker(&self.program))));
        (Rc::clone(checker), Release::noop())
    }

    // Go: compiler/checkerpool.go:451 (*checkerPool).forEachCheckerParallel
    pub fn for_each_checker_parallel(&self, cb: &mut dyn FnMut(usize, &mut Checker)) {
        let (checker, _release) = self.get_checker();
        cb(0, &mut checker.borrow_mut());
    }

    // Go: compiler/checkerpool.go:464 (*checkerPool).GetGlobalDiagnostics
    pub fn get_global_diagnostics(&self) -> Vec<Diagnostic> {
        let (checker, _release) = self.get_checker();
        let global_diagnostics = checker.borrow_mut().get_global_diagnostics();
        sort_and_deduplicate_diagnostics(global_diagnostics)
    }

    // Go: compiler/checkerpool.go:476 (*checkerPool).forEachCheckerGroupDo
    // The one checker visits the files in their order.
    fn for_each_checker_group_do(
        &self,
        files: &[Node],
        cb: &mut dyn FnMut(&mut Checker, usize, Node),
    ) {
        let (checker, _release) = self.get_checker();
        let mut checker = checker.borrow_mut();
        for (i, &file) in files.iter().enumerate() {
            cb(&mut checker, i, file);
        }
    }
}

// ---------------------------------------------------------------------------
// Program checker access (Go compiler/program.go:445-492)
// ---------------------------------------------------------------------------

// Go: compiler/program.go:600 BindSourceFiles
// PORT: the Rust binder binds every file of the program version into one
// arena (`program::bind_all`). A file version that an earlier version
// bound is not bound again.
// Go builds the include processor diagnostics at the first read, which in
// the project system comes after this bind (project.go:598), so their file
// format lines read the bound CommonJS indicator. They are built here, for
// the checker (`go_frontend::fill_include_diagnostics`).
pub fn bind_source_files(p: &NewProgram) {
    let _program = enter(p);
    bind_all();
    super::go_frontend::fill_include_diagnostics(p);
}

// PORT: each `get_type_checker*` function makes the program of `p` current
// until the returned release runs (see the module comment), so the caller
// uses the checker with its program current.

// Go: compiler/program.go:616 GetTypeChecker
// Return the type checker associated with the program.
pub fn get_type_checker(p: &NewProgram) -> (Rc<RefCell<Checker>>, Release) {
    let program = enter(p);
    let (checker, release) = program_checkers(p).checker_pool.get_checker();
    (checker, program.with_release(release))
}

// Go: compiler/program.go:623 ForEachCheckerParallel
pub fn for_each_checker_parallel(p: &NewProgram, cb: &mut dyn FnMut(usize, &mut Checker)) {
    let _program = enter(p);
    program_checkers(p)
        .checker_pool
        .for_each_checker_parallel(cb);
}

// Go: compiler/program.go:633 GetTypeCheckerForFile
// Return a checker for the given file. We may have multiple checkers in concurrent scenarios and this
// method returns the checker that was tasked with checking the file. Note that it isn't possible to mix
// types obtained from different checkers, so only non-type data (such as diagnostics or string
// representations of types) should be obtained from checkers returned by this method.
// PORT: Go's context argument went with the threads (DEL-006); every file
// has the one checker.
pub fn get_type_checker_for_file(p: &NewProgram, file: Node) -> (Rc<RefCell<Checker>>, Release) {
    let _ = file;
    get_type_checker(p)
}

// Go: compiler/program.go:642 GetTypeCheckerForFileExclusive
// Return a checker for the given file, locked to the current thread to prevent data races from multiple threads
// accessing the same checker. The lock will be released when the `done` function is called.
pub fn get_type_checker_for_file_exclusive(
    p: &NewProgram,
    file: Node,
) -> (Rc<RefCell<Checker>>, Release) {
    get_type_checker_for_file(p, file)
}

// ---------------------------------------------------------------------------
// Diagnostics (Go compiler/program.go:534-712 and 1290-1420)
// ---------------------------------------------------------------------------
//
// PORT: the per-file bodies that already exist in program.rs for the
// current program are called from here: `get_semantic_diagnostics_with_checker`
// (Go program.go:1315 getSemanticDiagnosticsWithChecker),
// `get_bind_and_check_diagnostics_with_checker` (:1325),
// `get_diagnostics_with_preceding_directives` (:1359),
// `get_suggestion_diagnostics_with_checker` (:1410) and
// `get_additional_js_syntactic_diagnostics` (:618). They read the file data
// of the current program; each public function here makes `p` current.
// Go's context argument went with the threads (DEL-006).

/// Go `p.files` as file nodes.
fn source_file_nodes(p: &NewProgram) -> Vec<Node> {
    p.files.iter().map(|file| file.root).collect()
}

// Go: compiler/program.go:696 collectDiagnostics
// collectDiagnostics collects diagnostics from a single file or all files.
// If sourceFile is non-nil, returns diagnostics for just that file.
// If sourceFile is nil, returns diagnostics for all files in the program.
fn collect_diagnostics(
    p: &NewProgram,
    source_file: Node,
    collect: &mut dyn FnMut(Node) -> Vec<Diagnostic>,
) -> Vec<Diagnostic> {
    let result = if source_file.is_some() {
        collect(source_file)
    } else {
        let diagnostics = collect_diagnostics_from_files(&source_file_nodes(p), collect);
        diagnostics.into_iter().flatten().collect()
    };
    // #4712
    filter_and_sort_diagnostics(result)
}

// Go: compiler/program.go:707 collectDiagnosticsFromFiles
// PORT: Go's single-threaded WorkGroup (D-005) runs the last queued file
// first (core/workgroup.go:66-88). The collects are independent reads of
// each file, so the port runs them in file order with the same result.
fn collect_diagnostics_from_files(
    source_files: &[Node],
    collect: &mut dyn FnMut(Node) -> Vec<Diagnostic>,
) -> Vec<Vec<Diagnostic>> {
    source_files.iter().map(|&file| collect(file)).collect()
}

// Go: compiler/program.go:724 collectCheckerDiagnostics
// collectCheckerDiagnostics collects diagnostics from a single file or all files,
// using a callback that receives the checker for each file.
fn collect_checker_diagnostics(
    p: &NewProgram,
    source_file: Node,
    collect: &mut dyn FnMut(&mut Checker, Node) -> Vec<Diagnostic>,
) -> Vec<Diagnostic> {
    if source_file.is_some() {
        if skip_type_checking(p, source_file, false) {
            return Vec::new();
        }
        let (c, done) = get_type_checker_for_file_exclusive(p, source_file);
        let result = collect(&mut c.borrow_mut(), source_file);
        done.call();
        // #4712
        return filter_and_sort_diagnostics(result);
    }
    let diagnostics = collect_checker_diagnostics_from_files(p, &source_file_nodes(p), collect);
    filter_and_sort_diagnostics(diagnostics.into_iter().flatten().collect())
}

// Go: compiler/program.go:749 collectCheckerDiagnosticsFromFiles
// collectCheckerDiagnosticsFromFiles collects checker diagnostics for a list of files.
fn collect_checker_diagnostics_from_files(
    p: &NewProgram,
    source_files: &[Node],
    collect: &mut dyn FnMut(&mut Checker, Node) -> Vec<Diagnostic>,
) -> Vec<Vec<Diagnostic>> {
    let mut diagnostics: Vec<Vec<Diagnostic>> = vec![Vec::new(); source_files.len()];
    program_checkers(p).checker_pool.for_each_checker_group_do(
        source_files,
        &mut |c, file_index, file| {
            diagnostics[file_index] = collect(c, file);
        },
    );
    diagnostics
}

// Go: compiler/program.go:772 GetSyntacticDiagnostics
pub fn get_syntactic_diagnostics(p: &NewProgram, source_file: Node) -> Vec<Diagnostic> {
    let _program = enter(p);
    let options = p.options();
    collect_diagnostics(p, source_file, &mut |file| {
        let info = source_file_info(file);
        let mut diags: Vec<Diagnostic> = info
            .diagnostics
            .iter()
            .chain(info.js_diagnostics.iter())
            .cloned()
            .collect();
        // For JS files that won't be checked by the checker (no checkJs/ts-check), we need
        // program-level syntactic checks that require compiler options. This mirrors Strada's
        // getJSSyntacticDiagnosticsForFile in program.ts.
        if is_source_file_js(file) && !is_check_js_enabled_for_file(file, options) {
            diags.extend(get_additional_js_syntactic_diagnostics(file, options));
        }
        diags
    })
}

// Go: compiler/program.go:816 GetBindDiagnostics
// PORT: Go binds only `sourceFile` when it is set, else every file. The
// Rust binder binds every file of the program version into one arena, so
// both cases bind all files.
pub fn get_bind_diagnostics(p: &NewProgram, source_file: Node) -> Vec<Diagnostic> {
    let _program = enter(p);
    bind_source_files(p);
    collect_diagnostics(p, source_file, &mut |file| {
        file_bind_data(file).bind_diagnostics.clone()
    })
}

// Go: compiler/program.go:827 GetSemanticDiagnostics
pub fn get_semantic_diagnostics(p: &NewProgram, source_file: Node) -> Vec<Diagnostic> {
    let _program = enter(p);
    collect_checker_diagnostics(p, source_file, &mut |c, file| {
        get_semantic_diagnostics_with_checker(c, file)
    })
}

// PORT: Go `GetSemanticDiagnosticsForIncremental` (program.go:833) served
// the incremental program, which went with the command line (DEL-004).

// Go: compiler/program.go:844 GetSuggestionDiagnostics
pub fn get_suggestion_diagnostics(p: &NewProgram, source_file: Node) -> Vec<Diagnostic> {
    let _program = enter(p);
    collect_checker_diagnostics(p, source_file, &mut |c, file| {
        get_suggestion_diagnostics_with_checker(c, file)
    })
}

// Go: compiler/program.go:848 GetProgramDiagnostics
pub fn get_program_diagnostics(p: &NewProgram) -> Vec<Diagnostic> {
    let _program = enter(p);
    let mut diagnostics = p.program_diagnostics.clone();
    // PORT: Go adds the content mapper diagnostics here (#4712); DEL-001
    // deleted the content mappers.
    diagnostics.extend(
        p.include_processor
            .get_diagnostics(p)
            .borrow_mut()
            .get_global_diagnostics(),
    );
    sort_and_deduplicate_diagnostics(diagnostics)
}

// Go: compiler/program.go:869 GetIncludeProcessorDiagnostics
pub fn get_include_processor_diagnostics(p: &NewProgram, source_file: Node) -> Vec<Diagnostic> {
    let _program = enter(p);
    if skip_type_checking(p, source_file, false) {
        return Vec::new();
    }
    // #4825: keyed by the source file, not its name.
    let diagnostics = p
        .include_processor
        .get_diagnostics(p)
        .borrow_mut()
        .get_diagnostics_for_file(source_file);
    let (filtered, _) = get_diagnostics_with_preceding_directives(source_file, diagnostics);
    filtered
}

// Go: compiler/program.go:877 SkipTypeChecking
// PORT: Go also skips a source file of a project reference
// (`IsSourceFromProjectReference`); DEL-012 deleted project references.
pub fn skip_type_checking(p: &NewProgram, source_file: Node, ignore_no_check: bool) -> bool {
    let _program = enter(p);
    let options = p.options();
    let info = source_file_info(source_file);
    let path = tspath::Path(info.path.clone());
    (!ignore_no_check && options.no_check.is_true())
        || options.skip_lib_check.is_true() && info.is_declaration_file
        || options.skip_default_lib_check.is_true() && p.is_source_file_default_library(&path)
        || !can_include_bind_and_check_diagnostics(p, source_file)
}

// Go: compiler/program.go:885 canIncludeBindAndCheckDiagnostics
fn can_include_bind_and_check_diagnostics(p: &NewProgram, source_file: Node) -> bool {
    let info = source_file_info(source_file);
    if info.check_js_directive.is_some_and(|d| !d.enabled) {
        return false;
    }

    // #4712: no ScriptKindExternal.
    if info.script_kind == ScriptKind::TS || info.script_kind == ScriptKind::TSX {
        return true;
    }

    let is_js = info.script_kind == ScriptKind::JS || info.script_kind == ScriptKind::JSX;
    let is_check_js = is_js && is_check_js_enabled_for_file(source_file, p.options());
    let is_plain_js = is_plain_js_file(source_file, p.options().check_js);

    // By default, only type-check .ts, .tsx, plain JS, and checked JS
    // - plain JS: .js files with no // ts-check and checkJs: undefined
    // - check JS: .js files with either // ts-check or checkJs: true
    // #4712: no ScriptKindDeferred.
    is_plain_js || is_check_js
}

// Go: compiler/program.go:1492 GetGlobalDiagnostics
pub fn get_global_diagnostics(p: &NewProgram) -> Vec<Diagnostic> {
    let _program = enter(p);
    if p.files.is_empty() {
        return Vec::new();
    }
    program_checkers(p).checker_pool.get_global_diagnostics()
}

// PORT: Go `GetDeclarationDiagnostics`, `getDeclarationDiagnosticsForFile`,
// `Program.Emit` and `HandleNoEmitOptions` (program.go:1504, :1655, :1903,
// :2012) and `newEmitHost` (emitHost.go:39) went with emit (DEL-003).

// Go: compiler/program.go:1822 IsGlobalTypingsFile
pub fn is_global_typings_file(p: &NewProgram, file_name: &str) -> bool {
    if !tspath::is_declaration_file_name(file_name) {
        return false;
    }
    // ts#64159 (program.go:1826): Go tests rooted paths with the file
    // system's case sensitivity (`CaseSensitivity.ContainsPath`). The
    // typings location and the program's file names are rooted.
    tspath::contains_rooted_path(
        &p.get_global_typings_cache_location(),
        file_name,
        p.use_case_sensitive_file_names(),
    )
}
