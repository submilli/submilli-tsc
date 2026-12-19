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
//!   past them (at the key); so too a property of a destructuring
//!   pattern of such a key (`const { [i]: x } = t`, `({ [i]: x } = t)`,
//!   nested, a parameter's; I-813), whose value the pattern reads alike.
//!   A key of a string type (`t["length"]`) reads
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

use crate::ast::{Ast, is_assignment_target, is_function_like, skip_parentheses};
use crate::diagnostic::{Diagnostic, Stc};
use crate::prelude::{
    AccessFlags, CheckMode, Checker, ElementFlags, Node, SyntaxKind, TypeData, TypeFlags, TypeId,
};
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

/// The assigned type of each assignment pattern met (an object or an
/// array literal that is an assignment's target, or a part of one).
#[derive(Default)]
struct Assigned {
    /// Each pattern's assigned type.
    types: FxHashMap<Node, TypeId>,
    /// The index of each element of an array pattern met, found by one
    /// pass over its elements.
    indices: FxHashMap<Node, usize>,
}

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
    // Each assignment pattern's assigned type, once.
    let mut assigned = Assigned::default();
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
            let Some((at, finding)) = finding(ast, checker, node, &closed, &mut assigned) else {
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
/// declarations a type query here may not name, `assigned` the assignment
/// patterns' types met.
fn finding(
    ast: &Ast,
    checker: &mut Checker<'_>,
    node: Node,
    closed: &Closed,
    assigned: &mut Assigned,
) -> Option<(Node, Finding)> {
    match node.kind(ast) {
        SyntaxKind::TypeQuery if !closed.is_empty() => {
            self_query(ast, checker, node, closed).or_else(|| never_argument(ast, checker, node))
        }
        SyntaxKind::ElementAccessExpression => tuple_key(ast, checker, node),
        SyntaxKind::BindingElement | SyntaxKind::PropertyAssignment => {
            pattern_tuple_key(ast, checker, node, assigned)
        }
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
    let receiver = checker
        .typed_facts()
        .expression(skip_parentheses(ast, node.expression(ast)))?
        .ty;
    tuple_read(ast, checker, receiver, key)
}

/// The finding of `node`, a binding element of an object binding pattern
/// or a property of an object assignment pattern, where its computed
/// property name reads a tuple by a key that is no numeric literal and
/// may be a number (`const { [i]: x } = t`, `({ [i]: x } = t)`, I-813):
/// the pattern's value is read as `t[i]` is. Its type is the checker's,
/// as TypeScript types the element (`getTypeForBindingElementParent`,
/// `getAssignedType`), each found once after the check.
fn pattern_tuple_key(
    ast: &Ast,
    checker: &mut Checker<'_>,
    node: Node,
    assigned: &mut Assigned,
) -> Option<(Node, Finding)> {
    let pattern = node.parent(ast);
    let binding = node.kind(ast) == SyntaxKind::BindingElement;
    let name = if binding {
        if pattern.kind(ast) != SyntaxKind::ObjectBindingPattern {
            return None;
        }
        node.property_name(ast)
    } else {
        if pattern.kind(ast) != SyntaxKind::ObjectLiteralExpression {
            return None;
        }
        node.name(ast)
    };
    // (The name first: whether a literal is a pattern climbs its parents.)
    if name.is_nil()
        || name.kind(ast) != SyntaxKind::ComputedPropertyName
        || (!binding && !is_assignment_target(ast, pattern))
    {
        return None;
    }
    let key = skip_parentheses(ast, name.expression(ast));
    // (A negative literal names its property, `{ [-1]: b = 0 }`, as
    // `{ "-1": b = 0 }` does: TypeScript reads either by name, the
    // pattern's default where the tuple has none.)
    let literal = match key.kind(ast) {
        SyntaxKind::NumericLiteral => true,
        SyntaxKind::PrefixUnaryExpression => {
            key.operator(ast) == SyntaxKind::MinusToken
                && skip_parentheses(ast, key.operand(ast)).kind(ast) == SyntaxKind::NumericLiteral
        }
        _ => false,
    };
    if literal {
        return None;
    }
    let value = if binding {
        checker.get_type_for_binding_element_parent(pattern.parent(ast), CheckMode::NORMAL)
    } else {
        assigned_type(ast, checker, pattern, assigned)
    };
    if value.is_nil() {
        return None;
    }
    tuple_read(ast, checker, value, key)
}

/// A part of an assignment pattern between it and the pattern that holds
/// it ([`assigned_type`]).
enum Part {
    /// The value of the property assignment (of the pattern's object
    /// literal).
    Property(Node),
    /// The element of the array literal.
    Element(Node, Node),
    /// The spread element's (of the array literal holding it).
    Spread,
    /// The target of the destructuring default, the binary expression.
    Default(Node),
}

/// The type the pin's destructuring check relates the assignment pattern
/// `pattern` to: `getAssignedType`'s, but at the value of a property of a
/// computed key that is no property name (`({ [i]: { [j]: x } } = ts)`),
/// where `getAssignedType` gives the error type, the indexed access of
/// the property's pattern's type by the key's, as the pin's
/// `checkObjectLiteralDestructuringPropertyAssignment` types it. Each
/// pattern's is kept in `assigned`, so the patterns of one assignment take
/// one walk up.
fn assigned_type(
    ast: &Ast,
    checker: &mut Checker<'_>,
    pattern: Node,
    assigned: &mut Assigned,
) -> TypeId {
    let mut parts = Vec::new();
    let mut current = pattern;
    let mut ty = loop {
        if let Some(&ty) = assigned.types.get(&current) {
            break ty;
        }
        let parent = current.parent(ast);
        let (part, holder) = match parent.kind(ast) {
            SyntaxKind::PropertyAssignment if parent.initializer(ast) == current => {
                (Part::Property(parent), parent.parent(ast))
            }
            SyntaxKind::ArrayLiteralExpression => (Part::Element(parent, current), parent),
            SyntaxKind::SpreadElement => (Part::Spread, parent.parent(ast)),
            // (As `getAssignedTypeOfBinaryExpression` tells a default.)
            SyntaxKind::BinaryExpression
                if parent.left(ast) == current
                    && is_destructuring_default(ast, checker, parent) =>
            {
                (Part::Default(parent), parent)
            }
            _ => break checker.get_assigned_type(current),
        };
        parts.push((current, part));
        current = holder;
    };
    assigned.types.insert(current, ty);
    while let Some((node, part)) = parts.pop() {
        // (A part of no type, a computed key the check did not type or an
        // index no type has, types nothing below it.)
        if ty.is_nil() {
            assigned.types.insert(node, ty);
            continue;
        }
        ty = match part {
            Part::Property(property) => {
                let name = property.name(ast);
                let name_type = checker.get_literal_type_from_property_name(name);
                if checker.is_type_usable_as_property_name(name_type) {
                    checker.get_type_of_destructured_property(ty, name)
                } else {
                    // (The key's type, of a computed name the check typed.)
                    let key = checker
                        .typed_facts()
                        .expression(name.expression(ast))
                        .map(|fact| fact.ty);
                    key.map_or(TypeId::NIL, |key| {
                        checker.get_indexed_access_type_or_undefined(
                            ty,
                            key,
                            AccessFlags::NONE,
                            Node::NIL,
                            None,
                        )
                    })
                }
            }
            Part::Element(array, element) => {
                if !assigned.indices.contains_key(&element) {
                    for (index, e) in array.elements(ast).iter().enumerate() {
                        assigned.indices.insert(e, index);
                    }
                }
                let index = assigned
                    .indices
                    .get(&element)
                    .and_then(|&index| i32::try_from(index).ok());
                index.map_or(TypeId::NIL, |index| {
                    checker.get_type_of_destructured_array_element(ty, index)
                })
            }
            Part::Spread => checker.get_type_of_destructured_spread_expression(ty),
            Part::Default(binary) => checker.get_type_with_default(ty, binary.right(ast)),
        };
        assigned.types.insert(node, ty);
    }
    ty
}

/// Whether the binary expression `node` is a destructuring default
/// (`{ a: { b } = d }`, `[{ b } = d]`), as `getAssignedTypeOfBinaryExpression`
/// tells.
fn is_destructuring_default(ast: &Ast, checker: &mut Checker<'_>, node: Node) -> bool {
    let parent = node.parent(ast);
    match parent.kind(ast) {
        SyntaxKind::ArrayLiteralExpression => checker.is_destructuring_assignment_target(parent),
        SyntaxKind::PropertyAssignment => {
            checker.is_destructuring_assignment_target(parent.parent(ast))
        }
        _ => false,
    }
}

/// The finding of a read of a value of `receiver` by the key expression
/// `key`, where `receiver` is a tuple of fixed length and the key is no
/// numeric literal and may be a number.
fn tuple_read(
    ast: &Ast,
    checker: &mut Checker<'_>,
    receiver: TypeId,
    key: Node,
) -> Option<(Node, Finding)> {
    if key.kind(ast) == SyntaxKind::NumericLiteral {
        return None;
    }
    let key_type = checker.typed_facts().expression(key)?.ty;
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
