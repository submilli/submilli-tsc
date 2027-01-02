//! Lowering of a checked program to the contract's [`TypedAst`].
//!
//! The lowering reads the program's syntax and what the checker recorded
//! while it checked it (`checker::typed_facts`, D-156); it never checks an
//! expression again. It builds a tree of the contract's shape that means to
//! upstream's back end (`capture`, `desugar`, `codegen`) what the program
//! means in TypeScript: the types are the pin checker's, the spans our
//! syntax tree's. It is tested on its own, by the back end accepting the
//! tree and the program running as it states (D-167), not by comparison
//! with what upstream's own front end would build.
//!
//! INT-004 lowers a script's own code (`script`; the subset of D-154): its
//! functions, globals, locals, literals, operators on numbers, strings and
//! booleans, assignments, `if`, `while`, `break`, `continue`, `return` and
//! the calls of its own functions and function values, with the types they
//! use (`types`). INT-014 adds what a script reaches in the global scope
//! (`declared`, `calls`, `members`): its imports of packages, the values and
//! functions of the prelude, the host packages and the standard library,
//! the methods and properties of their interfaces, the intrinsics, and the
//! script's generic functions (D-177). INT-005 lowers the types that need
//! no declaration of the script (`types`, `structures`, `named`, D-199):
//! the structural types, the interfaces, classes, enums and aliases of the
//! global scope with their type arguments, and a type parameter's
//! operators, with the runtime test of each (`interfaces`,
//! `runtime_tests`) and the shapes of a declaration's types. INT-006
//! lowers the reads the checker narrowed (`narrowing`: each a `Narrowed`
//! around the plain read, D-228) and the conditions and operators that
//! take a value of any type (`conditions`; D-227 leaves the rest of the
//! language to INT-019 to INT-025). INT-020 lowers templates and `+`
//! with strings (`strings`), the writes of a name (`assignments`), the
//! comma, `void`, `typeof` as a value, bigint and regular-expression
//! literals and the operators left (D-274); INT-034 the writes of a
//! property or an element in an expression (`member_writes`, D-277);
//! INT-021 closures (`closures`, D-281): arrow functions, function
//! expressions and the functions a block declares, a call of any
//! expression of a function type and a local of a block at the top
//! level (D-280 leaves the rest of functions as values to INT-036 to
//! INT-039, and D-350 the rest of INT-039 to INT-052 to INT-054);
//! INT-036 the generic and type-guard members of packages, the script's
//! own type guards and assertion signatures (D-291);
//! INT-042 the calls a value's type decides (`callees`, D-301): a value
//! of a union of function types or of a type parameter, a `new` of a
//! union, a member called by a literal key, a brand's method, a method
//! through a generic intersection's constraint and an operator on a type
//! parameter's value; INT-035 `delete` of an optional property
//! (`deletes`, CD-009's `DeleteField`, D-310); INT-045 tagged templates
//! (`templates`, CD-016's `TemplateObject`, D-341); INT-054 a predicate
//! of `this` as none, a member of the global scope named after the
//! operands of commas and a narrowed read with no binding to narrow
//! (`function_values`, `narrowing`, D-357); INT-022 the loops (`loops`:
//! `for`, `do`…`while`, `for…of`, `for…in`) and a `let` without an
//! initializer (D-359, D-360); INT-055 `switch` (`switches`, D-367);
//! INT-023 casts and assertions (`casts`, D-399); INT-024 the script's
//! classes of the top level with no `extends` and no type parameters
//! (`classes`, D-414).
//! Everything else is a lowering error
//! at the construct (STC0025, row `not-lowered`, D-157), whose place in
//! the tree is a placeholder. A program with errors is lowered too
//! (INT-026, `covering`): what an error covers is a placeholder with no
//! error of the lowering's, and the tree comes back with every
//! diagnostic, unfit to compile. INT-007 lowers a package: its modules
//! into one tree, in their evaluation order, under upstream's mangled names
//! (`module_set`), with its exports, its modules' surfaces and its
//! declaration (`exports`, `package_declaration`). Every produced tree passes the
//! validator (`validate`) before it is returned. The lowering keeps two
//! limits of its own, which are the contract's measures of a typed AST:
//! the tree's height and the size of its types bound the lowering's and
//! the validator's own walks. A limit that is only the back end's (the
//! closure ABI's arity, the engine's module limits) is not checked here
//! (D-190).
//!
//! Names (INT-142, I-674): the lowering writes and keeps every name of a
//! member, a key, a binding or a type in upstream's literal encoding
//! (`sources::literal_text`: a lone surrogate as a marker and the code point
//! naming it), the form the contract's names and string values have, so a
//! key `"\ud800"` names the same field everywhere. The checker names by the
//! port form (`byte_text`): a lookup by a name the lowering holds goes
//! through `sources::port_text`, the inverse.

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

