//! The Go checker pool of one checker (Go `compiler/checkerpool.go`) and the
//! diagnostics pipeline of a program (Go `compiler/program.go` diagnostics,
//! the non-pretty formatter of `diagnosticwriter.go`). They are above the
//! program crate because they make and read the checker. This module
//! re-exports the program crate's `program`, so `crate::program::` names the
//! `Program` methods too.
//!
//! Use: `let program = Program::load(options)?;`, then
//! `let mut pool = CheckerPool::new(&program);` and the diagnostics functions
//! below. A `Program` owns everything of its compilation, and its drop frees
//! what its checker made, after the pool that borrows it is gone.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::dbg_macro,
    clippy::exit,
    clippy::string_slice,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]

use crate::frontend::tspath;
use crate::prelude::*;
use submilli_tsc_core::budget::Counter;
use submilli_tsc_core::hashing::KeyedHashMap;
pub use submilli_tsc_program::program::*;

// ---------------------------------------------------------------------------
// The checker (Go compiler/checkerpool.go with one checker)
// PORT: one program is checked by one checker on the caller's thread
// (D-005): Go's pool of a `--singleThreaded` program (`checkerCount = 1`,
// checkerpool.go:310), whose work groups run on the calling goroutine. Every
// file is associated with that checker (Go `fileAssociations`), and Go's
// association split (checkerpool.go:383, only for two checkers or more) is
// not needed.
// ---------------------------------------------------------------------------

/// Go `checkerPool` with its one checker, which the caller holds next to the
/// `Program` it borrows: a `Program` that held it would borrow itself. Go makes
/// the checkers at their first use, so a program with syntactic errors never
/// binds; the pool keeps that order.
pub struct CheckerPool<'a> {
    program: &'a Program,
    // SUBMILLI INTERVENTION (O-137): the reads the checker takes as holding
    // `undefined`, until it is made (`CheckerPool::with_undefined_reads`,
    // row `missing-read-storage`); Go: compiler/checkerpool.go:checkerPool
    undefined_reads: FxHashSet<Node>,
    // SUBMILLI INTERVENTION (D-1626): whether the checker reads the value of
    // `Object.assign` by a key as TypeScript does
    // (`CheckerPool::with_typescripts_reads`, rows
    // `object-assign-record-source`, O-596, and
    // `object-assign-instance-source`, O-217); Go:
    // compiler/checkerpool.go:checkerPool
    has_typescripts_reads: bool,
    // SUBMILLI INTERVENTION (D-1686): what a check before told of the values
    // of `Object.assign`, until the checker is made
    // (`CheckerPool::with_told_values`, row `object-assign-record-source`,
    // O-596); Go: compiler/checkerpool.go:checkerPool
    told_values: Option<ToldValues>,
    // PERF: boxed, as `Checker` is large and the pool moves with its holder.
    checker: Option<Box<Checker<'a>>>,
}

impl<'a> CheckerPool<'a> {
    /// A pool with no checker yet.
    #[must_use]
    pub fn new(program: &'a Program) -> Self {
        // SUBMILLI INTERVENTION (O-137): no read of `undefined`; Go:
        // compiler/checkerpool.go:newCheckerPool
        Self::with_undefined_reads(program, FxHashSet::default())
    }

    // SUBMILLI INTERVENTION (O-137): the pool of a program checked again,
    // which its checks before leave as it was loaded and bound; Go:
    // compiler/checkerpool.go:newCheckerPool
    /// A pool with no checker yet, whose checker takes each of the reads
    /// `undefined_reads` as holding `undefined` beside its flow type (row
    /// `missing-read-storage`, `Checker::take_undefined_reads`).
    #[must_use]
    pub fn with_undefined_reads(program: &'a Program, undefined_reads: FxHashSet<Node>) -> Self {
        CheckerPool {
            program,
            undefined_reads,
            has_typescripts_reads: false,
            told_values: None,
            checker: None,
        }
    }

    // SUBMILLI INTERVENTION (D-1626): the pool of a program that is checked
    // again for TypeScript's own errors; Go:
    // compiler/checkerpool.go:newCheckerPool
    /// A pool with no checker yet, whose checker types a read by a key of the
    /// value of `Object.assign` as TypeScript does, and not by the rows
    /// `object-assign-record-source` and `object-assign-instance-source`
    /// (`Checker::read_as_typescript`): what it finds is TypeScript's error,
    /// and nothing is lowered of it.
    #[must_use]
    pub fn with_typescripts_reads(program: &'a Program) -> Self {
        CheckerPool {
            has_typescripts_reads: true,
            ..Self::new(program)
        }
    }

    // SUBMILLI INTERVENTION (D-1686): the pool of a program that is checked
    // again as its types tell what the check before guessed; Go:
    // compiler/checkerpool.go:newCheckerPool
    /// The pool, with no checker yet, whose checker is given what the checks of
    /// the program before told of the values of `Object.assign`, if one did
    /// (row `object-assign-record-source`,
    /// `Checker::values_for_another_check`).
    #[must_use]
    pub fn with_told_values(self, told_values: Option<ToldValues>) -> Self {
        CheckerPool {
            told_values,
            ..self
        }
    }

    /// The program of the pool.
    #[must_use]
    pub fn program(&self) -> &'a Program {
        self.program
    }

    // Go: compiler/checkerpool.go:367 createCheckers (one `checker.NewChecker`)
    /// The checker of the program, made first when it has none: the program
    /// binds (Go `NewChecker` binds the program), the include processor
    /// diagnostics are built (Go builds them at their first read, which comes
    /// after that bind), and the checker is made.
    pub fn checker(&mut self) -> &mut Checker<'a> {
        let program = self.program;
        let undefined_reads = &mut self.undefined_reads;
        let has_typescripts_reads = self.has_typescripts_reads;
        let told_values = &mut self.told_values;
        self.checker.get_or_insert_with(|| {
            bind_all(program);
            publish::fill_include_diagnostics(program);
            let mut checker = Box::new(Checker::new(program, 0));
            // SUBMILLI INTERVENTION (O-137): the reads the pool was made
            // with; Go: compiler/checkerpool.go:createCheckers
            checker.take_undefined_reads(std::mem::take(undefined_reads));
            // SUBMILLI INTERVENTION (D-1626): whether a read by a key is
            // TypeScript's; Go: compiler/checkerpool.go:createCheckers
            if has_typescripts_reads {
                checker.read_as_typescript();
            }
            // SUBMILLI INTERVENTION (D-1686): what the check before told; Go:
            // compiler/checkerpool.go:createCheckers
            if let Some(told) = told_values.take() {
                checker.take_told_values(told);
            }
            checker
        })
    }
}

// PORT: replaces Go's checker mutex. Lends the checker of the pool to `f`.
pub fn with_checker<'a, R>(pool: &mut CheckerPool<'a>, f: impl FnOnce(&mut Checker<'a>) -> R) -> R {
    f(pool.checker())
}

// Go: compiler/checkerpool.go:346 getCheckerForFileNonExclusive
// PORT: Go returns the checker and a release function. Here the checker is
// lent to `f` for the call (`with_checker`); every file has the one
// checker.
pub fn with_type_checker_for_file<'a, R>(
    pool: &mut CheckerPool<'a>,
    file: Node,
    f: impl FnOnce(&mut Checker<'a>) -> R,
) -> R {
    let _ = file;
    with_checker(pool, f)
}

// Go: compiler/checkerpool.go:451 forEachCheckerParallel
pub fn for_each_checker_parallel<'a, R>(
    pool: &mut CheckerPool<'a>,
    cb: fn(usize, &mut Checker<'a>) -> R,
) -> Vec<R> {
    vec![with_checker(pool, |checker| cb(0, checker))]
}

// Go: compiler/checkerpool.go:464 GetGlobalDiagnostics
fn pool_get_global_diagnostics(pool: &mut CheckerPool<'_>) -> Vec<Diagnostic> {
    let ast = pool.program().ast();
    sort_and_deduplicate_diagnostics(
        ast,
        with_checker(pool, |checker| checker.get_global_diagnostics()),
    )
}

