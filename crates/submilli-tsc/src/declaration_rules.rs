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
//!   is at the `!`. A declaration of a `!` has its error alone, not
//!   `required-initializer`'s too: removing the `!` is the repair of both.
//! - **`definite-assignment-field`** (STC0063; O-593, D-1448; PRF-158): the
//!   `!` of a class field (`x!: T`), whatever its type and whatever assigns
//!   it (a method, the constructor): without the `!` TypeScript checks the
//!   constructor's assignments (TS2564). The error is at the `!`.
//! - **`void-position`** (STC0064; O-07 as the operator revised it,
//!   D-920, D-921): a member of a union type that is not within the return
//!   type of a function or a signature (D-876: a return type's union, type
//!   argument or element, `void | number`, is a return type's), where the
//!   member, through parentheses, is `void` written (`boolean | void`) or
//!   a type the checker types `void` or a union with it (`V | null` of
//!   `type V = void`, `I["v"] | null`), but an alias of the caller's whose
//!   own union is the error; the error is at the member. Every other `void` is
//!   TypeScript's: a variable's, a parameter's (`this: void` too), a
//!   field's, a type argument (`Box<void>`), a type alias of `void`, a
//!   tuple's or an array's element, a constraint.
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

use rustc_hash::FxHashMap;
use submilli_front_end::compiler_error::CompilerFailure;

use crate::ast::Ast;
use crate::diagnostic::{Diagnostic, Stc};
use crate::prelude::{Checker, Node, NodeFlags, SymbolId, SyntaxKind, TypeFlags, TypeId};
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

/// The error of a class field's definite assignment assertion.
const DEFINITE_FIELD: &str =
    "A definite assignment assertion on a class field is excluded from this language profile.";

/// The error of a union with `void` outside a return type.
const VOID_POSITION: &str =
    "A union with 'void' outside a return type is excluded from this language profile.";

/// Why the repair of a union with `void` holds, after what it writes.
const VOID_POSITION_REASON: &str = "where the value is absent (a parameter that calls leave out: an optional one, `x?: T`), or `unknown` for the whole union where it holds what a `void` function returns: a `void` value may hold any value, and narrowing the union takes it for `undefined`";

/// The repair of a union with `void` that is a `this` parameter's type.
const VOID_THIS_REPAIR: &str = "the union is a `this` parameter's type: write `this: unknown` (a plain call passes `void` as `this`, which `undefined` does not hold), or remove the parameter";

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
    /// A class field's `!`, with the field as its repair declares it with an
    /// initializer and as it declares it to hold `undefined`: `None` where
    /// its type does, and the `!` says nothing.
    DefiniteField(Option<(String, String)>),
    /// A union's member `void` outside a return type, written (`None`) or
    /// another member, quoted for the repair, the checker types `void` or a
    /// union with it; whether the union is a `this` parameter's type, whose
    /// repair is the parameter's.
    VoidPosition {
        reference: Option<String>,
        this_parameter: bool,
    },
}

impl Finding {
    const fn code(&self) -> Stc {
        match self {
            Finding::RequiredInitializer { .. } => Stc::RequiredInitializer,
            Finding::DefiniteAssignment | Finding::DefiniteField(_) => {
                Stc::DefiniteAssignmentAssertion
            }
            Finding::VoidPosition { .. } => Stc::VoidPosition,
        }
    }

    /// Its row of `docs/divergences.md`.
    const fn row(&self) -> &'static str {
        match self {
            Finding::RequiredInitializer { .. } => "required-initializer",
            Finding::DefiniteAssignment => "definite-assignment-assertion",
            Finding::DefiniteField(_) => "definite-assignment-field",
            Finding::VoidPosition { .. } => "void-position",
        }
    }

    fn message(&self) -> &'static str {
        match self {
            Finding::RequiredInitializer { .. } => REQUIRED_INITIALIZER,
            Finding::DefiniteAssignment => DEFINITE_ASSIGNMENT,
            Finding::DefiniteField(_) => DEFINITE_FIELD,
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
            Finding::DefiniteField(None) => {
                "remove the `!`: the field's type holds the `undefined` it has before it is assigned"
                    .to_string()
            }
            Finding::DefiniteField(Some((initialized, or_undefined))) => format!(
                "remove the `!` and initialize the field, `{initialized}`, or assign it on every path through the constructor; a field that is first assigned later has a type that holds `undefined`, `{or_undefined}`"
            ),
            Finding::VoidPosition {
                this_parameter: true,
                ..
            } => VOID_THIS_REPAIR.to_string(),
            Finding::VoidPosition {
                reference: None, ..
            } => format!("write `undefined` in place of `void` {VOID_POSITION_REASON}"),
            Finding::VoidPosition {
                reference: Some(reference),
                ..
            } => format!(
                "`{reference}` is `void` or a union with it here: write `undefined` in place of its `void` {VOID_POSITION_REASON}"
            ),
        }
    }
}

