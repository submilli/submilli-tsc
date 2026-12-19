//! Row `generic-limits` (the operator's O-34, "adopt the runtime's
//! limits"; PRF-021, D-935): a rule of the layer after the check (D-231),
//! STC0077, which only adds its errors in `submilli` mode, each with its
//! repair. TypeScript accepts each form; the runtime's spec has none of
//! them:
//!
//! - a type argument of the type `never` (`Box<never>`, `f<never>()`, an
//!   alias of it, a conditional type the checker resolves to it; at the
//!   argument): `never` holds no value, and the runtime's type arguments
//!   are types of values ("`void`/`never` are not valid type arguments");
//! - a type query that names a binding inside its own type (`let g: { x:
//!   typeof g }`, a name of a destructuring pattern inside its
//!   declaration's type) or a parameter inside its own signature (`(q:
//!   number) => typeof q`, a parameter's, a type parameter's or the return
//!   type; not the body): "it names a value declared before the
//!   annotation" (at the query);
//! - an element access of a tuple of fixed length (a receiver typed a
//!   tuple of no rest or variadic element, out of `null` and `undefined`,
//!   at its base constraint or its apparent type, or a union or an
//!   intersection with one) by a key that is no numeric literal and may be
//!   a number (`t[i]` of an `i: number`, a key of a number literal type or
//!   a union of them, an enum member): "Index must be a numeric literal";
//!   TypeScript types `t[i]` the union of the elements, though `i` may be
//!   past them (at the key). A key of a string type (`t["length"]`) reads
//!   a member by name, and is none; a tuple of a rest element
//!   (`[number, ...string[]]`) is read by any index, as the runtime reads
//!   it.
//!
//! What it does not own: a form the pin reports an error at or inside,
//! and a query of a binding the pin reports at (`let g: typeof g`, TS2502
//! at `g`); an index past the tuple (TS2493); an
//! indexed access type (`T[number]`, a type, no read); `keyof T` of a type
//! parameter, which the row allows (D-127).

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

use crate::ast::{Ast, is_function_like, skip_parentheses};
use crate::diagnostic::{Diagnostic, Stc};
use crate::prelude::{Checker, ElementFlags, Node, SyntaxKind, TypeData, TypeFlags, TypeId};
use crate::program::{CheckerPool, Program};
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::Files;
use crate::span_sets::Inners;

/// The repair of a `never` type argument.
const NEVER_REPAIR: &str = "write the type of the values the argument stands for: `undefined` where there is none (`Promise<undefined>`), `unknown` where any value may come, or a type of its own; `never` holds no value";

/// The repair of a type query of a binding in its own type.
const BINDING_REPAIR: &str = "name the type with an `interface` or a `type` alias, which may refer to itself, and declare the binding with it";

/// The repair of a type query of a parameter in its own signature.
const PARAMETER_REPAIR: &str =
    "write the parameter's type itself where the query is, or name it with a `type` alias";

/// The repair of a tuple's element read by a computed key.
const TUPLE_REPAIR: &str = "read the element by a numeric literal (`t[0]`) or destructure the tuple (`const [a, b] = t`); to index it by a computed number, hold it at an array type (`const xs: (A | B)[] = t`) and read `xs[i]`";

/// A step of the walk of a source: a node entered, or the end of the
/// declarations a type query may not name (a binding's type, a signature
/// but its body).
enum Step {
    Enter(Node),
    Close(Vec<Node>),
}

/// The declarations a type query may not name, each by the count of the
/// scopes around that close it, and whether it is a parameter's (of a
/// signature) rather than a variable's (of its type).
type Closed = FxHashMap<Node, (u32, bool)>;

/// What a finding is.
enum Finding {
    Never,
    /// A query naming a binding inside its own type, of its declaration.
    Binding(String, Node),
    /// A query naming a parameter inside its own signature, of its
    /// declaration.
    Parameter(String, Node),
    /// A tuple read by a computed number: the type read, and whether it is
    /// a tuple itself (else a union that holds one).
    Tuple(TypeId, bool),
}