// Go: compiler/checkerpool.go:476 forEachCheckerGroupDo
// PORT: returns the results of `cb` by file position instead of passing the
// position to `cb`. The one checker visits the files in their order.
fn for_each_checker_group_do<'a>(
    pool: &mut CheckerPool<'a>,
    files: &[Node],
    cb: fn(&'a Program, &mut Checker<'a>, Node) -> Vec<Diagnostic>,
) -> Vec<Vec<Diagnostic>> {
    let program = pool.program();
    with_checker(pool, |checker| {
        files
            .iter()
            .map(|&file| cb(program, checker, file))
            .collect()
    })
}

// ---------------------------------------------------------------------------
// Diagnostics (Go compiler/program.go)
// ---------------------------------------------------------------------------

// Go: compiler/program.go:696 collectDiagnostics
// PORT: the per-file work runs serially (D-005).
fn collect_diagnostics(
    program: &Program,
    file: Node,
    collect: &mut dyn FnMut(Node) -> Vec<Diagnostic>,
) -> Vec<Diagnostic> {
    let result = if file.is_some() {
        collect(file)
    } else {
        source_files(program)
            .into_iter()
            .flat_map(&mut *collect)
            .collect()
    };
    // #4712
    filter_and_sort_diagnostics(program.ast(), result)
}

// Go: compiler/program.go:724 collectCheckerDiagnostics
/// Collects diagnostics for one file (or all files when `file` is nil) with
/// the checker that owns each file. The bin uses this to guard each file.
pub fn collect_checker_diagnostics_with<'a>(
    pool: &mut CheckerPool<'a>,
    file: Node,
    collect: fn(&'a Program, &mut Checker<'a>, Node) -> Vec<Diagnostic>,
) -> Vec<Diagnostic> {
    let program = pool.program();
    let ast = program.ast();
    if file.is_some() {
        if skip_type_checking(program, file, false) {
            return Vec::new();
        }
        let result = with_type_checker_for_file(pool, file, move |c| collect(program, c, file));
        // #4712
        return filter_and_sort_diagnostics(ast, result);
    }
    let files = source_files(program);
    let diagnostics = collect_checker_diagnostics_from_files(pool, &files, collect);
    filter_and_sort_diagnostics(ast, diagnostics.into_iter().flatten().collect())
}

// Go: compiler/program.go:732 filterAndSortDiagnostics (#4712)
// PORT: Go first drops a "reports unnecessary" diagnostic that lies in the
// synthesized code of a content-mapped file; DEL-001 deleted the content
// mappers, so no diagnostic is dropped.
fn filter_and_sort_diagnostics(ast: &Ast, diags: Vec<Diagnostic>) -> Vec<Diagnostic> {
    sort_and_deduplicate_diagnostics(ast, diags)
}

// Go: compiler/program.go:749 collectCheckerDiagnosticsFromFiles
fn collect_checker_diagnostics_from_files<'a>(
    pool: &mut CheckerPool<'a>,
    source_files: &[Node],
    collect: fn(&'a Program, &mut Checker<'a>, Node) -> Vec<Diagnostic>,
) -> Vec<Vec<Diagnostic>> {
    for_each_checker_group_do(pool, source_files, collect)
}

// Go: compiler/program.go:772 GetSyntacticDiagnostics
pub fn get_syntactic_diagnostics(program: &Program, source_file: Node) -> Vec<Diagnostic> {
    let ast = program.ast();
    collect_diagnostics(program, source_file, &mut |file| {
        let info = source_file_info(ast, file);
        info.diagnostics.iter().cloned().collect()
    })
}

// Go: compiler/program.go:816 GetBindDiagnostics
// PORT: Go binds one file when given one. The Rust binder binds every file
// of the program into one arena, so this always binds all files.
pub fn get_bind_diagnostics(program: &Program, source_file: Node) -> Vec<Diagnostic> {
    bind_all(program);
    let ast = program.ast();
    collect_diagnostics(program, source_file, &mut |file| {
        file_bind_data(ast, file).bind_diagnostics.clone()
    })
}

// Go: compiler/program.go:827 GetSemanticDiagnostics
// PORT: Go's context argument went with the threads (DEL-006); Go tsc
// passes context.Background() (execute/tsc/emit.go:76).
pub fn get_semantic_diagnostics(pool: &mut CheckerPool<'_>, source_file: Node) -> Vec<Diagnostic> {
    collect_checker_diagnostics_with(pool, source_file, get_semantic_diagnostics_with_checker)
}

// PORT: Go `GetSemanticDiagnosticsForIncremental` (program.go:833) served
// the incremental program, which went with the command line (DEL-004).

// Go: compiler/program.go:844 GetSuggestionDiagnostics
pub fn get_suggestion_diagnostics(
    pool: &mut CheckerPool<'_>,
    source_file: Node,
) -> Vec<Diagnostic> {
    collect_checker_diagnostics_with(pool, source_file, get_suggestion_diagnostics_with_checker)
}

// Go: compiler/program.go:848 GetProgramDiagnostics
pub fn get_program_diagnostics(program: &Program) -> Vec<Diagnostic> {
    let ast = program.ast();
    // Go builds the include processor diagnostics here.
    program.include_processor.mark_diagnostics_read();
    publish::fill_include_diagnostics(program);
    let mut diagnostics = program.program_diagnostics.clone();
    // PORT: Go adds the content mapper diagnostics here (#4712); DEL-001
    // deleted the content mappers.
    diagnostics.extend(
        program
            .include_processor
            .with_diagnostics(ast, program, |collection| {
                collection.get_global_diagnostics(ast)
            })
            .unwrap_or_default(),
    );
    sort_and_deduplicate_diagnostics(ast, diagnostics)
}

// Go: compiler/program.go:869 GetIncludeProcessorDiagnostics
pub fn get_include_processor_diagnostics(program: &Program, source_file: Node) -> Vec<Diagnostic> {
    if skip_type_checking(program, source_file, false) {
        return Vec::new();
    }
    let diagnostics = publish::get_include_processor_diagnostics(program, source_file);
    let (filtered, _) =
        get_diagnostics_with_preceding_directives(program, source_file, diagnostics);
    filtered
}

// Go: compiler/program.go:877 SkipTypeChecking
// PORT: Go also skips a source file of a project reference
// (`IsSourceFromProjectReference`); DEL-012 deleted project references.
pub fn skip_type_checking(program: &Program, source_file: Node, ignore_no_check: bool) -> bool {
    let ast = program.ast();
    let options = program.options();
    let info = source_file_info(ast, source_file);
    (!ignore_no_check && options.no_check.is_true())
        || options.skip_lib_check.is_true() && info.is_declaration_file
        || options.skip_default_lib_check.is_true()
            && is_source_file_default_library(program, &info.path)
        || !can_include_bind_and_check_diagnostics(program, source_file)
}

// Go: compiler/program.go:885 canIncludeBindAndCheckDiagnostics
fn can_include_bind_and_check_diagnostics(program: &Program, source_file: Node) -> bool {
    let ast = program.ast();
    let info = source_file_info(ast, source_file);
    // SUBMILLI INTERVENTION (O-10): in `submilli` mode a `// @ts-nocheck`
    // suppresses nothing (row `suppression-directives`): its file is
    // checked as any other, and the layer's rule warns at the pragma;
    // Go: compiler/program.go:canIncludeBindAndCheckDiagnostics.
    let inert = program.options().submilli_scope().is_some();
    if info.check_js_directive.is_some_and(|d| !d.enabled) && !inert {
        return false;
    }
    // #4712: no ScriptKindExternal, no ScriptKindDeferred.
    info.script_kind == ScriptKind::TS
}

// Go: compiler/program.go:1492 GetGlobalDiagnostics
/// Sends one job to each checker of the program and waits for them.
/// Each checker runs it after the jobs sent to it before, so the read sees
/// what those jobs added.
pub fn get_global_diagnostics(pool: &mut CheckerPool<'_>) -> Vec<Diagnostic> {
    if source_file_order(pool.program()).is_empty() {
        return Vec::new();
    }
    pool_get_global_diagnostics(pool)
}

// PORT: Go `GetDeclarationDiagnostics` and `getDeclarationDiagnosticsForFile`
// (program.go:1504, :1655) run the declaration emit transform, which went
// with emit (DEL-003).

