//! The rows of declarations and initialization (`docs/divergences.md` §4)
//! that `submilli` mode rejects, rules of the layer after the check
//! (D-231; PRF-002, D-874), each with the row's repair:
//!
//! - **`required-initializer`** (STC0062; the operator's O-02 as D-083
//!   revised it): a `let` of the module's top level (a script's or a
//!   package module's, exported or not, not `declare`d; a namespace body's
//!   too, which runs where the module is loaded, D-876) declared with a
//!   type and no initializer, whose type `undefined` is not assignable to
//!   (`let n: number;`). A function's or a block's `let` is TypeScript's:
//!   its reads are checked by definite assignment (TS2454). The error is at
//!   the name.
//! - **`definite-assignment-assertion`** (STC0063; O-03, D-872): the `!`
//!   of a variable's declaration (`let x!: T`), wherever it is; the error
//!   is at the `!`. A class field's `x!: T` is row
//!   `definite-assignment-field` (`Proposed`), TypeScript's until the
//!   operator decides it. A declaration of a `!` has its error alone, not
//!   `required-initializer`'s too: removing the `!` is the repair of both.
//! - **`void-position`** (STC0064; O-07): a written `void` that is not
//!   within the return type of a function or a signature (D-876: a return
//!   type's union, type argument or element, `Promise<void>`, `void |
//!   number`, is a return type's): a variable's, a parameter's (`this:
//!   void` too), a field's or an index signature's type, a union's member,
//!   an array's or a tuple's element or a type argument outside a return
//!   type (`Map<string, void>`), a constraint or default of a type
//!   parameter, a type alias. The `void` operator (`void 0`) is a value,
//!   no type; a value TypeScript types `void` that no `void` is written
//!   for (`const x = f()` of an `f(): void`) is TypeScript's (D-874).
//!
//! None where the pin reports an error within the finding's node: the
//! error is the pin's alone (`pin_errors`).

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

use submilli_front_end::compiler_error::CompilerFailure;

use crate::ast::Ast;
use crate::diagnostic::{Diagnostic, Stc};
use crate::prelude::{Checker, Node, NodeFlags, SyntaxKind};
use crate::program::{CheckerPool, Program};
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::Files;
use crate::span_sets::Inners;

/// The error of a module-level `let` of no initializer.
const REQUIRED_INITIALIZER: &str = "A module-level 'let' whose type excludes 'undefined' requires an initializer in this language profile.";

/// The error of a variable's definite assignment assertion.
const DEFINITE_ASSIGNMENT: &str =
    "A definite assignment assertion on a variable is excluded from this language profile.";

/// The repair of a variable's definite assignment assertion.
const DEFINITE_ASSIGNMENT_REPAIR: &str = "remove the `!` and assign the variable before it is read: TypeScript then checks every read of a function's `let`, and a module-level `let` needs an initializer or a type that holds `undefined`";

/// The error of a `void` outside a return type.
const VOID_POSITION: &str = "'void' outside a return type is excluded from this language profile.";

/// The repair of a `void` outside a return type.
const VOID_POSITION_REPAIR: &str = "write `undefined` where the value is absent, or `unknown` where it holds what a `void` function returns (a `void` function may return any value)";

/// The repair of a `this: void` parameter.
const VOID_THIS_REPAIR: &str =
    "remove the `this` parameter, or write `this: unknown` if the function reads no `this`";

/// A finding of the rules.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Finding {
    /// A module-level `let`'s name, with the written type quoted for the
    /// repair, and the union of it with `undefined` written out (in
    /// parentheses where `| undefined` would join a part of it: a function,
    /// a constructor or a conditional type).
    RequiredInitializer {
        name: String,
        ty: String,
        or_undefined: String,
    },
    DefiniteAssignment,
    /// A `void` outside a return type; whether it is a `this` parameter's
    /// type, whose repair is the parameter's.
    VoidPosition {
        this_parameter: bool,
    },
}

impl Finding {
    const fn code(&self) -> Stc {
        match self {
            Finding::RequiredInitializer { .. } => Stc::RequiredInitializer,
            Finding::DefiniteAssignment => Stc::DefiniteAssignmentAssertion,
            Finding::VoidPosition { .. } => Stc::VoidPosition,
        }
    }

