//! The front end behind the API (`compile`, `typechecker::infer`): one
//! program over the caller's sources in memory, checked by the pin's checker
//! in `submilli` mode, its diagnostics projected onto the contract's
//! [`Diagnostic`], and the checked program lowered to the contract's
//! [`TypedAst`] (`lowering`).
//!
//! The program's options are `submilli` mode's: `strict`, and the pin's
//! defaults at the newest language level for everything else. Its library is
//! the global scope rendered from the runtime's declarations
//! (`global_scope`, INT-002); no `lib.*.d.ts` is loaded. Each source is a
//! root file of the program at a path the front end gives it
//! ([`SCRIPT_PATH`], or the module table's for a package module,
//! `modules::ModuleTable`), and the program resolves its imports by
//! Submilli's rules (`modules`, INT-003): relative ones between a package's
//! modules by `ModulePath`, any other to a package of the compile by its
//! exact name.
//!
//! The projection of the pin's diagnostics is `sources`' (D-096). A
//! program that fails at its boundary gives one [`CompileError`] with the
//! failure, located in the caller's file when its span is in one.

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

use std::rc::Rc;

use submilli_front_end::compiler_error::{CompileError, CompilerFailure, CompilerStage};
use submilli_front_end::{
    Diagnostic, FileId, ModulePath, PackageDeclaration, PackageSurface, Severity, Span, TypedAst,
};

use crate::ast::{Ast, source_file_info};
use crate::bindings::Compile;
use crate::boundary::{self, ProgramFailure};
use crate::checker::ToldValues;
use crate::features::Features;
use crate::flags::ModuleDetectionKind;
use crate::frontend::compiler::{ProgramInput, ProgramOptions, new_cached_fs_compiler_host};
use crate::global_scope::{GlobalScope, LIBRARY_DIRECTORY};
use crate::hashing::KeyedState;
use crate::lowering::{FollowedReads, Lowering, Retyping, Trials, Tried, UndefinedReads, Verdict};
use crate::memory_fs::MemoryFs;
use crate::modules::{ModuleTable, Modules, Resolution};
use crate::prelude::{CompilerOptions, Node, SyntaxKind, Tristate};
use crate::program::{self, CheckerPool, Program};
pub use crate::sources::SourceModule;
use crate::sources::{Edit, Files, before_edits, literal_text};
use crate::syntax_tree::SyntaxTree;
use crate::typescripts_errors::TypeScriptsErrors;
use submilli_tsc_core::budget::Spent;
use submilli_tsc_core::options::{Profile, SubmilliScope};

/// The program path of a script.
pub const SCRIPT_PATH: &str = "/script.ts";

/// Parses `source` alone: its syntactic diagnostics and the module
/// specifiers it references, in source order (`import_specifiers`).
///
/// # Errors
///
/// The program's one failure.
pub fn parse(source: &str, file: FileId) -> Result<(SyntaxTree, Vec<Diagnostic>), CompileError> {
    parse_edited(source, file, &[])
}

/// [`parse`] of `source`, a text the caller's made by `edits`: each span
/// of its diagnostics is the caller's text's (`sources::Edit`).
///
/// # Errors
///
/// As [`parse`].
pub(crate) fn parse_edited(
    source: &str,
    file: FileId,
    edits: &[Edit],
) -> Result<(SyntaxTree, Vec<Diagnostic>), CompileError> {
    let module = SourceModule {
        path: SCRIPT_PATH,
        file,
        text: source,
        edits,
    };
    let modules = [module];
    let options = program_options(&modules, Library::None, &Rc::default())?;
    let program = boundary::load_program(options).map_err(|failure| located(failure, &modules))?;
    let read = boundary::read_program(&program, CompilerStage::Parse, |program| {
        parsed_facts(program, &modules)
    })
    .map_err(|failure| located(failure, &modules))?;
    let (imports, diagnostics) = read.map_err(CompileError::from)?;
    Ok((SyntaxTree::new(file, source, imports), diagnostics))
}