// Go: compiler/emitter.go:549 isSourceFileNotJson
fn is_source_file_not_json(ast: &Ast, file: Node) -> bool {
    !is_json_source_file(ast, file)
}

// PORT: Go `getDeclarationDiagnostics` (emitter.go:553) and `emitHost`
// (emitHost.go) went with emit (DEL-003).

// Go: compiler/program.go:1517 getSemanticDiagnosticsWithChecker
// PORT: Go's context argument went with the threads (DEL-006), here and
// in the two functions below.
pub fn get_semantic_diagnostics_with_checker(
    program: &Program,
    c: &mut Checker<'_>,
    source_file: Node,
) -> Vec<Diagnostic> {
    let mut diags = get_bind_and_check_diagnostics_with_checker(
        program,
        c,
        source_file,
        false, /*includeDeferredGlobals*/
    );
    diags.extend(get_include_processor_diagnostics(program, source_file));
    diags
}

// Go: compiler/program.go:1527 getBindAndCheckDiagnosticsWithChecker
// getBindAndCheckDiagnosticsWithChecker gets semantic diagnostics for a single file using a
// caller-provided checker, including bind diagnostics, checker diagnostics, and handling
// of @ts-ignore/@ts-expect-error directives.
pub fn get_bind_and_check_diagnostics_with_checker(
    program: &Program,
    file_checker: &mut Checker<'_>,
    source_file: Node,
    include_deferred_globals: bool,
) -> Vec<Diagnostic> {
    let ast = program.ast();
    if skip_type_checking(program, source_file, false) {
        return Vec::new();
    }
    let previous_globals = if include_deferred_globals {
        file_checker.get_global_diagnostics()
    } else {
        Vec::new()
    };

    // Checker creation forces binding, so bind diagnostics will be populated.
    bind_all(program);
    let mut diags = file_bind_data(ast, source_file).bind_diagnostics.clone();
    diags.extend(file_checker.get_diagnostics_exported(source_file));

    if include_deferred_globals {
        let current_globals = file_checker.get_global_diagnostics();
        if current_globals.len() > previous_globals.len() {
            for diagnostic in current_globals {
                let (_, found) = crate::gostd::slices::binary_search_func(
                    &previous_globals,
                    &diagnostic,
                    |previous: &Diagnostic, diagnostic: &&Diagnostic| {
                        compare_diagnostics(ast, previous, diagnostic)
                    },
                );
                if !found {
                    diags.push(diagnostic);
                }
            }
        }
    }

    let (mut filtered, directives_by_line) =
        get_diagnostics_with_preceding_directives(program, source_file, diags);
    for directive in directives_by_line.values() {
        // Above we changed all used directive kinds to @ts-ignore, so any @ts-expect-error directives that
        // remain are unused and thus errors.
        if directive.kind == CommentDirectiveKind::EXPECT_ERROR {
            filtered.push(new_diagnostic(
                source_file,
                directive.loc,
                diag::Unused_ts_expect_error_directive,
                Vec::new(),
            ));
        }
    }
    // PORT: Go applies the content mapper diagnostic directives here
    // (#4712); DEL-001 deleted the content mappers.
    filtered
}

// Go: compiler/program.go:1616 getDiagnosticsWithPrecedingDirectives
// PORT: Go returns a map by line; its iteration order is random and the
// caller sorts the result later. A BTreeMap gives a fixed order.
// SUBMILLI INTERVENTION (O-10): in `submilli` mode a diagnostic a
// `// @ts-ignore` or `// @ts-expect-error` covers is kept (row
// `suppression-directives`: a directive suppresses nothing); the directive
// is still marked used, so an unused `@ts-expect-error` is the pin's
// TS2578 in both modes, and the layer's rule warns at each directive and
// names the row on each error kept; the function takes the program for its
// mode; Go: compiler/program.go:getDiagnosticsWithPrecedingDirectives.
fn get_diagnostics_with_preceding_directives(
    program: &Program,
    source_file: Node,
    diags: Vec<Diagnostic>,
) -> (
    Vec<Diagnostic>,
    std::collections::BTreeMap<i32, CommentDirective>,
) {
    let ast = program.ast();
    let inert = program.options().submilli_scope().is_some();
    let mut directives_by_line = std::collections::BTreeMap::new();
    let info = source_file_info(ast, source_file);
    if info.comment_directives.is_empty() {
        return (diags, directives_by_line);
    }
    // Build map of directives by line number
    for directive in &info.comment_directives {
        let line = get_ecma_line_of_position(ast, source_file, directive.loc.pos());
        directives_by_line.insert(line, *directive);
    }
    let line_starts = &*get_ecma_line_starts(ast, source_file);
    let text = source_file_text(ast, source_file);
    let mut filtered = Vec::with_capacity(diags.len());
    for diagnostic in diags {
        let mut ignore_diagnostic = false;
        if diagnostic.file != source_file {
            filtered.push(diagnostic);
            continue;
        }
        let mut line = compute_line_of_position(line_starts, diagnostic.pos).saturating_sub(1);
        while line >= 0 {
            // If line contains a @ts-ignore or @ts-expect-error directive, ignore this diagnostic and change
            // the directive kind to @ts-ignore to indicate it was used.
            if let Some(directive) = directives_by_line.get_mut(&line) {
                ignore_diagnostic = true;
                directive.kind = CommentDirectiveKind::IGNORE;
                break;
            }
            // Stop searching backwards when we encounter a line that isn't blank or a comment.
            // The line is in the map: `compute_line_of_position` gives one.
            let line_start = usize::try_from(line)
                .ok()
                .and_then(|line| line_starts.get(line))
                .and_then(|&start| usize::try_from(start).ok());
            // Each line walked back over costs `DIRECTIVE_LINE_STEP_UNITS` and
            // the bytes the check reads (its leading blanks) to
            // `Counter::LineWalk`: n diagnostics on a line below B blank or
            // comment lines walked n × B lines (SAF-006, D-076). Past the
            // allowance, and once the budget holds a failure, the walk stops.
            let read = line_start
                .and_then(|start| text.as_bytes().get(start..))
                .map_or(0, |rest| {
                    rest.iter()
                        .take_while(|&&b| b == b' ' || b == b'\t')
                        .count()
                })
                .saturating_add(DIRECTIVE_LINE_STEP_UNITS);
            if ast
                .budget()
                .charge(Counter::LineWalk, u64::try_from(read).unwrap_or(u64::MAX))
                .is_err()
            {
                break;
            }
            if !line_start.is_some_and(|start| is_comment_or_blank_line(&text, start)) {
                break;
            }
            line = line.saturating_sub(1);
        }
        if !ignore_diagnostic || inert {
            filtered.push(diagnostic);
        }
    }
    (filtered, directives_by_line)
}

/// The units of `Counter::LineWalk` that one line of the walk back to a
/// comment directive costs beside the blanks it reads: a step (the line
/// lookup and the directive map) costs about as much as 64 bytes of a column
/// walk.
const DIRECTIVE_LINE_STEP_UNITS: usize = 64;

// Go: compiler/program.go:1671 getSuggestionDiagnosticsWithChecker
fn get_suggestion_diagnostics_with_checker(
    program: &Program,
    file_checker: &mut Checker<'_>,
    source_file: Node,
) -> Vec<Diagnostic> {
    if skip_type_checking(program, source_file, false) {
        return Vec::new();
    }

    // #4776: no bind suggestion diagnostics.
    file_checker.get_suggestion_diagnostics(source_file)
}

// Go: compiler/program.go:1679 isCommentOrBlankLine
fn is_comment_or_blank_line(text: &str, pos: usize) -> bool {
    let Some(rest) = text.as_bytes().get(pos..) else {
        return false;
    };
    let blanks = rest
        .iter()
        .take_while(|&&b| b == b' ' || b == b'\t')
        .count();
    let rest = rest.get(blanks..).unwrap_or_default();
    rest.is_empty() || matches!(rest.first(), Some(b'\r' | b'\n')) || rest.starts_with(b"//")
}

/// `index` of a list that `sort_and_deduplicate_diagnostics` numbers in
/// `u32` (it has fewer than 2^32 entries), as a `usize`.
fn slot(index: u32) -> usize {
    usize::try_from(index).unwrap_or(usize::MAX)
}