/// The STC0077 errors of the caller's sources, in the caller's order and
/// by position in each.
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
    checker.begin_query();
    let mut diagnostics = Vec::new();
    // Each tuple's type printed once, however many reads it has.
    let mut printed: FxHashMap<TypeId, String> = FxHashMap::default();
    for root in files.roots() {
        let mut found: Vec<(i32, i32, Node, Finding)> = Vec::new();
        // The declarations a type query here may not name, each by the
        // count of the scopes around that close it.
        let mut closed: Closed = FxHashMap::default();
        // An explicit stack: a source nests as deep as the parser allows.
        let mut stack = vec![Step::Enter(root)];
        while let Some(step) = stack.pop() {
            let node = match step {
                Step::Enter(node) => node,
                Step::Close(declarations) => {
                    for declaration in declarations {
                        if let Some((count, _)) = closed.get_mut(&declaration) {
                            *count = count.saturating_sub(1);
                            if *count == 0 {
                                closed.remove(&declaration);
                            }
                        }
                    }
                    continue;
                }
            };
            enter(ast, node, &mut stack, &mut closed);
            let Some((at, finding)) = finding(ast, checker, node, &closed) else {
                continue;
            };
            let start = get_token_pos_of_node(ast, at, root, false);
            if pin_errors.any_within(files.span(root, start, at.end(ast))?) {
                continue;
            }
            // (The pin reports a binding its own type reads circularly at
            // the binding's name, TS2502.)
            if let Finding::Binding(_, declaration) | Finding::Parameter(_, declaration) = finding {
                let name = declaration.name(ast);
                let name_start = get_token_pos_of_node(ast, name, root, false);
                if pin_errors.any_within(files.span(root, name_start, name.end(ast))?) {
                    continue;
                }
            }
            found.push((start, at.end(ast), at, finding));
        }
        found.sort_unstable_by_key(|(start, end, ..)| (*start, *end));
        for (start, end, at, finding) in found {
            let (message, repair) = match finding {
                Finding::Never => (
                    "The type argument 'never' is excluded from this language profile.".to_string(),
                    NEVER_REPAIR,
                ),
                Finding::Binding(name, _) => (
                    format!(
                        "'{}' names '{name}' inside its own type; this is excluded from this language profile.",
                        crate::quoting::quoted_source(ast, root, at)
                    ),
                    BINDING_REPAIR,
                ),
                Finding::Parameter(name, _) => (
                    format!(
                        "'{}' names the parameter '{name}' inside its own signature; this is excluded from this language profile.",
                        crate::quoting::quoted_source(ast, root, at)
                    ),
                    PARAMETER_REPAIR,
                ),
                Finding::Tuple(tuple, whole) => (
                    {
                        let tuple = printed
                            .entry(tuple)
                            .or_insert_with(|| checker.type_to_string_exported(tuple));
                        if whole {
                            format!(
                                "A tuple of type '{tuple}' is indexed by a key that is no numeric literal; this language profile reads a tuple's element only by a numeric literal."
                            )
                        } else {
                            format!(
                                "A value of type '{tuple}', which may be a tuple, is indexed by a key that is no numeric literal; this language profile reads a tuple's element only by a numeric literal."
                            )
                        }
                    },
                    TUPLE_REPAIR,
                ),
            };
            diagnostics.push(
                Diagnostic::stc(Stc::GenericLimits, files.span(root, start, end)?, message)
                    .with_note(repair),
            );
        }
    }
    Ok(diagnostics)
}