mod alias_flows;
mod alias_operators;
mod alias_roots;
mod alias_values;
mod assignment_patterns;
mod assignments;
mod auto_accessors;
mod built_types;
mod callees;
mod calls;
mod casts;
mod chains;
mod class_keys;
mod class_own_names;
mod class_writes;
mod classes;
mod closures;
mod conditions;
mod contextual;
mod covering;
mod declarations;
mod declared;
mod deletes;
mod dependency_statics;
mod dispatch;
mod docs;
mod dropped_results;
mod elements;
mod evaluations;
mod evolving_reads;
mod exceptions;
mod exports;
mod expressions;
mod field_checks;
mod function_values;
mod generic_classes;
mod generic_values;
mod guarded;
mod held_elements;
mod held_generics;
mod held_updates;
mod hidden_uses;
mod higher_order;
mod host_generics;
mod host_statics;
mod inferred_flow;
mod inheritance;
mod inherited_statics;
mod instantiated_parts;
mod interfaces;
mod kept_memory;
mod key_names;
mod keyed;
mod keyed_calls;
mod known_members;
mod labels;
mod literals;
mod loops;
mod member_casts;
mod member_writes;
mod members;
mod missing_reads;
mod module_set;
mod named;
mod narrowed_this;
mod narrowing;
mod one_type;
mod operators;
mod outer_bindings;
mod overload_sets;
mod own_calls;
mod package_declaration;
mod parameters;
mod passed_arguments;
mod pattern_reads;
mod pattern_rests;
mod pattern_steps;
mod patterns;
mod private_names;
mod receivers;
mod refused;
mod retyped;
mod ruled_out;
mod ruled_values;
mod runtime_entries;
mod runtime_tests;
mod script;
mod shared_arguments;
mod spreads;
mod stale_reads;
mod statements;
mod static_copies;
mod static_names;
mod static_shadows;
mod stored_locals;
mod stored_reads;
mod stored_texts;
mod strings;
mod structures;
mod super_fields;
#[cfg(test)]
mod sweep_tests;
mod switches;
mod templates;
#[cfg(test)]
mod tests;
mod trials;
mod types;
mod validate;
mod value_sources;
mod variadic_rests;
mod variadic_uses;

use submilli_front_end::compiler_error::{CompilerFailure, CompilerStage};
use submilli_front_end::{ModulePath, PackageDeclaration, TypedAst};

use crate::diagnostic::{Diagnostic, Stc};

use crate::global_scope::GlobalScope;
use crate::prelude::Node;
use crate::program::CheckerPool;
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::Files;
pub(crate) use auto_accessors::is_auto_accessor_storage;
pub(crate) use evaluations::take_evaluation;
pub(crate) use retyped::{CheckAgain, Retyping, UndefinedReads, ValueTellings};
use rustc_hash::FxHashMap;
pub(crate) use script::LoweringFailure;
pub(crate) use stored_reads::is_dropped;
pub(crate) use trials::{FollowedReads, Trials, Tried, TriedReads, Verdict};
pub(crate) use validate::Binders;

/// What a compile lowers: a script (or a package's test script), or the
/// modules of a package, whose program paths `table` gives and whose root
/// module is `root`.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Unit<'u> {
    Script,
    Package {
        table: &'u crate::modules::ModuleTable,
        root: &'u ModulePath,
        /// What its build exports (its modules' statics too, compiled for
        /// its tests).
        surface: submilli_front_end::PackageSurface,
    },
}

impl<'u> Unit<'u> {
    /// The modules of a package; none of a script.
    pub(crate) fn modules(self) -> Option<&'u crate::modules::ModuleTable> {
        match self {
            Unit::Script => None,
            Unit::Package { table, .. } => Some(table),
        }
    }
}

/// What [`lower`] gives.
pub(crate) enum Lowering {
    /// The tree, of a package its declaration, the lowering's own errors, and
    /// the reads another check may be tried with (`trials`).
    Tree(
        TypedAst,
        Option<PackageDeclaration>,
        Vec<Diagnostic>,
        TriedReads,
    ),
    /// Nothing is lowered: TypeScript infers types from these reads that may
    /// hold a stored missing value, so the program is checked again with
    /// each typed so (`retyped`).
    CheckAgain(UndefinedReads),
}