/// Parses `source` alone as the file `file` and reads its tree with
/// `read` (the program's syntax trees, the file's node and its sources,
/// which locate a node in the caller's text): what `read` gives, with the
/// parse's syntactic diagnostics, structured (`read` reads a tree with
/// errors too; the caller orders the two).
///
/// # Errors
///
/// The program's one failure, or `read`'s.
pub(crate) fn read_parsed<T>(
    source: &str,
    file: FileId,
    read: impl FnOnce(&Ast, Node, &Files<'_>) -> Result<T, CompilerFailure>,
) -> Result<(T, Vec<crate::diagnostic::Diagnostic>), CompileError> {
    let module = SourceModule {
        path: SCRIPT_PATH,
        file,
        text: source,
        edits: &[],
    };
    let modules = [module];
    let options = program_options(&modules, Library::None, &Rc::default())?;
    let program = boundary::load_program(options).map_err(|failure| located(failure, &modules))?;
    let read = boundary::read_program(&program, CompilerStage::Parse, |program| {
        let files = Files::of(program, &modules, CompilerStage::Parse)?;
        let root = files.only()?;
        let diagnostics = syntax_errors(program, root, &files)?;
        read(program.ast(), root, &files).map(|read| (read, diagnostics))
    })
    .map_err(|failure| located(failure, &modules))?;
    read.map_err(CompileError::from)
}

/// The syntactic diagnostics of the file `root` of a parse, structured,
/// with their hints (DIA-005).
fn syntax_errors(
    program: &Program,
    root: Node,
    files: &Files<'_>,
) -> Result<Vec<crate::diagnostic::Diagnostic>, CompilerFailure> {
    let reported = program::get_syntactic_diagnostics(program, root);
    let mut projected = files.project_all(&reported)?;
    crate::hints::attach_syntax(program.ast(), files, &reported, &mut projected)?;
    Ok(projected)
}

/// The import specifiers and the projected syntactic diagnostics of the
/// one source of a parse.
fn parsed_facts(
    program: &Program,
    modules: &[SourceModule<'_>],
) -> Result<(Vec<String>, Vec<Diagnostic>), CompilerFailure> {
    let files = Files::of(program, modules, CompilerStage::Parse)?;
    let root = files.only()?;
    let diagnostics = syntax_errors(program, root, &files)?;
    let ast = program.ast();
    Ok((
        import_specifiers(ast, root),
        crate::diagnostic::project_all(&diagnostics),
    ))
}

/// Checks `modules` as one program and lowers it for `package_name`, with
/// `importable` what their relative specifiers name (`modules`: a
/// package's modules by their program paths, none for a script, a test's
/// owner's modules) and, of a package, `root_module` its root and
/// `surface` the build it is checked for (one for its tests exports its
/// modules' statics too, `exports`): the
/// diagnostics of the check (not the syntactic ones, which are the
/// parse's), then the STC0027 errors, the import checks (`modules`) and
/// the Submilli rules of imports and scripts (`bindings`), then the
/// lowering's own errors, the typed AST and, of a package, its
/// declaration (INT-007): the whole tree of a program with errors too, its
/// placeholders where an error is (INT-026), and the empty tree and no
/// declaration of a program with a syntactic diagnostic, of which the pin
/// checks nothing (D-235).
///
/// # Errors
///
/// The program's one failure, after the diagnostics reported before a
/// failure of the lowering.
pub fn check(
    package_name: &str,
    modules: &[SourceModule<'_>],
    root_module: Option<&ModulePath>,
    scope: &GlobalScope<'_>,
    importable: Modules,
    surface: PackageSurface,
    features: Features,
) -> Result<Checked, CompileError> {
    let resolution = Resolution::new(importable, scope);
    // A package's modules lower together, a script, or a package's test
    // script, alone.
    let unit = match (resolution.table(), root_module) {
        (Some(table), Some(root)) => crate::lowering::Unit::Package {
            table,
            root,
            surface,
        },
        _ => crate::lowering::Unit::Script,
    };
    let options = program_options(modules, Library::Declarations(scope), &resolution)?;
    let program = boundary::load_program(options).map_err(|failure| located(failure, modules))?;
    LoadedCompile {
        package_name,
        modules,
        located_in: modules,
        scope,
        resolution: &resolution,
        unit,
        is_lowered: true,
        features,
    }
    .check(&program)
    .map_err(CompileError::from)
}

/// Why a compile whose program is loaded has no result: its one failure, its
/// span the caller's, and the diagnostics reported before it, structured.
pub(crate) struct Stopped {
    pub(crate) failure: CompilerFailure,
    pub(crate) before: Vec<crate::diagnostic::Diagnostic>,
}

impl From<CompilerFailure> for Stopped {
    fn from(failure: CompilerFailure) -> Self {
        Self {
            failure,
            before: Vec::new(),
        }
    }
}

impl From<Stopped> for CompileError {
    fn from(stopped: Stopped) -> Self {
        CompileError::from(stopped.failure)
            .with_prior_diagnostics(&crate::diagnostic::project_all(&stopped.before))
    }
}

/// What one check of a compile's program gives ([`LoadedCompile::lower`]).
enum Round {
    Done(Ended),
    /// The reads the next check types with `undefined`.
    CheckAgain(UndefinedReads),
    /// What the next check is given of the values of `Object.assign`, some of
    /// which this one guessed.
    TellAgain(ToldValues),
}

/// A program that is checked and lowered.
struct Ended {
    checked: Checked,
    /// The reads another check may be tried with.
    tried: FollowedReads,
    /// Whether TypeScript may have errors that the check has not
    /// (`typescripts_errors`).
    reads_more: bool,
}

/// A compile whose program is loaded: [`check`]'s, or the command line's
/// (`command_line`).
pub(crate) struct LoadedCompile<'c> {
    pub(crate) package_name: &'c str,
    /// The caller's sources: what is checked by the rules and lowered.
    pub(crate) modules: &'c [SourceModule<'c>],
    /// The files that a diagnostic may be located in: `modules`, first, and
    /// for the command line the library's.
    pub(crate) located_in: &'c [SourceModule<'c>],
    pub(crate) scope: &'c GlobalScope<'c>,
    /// What the program's specifiers name, for the hints.
    pub(crate) resolution: &'c Resolution,
    pub(crate) unit: crate::lowering::Unit<'c>,
    /// Whether the program has a typed AST: one with a declaration file of
    /// the caller's, which only the command line takes, has none.
    pub(crate) is_lowered: bool,
    pub(crate) features: Features,
}