    fn message(&self) -> &'static str {
        match self {
            Finding::RequiredInitializer { .. } => REQUIRED_INITIALIZER,
            Finding::DefiniteAssignment => DEFINITE_ASSIGNMENT,
            Finding::VoidPosition { .. } => VOID_POSITION,
        }
    }

    fn repair(&self) -> String {
        match self {
            Finding::RequiredInitializer {
                name,
                ty,
                or_undefined,
            } => format!(
                "initialize it, `let {name}: {ty} = <value>;`, or declare a type that holds `undefined`, `let {name}: {or_undefined};`"
            ),
            Finding::DefiniteAssignment => DEFINITE_ASSIGNMENT_REPAIR.to_string(),
            Finding::VoidPosition {
                this_parameter: true,
            } => VOID_THIS_REPAIR.to_string(),
            Finding::VoidPosition {
                this_parameter: false,
            } => VOID_POSITION_REPAIR.to_string(),
        }
    }
}

/// The errors of the three rows over the caller's sources, in the caller's
/// order and by position in each; none where the pin reports an error
/// (`pin_errors`) within the finding's node.
///
/// # Errors
///
/// An internal failure when a finding's range is outside its file.
pub(crate) fn check(
    program: &Program,
    pool: &mut CheckerPool<'_>,
    files: &Files<'_>,
    pin_errors: &Inners,
) -> Result<Vec<Diagnostic>, CompilerFailure> {
    let ast = program.ast();
    let checker = pool.checker();
    let mut diagnostics = Vec::new();
    for root in files.roots() {
        let mut found: Vec<(i32, i32, Finding)> = Vec::new();
        // An explicit stack: a source nests as deep as the parser allows.
        // Each node with its context, decided from its parent's so that
        // each node is decided once: whether it is within a written return
        // type (`in_return_type`), and whether it is a statement of a body
        // that runs where the module is loaded (`runs_at_load`).
        let mut stack = vec![(
            root,
            Context {
                in_return: false,
                at_load: false,
            },
        )];
        while let Some((node, context)) = stack.pop() {
            let at_load = runs_at_load(ast, node, context.at_load);
            node.for_each_child(ast, |child| {
                stack.push((
                    child,
                    Context {
                        in_return: in_return_type(ast, node, context.in_return, child),
                        at_load,
                    },
                ));
                false
            });
            for (within, at, finding) in findings(ast, checker, root, node, context) {
                let start = get_token_pos_of_node(ast, within, root, false);
                if pin_errors.any_within(files.span(root, start, within.end(ast))?) {
                    continue;
                }
                let at_start = get_token_pos_of_node(ast, at, root, false);
                found.push((at_start, at.end(ast), finding));
            }
        }
        found.sort_unstable();
        for (start, end, finding) in found {
            diagnostics.push(
                Diagnostic::stc(
                    finding.code(),
                    files.span(root, start, end)?,
                    finding.message(),
                )
                .with_note(finding.repair()),
            );
        }
    }
    Ok(diagnostics)
}

/// Where a node of the walk is.
#[derive(Clone, Copy)]
struct Context {
    /// Within a written return type.
    in_return: bool,
    /// A child of a body that runs where the module is loaded (a statement
    /// of the source file or of such a namespace's body).
    at_load: bool,
}

/// The findings at `node` of the source `root`, at `context`: each with the
/// node the pin's errors are looked for within and the node its error is
/// at.
fn findings(
    ast: &Ast,
    checker: &mut Checker<'_>,
    root: Node,
    node: Node,
    context: Context,
) -> Vec<(Node, Node, Finding)> {
    match node.kind(ast) {
        SyntaxKind::VariableDeclaration => {
            let exclamation = node.exclamation_token(ast);
            if exclamation.is_some() {
                return vec![(node, exclamation, Finding::DefiniteAssignment)];
            }
            Vec::new()
        }
        SyntaxKind::VariableStatement if context.at_load => {
            module_level_lets(ast, checker, root, node)
        }
        SyntaxKind::VoidKeyword if !context.in_return => {
            vec![(
                node,
                node,
                Finding::VoidPosition {
                    this_parameter: is_this_type(ast, node),
                },
            )]
        }
        _ => Vec::new(),
    }
}