/// The errors of the four rows over the caller's sources, in the caller's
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
    // Each alias's one-root decision, made once (`holds_unreported_void`).
    let mut excused = FxHashMap::default();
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
            for (within, at, finding) in
                findings(ast, checker, files, &mut excused, root, node, context)
            {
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
                .with_rule(finding.row())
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
    files: &Files<'_>,
    excused: &mut FxHashMap<SymbolId, bool>,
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
        SyntaxKind::PropertyDeclaration => {
            // (`x?: T` has a `?` there.)
            let postfix = node.postfix_token(ast);
            let ty = node.type_(ast);
            if postfix.is_nil() || postfix.kind(ast) != SyntaxKind::ExclamationToken || ty.is_nil()
            {
                return Vec::new();
            }
            checker.begin_query();
            let repair = (!needs_no_initializer(checker, ty)).then(|| {
                let name = crate::quoting::quoted_source(ast, root, node.name(ast));
                let written = crate::quoting::quoted_source(ast, root, ty);
                let or_undefined = crate::quoting::quoted_or_undefined(ast, root, ty);
                (
                    format!("{name}: {written} = <value>;"),
                    format!("{name}: {or_undefined};"),
                )
            });
            vec![(node, postfix, Finding::DefiniteField(repair))]
        }
        SyntaxKind::VariableStatement if context.at_load => {
            module_level_lets(ast, checker, root, node)
        }
        SyntaxKind::UnionType if !context.in_return && !is_single_union(ast, node) => {
            void_members(ast, checker, files, excused, root, node)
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
        found.push((
            declaration,
            name,
            Finding::RequiredInitializer {
                name: crate::quoting::quoted_source(ast, root, name),
                ty: crate::quoting::quoted_source(ast, root, ty),
                or_undefined: crate::quoting::quoted_or_undefined(ast, root, ty),
            },
        ));
    }
    found
}