/// The typed AST of the checked program `files`, whose global scope is
/// `scope`, for `package_name`, of the script or the package `unit` (a
/// package's with its declaration, INT-007), with the lowering's own
/// errors: the STC0025 errors of the constructs it cannot express.
/// `reported` are the diagnostics of the checks before it, each with its
/// code: a program with an error is lowered too, and what an error covers
/// adds no error of the lowering's (`covering`, INT-026), nor does a
/// refusal of a type that holds what a form the rules after the check
/// reported makes (`made`, D-867). The tree is always whole and valid;
/// it is fit to compile only when no diagnostic is an error. Where
/// `check_again` allows it, a program that needs another check is not
/// lowered ([`Lowering::CheckAgain`]).
///
/// # Errors
///
/// An internal failure for a node whose range does not fit its file or a
/// produced tree the validator rejects, and a limit for a tree taller than
/// the typed tree's height or a type past the type limits, each with the
/// lowering's errors before it.
pub(crate) fn lower(
    pool: &mut CheckerPool<'_>,
    files: &Files<'_>,
    scope: &GlobalScope<'_>,
    package_name: &str,
    unit: Unit<'_>,
    reported: &[Diagnostic],
    made: crate::feature_rules::Made,
    check_again: CheckAgain,
) -> Result<Lowering, LoweringFailure> {
    let mut modules = match unit {
        Unit::Script => {
            let mut roots = files.roots();
            let (Some(root), None) = (roots.next(), roots.next()) else {
                return Err(LoweringFailure::from(CompilerFailure::Internal {
                    stage: CompilerStage::Infer,
                    span: None,
                    message: "lowering: a script compile has more or fewer files than one"
                        .to_string(),
                }));
            };
            let Some(file) = files.file_of(root) else {
                return Err(LoweringFailure::from(CompilerFailure::Internal {
                    stage: CompilerStage::Infer,
                    span: None,
                    message: "lowering: the script's file is none of the compile's".to_string(),
                }));
            };
            module_set::ModuleSet::script(package_name, root, file)
        }
        Unit::Package {
            table,
            root,
            surface,
        } => module_set::ModuleSet::package(
            files,
            pool.checker(),
            table,
            package_name,
            root,
            surface,
        ),
    };
    let ast = pool.program().ast();
    let library = declared::Library::new(pool.program(), scope);
    let checker = pool.checker();
    modules.bind_imports(ast, checker);
    modules.note_cycle(reported);
    if !checker.typed_facts().is_settled() {
        return Err(LoweringFailure::from(CompilerFailure::Internal {
            stage: CompilerStage::Infer,
            span: None,
            message: "lowering: a check of an expression never ended".to_string(),
        }));
    }
    checker.settle_casts_of_empties();
    // (The lowering adds the errors of row `missing-read-storage`'s rule,
    // then finds what they all cover, `add_recovered`.)
    let mut covering = covering::Covering::of(reported);
    covering.add_errors(&made.hidden_anys);
    covering.set_made(made);
    // The audit of the typed facts (D-230), which keeps something to find
    // with the checker's `test-support` only: every test that lowers holds
    // its program to it. In a program with errors, only the records the
    // lowering reads: the pin types what it reports an error in by its
    // error recovery (a call that matched no signature takes a candidate
    // inferred after the arguments' settled checks), and the lowering
    // reads no record under a placeholder or in a function it leaves out
    // (INT-026).
    let mut mixed = Vec::new();
    let mut starts: FxHashMap<Node, covering::TokenStarts> = FxHashMap::default();
    for record in checker.typed_facts().mixed_records() {
        // (The pin checks a spread's operand from the spread and from the call
        // or literal around it, each for a type of its own (`getSpreadArgumentType`),
        // and the lowering reads the operand's record alone: I-2789.)
        let around = record.operand.parent(ast);
        if around.kind(ast) == crate::prelude::SyntaxKind::SpreadElement
            && (record.node == around || record.node == around.parent(ast))
        {
            continue;
        }
        let root = crate::ast::get_source_file_of_node(ast, record.node);
        let start = starts.entry(root).or_default().of(ast, record.node, root);
        let span = files.span(root, start, record.node.end(ast))?;
        if !covering.has_errors() {
            return Err(LoweringFailure::from(mixed_failure(ast, record)));
        }
        mixed.push((record, span));
    }
    let script::Lowered {
        typed_ast,
        externals,
        refusals,
        unread,
        declaration,
        with_errors,
        undefined_reads,
        tried,
    } = script::lower_script(
        ast,
        checker,
        files,
        library,
        &modules,
        covering,
        check_again,
    )?;
    if !undefined_reads.is_empty() {
        return Ok(Lowering::CheckAgain(undefined_reads));
    }
    let refusals: Vec<Diagnostic> = refusals.into_iter().map(readable).collect();
    if let Some((record, _)) = mixed.into_iter().find(|(_, span)| {
        !unread.iter().any(|outer| {
            outer.start <= span.start && span.end <= outer.end && outer.file == span.file
        })
    }) {
        return Err(LoweringFailure {
            failure: mixed_failure(ast, record),
            diagnostics: refusals,
        });
    }
    let with_errors = with_errors || !refusals.is_empty();
    if let Err(failure) = validate::validate(&typed_ast, &externals, &modules, with_errors, ast) {
        return Err(LoweringFailure {
            failure,
            diagnostics: refusals,
        });
    }
    Ok(Lowering::Tree(typed_ast, declaration, refusals, tried))
}