/// Pushes the children of `node` onto `stack`; of a variable declaration's
/// type, and of a signature's parts but its body, between the declarations
/// a type query there may not name (the declaration's bindings, the
/// signature's parameters), each counted in `closed` until its
/// [`Step::Close`].
fn enter(ast: &Ast, node: Node, stack: &mut Vec<Step>, closed: &mut Closed) {
    let mut children = Vec::new();
    node.for_each_child(ast, |child| {
        children.push(child);
        false
    });
    let (scope, declarations) = if node.kind(ast) == SyntaxKind::VariableDeclaration {
        (node.type_(ast), bindings(ast, node))
    } else if is_function_like(ast, node) {
        let mut declarations = Vec::new();
        for parameter in node.parameters(ast).iter() {
            declarations.extend(bindings(ast, parameter));
        }
        (node.body(ast), declarations)
    } else {
        stack.extend(children.into_iter().map(Step::Enter));
        return;
    };
    let parameters = node.kind(ast) != SyntaxKind::VariableDeclaration;
    // (A signature of no body, a function type's, is closed whole.)
    if (scope.is_nil() && !parameters) || declarations.is_empty() {
        stack.extend(children.into_iter().map(Step::Enter));
        return;
    }
    let inside: Vec<Node>;
    let outside: Vec<Node>;
    if !parameters {
        // The type is the closed scope.
        (inside, outside) = children.into_iter().partition(|&child| child == scope);
    } else {
        // Every part but the body is.
        (outside, inside) = children.into_iter().partition(|&child| child == scope);
    }
    stack.extend(outside.into_iter().map(Step::Enter));
    stack.push(Step::Close(declarations.clone()));
    stack.extend(inside.into_iter().map(Step::Enter));
    for declaration in declarations {
        let (count, _) = closed.entry(declaration).or_insert((0, parameters));
        *count = count.saturating_add(1);
    }
}

/// The declarations of the names `declaration` (a variable declaration or
/// a parameter) binds: itself where its name is an identifier, else each
/// binding element of its pattern that names one.
fn bindings(ast: &Ast, declaration: Node) -> Vec<Node> {
    let mut found = Vec::new();
    let mut stack = vec![declaration];
    while let Some(node) = stack.pop() {
        let name = node.name(ast);
        // (A hole of an array pattern is a binding element of no name.)
        if name.is_nil() {
            continue;
        }
        match name.kind(ast) {
            SyntaxKind::Identifier => found.push(node),
            SyntaxKind::ObjectBindingPattern | SyntaxKind::ArrayBindingPattern => {
                for element in name.elements(ast).iter() {
                    if element.kind(ast) == SyntaxKind::BindingElement {
                        stack.push(element);
                    }
                }
            }
            _ => {}
        }
    }
    found
}

/// The finding at `node`, with the node it is at; `closed` holds the
/// declarations a type query here may not name.
fn finding(
    ast: &Ast,
    checker: &mut Checker<'_>,
    node: Node,
    closed: &Closed,
) -> Option<(Node, Finding)> {
    match node.kind(ast) {
        SyntaxKind::TypeQuery if !closed.is_empty() => {
            self_query(ast, checker, node, closed).or_else(|| never_argument(ast, checker, node))
        }
        SyntaxKind::ElementAccessExpression => tuple_key(ast, checker, node),
        _ => never_argument(ast, checker, node),
    }
}

/// The finding of the type query `node` where its first name resolves to
/// a declaration `closed` holds.
fn self_query(
    ast: &Ast,
    checker: &mut Checker<'_>,
    node: Node,
    closed: &Closed,
) -> Option<(Node, Finding)> {
    let mut name = node.expr_name(ast);
    while name.kind(ast) == SyntaxKind::QualifiedName {
        name = name.left(ast);
    }
    if name.kind(ast) != SyntaxKind::Identifier {
        return None;
    }
    let symbol = checker.get_symbol_at_location_exported(name);
    if symbol.is_nil() {
        return None;
    }
    let declaration = checker.sym(symbol).value_declaration;
    let &(_, parameter) = closed.get(&declaration)?;
    let text = name.text(ast).to_string();
    let finding = if parameter {
        Finding::Parameter(text, declaration)
    } else {
        Finding::Binding(text, declaration)
    };
    Some((node, finding))
}