/// The number of an entry of such a list.
fn slot_number(index: usize) -> u32 {
    u32::try_from(index).unwrap_or(u32::MAX)
}

// Go: compiler/program.go:1688 SortAndDeduplicateDiagnostics
// PERF (startexit1): Go sorts pointers, and each compare reads the two file
// names. The port sorts the indexes of the diagnostics with each file name
// ranked once (`DiagnosticPaths`), so a compare reads no file name and moves
// no diagnostic, and the merge moves each diagnostic where it cloned each
// one. The sort makes the same compares and swaps on the indexes as on the
// diagnostics, so the order is Go's (`gostd::slices`, `by_index`). midway
// (10,572 diagnostic lines) sorted 7x slower than Go (perfmeas1/phase).
pub fn sort_and_deduplicate_diagnostics(
    ast: &Ast,
    diagnostics: Vec<Diagnostic>,
) -> Vec<Diagnostic> {
    // The indexes are `u32`; a list of 2^32 diagnostics or more (about 1 TB
    // of them) is an internal error, and stays unsorted.
    let Ok(len) = u32::try_from(diagnostics.len()) else {
        ast.fail("program::sort_and_deduplicate_diagnostics: 2^32 diagnostics or more");
        return diagnostics;
    };
    let paths = DiagnosticPaths::new(ast, &diagnostics);
    let mut order: Vec<u32> = (0..len).collect();
    // Go: compiler/program.go:1690 slices.SortFunc(diagnostics, ast.CompareDiagnostics)
    crate::gostd::slices::sort_func(&mut order, |&a, &b| {
        let (a, b) = (slot(a), slot(b));
        if a == b {
            return 0;
        }
        match paths.rank(a).cmp(&paths.rank(b)) {
            std::cmp::Ordering::Equal => match (diagnostics.get(a), diagnostics.get(b)) {
                (Some(a), Some(b)) => compare_diagnostics_after_path(ast, a, b),
                _ => 0,
            },
            order => order as i32,
        }
    });
    compact_and_merge_related_infos(ast, diagnostics, &order, &paths)
}

/// The Go path of each diagnostic of a list (`get_diagnostic_path`), read
/// once per file, as an index into the distinct paths, and the rank of each
/// distinct path in Go byte order (`compare_text_bytes`; paths with the same
/// Go bytes have the same rank). For `sort_and_deduplicate_diagnostics`.
struct DiagnosticPaths<'a> {
    /// Per diagnostic: its path, as an index into `names` and `ranks`.
    path: Vec<u32>,
    names: Vec<&'a str>,
    ranks: Vec<u32>,
}

impl<'a> DiagnosticPaths<'a> {
    fn new(ast: &'a Ast, diagnostics: &[Diagnostic]) -> Self {
        let mut by_file: FxHashMap<Node, u32> = FxHashMap::default();
        // The paths are the sources' file names: under the program's keys
        // (D-080).
        let mut by_name: KeyedHashMap<&'a str, u32> = ast.keys().hash_map();
        let mut names = Vec::new();
        let mut last: Option<(Node, u32)> = None;
        let path = diagnostics
            .iter()
            .map(|d| {
                let file = d.file();
                if let Some((last_file, index)) = last
                    && last_file == file
                {
                    return index;
                }
                let index = *by_file.entry(file).or_insert_with(|| {
                    let name = get_diagnostic_path(ast, d);
                    *by_name.entry(name).or_insert_with(|| {
                        names.push(name);
                        slot_number(names.len().saturating_sub(1))
                    })
                });
                last = Some((file, index));
                index
            })
            .collect();
        let name_of = |index: u32| names.get(slot(index)).copied().unwrap_or_default();
        let mut sorted: Vec<u32> = (0..slot_number(names.len())).collect();
        crate::gostd::slices::stable_sort_by(&mut sorted, |&a, &b| {
            compare_text_bytes(name_of(a), name_of(b))
        });
        let mut ranks = vec![0; names.len()];
        let mut rank: u32 = 0;
        let mut previous: Option<u32> = None;
        for &index in &sorted {
            if let Some(previous) = previous
                && compare_text_bytes(name_of(previous), name_of(index)).is_ne()
            {
                rank = rank.saturating_add(1);
            }
            if let Some(slot) = ranks.get_mut(slot(index)) {
                *slot = rank;
            }
            previous = Some(index);
        }
        Self { path, names, ranks }
    }

    /// The path of diagnostic `i`, an index into `names` and `ranks`.
    fn path_of(&self, i: usize) -> Option<usize> {
        self.path.get(i).map(|&path| slot(path))
    }

    /// The rank of the path of diagnostic `i`.
    fn rank(&self, i: usize) -> u32 {
        self.path_of(i)
            .and_then(|path| self.ranks.get(path))
            .copied()
            .unwrap_or_default()
    }

    /// Whether diagnostics `a` and `b` have the same path (Go `==` of the
    /// paths in `equal_diagnostics_no_related_info`).
    fn same(&self, a: usize, b: usize) -> bool {
        let name = |i: usize| self.path_of(i).and_then(|path| self.names.get(path));
        name(a) == name(b)
    }
}

// Go: compiler/program.go:1696 compactAndMergeRelatedInfos
// Remove duplicate diagnostics and, for sequences of diagnostics that differ only by related information,
// create a single diagnostic with sorted and deduplicated related information.
// PORT: `order` is the sorted order of `diagnostics` (see
// `sort_and_deduplicate_diagnostics`). Each kept diagnostic moves to the
// result; Go keeps the pointer, or a clone with the merged related
// information.
fn compact_and_merge_related_infos(
    ast: &Ast,
    diagnostics: Vec<Diagnostic>,
    order: &[u32],
    paths: &DiagnosticPaths<'_>,
) -> Vec<Diagnostic> {
    // `order` is a permutation of the indexes of `slots`, so each slot is
    // read before it is taken, and taken once; a broken order latches an
    // internal error and drops the diagnostic.
    let mut slots: Vec<Option<Diagnostic>> = diagnostics.into_iter().map(Some).collect();
    let mut result = Vec::with_capacity(order.len());
    let mut i: usize = 0;
    while let Some(&first) = order.get(i) {
        let first = slot(first);
        let mut n: usize = 1;
        while let Some(&next) = order.get(i.saturating_add(n))
            && paths.same(first, slot(next))
            && match (
                slots.get(first).and_then(Option::as_ref),
                slots.get(slot(next)).and_then(Option::as_ref),
            ) {
                (Some(a), Some(b)) => equal_diagnostics_no_related_info_after_path(a, b),
                _ => false,
            }
        {
            n = n.saturating_add(1);
        }
        let group = order
            .get(i.saturating_add(1)..i.saturating_add(n))
            .unwrap_or_default();
        i = i.saturating_add(n);
        let Some(mut d) = slots.get_mut(first).and_then(Option::take) else {
            ast.fail("program::compact_and_merge_related_infos: a diagnostic taken twice");
            continue;
        };
        if n > 1 {
            let mut related_infos: Vec<Diagnostic> = std::mem::take(&mut d.related_information);
            for &other in group {
                let Some(other) = slots.get_mut(slot(other)).and_then(Option::take) else {
                    ast.fail("program::compact_and_merge_related_infos: a diagnostic taken twice");
                    continue;
                };
                related_infos.extend(other.related_information);
            }
            // PORT: Go tests `relatedInfos != nil`; appending empty slices
            // keeps it nil, so an empty list means "leave d alone".
            if !related_infos.is_empty() {
                // Go: compiler/program.go:1714 slices.SortFunc(relatedInfos, ast.CompareDiagnostics)
                crate::gostd::slices::sort_func(&mut related_infos, |a, b| {
                    compare_diagnostics(ast, a, b)
                });
                related_infos.dedup_by(|b, a| equal_diagnostics(ast, a, b));
            }
            d.set_related_info(related_infos);
        }
        result.push(d);
    }
    result
}

// Go: compiler/program.go:1727 LineCount
pub fn line_count(program: &Program) -> i32 {
    let ast = program.ast();
    let mut count: i32 = 0;
    for file in source_files(program) {
        let lines = get_ecma_line_starts(ast, file).len();
        count = count.wrapping_add(i32::try_from(lines).unwrap_or(i32::MAX));
    }
    count
}