impl LoadedCompile<'_> {
    /// The diagnostics of the program's check, with its typed AST and, of a
    /// package, its declaration ([`check`]).
    ///
    /// # Errors
    ///
    /// The program's one failure, after the diagnostics before it.
    pub(crate) fn check(&self, program: &Program) -> Result<Checked, Stopped> {
        let budget = program.ast().budget();
        let loaded = budget.spent_so_far();
        let mut retyping = Retyping::default();
        let mut ended = self.check_retyped(program, &loaded, &mut retyping)?;
        if ended.reads_more {
            retyping.begin_check(budget, &loaded);
            let errors = self.typescripts_errors(program)?;
            if !errors.is_empty() {
                retyping.begin_check(budget, &loaded);
                retyping.ask_beside(errors);
                ended = self.check_retyped(program, &loaded, &mut retyping)?;
            }
        }
        let Ended {
            checked: mut kept,
            tried,
            ..
        } = ended;
        if tried.is_empty() || crate::diagnostic::has_errors(&kept.2) {
            return Ok(kept);
        }
        // The program compiles: what may be typed better is tried.
        let mut trials = Trials::new(tried);
        loop {
            retyping.begin_check(budget, &loaded);
            if !retyping.may_try(budget) {
                return Ok(kept);
            }
            let Some(reads) = trials.next_reads() else {
                return Ok(kept);
            };
            let mut trial = retyping.trying(reads);
            let ended = self.check_retyped(program, &loaded, &mut trial);
            retyping.count_trial(&trial);
            let ended = match ended {
                Ok(ended) => ended,
                // (A limit the wider types meet is no error of the program's.)
                Err(Stopped {
                    failure: CompilerFailure::Limit { .. },
                    ..
                }) => return Ok(kept),
                Err(stopped) => return Err(stopped),
            };
            let (_, declared, reported) = &ended.checked;
            let tried = Tried::of(reported, declared.as_ref(), kept.1.as_ref());
            match trials.judge(tried) {
                Verdict::Taken => kept = ended.checked,
                Verdict::Refused(errors) => {
                    kept.2.extend(errors);
                    return Ok(kept);
                }
                Verdict::AsItWas => {}
            }
        }
    }

    /// Checks and lowers the program, with one check, and another for each
    /// round of reads that may hold a stored missing value by which TypeScript
    /// infers a type (row `missing-read-storage`, `lowering`'s `retyped`),
    /// each with the allowances `loaded` of a loaded program. `retyping` is
    /// what the checks before these found. A check that guessed what a write by a
    /// key puts into the value of an `Object.assign` is followed by one that is
    /// told (row `object-assign-record-source`, D-1686), before anything else is
    /// asked of it.
    fn check_retyped(
        &self,
        program: &Program,
        loaded: &Spent,
        retyping: &mut Retyping,
    ) -> Result<Ended, Stopped> {
        loop {
            let pool = CheckerPool::with_undefined_reads(program, retyping.reads())
                .with_told_values(retyping.told_values.told());
            let checked =
                boundary::check_loaded_with_pool(program, pool, |program, pool, diagnostics| {
                    self.lower(program, pool, diagnostics, retyping)
                })
                // (A later check for its reads that fails loses none of the first's
                // errors; those of a check that guessed may be none of the program's.)
                .map_err(|failure| Stopped {
                    failure: located(failure, self.located_in),
                    before: retyping.first_errors().to_vec(),
                })?;
            match checked?? {
                Round::Done(ended) => return Ok(ended),
                Round::CheckAgain(reads) => retyping.add(reads),
                Round::TellAgain(told) => retyping.told_values.tell(told),
            }
            retyping.begin_check(program.ast().budget(), loaded);
        }
    }

    /// The errors that TypeScript has of the program where its own check, which
    /// types a read by a key wider, may have none. (A limit that TypeScript's
    /// types alone meet is no error of the program's.)
    fn typescripts_errors(&self, program: &Program) -> Result<TypeScriptsErrors, Stopped> {
        let pool = CheckerPool::with_typescripts_reads(program);
        let found = boundary::check_loaded_with_pool(program, pool, |program, pool, reported| {
            let files = Files::of(program, self.modules, CompilerStage::Infer)?;
            let (scope, resolution) = (self.scope, self.resolution);
            TypeScriptsErrors::of(program, pool, &files, scope, resolution, reported)
        });
        match found {
            Ok(found) => found.map_err(Stopped::from),
            Err(ProgramFailure {
                failure: CompilerFailure::Limit { .. },
                ..
            }) => Ok(TypeScriptsErrors::default()),
            Err(failure) => Err(located(failure, self.located_in).into()),
        }
    }

    /// The program's diagnostics and its typed AST, from the check that
    /// `pool` holds, or the reads it is checked again for. `retyping` is what
    /// the checks before this one found.
    fn lower(
        &self,
        program: &Program,
        pool: &mut CheckerPool<'_>,
        diagnostics: &[crate::prelude::Diagnostic],
        retyping: &mut Retyping,
    ) -> Result<Result<Round, Stopped>, CompilerFailure> {
        let files = Files::of(program, self.modules, CompilerStage::Infer)?;
        // With a syntactic diagnostic anywhere, the pin's diagnostics are
        // the syntactic ones only: those of the caller's files are the
        // parse's to report, and nothing was checked.
        let syntax_errors = files
            .roots()
            .any(|root| !program::get_syntactic_diagnostics(program, root).is_empty());
        let reported: Vec<_> = diagnostics
            .iter()
            .filter(|diagnostic| !(syntax_errors && files.is_source(diagnostic.file)))
            .cloned()
            .collect();
        // (Each with its code: the lowering tells an argument's own
        // errors apart.)
        let mut projected = if self.located_in.len() > self.modules.len() {
            Files::of(program, self.located_in, CompilerStage::Infer)?.project_all(&reported)?
        } else {
            files.project_all(&reported)?
        };
        // A program TypeScript checked nothing of has no tree (D-235).
        if syntax_errors {
            let tree = TypedAst::with_package(self.package_name);
            return Ok(Ok(Round::Done(Ended {
                checked: (tree, None, projected),
                tried: FollowedReads::default(),
                reads_more: false,
            })));
        }
        // The check is over: the questions after it keep its records
        // (D-392).
        pool.checker().settle_typed_facts();
        let has_errors = !reported.is_empty();
        if let Some(told) = pool.checker().values_for_another_check(has_errors) {
            return Ok(Ok(Round::TellAgain(told)));
        }
        let reads_more = pool.checker().reads_more_than_typescript();
        // The hints of the pin's diagnostics, each of its
        // projection (DIA-002), before anything is added.
        crate::hints::attach(
            program,
            pool,
            &files,
            self.scope,
            self.resolution,
            &reported,
            &mut projected,
        )?;
        if let Some(errors) = retyping.take_asked() {
            let (scope, resolution) = (self.scope, self.resolution);
            let own = retyping.known_errors(&projected);
            let beside = errors.beside(program, pool, &files, scope, resolution, &own);
            retyping.add_first_errors(beside);
        }
        retyping.keep_first_errors(&mut projected);
        let (gate, made) = submilli_checks(
            program,
            pool,
            &files,
            self.scope,
            self.package_name,
            self.unit.modules(),
            self.features,
            &mut projected,
        )?;
        if !self.is_lowered {
            crate::hints::drop_repeats(program, pool, &files, &mut projected)?;
            crate::hints::repair(program, pool, &files, &mut projected)?;
            return Ok(Ok(Round::Done(Ended {
                checked: (TypedAst::with_package(self.package_name), None, projected),
                tried: FollowedReads::default(),
                reads_more,
            })));
        }
        // Errors or not, the program is lowered (INT-026): what an
        // error covers adds no error of the lowering's. The syntax
        // gate's errors cover nothing: the lowering runs as without
        // the gate, and its refusals around a construct the gate
        // rejected are dropped after it (D-859). A lowering that fails
        // keeps the diagnostics before it.
        let covering = gate.without_errors(&projected);
        let covering = without_uncovering_rules(covering);
        let lowered = crate::lowering::lower(
            pool,
            &files,
            self.scope,
            self.package_name,
            self.unit,
            &covering,
            made,
            retyping.check_again(program.ast().budget()),
        );
        drop(covering);
        Ok(match lowered {
            Ok(Lowering::Tree(typed_ast, declaration, mut lowered, tried)) => {
                gate.recover(&mut lowered);
                retyping.name_errors(&mut projected);
                projected.extend(lowered);
                crate::hints::drop_repeats(program, pool, &files, &mut projected)?;
                crate::hints::repair(program, pool, &files, &mut projected)?;
                // (Nothing is tried of a program with an error, nor of a trial's.)
                let has_error = projected
                    .iter()
                    .any(crate::diagnostic::Diagnostic::is_error);
                let tried = if has_error || retyping.is_trial() {
                    FollowedReads::default()
                } else {
                    tried.followed(program.ast(), pool.checker(), &files)?
                };
                Ok(Round::Done(Ended {
                    checked: (typed_ast, declaration, projected),
                    tried,
                    reads_more,
                }))
            }
            Ok(Lowering::CheckAgain(reads)) => Ok(Round::CheckAgain(reads)),
            Err(crate::lowering::LoweringFailure {
                failure,
                mut diagnostics,
            }) => {
                gate.recover(&mut diagnostics);
                retyping.name_errors(&mut projected);
                projected.extend(diagnostics);
                Err(Stopped {
                    failure,
                    before: projected,
                })
            }
        })
    }
}