/// The finding of the element access `node` where it reads a tuple by a
/// key that is no numeric literal and may be a number.
fn tuple_key(ast: &Ast, checker: &mut Checker<'_>, node: Node) -> Option<(Node, Finding)> {
    let key = skip_parentheses(ast, node.argument_expression(ast));
    if key.kind(ast) == SyntaxKind::NumericLiteral {
        return None;
    }
    let facts = checker.typed_facts();
    let receiver = facts
        .expression(skip_parentheses(ast, node.expression(ast)))?
        .ty;
    let key_type = facts.expression(key)?.ty;
    if checker.ty(key_type).flags.intersects(TypeFlags::ANY) {
        return None;
    }
    if !checker.maybe_type_of_kind_considering_base_constraint(key_type, TypeFlags::NUMBER_LIKE) {
        return None;
    }
    let present = checker.get_non_nullable_type(receiver);
    let base = checker.get_base_constraint_or_type(present);
    let apparent = checker.get_apparent_type(present);
    // A tuple of fixed length, or a union or an intersection with one.
    let holds_tuple = |checker: &Checker<'_>, ty: TypeId| {
        is_fixed_tuple(checker, ty)
            || (checker
                .ty(ty)
                .flags
                .intersects(TypeFlags::UNION | TypeFlags::INTERSECTION)
                && checker
                    .ty(ty)
                    .types_list()
                    .iter()
                    .any(|&member| is_fixed_tuple(checker, member)))
    };
    let viewed = if holds_tuple(checker, base) {
        base
    } else if holds_tuple(checker, apparent) {
        apparent
    } else {
        return None;
    };
    // (An intersection with a tuple is a tuple, and so is a union of
    // tuples only; another union may be another.)
    let flags = checker.ty(viewed).flags;
    let whole = is_fixed_tuple(checker, viewed)
        || (flags.intersects(TypeFlags::INTERSECTION)
            && checker
                .ty(viewed)
                .types_list()
                .iter()
                .any(|&member| is_fixed_tuple(checker, member)))
        || (flags.intersects(TypeFlags::UNION)
            && checker
                .ty(viewed)
                .types_list()
                .iter()
                .all(|&member| is_fixed_tuple(checker, member)));
    Some((key, Finding::Tuple(viewed, whole)))
}

/// Whether `t` is a tuple of a fixed length: no rest or variadic
/// element (`[number, ...string[]]` is read by any index, as an array, at
/// the runtime too).
fn is_fixed_tuple(checker: &Checker<'_>, t: TypeId) -> bool {
    let target = match &checker.ty(t).data {
        TypeData::TypeReference(reference) => reference.object.target,
        TypeData::Tuple(_) => t,
        _ => return false,
    };
    match &checker.ty(target).data {
        TypeData::Tuple(tuple) => !tuple.combined_flags.intersects(ElementFlags::VARIABLE),
        _ => false,
    }
}

/// The finding of `node` where it holds a type argument of the type
/// `never`.
fn never_argument(ast: &Ast, checker: &mut Checker<'_>, node: Node) -> Option<(Node, Finding)> {
    let arguments = node.type_arguments(ast);
    if arguments.is_empty() || !is_type_argument_holder(node.kind(ast)) {
        return None;
    }
    let never = arguments.iter().find(|&argument| {
        let ty = checker.get_type_from_type_node(argument);
        checker.ty(ty).flags.intersects(TypeFlags::NEVER)
    })?;
    Some((never, Finding::Never))
}

/// Whether a node of the kind `kind` holds type arguments: a type
/// reference, an expression with type arguments (`extends B<T>`), a call,
/// a `new`, a tagged template, a type query or an import type.
fn is_type_argument_holder(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::TypeReference
            | SyntaxKind::ExpressionWithTypeArguments
            | SyntaxKind::CallExpression
            | SyntaxKind::NewExpression
            | SyntaxKind::TaggedTemplateExpression
            | SyntaxKind::TypeQuery
            | SyntaxKind::ImportType
    )
}