/// Whether a field of the type written `written` needs no initializer: its
/// type holds `undefined`, as the pin asks of a field without the `!`
/// (`checkPropertyInitialization`, TS2564), by the type's own flags.
pub(crate) fn needs_no_initializer(checker: &mut Checker<'_>, written: Node) -> bool {
    let declared = checker.get_type_from_type_node(written);
    checker
        .ty(declared)
        .flags
        .intersects(TypeFlags::ANY_OR_UNKNOWN)
        || checker.contains_undefined_type(declared)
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

/// The findings of row `void-position` of `union`, a union type outside a
/// return type (D-921): each member that is, through parentheses, `void`
/// written, or another type the checker types `void` or a union with it
/// (an alias of it, `V` of `type V = void`, `Id<void>`, `import("./m").V`,
/// an indexed access `I["v"]`, a `typeof` query of a `void` value, a
/// conditional type that resolves to it), except a union an alias of the
/// caller's sources declares with `void` in it, whose declaration is the
/// error (one root). A member that is a union is that union's own, which
/// the walk visits. (Linear: each chain of parentheses is a member's
/// alone, each member's type is asked once, and each alias's declaration
/// read once, `excused`.)
fn void_members(
    ast: &Ast,
    checker: &mut Checker<'_>,
    files: &Files<'_>,
    excused: &mut FxHashMap<SymbolId, bool>,
    root: Node,
    union: Node,
) -> Vec<(Node, Node, Finding)> {
    let mut found = Vec::new();
    let mut this_parameter = None;
    for member in union.types(ast).nodes(ast).iter() {
        let at = written_member(ast, member);
        let reference = match at.kind(ast) {
            SyntaxKind::VoidKeyword => None,
            SyntaxKind::UnionType => continue,
            _ if holds_unreported_void(ast, checker, files, excused, at) => {
                Some(crate::quoting::quoted_source(ast, root, at))
            }
            _ => continue,
        };
        let this_parameter = *this_parameter.get_or_insert_with(|| is_this_type(ast, union));
        found.push((
            union,
            at,
            Finding::VoidPosition {
                reference,
                this_parameter,
            },
        ));
    }
    found
}

/// Whether the checker types the type node `node` as `void`, or as a union
/// with a member `void` that is not the declared type of an alias the
/// caller's sources declare as a written union with it (`W` of `type W =
/// void | null`, reported at its own members), nor an instance of one. An
/// alias whose declaration writes no union (`type W = Maybe<void>`, whose
/// instance TypeScript names `W`) reports nothing there: the reference is
/// the error. Each alias is decided once, in `excused`.
fn holds_unreported_void(
    ast: &Ast,
    checker: &mut Checker<'_>,
    files: &Files<'_>,
    excused: &mut FxHashMap<SymbolId, bool>,
    node: Node,
) -> bool {
    checker.begin_query();
    let ty = checker.get_type_from_type_node(node);
    if checker.ty(ty).flags.intersects(TypeFlags::VOID) {
        return true;
    }
    if !is_union_with_void(checker, ty) {
        return false;
    }
    let Some(alias) = checker.ty(ty).alias.as_ref().map(|alias| alias.symbol) else {
        return true;
    };
    if let Some(&excused) = excused.get(&alias) {
        return !excused;
    }
    let written_here = checker.sym(alias).declarations.iter().any(|&declaration| {
        declaration.kind(ast) == SyntaxKind::TypeAliasDeclaration
            && files.is_source(crate::ast::get_source_file_of_node(ast, declaration))
            && is_written_union(ast, declaration.type_(ast))
    });
    let is_excused = written_here && {
        let declared = checker.get_declared_type_of_type_alias(alias);
        is_union_with_void(checker, declared)
    };
    excused.insert(alias, is_excused);
    !is_excused
}

/// Whether the type node `node` is, through parentheses, a union.
fn is_written_union(ast: &Ast, node: Node) -> bool {
    written_member(ast, node).kind(ast) == SyntaxKind::UnionType
}

/// The type node `node` is, through parentheses and unions of one member
/// (`| void`, a leading `|`, which TypeScript types as its member alone).
/// A union it gives has two members or more.
fn written_member(ast: &Ast, node: Node) -> Node {
    let mut at = node;
    loop {
        at = match at.kind(ast) {
            SyntaxKind::ParenthesizedType => at.type_(ast),
            SyntaxKind::UnionType if is_single_union(ast, at) => {
                match at.types(ast).nodes(ast).first() {
                    Some(member) => member,
                    None => return at,
                }
            }
            _ => return at,
        };
    }
}

/// Whether the union type node `union` has one member (a leading `|`).
fn is_single_union(ast: &Ast, union: Node) -> bool {
    union.types(ast).nodes(ast).len() == 1
}

/// Whether the union type `union` is, through parentheses, the type of a
/// `this` parameter (`this: void | T`). (Linear: a chain of parentheses
/// holds one union, climbed once for it.)
fn is_this_type(ast: &Ast, union: Node) -> bool {
    let mut parent = union.parent(ast);
    while parent.kind(ast) == SyntaxKind::ParenthesizedType
        || parent.kind(ast) == SyntaxKind::UnionType && is_single_union(ast, parent)
    {
        parent = parent.parent(ast);
    }
    // (A type node a parameter holds is its type: its other children are
    // its modifiers, its name and its initializer.)
    parent.kind(ast) == SyntaxKind::Parameter && crate::ast::is_this_parameter(ast, parent)
}

/// Whether `ty` is a union with a member `void`.
fn is_union_with_void(checker: &Checker<'_>, ty: TypeId) -> bool {
    checker.ty(ty).flags.intersects(TypeFlags::UNION)
        && checker
            .ty(ty)
            .data
            .as_union_or_intersection_type()
            .is_some_and(|data| {
                data.types
                    .iter()
                    .any(|&member| checker.ty(member).flags.intersects(TypeFlags::VOID))
            })
}