/// What [`check`] gives: the typed AST, of a package its declaration, and
/// the diagnostics, structured (`diagnostic`).
pub type Checked = (
    TypedAst,
    Option<PackageDeclaration>,
    Vec<crate::diagnostic::Diagnostic>,
);

/// The checks of a checked program beside TypeScript's (without a
/// syntactic diagnostic), added to `reported`, the pin's diagnostics: the
/// syntax gate's errors, with the features `features` lifted (`gate`,
/// whose record of the constructs it rejected is returned for the
/// lowering's refusals, D-859), the STC0027 errors but at a reference the
/// gate rejects, each before the pin's errors that follow from it
/// (`unavailable::relate`), then the import checks (`modules`), the
/// Submilli rules of imports and scripts (`bindings`), of generic function
/// values (`generic_conversions`), of the placement and forms of a class's
/// `this`, statics and interfaces (`class_declaration_rules`), of default
/// exports (`module_rules`), of a `toString` no conversion calls
/// (`conversion_rules`), of the class forms TypeScript types unsoundly
/// (`class_rules`), of the copies that are not of their type (`copy_rules`),
/// of the writes to a built-in namespace
/// (`namespace_rules`), of a pattern's circular reads (`pattern_rules`),
/// of the length form of the `Array` constructor (`array_rules`) and of
/// the exceptions, a thrown value of no `Error` class and a catch clause no
/// error reaches (`exception_rules`), in that order, with the others of
/// the layer: the writes through a union or a brand and of a method (`member_rules`,
/// after a `delete`'s, `delete_rules`), the reads of a member a value may
/// not have by its type (`absent_member_rules`), the writes through a cast (`cast_rules`), and of a module-level `let`'s initializer, a variable's definite
/// assignment assertion and a union with `void` outside a return type
/// among them (`declaration_rules`), and the prototypes a program sets or
/// reads (`prototype_rules`, before them); then a read narrowed to the type
/// `Function` (`function_type_rules`), the narrowings the profile does not
/// take (`narrowing_rules`), the type predicates a function writes
/// (`predicate_rules`) and a value of a type parameter a
/// function literal shares with an enclosing one (`generic_rules`) and the
/// runtime's limits of the generic forms (`generic_rules::limits`); then,
/// over every error before it, the `any` ban (`any_rules`). Last, over all
/// of `reported`, each suppression directive's warning and the row named
/// on each error a directive no longer hides (`directive_rules`). The
/// detectors of the run-time causes ask them too (`causes`, test-support).
pub(crate) fn submilli_checks(
    program: &Program,
    pool: &mut CheckerPool<'_>,
    files: &Files<'_>,
    scope: &GlobalScope<'_>,
    package_name: &str,
    package_modules: Option<&ModuleTable>,
    features: Features,
    reported: &mut Vec<crate::diagnostic::Diagnostic>,
) -> Result<(crate::gate::Gate, crate::feature_rules::Made), CompilerFailure> {
    // (The pin's errors, before the checks after it add theirs: a rule
    // leaves a construct the pin reports an error inside to that error.)
    let pin_errors = crate::span_sets::Inners::pin_errors(reported);
    // (Before any rule reads the typed facts, which it completes.)
    let circular_reads = crate::pattern_rules::settle(program, pool, files, reported)?;
    let mut gate = crate::gate::check(program, pool, files, features, &pin_errors)?;
    gate.relate_global_types(reported);
    gate.place(reported);
    let mut unavailable = crate::unavailable::check(program, pool, files, scope)?;
    unavailable.retain(|(diagnostic, _)| !gate.reports_at(diagnostic.span));
    crate::unavailable::relate(reported, unavailable);
    reported.extend(crate::modules::type_only_imports(
        files,
        package_name,
        &scope.type_only_packages(),
    )?);
    if let Some(table) = package_modules {
        reported.extend(crate::modules::cycle(files, table)?);
    }
    let compile = match package_modules {
        Some(table) => Compile::Package(table),
        None => Compile::Script,
    };
    reported.extend(crate::bindings::check(
        files,
        scope.submilli_scope(),
        compile,
    )?);
    reported.extend(crate::generic_conversions::check(program, pool, files)?);
    reported.extend(crate::class_declaration_rules::check(
        program,
        pool,
        files,
        &pin_errors,
    )?);
    reported.extend(crate::module_rules::check(program, pool, files)?);
    reported.extend(crate::conversion_rules::check(program, pool, files)?);
    reported.extend(crate::class_rules::check(program, pool, files)?);
    reported.extend(crate::copy_rules::check(program, pool, files, &pin_errors)?);
    reported.extend(crate::override_rules::check(program, pool, files)?);
    reported.extend(crate::namespace_rules::check(program, pool, files)?);
    reported.extend(crate::pattern_rules::check(
        program,
        files,
        &circular_reads,
    )?);
    reported.extend(crate::array_rules::check(
        program,
        pool,
        files,
        &pin_errors,
    )?);
    reported.extend(crate::spread_rules::check(
        program,
        pool,
        files,
        &pin_errors,
    )?);
    reported.extend(crate::computed_key_rules::check(
        program,
        pool,
        files,
        &pin_errors,
    )?);
    reported.extend(crate::exception_rules::check(program, pool, files)?);
    // (Off, the gate rejects every `delete`: its one error.)
    if features.has(crate::features::Feature::Delete) {
        reported.extend(crate::delete_rules::check(
            program,
            pool,
            files,
            &pin_errors,
        )?);
    }
    reported.extend(crate::member_rules::check(
        program,
        pool,
        files,
        features,
        &pin_errors,
    )?);
    reported.extend(crate::absent_member_rules::check(
        program,
        pool,
        files,
        &pin_errors,
    )?);
    reported.extend(crate::cast_rules::check(program.ast(), files, &pin_errors)?);
    reported.extend(crate::function_rules::check(program, pool, files)?);
    reported.extend(crate::early_error_rules::check(
        program.ast(),
        files,
        &pin_errors,
    )?);
    reported.extend(crate::prototype_rules::check(
        program,
        pool,
        files,
        &pin_errors,
    )?);
    reported.extend(crate::declaration_rules::check(
        program,
        pool,
        files,
        &pin_errors,
    )?);
    reported.extend(crate::operator_rules::check(
        program,
        pool,
        files,
        &pin_errors,
    )?);
    let found = crate::feature_rules::check(
        program,
        pool,
        files,
        scope,
        features,
        &pin_errors,
        gate.errors(),
    )?;
    reported.extend(found.diagnostics);
    gate.add_lifted(found.lifted);
    let function_types = crate::function_type_rules::check(program, pool, files)?;
    reported.extend(function_types);
    reported.extend(crate::narrowing_rules::check(
        program,
        pool,
        files,
        features,
        &pin_errors,
    )?);
    reported.extend(crate::predicate_rules::check(
        program,
        pool,
        files,
        &pin_errors,
        package_modules.is_none(),
    )?);
    let shared = crate::generic_rules::check(program, pool, files)?;
    reported.extend(shared);
    reported.extend(crate::generic_rules::limits::check(
        program,
        pool,
        files,
        &pin_errors,
    )?);
    let anys = crate::any_rules::check(program, pool, files, &gate, &circular_reads, reported)?;
    reported.extend(anys.diagnostics);
    crate::directive_rules::check(program.ast(), files, reported)?;
    let mut made = found.made;
    made.hidden_anys = anys.hidden;
    made.circular_reads = circular_reads;
    Ok((gate, made))
}