/// The findings of row `required-initializer` of the module-level
/// statement `statement` (of a source file, or of a namespace's body, which
/// runs once where the module is loaded, as the module's statements do,
/// D-876; `runs_at_load`): each `let` of an identifier declared with a type and no
/// initializer (nor a `!`, which is the other row's), whose type
/// `undefined` is not assignable to; none of a `declare`d statement or of
/// one in an ambient context (`declare namespace`).
fn module_level_lets(
    ast: &Ast,
    checker: &mut Checker<'_>,
    root: Node,
    statement: Node,
) -> Vec<(Node, Node, Finding)> {
    let list = statement.declaration_list(ast);
    // (The parser parses a `declare`d statement, and each of an ambient
    // namespace's, in the ambient context, whose flag the node keeps.)
    if !crate::ast::is_let(ast, list) || statement.flags(ast).intersects(NodeFlags::AMBIENT) {
        return Vec::new();
    }
    let mut found = Vec::new();
    for declaration in list.declarations(ast).nodes(ast).iter() {
        let name = declaration.name(ast);
        let ty = declaration.type_(ast);
        // (A pattern has no symbol of its own to ask the type of: it is
        // the pin's TS1182 without an initializer.)
        if name.kind(ast) != SyntaxKind::Identifier
            || ty.is_nil()
            || declaration.initializer(ast).is_some()
            || declaration.exclamation_token(ast).is_some()
        {
            continue;
        }
        // (Each declaration's query on its own, as the other rules ask.)
        checker.begin_query();
        let symbol = checker.get_symbol_of_declaration(declaration);
        if symbol.is_nil() {
            continue;
        }
        let declared = checker.get_type_of_symbol(symbol);
        let undefined = checker.undefined_type;
        if checker.is_type_assignable_to(undefined, declared) {
            continue;
        }
        let written = crate::quoting::quoted_source(ast, root, ty);
        let or_undefined = if matches!(
            ty.kind(ast),
            SyntaxKind::FunctionType | SyntaxKind::ConstructorType | SyntaxKind::ConditionalType
        ) {
            format!("({written}) | undefined")
        } else {
            format!("{written} | undefined")
        };
        found.push((
            declaration,
            name,
            Finding::RequiredInitializer {
                name: crate::quoting::quoted_source(ast, root, name),
                ty: written,
                or_undefined,
            },
        ));
    }
    found
}

/// Whether the statements of `node` (a node whose own place is decided by
/// `node_at_load`, the context its parent gave it) run where the module is
/// loaded: a source file's, and a namespace's body's where the namespace
/// is such a statement (or the inner name of a dotted one, `namespace
/// A.B`) of an identifier's name; not a namespace in a function (the
/// pin's TS1235), of a quoted name (an ambient module's) or the global
/// scope's augmentation (`global`), whose `let` the rule leaves to the
/// pin.
fn runs_at_load(ast: &Ast, node: Node, node_at_load: bool) -> bool {
    match node.kind(ast) {
        SyntaxKind::SourceFile => true,
        SyntaxKind::ModuleDeclaration => {
            node_at_load
                && node.name(ast).kind(ast) == SyntaxKind::Identifier
                && !crate::ast::is_global_scope_augmentation(ast, node)
        }
        SyntaxKind::ModuleBlock => node_at_load,
        _ => false,
    }
}

/// Whether `child`, a child of `parent`, is within the written return type
/// of a function or a signature, where `parent` is so when `parent_in_return`
/// holds: the `type` of a function-like node but an index signature (whose
/// `type` is its values') is; below it, a node is while its parent is a type
/// node, through parentheses, a union's member, a type argument, an array's
/// or a tuple's element, a conditional type's part (`Promise<void>`, `void
/// | number`), not through a member, a parameter or a type parameter (none
/// of which is a type node) nor a mapped type's member type (`{ [K in X]:
/// void }` is a field's, as `{ a: void }` is). (The `void` operator's
/// keyword is a token of its expression, no node the walk visits.)
fn in_return_type(ast: &Ast, parent: Node, parent_in_return: bool, child: Node) -> bool {
    if crate::ast::is_function_like(ast, parent) && parent.kind(ast) != SyntaxKind::IndexSignature {
        return parent.type_(ast) == child;
    }
    parent_in_return
        && parent.kind(ast) != SyntaxKind::MappedType
        && crate::ast::is_type_node(ast, parent)
}

/// Whether the written `void` is, through parentheses, the type of a `this`
/// parameter (`this: void`). (Linear over the rule's findings: a chain of
/// parentheses holds one type, so each is climbed for one `void` alone.)
fn is_this_type(ast: &Ast, void: Node) -> bool {
    let mut parent = void.parent(ast);
    while parent.kind(ast) == SyntaxKind::ParenthesizedType {
        parent = parent.parent(ast);
    }
    // (A type node a parameter holds is its type: its other children are
    // its modifiers, its name and its initializer.)
    parent.kind(ast) == SyntaxKind::Parameter && crate::ast::is_this_parameter(ast, parent)
}