// Go: compiler/program.go:1735 IdentifierCount
// PORT: Go `int`, so `i64`: the sum can pass 2^31 (idcount64). Go's `int`
// wraps past 2^63, so the adds wrap too: a debug build gives the release
// result and does not panic.
#[must_use]
pub fn identifier_count(program: &Program) -> i64 {
    let mut count: i64 = 0;
    for file in program.source_files() {
        count = count.wrapping_add(file.identifier_count);
    }
    count
}

// Go: compiler/program.go:1743 SymbolCount
// PORT: an unbound file (the program had syntactic errors) has the Go zero
// value.
pub fn symbol_count(pool: &mut CheckerPool<'_>) -> i32 {
    let ast = pool.program().ast();
    let mut count: u32 = 0;
    for &file in source_file_order(pool.program()) {
        let bound = crate::ast::loaded_file(ast, file)
            .file_bind
            .get()
            .map_or(0, |data| data.symbol_count.cast_unsigned());
        count = count.wrapping_add(bound);
    }
    for value in for_each_checker_parallel(pool, |_, c| c.symbol_count) {
        count = count.wrapping_add(value);
    }
    count.cast_signed()
}

// Go: compiler/program.go:1756 TypeCount
pub fn type_count(pool: &mut CheckerPool<'_>) -> i32 {
    let mut val: u32 = 0;
    for value in for_each_checker_parallel(pool, |_, c| c.type_count) {
        val = val.wrapping_add(value);
    }
    val.cast_signed()
}

// Go: compiler/program.go:1764 InstantiationCount
pub fn instantiation_count(pool: &mut CheckerPool<'_>) -> i32 {
    let mut val: u32 = 0;
    for value in for_each_checker_parallel(pool, |_, c| c.total_instantiation_count) {
        val = val.wrapping_add(value);
    }
    val.cast_signed()
}

// Go: compiler/program.go:2046 GetDiagnosticsOfAnyProgram
// PORT: Go calls `program.GetGlobalDiagnostics` directly. It is a callback
// here so a caller can guard it the same way as the bind and semantic
// callbacks. Go's last step, the declaration diagnostics of a `noEmit` (or
// `skipNoEmitCheckForDtsDiagnostics`) program with declarations on, went
// with declaration emit (DEL-003), and with it that parameter.
// Go nil `files` is `None` (#4699). `is_compiler_program` is the Go type
// assertion `program.(*Program)`: true for a plain program, false for an
// incremental one.
pub fn get_diagnostics_of_any_program(
    program: &Program,
    files: Option<&[Node]>,
    get_bind_diagnostics: &mut dyn FnMut(Node) -> Vec<Diagnostic>,
    get_semantic_diagnostics: &mut dyn FnMut(Node) -> Vec<Diagnostic>,
    get_global_diagnostics: &mut dyn FnMut() -> Vec<Diagnostic>,
    is_compiler_program: bool,
) -> Vec<Diagnostic> {
    // Go `appendDiagnosticsForAllFiles` (a closure over `files`).
    fn append_diagnostics_for_all_files(
        files: Option<&[Node]>,
        diagnostics: &mut Vec<Diagnostic>,
        get_diagnostics: &mut dyn FnMut(Node) -> Vec<Diagnostic>,
    ) {
        match files {
            None => diagnostics.extend(get_diagnostics(Node::NIL)),
            Some(files) => {
                for &file in files {
                    diagnostics.extend(get_diagnostics(file));
                }
            }
        }
    }

    let mut all_diagnostics: Vec<Diagnostic> = Vec::new();

    // #4712
    let mut syntactic_diagnostics = Vec::new();
    append_diagnostics_for_all_files(files, &mut syntactic_diagnostics, &mut |file| {
        get_syntactic_diagnostics(program, file)
    });
    // PORT: with syntactic diagnostics, Go also reports the content mapper
    // diagnostics here (#4712); DEL-001 deleted the content mappers.
    all_diagnostics.extend(syntactic_diagnostics);

    // If we didn't have any syntactic errors, then also try getting the program (options),
    // global and semantic errors.
    if all_diagnostics.is_empty() {
        all_diagnostics.extend(get_program_diagnostics(program));

        // Do binding early so we can track the time.
        append_diagnostics_for_all_files(files, &mut Vec::new(), get_bind_diagnostics);

        all_diagnostics.extend(get_global_diagnostics());

        if all_diagnostics.is_empty() {
            append_diagnostics_for_all_files(files, &mut all_diagnostics, get_semantic_diagnostics);
            if is_compiler_program {
                // Incremental programs cache checking globals with file diagnostics;
                // a late sweep would also collect incidental signature-generation globals.
                all_diagnostics.extend(get_global_diagnostics());
            }
        }
    }
    all_diagnostics
}

// ---------------------------------------------------------------------------
// Output (Go diagnosticwriter/diagnosticwriter.go, non-pretty)
// ---------------------------------------------------------------------------

// Go: diagnosticwriter/diagnosticwriter.go:576 WriteFormatDiagnostic
// PORT: Go writes to an io.Writer; this returns the text.
// PORT: Go wraps the diagnostic in `ASTDiagnostic`, whose `File` and `Pos`
// go through `resolve` (#4712), which maps a content-mapped file's virtual
// range to its original text. DEL-001 deleted the content mappers, so the
// original text is the file's text and the range stays.
pub fn format_diagnostic(program: &Program, diagnostic: &Diagnostic) -> String {
    let ast = program.ast();
    let mut output = String::new();
    if diagnostic.file.is_some() {
        let (line, character) =
            get_ecma_line_and_utf16_character_of_position(ast, diagnostic.file, diagnostic.pos);
        let file_name = &source_file_info(ast, diagnostic.file).file_name;
        let compare_options = tspath::ComparePathsOptions {
            use_case_sensitive_file_names: use_case_sensitive_file_names(program),
            current_directory: get_current_directory(program).to_string(),
        };
        output.push_str(&format!(
            "{}({},{}): ",
            tspath::convert_to_relative_path(file_name, &compare_options),
            line.saturating_add(1),
            character.saturating_add(1)
        ));
    }
    output.push_str(&format!(
        "{} {}{}: ",
        diagnostic.category.name(),
        diagnostic_prefix(diagnostic),
        diagnostic.code
    ));
    write_flattened_diagnostic_message(ast, &mut output, diagnostic, "\n");
    output.push('\n');
    output
}

// Go: diagnosticwriter/diagnosticwriter.go:388 diagnosticPrefix (#4712)
// diagnosticPrefix returns the prefix shown before a diagnostic's code, e.g. "TS" for compiler
// diagnostics or a content mapper's custom source for its diagnostics.
fn diagnostic_prefix(diagnostic: &Diagnostic) -> &str {
    let source = diagnostic.source();
    if !source.is_empty() {
        return source;
    }
    "TS"
}

// Go: diagnosticwriter/diagnosticwriter.go:570 WriteFormatDiagnostics
pub fn write_format_diagnostics(
    program: &Program,
    output: &mut String,
    diagnostics: &[Diagnostic],
) {
    for diagnostic in diagnostics {
        output.push_str(&format_diagnostic(program, diagnostic));
    }
}

// Go: diagnosticwriter/diagnosticwriter.go:366 WriteFlattenedDiagnosticMessage
// PORT: this writer has no Go `FormattingOptions`; the text is English, Go's
// `locale.Default` (the messages are English only, D-045).
// The recursion follows the message chain, one level per elaboration step
// of the checker, which bounds it where it builds the chain (SAF-009, D-071).
fn write_flattened_diagnostic_message(
    ast: &Ast,
    writer: &mut String,
    diagnostic: &Diagnostic,
    newline: &str,
) {
    writer.push_str(&diagnostic.formatted_text_or_fail(ast));
    for chain in &diagnostic.message_chain {
        flatten_diagnostic_message_chain(ast, writer, chain, newline, 1);
    }
}

// PORT: Go's `(*ASTDiagnostic).MessageChain` (#4712) adds a note to the
// chain of a diagnostic in the synthesized code of a content-mapped file;
// DEL-001 deleted the content mappers, so the chain is the diagnostic's.