/// The Submilli codes whose errors cover nothing of the lowering's (PRF-021,
/// D-935): rules after the check that reject a construct the lowering
/// lowers as TypeScript means it (a write through a union or a brand, the
/// runtime's limits of the generic forms, a write to a method, D-949, a
/// read the profile does not narrow and a call whose flow it does not
/// take, D-989, a type predicate its function does not keep, D-1012, a `flat`,
/// a spread argument and a tuple's method whose types the run does not
/// keep, PRF-007; an `Array.from` whose elements are missing, PRF-009; a
/// declaration named as its catch clause's variable, PRF-158, PRF-225; a
/// computed name or a record over a member, PRF-397, PRF-472), so
/// that the lowering runs as without them, as it runs without the gate's
/// errors (D-859).
const UNCOVERING: [crate::diagnostic::Stc; 17] = [
    crate::diagnostic::Stc::UnionMemberWrite,
    crate::diagnostic::Stc::BrandedMemberWrite,
    crate::diagnostic::Stc::GenericLimits,
    crate::diagnostic::Stc::MethodSlotWrite,
    crate::diagnostic::Stc::UnstableNarrowing,
    crate::diagnostic::Stc::CallFlow,
    crate::diagnostic::Stc::UserPredicate,
    crate::diagnostic::Stc::GuardFalseBranch,
    crate::diagnostic::Stc::AssertionPredicate,
    crate::diagnostic::Stc::InferredGuard,
    crate::diagnostic::Stc::FlatStaticType,
    crate::diagnostic::Stc::SpreadPositionShift,
    crate::diagnostic::Stc::TupleMutators,
    crate::diagnostic::Stc::ArrayFromArrayLike,
    crate::diagnostic::Stc::CatchBlockDeclaration,
    crate::diagnostic::Stc::ComputedKeyOverMember,
    crate::diagnostic::Stc::RecordOverMember,
];

