//! The calls of the prelude's array methods whose types JavaScript does not
//! keep (PRF-007): rules of the layer after the check (D-231), which only
//! add their errors in `submilli` mode.
//!
//! - `flat` (row `flat-static-type`, O-140, STC0089): [`super::flat`];
//! - `push`, `pop`, `shift`, `unshift` and `splice` of a tuple (rows
//!   `tuple-mutators`, O-123, and `tuple-rest-mutators`, O-295, STC0092):
//!   [`super::tuple_mutators`];
//! - `reverse`, `sort`, `copyWithin` and `fill` of a tuple (row
//!   `tuple-element-order`, O-252, STC0156; PRF-052):
//!   [`super::tuple_order`];
//! - `concat` of an array meant as one element (row
//!   `concat-array-element`, O-251, STC0155; PRF-052): [`super::concat`];
//! - `Array.from` of an array-like (row `array-from-array-like`, O-124,
//!   STC0128; PRF-009): [`super::from`].
//!
//! A call is of one of them where the signature it resolved to is one the
//! prelude's `Array` or `ReadonlyArray` (for `from`, the `Array` value's
//! type) declares for that name: through
//! `.` and a literal key, `?.`, parentheses and `!`, a union's or a type
//! parameter's receiver and an interface over an array; a method of a
//! program's own class is not. None where the pin reports an error within
//! the call, whose types are that error's.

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

use super::flat::FlatTypes;
use super::{concat, from, tuple_mutators, tuple_order};
use crate::ast::{Ast, skip_parentheses};
use crate::diagnostic::Diagnostic;
use crate::prelude::{Checker, IterationUse, Node, SymbolId, SyntaxKind, TypeId};
use crate::program::{CheckerPool, Program};
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::Files;
use crate::span_sets::Inners;

/// A method of an array that the rules ask about.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Method {
    Flat,
    Push,
    Pop,
    Shift,
    Unshift,
    Splice,
    Reverse,
    Sort,
    CopyWithin,
    Fill,
    Concat,
    From,
}

impl Method {
    /// The methods of an array's own.
    const ALL: [Method; 11] = [
        Method::Flat,
        Method::Push,
        Method::Pop,
        Method::Shift,
        Method::Unshift,
        Method::Splice,
        Method::Reverse,
        Method::Sort,
        Method::CopyWithin,
        Method::Fill,
        Method::Concat,
    ];

    /// The method's name.
    pub(super) const fn name(self) -> &'static str {
        match self {
            Method::Flat => "flat",
            Method::Push => "push",
            Method::Pop => "pop",
            Method::Shift => "shift",
            Method::Unshift => "unshift",
            Method::Splice => "splice",
            Method::Reverse => "reverse",
            Method::Sort => "sort",
            Method::CopyWithin => "copyWithin",
            Method::Fill => "fill",
            Method::Concat => "concat",
            Method::From => "from",
        }
    }
}

/// The errors of the methods' calls in the caller's sources, in the caller's
/// order and by position in each; none in a call the pin reports an error
/// within (`pin_errors`).
///
/// # Errors
///
/// An internal failure when a finding's range is outside its file.
pub(super) fn check(
    program: &Program,
    pool: &mut CheckerPool<'_>,
    files: &Files<'_>,
    pin_errors: &Inners,
) -> Result<Vec<Diagnostic>, CompilerFailure> {
    let ast = program.ast();
    let checker = pool.checker();
    checker.begin_query();
    let declarations = declarations(checker);
    let mut flats = FlatTypes::default();
    let mut diagnostics = Vec::new();
    for root in files.roots() {
        let mut found: Vec<Diagnostic> = Vec::new();
        // An explicit stack: a source nests as deep as the parser allows.
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
            let Some(call) = method_call(checker, ast, &declarations, node) else {
                continue;
            };
            let start = get_token_pos_of_node(ast, node, root, false);
            let span = files.span(root, start, node.end(ast))?;
            if pin_errors.any_within(span) {
                continue;
            }
            match call.method {
                Method::Flat => found.extend(flats.error(checker, ast, &call, span)),
                Method::From => found.extend(from::error(checker, ast, &call, span)),
                Method::Push | Method::Pop | Method::Shift | Method::Unshift | Method::Splice => {
                    found.extend(tuple_mutators::error(checker, ast, root, &call, span));
                }
                Method::Reverse | Method::Sort | Method::CopyWithin | Method::Fill => {
                    found.extend(tuple_order::error(checker, ast, root, &call, span));
                }
                Method::Concat => {
                    for (argument, error) in concat::errors(checker, ast, root, &call) {
                        let start = get_token_pos_of_node(ast, argument, root, false);
                        found.push(error.at(files.span(root, start, argument.end(ast))?));
                    }
                }
            }
        }
        found.sort_by_key(|diagnostic| (diagnostic.span.start, diagnostic.span.end));
        diagnostics.extend(found);
    }
    Ok(diagnostics)
}