// Go: diagnosticwriter/diagnosticwriter.go:374 flattenDiagnosticMessageChain
fn flatten_diagnostic_message_chain(
    ast: &Ast,
    writer: &mut String,
    chain: &Diagnostic,
    new_line: &str,
    level: usize,
) {
    writer.push_str(new_line);
    for _ in 0..level {
        writer.push_str("  ");
    }
    writer.push_str(&chain.formatted_text_or_fail(ast));
    for child in &chain.message_chain {
        flatten_diagnostic_message_chain(ast, writer, child, new_line, level.saturating_add(1));
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::panic,
    clippy::arithmetic_side_effects
)]
mod tests {
    use super::*;

    // startexit1: the index sort with ranked file names gives the order and
    // the merges of Go's `SortAndDeduplicateDiagnostics` (compiler/program.go:
    // 1651): a sort of the diagnostics with `ast.CompareDiagnostics` and
    // `compactAndMergeRelatedInfos`, as the port did before (`reference`).
    // The files include two parses with one name, so diagnostics that compare
    // equal but keep different file nodes show the tie order of the sort.
    #[test]
    fn sort_and_deduplicate_matches_the_value_sort() {
        let ast = &Ast::for_tests();
        use crate::frontend::parser::{SourceFileParseOptions, parse_source_file};
        fn reference(ast: &Ast, mut diagnostics: Vec<Diagnostic>) -> Vec<Diagnostic> {
            crate::gostd::slices::sort_func(&mut diagnostics, |a, b| {
                compare_diagnostics(ast, a, b)
            });
            let mut result = Vec::new();
            let mut i = 0;
            while i < diagnostics.len() {
                let d = &diagnostics[i];
                let mut n = 1;
                while i + n < diagnostics.len()
                    && equal_diagnostics_no_related_info(ast, d, &diagnostics[i + n])
                {
                    n += 1;
                }
                let mut merged = d.clone();
                if n > 1 {
                    let mut related: Vec<Diagnostic> = diagnostics[i..i + n]
                        .iter()
                        .flat_map(|x| x.related_information.iter().cloned())
                        .collect();
                    if !related.is_empty() {
                        crate::gostd::slices::sort_func(&mut related, |a, b| {
                            compare_diagnostics(ast, a, b)
                        });
                        related.dedup_by(|b, a| equal_diagnostics(ast, a, b));
                        merged.set_related_info(related);
                    }
                }
                result.push(merged);
                i += n;
            }
            result
        }
        // The parsed files stay unpublished: the test reads them to its end.
        let parse = |name: &str| {
            let opts = SourceFileParseOptions {
                file_name: name.to_string(),
                ..Default::default()
            };
            parse_source_file(ast, &opts, "let a = 1;\n", ScriptKind::TS).root
        };
        // "/B.ts" < "/a.ts" < "/a.ts" (another parse) < "/b.ts" < "/\u{e4}.ts" by bytes.
        let files = [
            Node::NIL,
            parse("/b.ts"),
            parse("/a.ts"),
            parse("/\u{e4}.ts"),
            parse("/B.ts"),
            parse("/a.ts"),
        ];
        let messages = [
            diag::Cannot_find_name_0,
            diag::Cannot_redeclare_block_scoped_variable_0,
            diag::Unused_ts_expect_error_directive,
        ];
        let mut seed = 0x2545_f491_4f6c_dd1d_u64;
        let mut next = |bound: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % bound
        };
        let mut make = |next: &mut dyn FnMut(u64) -> u64| {
            let file = files[usize::try_from(next(u64::try_from(files.len()).unwrap())).unwrap()];
            let pos = i32::try_from(next(4)).unwrap();
            let message =
                messages[usize::try_from(next(u64::try_from(messages.len()).unwrap())).unwrap()];
            let args = vec![["x", "y"][usize::try_from(next(2)).unwrap()].to_string()];
            new_diagnostic(
                file,
                TextRange::new(pos, pos + i32::try_from(next(2)).unwrap()),
                message,
                args,
            )
        };
        let mut diagnostics = Vec::new();
        for _ in 0..3000 {
            let mut d = make(&mut next);
            for _ in 0..next(3).saturating_sub(1) {
                let related = make(&mut next);
                d.add_related_info(Some(related));
            }
            diagnostics.push(d);
        }
        let expected = reference(ast, diagnostics.clone());
        let got = sort_and_deduplicate_diagnostics(ast, diagnostics);
        assert!(expected.len() < 1000, "the list has duplicates to merge");
        assert!(
            expected.iter().any(|d| d.related_information.len() > 2),
            "some merges join related information"
        );
        let text = |list: &[Diagnostic]| list.iter().map(|d| format!("{d:?}")).collect::<Vec<_>>();
        assert_eq!(text(&got), text(&expected));
        assert!(sort_and_deduplicate_diagnostics(ast, Vec::new()).is_empty());
    }

    // followups63 (R214 reviewer item 2): the binder names a pattern
    // ambient module with import attributes after the node id of the
    // attributes (Go binder.go:311 getDeclarationName, `ast.GetNodeId`). The
    // bind thread that lost such an id went with the threads (DEL-006).
    #[test]
    fn a_bind_names_pattern_modules_after_node_ids() {
        let dir =
            std::env::temp_dir().join(format!("submilli-tsc-bind-node-id-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let files = [
            ("a.d.ts", "declare const a: number;\n"),
            (
                "b.d.ts",
                "declare module \"*.b\" with { type: \"b\" } {\n    export const b: number;\n}\n",
            ),
            ("c.d.ts", "declare const c: number;\n"),
            (
                "d.d.ts",
                "declare module \"*.d\" with { type: \"d\" } {\n    export const d: number;\n}\n",
            ),
            ("e.d.ts", "declare const e: number;\n"),
        ];
        for (name, text) in files {
            std::fs::write(dir.join(name), text).unwrap();
        }
        std::fs::write(
            dir.join("tsconfig.json"),
            r#"{ "compilerOptions": { "noLib": true, "types": [] },
                 "files": ["a.d.ts", "b.d.ts", "c.d.ts", "d.d.ts", "e.d.ts"] }"#,
        )
        .unwrap();
        let config = dir.join("tsconfig.json");
        let names: Vec<String> = std::thread::spawn(move || {
            let program = crate::program::load_input(
                crate::frontend::compiler::test_config::input_of(&config.to_string_lossy())
                    .unwrap(),
            )
            .unwrap_or_else(|e| panic!("cannot load {}: {e}", config.display()));
            let ast = program.ast();
            bind_all(&program);
            let symbols = bound_symbols(&program);
            let names = source_files(&program)
                .into_iter()
                .flat_map(|file| {
                    symbols
                        .iter(file.locals(ast))
                        .map(|(name, _)| ast.names.text(&name).to_string())
                        .collect::<Vec<_>>()
                })
                .collect();
            names
        })
        .join()
        .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(
            names
                .iter()
                .filter(|name| name.contains("pattern@"))
                .count(),
            2,
            "the pattern modules are named after node ids: {names:?}"
        );
    }

    // DEL-006: a checker owns its synthetic flow nodes, and its program owns
    // the synthetic nodes that it makes, so the drops free them, with the ids
    // of the symbols (`SymbolArena`). A type predicate inferred from
    // `typeof` and used to narrow makes flow nodes
    // (`check_if_expression_refines_parameter`), and the spread calls make
    // synthetic nodes.
    #[test]
    fn a_release_frees_what_the_checker_made() {
        let dir =
            std::env::temp_dir().join(format!("submilli-tsc-release-owns-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let text: String = (0..10)
            .map(|i| {
                format!(
                    "export function f{i}(x: string | number) {{ return typeof x === \"string\"; }}\n\
                     declare const z{i}: string | number;\n\
                     if (f{i}(z{i})) {{ const s{i}: number = z{i}; }}\n\
                     declare function g{i}(a: number, b: string, ...c: boolean[]): void;\n\
                     const t{i}: [number, string, boolean] = [1, \"a\", true];\n\
                     g{i}(...t{i});\n\
                     const o{i}: {{ a: {{ b: number }} }} = {{ a: {{ b: \"s\" }} }};\n"
                )
            })
            .collect();
        // A list of two declarations with chunks of symbols on both sides (an
        // interface, as a bind takes functions first): it comes to the binder
        // array in a chunk that moves whole.
        let fill = |range: std::ops::Range<usize>| {
            range
                .map(|i| format!("declare const c{i}: number;\n"))
                .collect::<String>()
        };
        let text = format!(
            "{}interface Over {{ a: number }}\ninterface Over {{ b: string }}\n{}{text}",
            fill(0..1000),
            fill(1000..2000)
        );
        std::fs::write(dir.join("a.ts"), text).unwrap();
        std::fs::write(
            dir.join("tsconfig.json"),
            r#"{ "compilerOptions": { "noLib": true, "types": [], "strict": true }, "files": ["a.ts"] }"#,
        )
        .unwrap();
        let config = dir.join("tsconfig.json");
        std::thread::spawn(move || {
            let program = crate::program::load_input(
                crate::frontend::compiler::test_config::input_of(&config.to_string_lossy())
                    .unwrap(),
            )
            .unwrap_or_else(|e| panic!("cannot load {}: {e}", config.display()));
            let slots = crate::ast::synthetic_live_slot_count(program.ast());
            let mut pool = CheckerPool::new(&program);
            let messages: usize = source_files(&program)
                .into_iter()
                .map(|file| get_semantic_diagnostics(&mut pool, file).len())
                .sum();
            let flow = with_checker(&mut pool, |checker| {
                Rc::downgrade(&checker.synthetic_flows[0])
            });
            let arena = bound_symbols(&program).id_counters_of_arena();
            let ast = program.ast();
            let list = source_files(&program)
                .into_iter()
                .filter_map(|file| {
                    let symbols = bound_symbols(&program);
                    let locals = file.locals(ast);
                    locals
                        .is_some()
                        .then(|| symbols.get(locals, &ast.names.intern("Over")))
                })
                .find(|symbol| symbol.is_some())
                .map(|symbol| bound_symbols(&program).declaration_list_of_arena(symbol))
                .expect("a.ts declares `Over`");
            assert!(list.upgrade().is_some(), "`Over` has a list");
            assert!(messages > 0, "the check reports the object literals");
            let checked = crate::ast::synthetic_live_slot_count(ast);
            assert!(checked > slots, "the check made synthetic nodes");
            let node = with_checker(&mut pool, |checker| {
                checker.factory.new_identifier("made by the checker")
            });
            let chunk = crate::ast::synthetic::data_chunk_of(ast, node);
            drop(pool);
            drop(program);
            assert!(chunk.upgrade().is_none(), "the drop frees the nodes");
            assert!(flow.upgrade().is_none(), "the release frees the flow nodes");
            assert!(arena.upgrade().is_none(), "the drop frees the binder arena");
            assert!(list.upgrade().is_none(), "the drop frees the lists");
        })
        .join()
        .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    // A factory SourceFile reads the parsed file at its path (Go
    // SourceFile.copyFrom), for each file of a loaded program.
    #[test]
    fn a_factory_source_file_reads_the_file_at_its_path() {
        let dir =
            std::env::temp_dir().join(format!("submilli-tsc-factory-file-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["a.ts", "b.ts"] {
            std::fs::write(dir.join(name), "export const a = 1;\n").unwrap();
        }
        std::fs::write(
            dir.join("tsconfig.json"),
            r#"{ "compilerOptions": { "noLib": true, "types": [] }, "files": ["a.ts", "b.ts"] }"#,
        )
        .unwrap();
        let config = dir.join("tsconfig.json");
        std::thread::spawn(move || {
            let program = crate::program::load_input(
                crate::frontend::compiler::test_config::input_of(&config.to_string_lossy())
                    .unwrap(),
            )
            .unwrap_or_else(|e| panic!("cannot load {}: {e}", config.display()));
            let ast = program.ast();
            let factory = crate::ast::NodeFactory::new(ast);
            let files = source_files(&program);
            assert_eq!(files.len(), 2);
            for file in files {
                let info = crate::ast::source_file_info(ast, file);
                let statements = factory.new_node_list(&[]);
                let end = factory.new_token(SyntaxKind::EndOfFile);
                let copy = factory.new_source_file("/factory.ts", &info.path, "", statements, end);
                assert_eq!(crate::ast::source_file_file_name(ast, copy), "/factory.ts");
                assert_eq!(
                    crate::ast::source_file_info(ast, copy).file_name,
                    info.file_name
                );
            }
        })
        .join()
        .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    // Each program of a thread owns the nodes that its checker makes: a drop
    // frees its own and leaves the other's.
    #[test]
    fn a_drop_leaves_the_nodes_of_another_program() {
        let dir =
            std::env::temp_dir().join(format!("submilli-tsc-two-owners-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.ts"), "export const a = 1;\n").unwrap();
        std::fs::write(
            dir.join("tsconfig.json"),
            r#"{ "compilerOptions": { "noLib": true, "types": [] }, "files": ["a.ts"] }"#,
        )
        .unwrap();
        let config = dir.join("tsconfig.json");
        std::thread::spawn(move || {
            let load = || {
                crate::program::load_input(
                    crate::frontend::compiler::test_config::input_of(&config.to_string_lossy())
                        .unwrap(),
                )
                .unwrap_or_else(|e| panic!("cannot load {}: {e}", config.display()))
            };
            for first_goes in [true, false] {
                let (first, second) = (load(), load());
                let (mut first_pool, mut second_pool) =
                    (CheckerPool::new(&first), CheckerPool::new(&second));
                let node_of = |pool: &mut CheckerPool, text: &str| {
                    with_checker(pool, |checker| {
                        crate::ast::NodeFactory::new(checker.ast).new_identifier(text)
                    })
                };
                let first_node = node_of(&mut first_pool, "first");
                let second_node = node_of(&mut second_pool, "second");
                assert_eq!(first_node, second_node, "one handle in each arena");
                assert_eq!(first_node.text(first.ast()), "first");
                assert_eq!(second_node.text(second.ast()), "second");
                let chunks = [
                    crate::ast::synthetic::data_chunk_of(first.ast(), first_node),
                    crate::ast::synthetic::data_chunk_of(second.ast(), second_node),
                ];
                if first_goes {
                    drop(first_pool);
                    drop(first);
                    assert_eq!(second_node.text(second.ast()), "second");
                    assert!(chunks[0].upgrade().is_none(), "the drop frees its nodes");
                } else {
                    drop(second_pool);
                    drop(second);
                    assert_eq!(first_node.text(first.ast()), "first");
                    assert!(chunks[1].upgrade().is_none(), "the drop frees its nodes");
                }
            }
        })
        .join()
        .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    // A symbol name can hold an id: a pattern module with attributes a node
    // id, a late-bound name a block id. No report prints them (the names are
    // cut first), but a name is a key, and the length of a late-bound name
    // counts toward truncation (`late_bound_names_hold_block_ids`). Each
    // program counts its own ids, so two programs on one thread give each
    // symbol one name.
    #[test]
    fn programs_on_a_thread_give_their_symbols_one_name() {
        let dir =
            std::env::temp_dir().join(format!("submilli-tsc-id-names-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("a.d.ts"),
            "declare module \"*.x\" with { type: \"x\" } {\n    export const v: number;\n}\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("b.ts"),
            "declare const k: unique symbol;\ndeclare const u: { [k]: number };\n\
             const o: string = u;\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("tsconfig.json"),
            r#"{ "compilerOptions": { "noLib": true, "types": [] }, "files": ["a.d.ts", "b.ts"] }"#,
        )
        .unwrap();
        let config = dir.join("tsconfig.json");
        let names = move || {
            let program = crate::program::load_input(
                crate::frontend::compiler::test_config::input_of(&config.to_string_lossy())
                    .unwrap(),
            )
            .unwrap_or_else(|e| panic!("cannot load {}: {e}", config.display()));
            let ast = program.ast();
            let mut pool = CheckerPool::new(&program);
            for file in source_files(&program) {
                get_semantic_diagnostics(&mut pool, file);
            }
            let symbols = bound_symbols(&program);
            let mut names: Vec<String> = source_files(&program)
                .into_iter()
                .flat_map(|file| symbols.iter(file.locals(ast)))
                .map(|(name, _)| ast.names.text(&name).to_string())
                .collect();
            names.extend(with_checker(&mut pool, |checker| {
                checker
                    .symbols
                    .own_symbols()
                    .map(|symbol| {
                        checker
                            .ast
                            .names
                            .text(&checker.symbols.sym(symbol).name)
                            .to_string()
                    })
                    .collect::<Vec<_>>()
            }));
            names.retain(|name| name.contains('@'));
            names
        };
        let [first, second] = std::thread::spawn(move || [names(), names()])
            .join()
            .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        for mark in ["pattern@", "@k@"] {
            assert!(
                first.iter().any(|name| name.contains(mark)),
                "{mark} in {first:?}"
            );
        }
        assert_eq!(first, second);
    }

    // privname1 (Bun corpus case 05-P4): Go's bind gives each class with
    // private names its symbol id when it names the first private member
    // (binder.go:375), and the node builder prints that id in the name
    // (`typeof D.\u{FFFD}#1@#d`). `bind_all` gives the ids after the bind,
    // in Go's `--singleThreaded` order: b.ts first, then a.ts in binder
    // order (function declarations first). With or without
    // `--singleThreaded` the port gives the same ids. Go with
    // `--singleThreaded` prints the two lines below with ids 1 and 4. Go's
    // default parallel bind races: it printed other ids (B=3, D=4) in 6 of
    // 120 runs (R227 reviewer).
    #[test]
    fn bind_all_gives_private_name_classes_go_bind_ids() {
        let dir =
            std::env::temp_dir().join(format!("submilli-tsc-private-ids-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let globals = "interface Array<T> {}\ninterface Boolean {}\ninterface CallableFunction {}\n\
                       interface Function {}\ninterface IArguments {}\ninterface NewableFunction {}\n\
                       interface Number {}\ninterface Object {}\ninterface RegExp {}\n\
                       interface String {}\n";
        let files = [
            ("globals.d.ts", globals),
            (
                "a.ts",
                "class A { #a = 1; x = class B { static readonly #b: unique symbol; \
                 static t() { const n: number = B.#b; } }; }\n\
                 function f() { class C { #c = 1; } }\n",
            ),
            (
                "b.ts",
                "class D { static readonly #d: unique symbol; \
                 static t() { const n: number = D.#d; } }\n",
            ),
        ];
        for (name, text) in files {
            std::fs::write(dir.join(name), text).unwrap();
        }
        // Loads, binds and checks the program on a new thread, with
        // `singleThreaded` as given (it changes nothing since DEL-006).
        // Returns the classes of each file with their ids, which each
        // program counts from its first, and the TS2322 messages.
        let run = |name: &str, single_threaded: bool| {
            let config = dir.join(format!("{name}.json"));
            std::fs::write(
                &config,
                format!(
                    r#"{{ "compilerOptions": {{ "noLib": true, "types": [], "noEmit": true,
                         "singleThreaded": {single_threaded} }},
                         "files": ["globals.d.ts", "a.ts", "b.ts"] }}"#
                ),
            )
            .unwrap();
            std::thread::spawn(move || {
                let program = crate::program::load_input(
                    crate::frontend::compiler::test_config::input_of(&config.to_string_lossy())
                        .unwrap(),
                )
                .unwrap_or_else(|e| panic!("cannot load {}: {e}", config.display()));
                let ast = program.ast();
                let mut pool = CheckerPool::new(&program);
                bind_all(&program);
                let symbols = bound_symbols(&program);
                let classes: Vec<Vec<(String, u64)>> = source_files(&program)
                    .into_iter()
                    .map(|file| {
                        let loaded_file = crate::ast::loaded_file(ast, file.file_index());
                        let bind = loaded_file.file_bind.get().expect("file is bound");
                        bind.private_name_classes
                            .iter()
                            .map(|class| {
                                let id = crate::ast::get_symbol_id(symbols, class.symbol(ast));
                                (class.name(ast).text(ast).to_string(), id)
                            })
                            .collect()
                    })
                    .collect();
                let messages: Vec<String> = source_files(&program)
                    .into_iter()
                    .flat_map(|file| get_semantic_diagnostics(&mut pool, file))
                    .map(|d| format_diagnostic(&program, &d))
                    .collect();
                (classes, messages)
            })
            .join()
            .unwrap()
        };
        let serial = run("serial", false);
        let single = run("single", true);
        let _ = std::fs::remove_dir_all(&dir);
        let named = |names: &[(&str, u64)]| -> Vec<(String, u64)> {
            names.iter().map(|&(n, id)| (n.to_string(), id)).collect()
        };
        assert_eq!(
            serial.0,
            [
                vec![],
                named(&[("C", 2), ("A", 3), ("B", 4)]),
                named(&[("D", 1)])
            ],
            "the classes in binder order, with Go's ids"
        );
        assert_eq!(
            single.0, serial.0,
            "a --singleThreaded bind gives the same ids"
        );
        for messages in [&serial.1, &single.1] {
            // The output writes the internal prefix as U+FFFD, as Go's does.
            let (b, d) = (4, 1);
            assert!(
                messages.len() == 2
                    && messages[0].contains(&format!(
                        "Type 'typeof B.\u{FFFD}#{b}@#b' is not assignable"
                    ))
                    && messages[1].contains(&format!(
                        "Type 'typeof D.\u{FFFD}#{d}@#d' is not assignable"
                    )),
                "the node builder prints Go's ids: {messages:?}"
            );
        }
    }

    // TS2783 prints `left.Name()` (checker.go:13626). For a private name Go
    // holds the class's symbol id there, which Go's bind gives (binder.go:375):
    // at pin 3e9236361fa9 Go prints `'\u{FFFD}#1@#x'` and `'\u{FFFD}#2@#y'`
    // for this file. The port's name holds a class key, so the message must
    // print Go's id, not the key.
    #[test]
    fn spread_override_prints_go_private_name_ids() {
        let dir = std::env::temp_dir().join(format!("submilli-tsc-ts2783-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let globals = "interface Array<T> {}\ninterface Boolean {}\ninterface CallableFunction {}\n\
                       interface Function {}\ninterface IArguments {}\ninterface NewableFunction {}\n\
                       interface Number {}\ninterface Object {}\ninterface RegExp {}\n\
                       interface String {}\n";
        let a = "class K { m() { return { #x: 1, ...{ #x: 2 } }; } }\n\
                 class L { #y = 1; n() { return { #y: 1, a: 1, ...{ #y: 2, a: 2 } }; } }\n";
        std::fs::write(dir.join("globals.d.ts"), globals).unwrap();
        std::fs::write(dir.join("a.ts"), a).unwrap();
        let config = dir.join("tsconfig.json");
        std::fs::write(
            &config,
            r#"{ "compilerOptions": { "noLib": true, "types": [], "noEmit": true },
                 "files": ["globals.d.ts", "a.ts"] }"#,
        )
        .unwrap();
        let messages = std::thread::spawn(move || {
            let program = crate::program::load_input(
                crate::frontend::compiler::test_config::input_of(&config.to_string_lossy())
                    .unwrap(),
            )
            .unwrap_or_else(|e| panic!("cannot load {}: {e}", config.display()));
            let mut pool = CheckerPool::new(&program);
            bind_all(&program);
            let messages: Vec<String> = source_files(&program)
                .into_iter()
                .flat_map(|file| get_semantic_diagnostics(&mut pool, file))
                .filter(|d| d.code() == 2783)
                .map(|d| format_diagnostic(&program, &d))
                .collect();
            messages
        })
        .join()
        .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let (k, l) = (1, 2);
        assert!(
            messages.len() == 3
                && messages[0].contains(&format!("'\u{FFFD}#{k}@#x' is specified more than once"))
                && messages[1].contains(&format!("'\u{FFFD}#{l}@#y' is specified more than once"))
                && messages[2].contains("'a' is specified more than once"),
            "TS2783 prints Go's private name ids: {messages:?}"
        );
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::panic,
    clippy::arithmetic_side_effects
)]
mod modulespecifiers_tests;

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::panic,
    clippy::arithmetic_side_effects
)]
mod names_tests;

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::panic,
    clippy::arithmetic_side_effects
)]
mod publish_tests;