/// The row whose errors cover nothing either, where its code reports another
/// that does (PRF-158): a class field's `!`, whose type is as without it.
const UNCOVERING_ROW: &str = "definite-assignment-field";

/// `covering` without the errors of [`UNCOVERING`]'s codes and of
/// [`UNCOVERING_ROW`].
fn without_uncovering_rules(
    covering: std::borrow::Cow<'_, [crate::diagnostic::Diagnostic]>,
) -> std::borrow::Cow<'_, [crate::diagnostic::Diagnostic]> {
    let uncovering = |diagnostic: &crate::diagnostic::Diagnostic| {
        let crate::diagnostic::Code::Stc(stc) = diagnostic.code else {
            return false;
        };
        UNCOVERING.contains(&stc) || diagnostic.rule == Some(UNCOVERING_ROW)
    };
    if !covering.iter().any(uncovering) {
        return covering;
    }
    std::borrow::Cow::Owned(
        covering
            .iter()
            .filter(|diagnostic| !uncovering(diagnostic))
            .cloned()
            .collect(),
    )
}

/// Whether `diagnostics` has an error.
pub fn has_errors(diagnostics: &[Diagnostic]) -> bool {
    diagnostics
        .iter()
        .any(|diagnostic| diagnostic.severity == Severity::Error)
}