/// `diagnostic`, a refusal of the lowering's, with each name it quotes in
/// upstream's literal encoding (D-786) written readably: a lone surrogate
/// as its escape (I-712). Quoted source and printed types are in the same
/// encoding (`quoting::as_literal`), so they stay as written (I-737).
fn readable(mut diagnostic: Diagnostic) -> Diagnostic {
    use submilli_tsc_core::literal_text::readable_text;
    diagnostic.message = readable_text(&diagnostic.message);
    for related in &mut diagnostic.related {
        related.message = readable_text(&related.message);
    }
    for help in &mut diagnostic.help {
        if let crate::diagnostic::Help::Note { text } = help {
            *text = readable_text(text);
        }
    }
    diagnostic
}

/// The internal failure of the audit's record `record` (D-230).
fn mixed_failure(ast: &crate::ast::Ast, record: crate::prelude::MixedRecord) -> CompilerFailure {
    CompilerFailure::Internal {
        stage: CompilerStage::Infer,
        span: None,
        message: format!(
            "lowering: the record of the expression at {}..{} is of another check than its operand's at {}..{}",
            record.node.pos(ast),
            record.node.end(ast),
            record.operand.pos(ast),
            record.operand.end(ast),
        ),
    }
}

/// The STC0025 phrase of a construct by its syntax kind: "a `Block`", "an
/// `EnumDeclaration`".
fn kind_phrase(kind: crate::prelude::SyntaxKind) -> String {
    let kind = format!("{kind:?}");
    let article = if kind.starts_with(['A', 'E', 'I', 'O', 'U']) {
        "an"
    } else {
        "a"
    };
    format!("{article} `{kind}`")
}

/// Whether the check before the lowering reported an error, which an
/// STC0025 error's help says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Checked {
    /// The program type checks.
    Clean,
    /// It has errors (INT-026): fixing them is not enough to compile it.
    WithErrors,
}

impl Checked {
    fn of(covering: &covering::Covering) -> Self {
        if covering.has_errors() {
            Checked::WithErrors
        } else {
            Checked::Clean
        }
    }

    /// The help of a construct's STC0025 error.
    fn construct_help(self) -> &'static str {
        match self {
            Checked::Clean => {
                "the program type checks, but it cannot be compiled to run until the lowering supports this construct"
            }
            Checked::WithErrors => {
                "even once the program's errors are fixed, it cannot be compiled to run until the lowering supports this construct"
            }
        }
    }
}

/// The STC0025 error at `node` for `construct` ("a `<kind>`", "the type
/// `<T>`" or "the narrowing of `<x>`"), whose help says whether the program
/// type checks.
fn not_lowered(
    files: &Files<'_>,
    node: Node,
    construct: &str,
    checked: Checked,
) -> Result<Diagnostic, CompilerFailure> {
    let ast = files.ast();
    let root = crate::ast::get_source_file_of_node(ast, node);
    let start = get_token_pos_of_node(ast, node, root, false);
    Ok(Diagnostic::stc(
        Stc::NotLowered,
        files.span(root, start, node.end(ast))?,
        format!("this compiler cannot lower {construct} to the runtime's typed AST yet"),
    )
    .with_note(checked.construct_help()))
}