/// A call of one of the methods.
pub(super) struct MethodCall {
    pub(super) method: Method,
    pub(super) call: Node,
    /// The expression the method is read off; of a value of `from`, which
    /// needs no receiver, the value.
    pub(super) receiver: Node,
}

/// The declarations of the methods in the prelude's `Array` and
/// `ReadonlyArray`, and of `from` in its `ArrayConstructor`.
fn declarations(checker: &mut Checker<'_>) -> FxHashMap<Node, Method> {
    let mut declarations = FxHashMap::default();
    // (A defence: the prelude declares `Array`.)
    if let Some(array) = crate::namespace_rules::global_value(checker, "Array") {
        let constructor = checker.get_type_of_symbol(array);
        note_method(checker, constructor, Method::From, &mut declarations);
    }
    for array in [
        checker.global_array_type,
        checker.global_readonly_array_type,
    ] {
        // (A defence: the prelude declares both.)
        if array.is_nil() {
            continue;
        }
        for method in Method::ALL {
            note_method(checker, array, method, &mut declarations);
        }
    }
    declarations
}

/// Adds the declarations of `method` in the type `holder`.
fn note_method(
    checker: &mut Checker<'_>,
    holder: TypeId,
    method: Method,
    declarations: &mut FxHashMap<Node, Method>,
) {
    let member: SymbolId = checker.get_property_of_type_exported(holder, method.name());
    if member.is_nil() {
        return;
    }
    for &declaration in &checker.sym(member).declarations {
        declarations.insert(declaration, method);
    }
}

/// The call of one of the methods that `node` is, by the declaration of
/// the signature the checker resolved it to.
fn method_call(
    checker: &Checker<'_>,
    ast: &Ast,
    declarations: &FxHashMap<Node, Method>,
    node: Node,
) -> Option<MethodCall> {
    if node.kind(ast) != SyntaxKind::CallExpression {
        return None;
    }
    let signature = checker.typed_facts().expression(node)?.signature?;
    let method = *declarations.get(&checker.sig(signature).declaration)?;
    let callee = unwrapped(ast, node.expression(ast));
    let receiver = match callee.kind(ast) {
        SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
            callee.expression(ast)
        }
        // `const from = Array.from; from({ length: 2 })` (CD-035).
        _ if method == Method::From => callee,
        // (A method of an array held in a variable and called with no
        // receiver throws in JavaScript; the lowering refuses its read,
        // CD-020.)
        _ => return None,
    };
    Some(MethodCall {
        method,
        call: node,
        receiver,
    })
}

/// `node` without the parentheses and the `!`s around it.
fn unwrapped(ast: &Ast, node: Node) -> Node {
    let mut node = skip_parentheses(ast, node);
    while node.kind(ast) == SyntaxKind::NonNullExpression {
        node = skip_parentheses(ast, node.expression(ast));
    }
    node
}

/// The element type a spread of a value of `ty` gives, as the checker reads
/// a spread (`checkSpreadExpression`, `getIteratedTypeOrElementType`);
/// `None` for a value it cannot iterate, the pin's TS2488.
pub(crate) fn iterated_type(checker: &mut Checker<'_>, ty: TypeId) -> Option<TypeId> {
    let undefined = checker.undefined_type;
    checker.begin_query();
    let element = checker.get_iterated_type_or_element_type(
        IterationUse::SPREAD,
        ty,
        undefined,
        Node::NIL,
        false,
    );
    (!element.is_nil()).then_some(element)
}