/// Which library a program loads.
#[derive(Clone, Copy)]
pub(crate) enum Library<'s, 'd> {
    /// None, and no module resolution: a parse.
    None,
    /// The rendered declarations of a global scope.
    Declarations(&'s GlobalScope<'d>),
}

/// The compiler options of `submilli` mode.
pub(crate) fn submilli_options() -> CompilerOptions {
    // A Submilli script or module is a module, as upstream's are: its top
    // level is its own, never the global scope (D-092). The rendered
    // declarations are the runtime's, which upstream does not check by
    // TypeScript's rules: the pin reads them as declared and checks only the
    // caller's sources (`skipDefaultLibCheck`, D-104).
    // The profile hooks know the global scope's packages and prelude
    // namespaces once a library is loaded (`program_options_with`).
    // TypeScript's rules of §13 of `docs/divergences.md` are this checker's
    // (D-125, D-225): the four options below make the pin report a missing
    // return, unreachable code, a clause that falls through and a property
    // never assigned as errors (INT-008). A type in a message is printed in
    // full (`noErrorTruncation`, `docs/diagnostics.md` principle 6, DIA-001)
    // until the checker has so printed 1 MiB, then at the pin's default
    // length (D-827, `profile::UNTRUNCATED_TYPE_TEXT`).
    CompilerOptions {
        strict: Tristate::True,
        no_error_truncation: Tristate::True,
        no_implicit_returns: Tristate::True,
        allow_unreachable_code: Tristate::False,
        no_fallthrough_cases_in_switch: Tristate::True,
        strict_property_initialization: Tristate::True,
        // An array's, a string's, a `Record`'s and a match's group's read by
        // an index is `T`, as the pin's default has it (D-098, PRF-007); the
        // element that is not there is the run's (row `missing-value`).
        no_unchecked_indexed_access: Tristate::False,
        module_detection: ModuleDetectionKind::FORCE,
        skip_default_lib_check: Tristate::True,
        profile: Profile::Submilli(SubmilliScope::default()),
        ..CompilerOptions::default()
    }
}

/// The options of a program of `modules` in `submilli` mode, which
/// resolves its imports through `resolution` (`modules`).
pub(crate) fn program_options(
    modules: &[SourceModule<'_>],
    library: Library<'_, '_>,
    resolution: &Rc<Resolution>,
) -> Result<ProgramOptions, CompilerFailure> {
    program_options_with(modules, library, submilli_options(), resolution)
}

/// [`program_options`] with `compiler_options`, whose profile, in
/// `submilli` mode, is given the scope of the library's declarations.
pub(crate) fn program_options_with(
    modules: &[SourceModule<'_>],
    library: Library<'_, '_>,
    mut compiler_options: CompilerOptions,
    resolution: &Rc<Resolution>,
) -> Result<ProgramOptions, CompilerFailure> {
    let declarations = match library {
        Library::None => &[][..],
        Library::Declarations(scope) => {
            if let Profile::Submilli(profile_scope) = &mut compiler_options.profile {
                *profile_scope = scope.submilli_scope().clone();
            }
            scope.files()
        }
    };
    let fs: Rc<dyn crate::frontend::vfs::Fs> = Rc::new(MemoryFs::new(
        modules
            .iter()
            .map(|module| (module.path.to_string(), module.text.to_string()))
            .chain(declarations.iter().map(|file| {
                (
                    format!("{LIBRARY_DIRECTORY}/{}", file.name),
                    file.text.clone(),
                )
            })),
    ));
    let input = ProgramInput::new(
        Rc::new(compiler_options),
        modules
            .iter()
            .map(|module| module.path.to_string())
            .collect(),
        Some(declarations.iter().map(|file| file.name.clone()).collect()),
        "/".to_string(),
    );
    // The host's file system caches hash under keys of their own (D-080).
    let keys = KeyedState::from_entropy()
        .map_err(|error| error.into_compiler_failure(CompilerStage::Parse))?;
    Ok(ProgramOptions {
        host: new_cached_fs_compiler_host("/", fs, LIBRARY_DIRECTORY, None, &keys),
        config: Rc::new(input),
        typings_location: String::new(),
        project_name: String::new(),
        create_module_resolver: Some(resolution.factory()),
        skip_module_resolution: matches!(library, Library::None),
    })
}

/// The module names of `root` that the pin's loader resolves
/// (`fileloader.go`'s `resolveImportsAndModuleAugmentations`): the module
/// references the parser collects (`collectExternalModuleReferences`: the
/// string specifiers of imports and re-exports, the absolute ones inside an
/// ambient module, dynamic imports and `import()` types), then the string
/// names of module augmentations (`declare module "m" {}` in a module; a
/// `declare global` names none), in source order (the parser collects the
/// dynamic ones and the augmentations apart).
fn import_specifiers(ast: &Ast, root: Node) -> Vec<String> {
    let info = source_file_info(ast, root);
    let mut specifiers: Vec<Node> = info
        .imports
        .iter()
        .copied()
        .chain(
            info.module_augmentations
                .iter()
                .copied()
                .filter(|name| name.kind(ast) == SyntaxKind::StringLiteral),
        )
        .collect();
    specifiers.sort_by_key(|specifier| specifier.pos(ast));
    specifiers
        .into_iter()
        .map(|specifier| literal_text(specifier.text(ast)))
        .collect()
}

/// A program failure as the caller's: its span, which names a file of the
/// program's `Ast`, mapped to the caller's file id when the failure is
/// located in one of `modules`, and dropped otherwise.
pub(crate) fn located(failure: ProgramFailure, modules: &[SourceModule<'_>]) -> CompilerFailure {
    let ProgramFailure { failure, location } = failure;
    let span = location.and_then(|location| {
        let module = modules
            .iter()
            .find(|module| module.path == location.file_name)?;
        // (Of a text made by edits, the caller's offset.)
        let caller = |offset: u32| {
            let at = usize::try_from(offset).ok()?;
            u32::try_from(before_edits(module.edits, at)).ok()
        };
        let (start, end) = (location.byte_start, location.byte_end);
        Span::new(module.file, caller(start)?, caller(end)?).ok()
    });
    match failure {
        CompilerFailure::Limit {
            stage,
            message,
            help,
            ..
        } => CompilerFailure::Limit {
            stage,
            span,
            message,
            help,
        },
        CompilerFailure::Internal { stage, message, .. } => CompilerFailure::Internal {
            stage,
            span,
            message,
        },
        // A failure of the program's work is never this one, which says the
        // compiler did not run (`compile_thread`); it has no span to map.
        unavailable @ CompilerFailure::Unavailable { .. } => unavailable,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn a_failure_in_a_text_made_by_edits_is_located_in_the_callers() {
        // `export const a = "much longer";` made of the caller's
        // `export const a = "x";`: a failure at the `;` after the edit is
        // at the caller's `;`.
        let edits = [crate::sources::Edit {
            text: (17, 30),
            caller: (17, 20),
        }];
        let module = SourceModule {
            path: "/config.ts",
            file: FileId(2),
            text: "export const a = \"much longer\";",
            edits: &edits,
        };
        let failure = ProgramFailure {
            failure: CompilerFailure::Limit {
                stage: CompilerStage::Infer,
                span: None,
                message: String::new(),
                help: Vec::new(),
            },
            location: Some(boundary::FailureLocation {
                file_name: "/config.ts".to_string(),
                start: 30,
                end: 31,
                line: 0,
                column: 30,
                byte_start: 30,
                byte_end: 31,
                text: String::new(),
            }),
        };
        let CompilerFailure::Limit { span, .. } = located(failure, &[module]) else {
            panic!("a limit");
        };
        assert_eq!(span, Span::new(FileId(2), 20, 21).ok());
    }

    #[test]
    fn a_module_the_program_has_no_file_of_is_an_internal_failure() {
        let module = SourceModule {
            path: "/lib.ts",
            file: FileId(0),
            text: "export {};",
            edits: &[],
        };
        let modules = [module];
        let program = boundary::load_program(
            program_options(&modules, Library::None, &Rc::default()).unwrap(),
        )
        .unwrap();
        assert!(Files::of(&program, &modules, CompilerStage::Parse).is_ok());
        let missing = SourceModule {
            path: "/missing.ts",
            file: FileId(3),
            text: "",
            edits: &[],
        };
        let failure = Files::of(&program, &[module, missing], CompilerStage::Infer).err();
        assert!(
            matches!(
                failure,
                Some(CompilerFailure::Internal {
                    stage: CompilerStage::Infer,
                    span: Some(span),
                    ..
                }) if span == Span::at(FileId(3))
            ),
            "{failure:?}"
        );
    }
}
