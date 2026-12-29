//! A read TypeScript types `any` while its type is circular (the
//! operator's O-171, D-497; INT-076): a rule of the layer after the check
//! (D-231), which only adds its errors (STC0039) in `submilli` mode, with
//! its repair, and the reading of that read the lowering shares with it.
//!
//! In a default of a destructuring pattern, a read of an earlier name of
//! the same pattern (`const [s, t = id<{ k: number }>(s).k] = id(["x"])`)
//! is checked while that name's type waits for the pattern's initializer,
//! which TypeScript checks for the pattern's implied type
//! (`checkDeclarationInitializer` with the pattern as its contextual
//! type): it reads the name as `any` there, with no error, and caches what
//! it inferred from it, so nothing checks where its value goes (row
//! `circular-pattern-read`). The rule rejects such a read where its value
//! reaches a place the name's resolved type does not fit, by TypeScript's
//! own criterion there (INT-088, D-523): an argument whose parameter, at
//! the signature the call resolved to, does not take that type
//! (`id<number>(s)` of a `string`), a tagged template's substitution
//! likewise, a cast, an operand, a condition, a property's read or the
//! default's binding that TypeScript's check would reject at that type
//! (`s * 2` of a `string`), and the places INT-095 decides (I-461): an
//! element's key (the element's type at the key's type, TS7053, TS2538,
//! TS2493), the left or right of `instanceof` (TS2358, TS2359), a spread
//! argument (the call's arguments as the spread makes them at its type, of
//! the signature's arity and parameters), a computed key (TS2464; a key of
//! one literal's name that a member written before it names), a callable
//! condition (TS2774), an update (`s++`) and a `delete`
//! (TS2704, TS2790). Where the place takes it, the read is sound and the
//! lowering reads the name's slot, and each node on the way at the type
//! TypeScript gives it there ([`circular_read_place`]); from a node the
//! check typed as it types it at the resolved type, every place above is
//! as TypeScript checked it. A place TypeScript types `any` from the read
//! is row `any-ban`'s (PRF-015), and the few no criterion here decides yet
//! the lowering refuses (I-496, owner INT-104).
//!
//! What it does not own: a name whose type the check left `any` (circular
//! in its own initializer), which is the pin's error (TS7022), and the
//! lowering's refusal of a rejected read, which the rule's error covers
//! (`lowering::narrowing`, INT-026).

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

mod conditions;
mod elements;
mod keys;
mod spreads;

use crate::diagnostic::{Diagnostic, Stc};
use submilli_front_end::compiler_error::CompilerFailure;

use crate::ast::{Ast, NodeSlice, skip_parentheses};
use crate::prelude::{
    AssignmentKind, Checker, ElementFlags, Node, SymbolId, SyntaxKind, Tristate, TypeData,
    TypeFlags, TypeId, get_assignment_target_kind,
};
use crate::program::{CheckerPool, Program};
use crate::scanner_util::{get_text_of_node, get_token_pos_of_node};
use crate::sources::{Files, text_of};

/// What the places of the circular reads of one script share, each part
/// found once: the calls its spreads ask of (`spreads`), the object
/// literals its computed keys ask of (`keys`).
#[derive(Default)]
pub(crate) struct Places {
    calls: spreads::Calls,
    literals: keys::Literals,
}

/// The STC0039 errors of the caller's sources, in the caller's order and
/// by position in each.
///
/// # Errors
///
/// An internal failure when a finding's range is outside its file.
pub(crate) fn check(
    program: &Program,
    pool: &mut CheckerPool<'_>,
    files: &Files<'_>,
) -> Result<Vec<Diagnostic>, CompilerFailure> {
    let ast = program.ast();
    let checker = pool.checker();
    let mut diagnostics = Vec::new();
    for root in files.roots() {
        let mut found: Vec<(i32, i32, String, Rejection)> = Vec::new();
        let mut places = Places::default();
        // An explicit stack: a source nests as deep as the parser allows.
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
            if let Some(rejection) = rejected_read(checker, ast, node, &mut places) {
                found.push((
                    get_token_pos_of_node(ast, node, root, false),
                    node.end(ast),
                    text_of(&get_text_of_node(ast, node)),
                    rejection,
                ));
            }
        }
        found.sort_by(|(start, end, ..), (other_start, other_end, ..)| {
            (start, end).cmp(&(other_start, other_end))
        });
        for (start, end, name, rejection) in found {
            let place = match rejection {
                Rejection::OtherType => "the value reaches a place of another type",
                Rejection::UncalledFunction => {
                    "the value is a function its condition tests and its branch does not use"
                }
                Rejection::Duplicate => {
                    "the value names a member its object or class already declares"
                }
                Rejection::ReadOnly => "the value names a read-only property it writes or deletes",
                Rejection::NotOptional => {
                    "the value names a property `delete` removes that is not optional"
                }
                Rejection::NoElement => "the value is an index its tuple has no element at",
                Rejection::Void => "the value is `void`, which a condition does not test",
            };
            diagnostics.push(
                Diagnostic::stc(
                    Stc::CircularPatternRead,
                    files.span(root, start, end)?,
                    format!(
                        "`{name}` is read in a default of its own pattern, where TypeScript types it `any` while its type is circular, and {place}"
                    ),
                )
                .with_note(format!(
                    "TypeScript checks this default before `{name}` has its type, and checks nothing of where the value goes"
                ))
                .with_note(format!(
                    "destructure in two statements (declare `{name}` first, then read it), or annotate the pattern"
                )),
            );
        }
    }
    Ok(diagnostics)
}

/// Why `node` is a read the rule rejects, where it is one: a name the
/// check recorded with no declared type, whose value reaches a place that
/// does not take its resolved type ([`CircularRead::Rejected`]), and why.
fn rejected_read(
    checker: &mut Checker<'_>,
    ast: &Ast,
    node: Node,
    places: &mut Places,
) -> Option<Rejection> {
    match circular_read_of(checker, ast, node, places) {
        Some((CircularRead::Rejected(rejection), _)) => Some(rejection),
        _ => None,
    }
}

/// [`circular_read_place`] of the node `node` where it is a name the check
/// recorded with no declared type (the reading the rule and the lowering
/// share): its variable's symbol as the lowering reads it, an exported
/// declaration's; `None` for any other node.
pub(crate) fn circular_read_of(
    checker: &mut Checker<'_>,
    ast: &Ast,
    node: Node,
    places: &mut Places,
) -> Option<(CircularRead, Vec<Retyped>)> {
    if node.kind(ast) != SyntaxKind::Identifier {
        return None;
    }
    let facts = checker.typed_facts().expression(node).copied()?;
    let (None, Some(symbol)) = (facts.declared, facts.symbol) else {
        return None;
    };
    let symbol = checker.get_export_symbol_of_value_symbol_if_exported(symbol);
    circular_read_place(checker, ast, node, symbol, facts.ty, places)
}

/// What [`circular_pattern_read`] finds of a read the check made while
/// its variable's type was circular, by the place its value reaches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CircularRead {
    /// A place that takes the variable's resolved type by TypeScript's own
    /// criterion there (an argument whose parameter takes it, a cast's
    /// type comparable to it, an operator that takes it as an operand):
    /// its plain read is sound.
    Sound,
    /// A place that does not take it (`id<number>(s)`, `s * 2` of a
    /// string, `s.k` of a type of no `k`): the value reaches a place its
    /// resolved type does not fit, which the rule rejects (O-171).
    Rejected(Rejection),
    /// A place no criterion decides: one TypeScript types `any` from the
    /// read (`s || "d"`, `s.toUpperCase()`), or another listed in
    /// [`Undecided`]; the lowering refuses it.
    Undecided(Undecided),
}

/// What TypeScript's check at the resolved type would reject of a circular
/// read's place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rejection {
    /// A place of another type (an argument, an operand, a cast, a key).
    OtherType,
    /// A function a condition tests with no use of it in the branch it
    /// guards (TS2774).
    UncalledFunction,
    /// A computed name another member of its object literal or class
    /// already declares (TS1117, TS2783, TS2300, TS2393).
    Duplicate,
    /// A read-only property it writes or deletes (TS2540, TS2704).
    ReadOnly,
    /// A property `delete` removes that is not optional (TS2790).
    NotOptional,
    /// A numeric key its tuple has no element at (TS2493, TS2514).
    NoElement,
    /// `void`, which a condition does not test (TS1345).
    Void,
}

/// Why no criterion decides the place of a circular read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Undecided {
    /// TypeScript types the place `any` from the read (row `any-ban`, the
    /// operator's O-04, PRF-015).
    AnyTyped,
    /// A place of another type no criterion here decides yet (I-496).
    Other,
}

/// A node of a circular read's chain of places, and the type TypeScript
/// would give it with the read at its variable's resolved type (and, of
/// a member's read, the property it reads), which the lowering reads it
/// at where the read is [`CircularRead::Sound`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Retyped {
    pub(crate) node: Node,
    pub(crate) ty: TypeId,
    pub(crate) symbol: Option<SymbolId>,
    /// Whether the node is the read itself (not a node its value goes
    /// through), which is read at its slot's declared type.
    pub(crate) read: bool,
}

/// Whether the read `node` of the variable `symbol`, which the check
/// recorded at `ty` with no declared type, is one it made while the
/// variable's type was circular, and if so what its place is
/// ([`CircularRead`]); `None` for any other ([`circular_read_place`]).
pub(crate) fn circular_pattern_read(
    checker: &mut Checker<'_>,
    ast: &Ast,
    node: Node,
    symbol: SymbolId,
    ty: TypeId,
    places: &mut Places,
) -> Option<CircularRead> {
    circular_read_place(checker, ast, node, symbol, ty, places).map(|(read, _)| read)
}

/// [`circular_pattern_read`], with the nodes of the read's chain retyped
/// at its variable's resolved type where the read is sound.
///
/// Such a read is `any`, of a variable a destructuring pattern declares,
/// read in a default of the pattern (`const [s, t = id(s)] = id(["x"])`),
/// which TypeScript checks for the pattern's implied type, the outer
/// initializer's contextual type, while `s`'s own type waits for that
/// initializer: it reads `s` as `any` there, with no error, and caches
/// what it inferred from it, so no later check records the read again
/// (I-301). The variable's slot holds the type the check resolved for it
/// after. The place the value reaches decides (I-454, D-523), each by
/// TypeScript's own criterion there, asked of the resolved type: through
/// parentheses, `!` (the type made non-nullable), `satisfies` (assignable
/// to its type) and a property's read (one the type has, of its type
/// there), up to an argument (its parameter, at the signature the call
/// resolved to, takes it), a cast (its type comparable to the resolved
/// one, `checkAssertionDeferred`), an operand (the operator takes it:
/// `checkBinaryLikeExpression`'s, `checkPrefixUnaryExpression`'s and a
/// template's criteria), a condition, `typeof`, `void`, the left of a
/// comma, or the default itself (the binding's type takes it), and the
/// places of INT-095 (an element's key, `instanceof`, a spread, a computed
/// key, an update, a `delete`; the module documentation). Where the
/// place takes it, the read is the plain read of the slot, and each node
/// on the way is of the type TypeScript gives it there at the resolved
/// type; where it does not, TypeScript's `any` lets the value reach a
/// place of another type (`id<{ k: number }>(s).k`, `s * 2` of a string),
/// which the tree would type falsely: the rule rejects it.
pub(crate) fn circular_read_place(
    checker: &mut Checker<'_>,
    ast: &Ast,
    node: Node,
    symbol: SymbolId,
    ty: TypeId,
    places: &mut Places,
) -> Option<(CircularRead, Vec<Retyped>)> {
    let declaration = checker.sym(symbol).value_declaration;
    if !checker.ty(ty).flags.intersects(TypeFlags::ANY)
        || declaration.is_nil()
        || declaration.kind(ast) != SyntaxKind::BindingElement
    {
        return None;
    }
    // A variable whose type the check left `any` (circular in its own
    // initializer, the pin's TS7022) has that error, which covers its
    // reads.
    let resolved = checker.get_type_of_symbol(symbol);
    if checker.ty(resolved).flags.intersects(TypeFlags::ANY) {
        return None;
    }
    let mut retyped = vec![Retyped {
        node,
        ty: resolved,
        symbol: None,
        read: true,
    }];
    // The chain of places, one parent a step: bounded by the source's
    // nesting.
    let mut at = node;
    let mut value = resolved;
    let read = loop {
        // (Each step's questions after the check, with their own
        // instantiation count.)
        checker.begin_query();
        let parent = at.parent(ast);
        let step = match parent.kind(ast) {
            SyntaxKind::ParenthesizedExpression => Step::Through(value, None),
            SyntaxKind::NonNullExpression => {
                Step::Through(checker.get_non_nullable_type(value), None)
            }
            SyntaxKind::SatisfiesExpression => {
                let target = checker.get_type_from_type_node(parent.type_(ast));
                checker.begin_query();
                if checker.is_type_assignable_to(value, target) {
                    Step::Through(value, None)
                } else {
                    Step::Decided(false)
                }
            }
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression => {
                Step::Decided(fits_cast(checker, ast, parent, value))
            }
            SyntaxKind::PropertyAccessExpression if parent.expression(ast) == at => {
                property_step(checker, ast, parent, value)
            }
            SyntaxKind::CallExpression | SyntaxKind::NewExpression => {
                argument_step(checker, ast, parent, at, value)
            }
            SyntaxKind::BinaryExpression => binary_step(checker, ast, parent, at, value),
            SyntaxKind::PrefixUnaryExpression => prefix_step(checker, ast, parent, value),
            // `s++`, `s--` (`checkPostfixUnaryExpression`): as `++s`.
            SyntaxKind::PostfixUnaryExpression => Step::Decided(
                checker.is_type_assignable_to_kind_ex(value, TypeFlags::NUMBER_LIKE, true),
            ),
            SyntaxKind::DeleteExpression => {
                elements::delete_step(checker, ast, skip_parentheses(ast, at), &retyped)
            }
            SyntaxKind::TemplateSpan => template_step(checker, ast, parent, value),
            SyntaxKind::TypeOfExpression | SyntaxKind::VoidExpression => Step::Decided(true),
            SyntaxKind::ConditionalExpression if parent.condition(ast) == at => {
                conditions::truthiness_step(checker, ast, parent, value, &retyped)
            }
            SyntaxKind::ElementAccessExpression if parent.argument_expression(ast) == at => {
                elements::element_key_step(checker, ast, parent, value)
            }
            SyntaxKind::SpreadElement => {
                spreads::spread_step(checker, ast, parent, value, &mut places.calls)
            }
            SyntaxKind::ComputedPropertyName => {
                keys::computed_key_step(checker, ast, parent, value, &mut places.literals)
            }
            SyntaxKind::BindingElement if parent.initializer(ast) == at => {
                let binding = checker.get_symbol_of_declaration(parent);
                if binding.is_nil() {
                    Step::Undecided
                } else {
                    let target = checker.get_type_of_symbol(binding);
                    checker.begin_query();
                    Step::Decided(checker.is_type_assignable_to(value, target))
                }
            }
            _ => Step::Undecided,
        };
        match step {
            Step::Through(ty, symbol) => {
                retyped.push(Retyped {
                    node: parent,
                    ty,
                    symbol,
                    read: false,
                });
                // A place of `any` at the resolved type is row `any-ban`'s.
                if checker.ty(ty).flags.intersects(TypeFlags::ANY) {
                    break CircularRead::Undecided(Undecided::AnyTyped);
                }
                // A node the check typed as it types it at the resolved
                // type: every place above it was checked at that type, but
                // a `delete`, which asks of the property the node reads
                // (its symbol at the resolved key, not its type).
                if checker
                    .typed_facts()
                    .expression(parent)
                    .is_some_and(|facts| facts.ty == ty)
                    && !is_deleted(ast, parent)
                {
                    break CircularRead::Sound;
                }
                value = ty;
                at = parent;
            }
            Step::Decided(true) => break CircularRead::Sound,
            Step::Decided(false) => break CircularRead::Rejected(Rejection::OtherType),
            Step::Rejected(rejection) => break CircularRead::Rejected(rejection),
            Step::AnyTyped => break CircularRead::Undecided(Undecided::AnyTyped),
            Step::Undecided => {
                // (A literal that holds the read too, `new Set([s])`'s `[s]`
                // of `any[]`, I-768.)
                let any = checker
                    .typed_facts()
                    .expression(parent)
                    .map(|facts| facts.ty)
                    .is_some_and(|place| {
                        crate::type_parts::holds_part(checker, place, |checker, part| {
                            checker.ty(part).flags.intersects(TypeFlags::ANY)
                        }) == Some(true)
                    });
                break CircularRead::Undecided(if any {
                    Undecided::AnyTyped
                } else {
                    Undecided::Other
                });
            }
        }
    };
    if read != CircularRead::Sound {
        retyped.clear();
    }
    Some((read, retyped))
}

/// One step up a circular read's chain of places.
enum Step {
    /// The value goes on through the parent, of this type there (and, of
    /// a property's read, the property).
    Through(TypeId, Option<SymbolId>),
    /// The parent decides: it takes the value, or not (a place of another
    /// type).
    Decided(bool),
    /// The parent does not take the value, for this reason.
    Rejected(Rejection),
    /// No criterion decides the parent.
    Undecided,
    /// The parent is a place TypeScript types `any` from the read.
    AnyTyped,
}

/// The checker's recorded type of the expression `node`, out of its
/// parentheses.
fn recorded(checker: &Checker<'_>, ast: &Ast, mut node: Node) -> Option<TypeId> {
    while node.kind(ast) == SyntaxKind::ParenthesizedExpression {
        node = node.expression(ast);
    }
    checker.typed_facts().expression(node).map(|facts| facts.ty)
}

/// Whether the cast `cast` (`v as X`, `<X>v`) of a value of `value` is
/// valid, by TypeScript's criterion (`checkAssertionDeferred`): its type
/// is comparable to the value's widened type, or the value's type to it.
fn fits_cast(checker: &mut Checker<'_>, ast: &Ast, cast: Node, value: TypeId) -> bool {
    let target = checker.get_type_from_type_node(cast.type_(ast));
    let base = checker.get_base_type_of_literal_type(value);
    let source = checker.get_regular_type_of_object_literal(base);
    let widened = checker.get_widened_type(source);
    checker.begin_query();
    checker.is_type_comparable_to(target, widened) || checker.is_type_comparable_to(source, target)
}

/// The read `access` (`v.name`) of a property of a value of `value`: the
/// property's type where the value's apparent type has it; a value of no
/// such property does not fit (TS2339). An optional chain's step is not
/// decided here.
fn property_step(checker: &mut Checker<'_>, ast: &Ast, access: Node, value: TypeId) -> Step {
    let name = access.name(ast);
    if name.kind(ast) != SyntaxKind::Identifier || access.question_dot_token(ast).is_some() {
        return Step::Undecided;
    }
    // A write's target (an assignment's, an update's) reads the property's
    // write type, which may be read-only: not decided here.
    if get_assignment_target_kind(ast, access) != AssignmentKind::NONE {
        return Step::Undecided;
    }
    let text = text_of(name.text(ast));
    let apparent = checker.get_apparent_type_exported(value);
    let property = checker.get_property_of_type_exported(apparent, &text);
    if !property.is_nil() {
        return Step::Through(checker.get_type_of_symbol(property), Some(property));
    }
    // A name an index signature reads (`checkPropertyAccessExpression`'s
    // fallback, `getApplicableIndexInfoForName`): of the signature's type,
    // with `undefined` under `noUncheckedIndexedAccess`; a name no index
    // signature reads, or one TypeScript asks to be read by an element
    // access (`noPropertyAccessFromIndexSignature`), does not fit. (The two
    // options are the pin's criterion: `submilli` mode, where the rule
    // runs, sets neither.)
    let info = checker.get_applicable_index_info_for_name(apparent, &text);
    if info.is_nil()
        || checker
            .compiler_options
            .no_property_access_from_index_signature
            == Tristate::True
    {
        return Step::Decided(false);
    }
    let mut ty = checker.index_info(info).value_type;
    if checker.compiler_options.no_unchecked_indexed_access == Tristate::True {
        let missing = checker.missing_type;
        ty = checker.get_union_type(&[ty, missing]);
    }
    Step::Through(ty, None)
}

/// A substitution, of `value`, of the template whose span is `span`: of a
/// tagged template, an argument of the tag (its parameter at the
/// substitution's position past the template object, at the signature the
/// call resolved to, takes it); of a plain one, converted to a string,
/// which any value but a symbol is (`checkTemplateExpression`).
fn template_step(checker: &mut Checker<'_>, ast: &Ast, span: Node, value: TypeId) -> Step {
    let template = span.parent(ast);
    let tagged = template.parent(ast);
    if tagged.kind(ast) != SyntaxKind::TaggedTemplateExpression {
        return Step::Decided(
            !checker
                .maybe_type_of_kind_considering_base_constraint(value, TypeFlags::ES_SYMBOL_LIKE),
        );
    }
    // (The spans are in source order: found by position, in logarithmic
    // time, a template of many substitutions stepped once each.)
    let Some(index) = index_in(ast, template.template_spans(ast).nodes(ast), span) else {
        return Step::Undecided;
    };
    let Some(position) = index
        .checked_add(1)
        .and_then(|position| i32::try_from(position).ok())
    else {
        return Step::Undecided;
    };
    parameter_step(checker, tagged, position, value)
}

/// The index of `node` in `nodes`, a list in source order, found by its
/// position in logarithmic time (a call of many arguments, a template of
/// many substitutions, each stepped once per read); `None` where it is
/// none of them.
fn index_in(ast: &Ast, nodes: NodeSlice<'_>, node: Node) -> Option<usize> {
    let at = node.pos(ast);
    let (mut low, mut high) = (0usize, nodes.len());
    while low < high {
        let middle = low.saturating_add(high.saturating_sub(low) / 2);
        if nodes.get(middle).pos(ast) < at {
            low = middle.saturating_add(1);
        } else {
            high = middle;
        }
    }
    (low < nodes.len() && nodes.get(low) == node).then_some(low)
}

/// Whether `node`, through its parentheses, is the operand of a `delete`.
fn is_deleted(ast: &Ast, mut node: Node) -> bool {
    let mut parent = node.parent(ast);
    while parent.kind(ast) == SyntaxKind::ParenthesizedExpression {
        node = parent;
        parent = node.parent(ast);
    }
    parent.kind(ast) == SyntaxKind::DeleteExpression && parent.expression(ast) == node
}

/// The element flags of the tuple `t` (a reference to a tuple target), by
/// its data: `None` for any other type. The rule of row
/// `array-length-constructor` (`array_rules`) reads it alike.
pub(crate) fn tuple_element_flags(checker: &Checker<'_>, t: TypeId) -> Option<Vec<ElementFlags>> {
    let TypeData::TypeReference(reference) = &checker.ty(t).data else {
        return None;
    };
    let TypeData::Tuple(tuple) = &checker.ty(reference.object.target).data else {
        return None;
    };
    Some(tuple.element_infos.iter().map(|info| info.flags).collect())
}

/// Whether a value of `value` passes `checkNonNullType`: no nullable
/// member, and not `unknown` (TS18046).
fn is_non_null(checker: &Checker<'_>, value: TypeId) -> bool {
    !checker.maybe_type_of_kind(value, TypeFlags::NULLABLE)
        && !checker.ty(value).flags.intersects(TypeFlags::UNKNOWN)
}

/// The value `at`, of `value`, in the call or `new` `call`: an argument
/// whose parameter, at the signature the call resolved to, takes it; the
/// callee, or a spread, no criterion decides.
fn argument_step(
    checker: &mut Checker<'_>,
    ast: &Ast,
    call: Node,
    at: Node,
    value: TypeId,
) -> Step {
    let Some(position) = index_in(ast, call.arguments(ast), at) else {
        return Step::Undecided;
    };
    let Ok(position) = i32::try_from(position) else {
        return Step::Undecided;
    };
    parameter_step(checker, call, position, value)
}

/// The argument, of `value`, at `position` of the call-like `call` (a call,
/// a `new`, a tagged template): its parameter, at the signature the call
/// resolved to, takes it.
fn parameter_step(checker: &mut Checker<'_>, call: Node, position: i32, value: TypeId) -> Step {
    let Some(signature) = checker
        .typed_facts()
        .expression(call)
        .and_then(|facts| facts.signature)
    else {
        return Step::Undecided;
    };
    let parameter = checker.get_type_at_position(signature, position);
    // A parameter TypeScript typed `any` (inferred from the read, `id(s!)`
    // of `id<any>`) is a place of `any`.
    if checker.ty(parameter).flags.intersects(TypeFlags::ANY) {
        return Step::AnyTyped;
    }
    // (A question after the check, with its own instantiation count.)
    checker.begin_query();
    Step::Decided(checker.is_type_assignable_to(value, parameter))
}

/// The operand `at`, of `value`, of the binary operator `binary`, by
/// TypeScript's criterion for the operator (`checkBinaryLikeExpression`):
/// the operator's result of the type the check recorded with the read
/// `any`, where that is no `any`.
fn binary_step(
    checker: &mut Checker<'_>,
    ast: &Ast,
    binary: Node,
    at: Node,
    value: TypeId,
) -> Step {
    let operator = binary.operator_token(ast).kind(ast);
    let left = binary.left(ast) == at;
    if operator == SyntaxKind::CommaToken {
        // The left operand's value is dropped; the right one's is the
        // comma's.
        return if left {
            Step::Decided(true)
        } else {
            Step::Through(value, None)
        };
    }
    let other = if left {
        binary.right(ast)
    } else {
        binary.left(ast)
    };
    let (Some(result), Some(other)) = (
        recorded(checker, ast, binary),
        recorded(checker, ast, other),
    ) else {
        return Step::Undecided;
    };
    let result_flags = checker.ty(result).flags;
    if result_flags.intersects(TypeFlags::ANY) {
        return Step::Undecided;
    }
    let symbol_like =
        checker.maybe_type_of_kind_considering_base_constraint(value, TypeFlags::ES_SYMBOL_LIKE);
    // A compound assignment's target (`o[s] += v`, an element by the
    // read's key, of its type there): its operator's criterion, then the
    // result of the target's type (`checkAssignmentOperator`).
    let compound = if left {
        compound_operator(operator)
    } else {
        None
    };
    let operator = compound.unwrap_or(operator);
    let fits = match operator {
        // With the read `any`, `+` is a concatenation only beside a string,
        // which it is with the resolved type too.
        SyntaxKind::PlusToken if result_flags.intersects(TypeFlags::STRING_LIKE) => !symbol_like,
        // (Of numbers or bigints: a compound assignment's, whose target is
        // no `any`.)
        SyntaxKind::PlusToken
        | SyntaxKind::MinusToken
        | SyntaxKind::AsteriskToken
        | SyntaxKind::AsteriskAsteriskToken
        | SyntaxKind::SlashToken
        | SyntaxKind::PercentToken
        | SyntaxKind::LessThanLessThanToken
        | SyntaxKind::GreaterThanGreaterThanToken
        | SyntaxKind::GreaterThanGreaterThanGreaterThanToken
        | SyntaxKind::AmpersandToken
        | SyntaxKind::BarToken
        | SyntaxKind::CaretToken => {
            // An operand of the result's kind (`checkArithmeticOperandType`;
            // a bigint where TypeScript typed the result `number` is
            // another type).
            let kind = if result_flags.intersects(TypeFlags::BIG_INT_LIKE) {
                TypeFlags::BIG_INT_LIKE
            } else {
                TypeFlags::NUMBER_LIKE
            };
            checker.is_type_assignable_to_kind_ex(value, kind, true)
        }
        SyntaxKind::LessThanToken
        | SyntaxKind::GreaterThanToken
        | SyntaxKind::LessThanEqualsToken
        | SyntaxKind::GreaterThanEqualsToken => {
            // No symbol and no nullable operand (`checkNonNullType`), then
            // both of numbers or bigints, or neither and comparable.
            if symbol_like || !is_non_null(checker, value) {
                false
            } else if checker.ty(other).flags.intersects(TypeFlags::ANY) {
                // The pin's comparison takes any operand beside an `any`
                // (`isTypeAny`), another circular read's too.
                true
            } else {
                let value = checker.get_base_type_of_literal_type_for_comparison(value);
                let other = checker.get_base_type_of_literal_type_for_comparison(other);
                let numeric = checker.number_or_big_int_type;
                checker.begin_query();
                let value_numeric = checker.is_type_assignable_to(value, numeric);
                let other_numeric = checker.is_type_assignable_to(other, numeric);
                (value_numeric && other_numeric)
                    || (!value_numeric
                        && !other_numeric
                        && checker.are_types_comparable(value, other))
            }
        }
        SyntaxKind::EqualsEqualsToken
        | SyntaxKind::ExclamationEqualsToken
        | SyntaxKind::EqualsEqualsEqualsToken
        | SyntaxKind::ExclamationEqualsEqualsToken => {
            checker.begin_query();
            checker.is_type_equality_comparable_to(value, other)
                || checker.is_type_equality_comparable_to(other, value)
        }
        // An assignment's target of the circular read's element
        // (`checkAssignmentOperator`): the value assigned of the target's
        // type at the resolved key.
        SyntaxKind::EqualsToken if left => {
            checker.begin_query();
            checker.is_type_assignable_to(other, value)
        }
        // `checkInstanceOfExpression`: the left operand not of primitives
        // alone (TS2358); `resolveInstanceofExpression`: the right one a
        // function, a class or a value of call or construct signatures
        // (TS2359). (A `[Symbol.hasInstance]` method, which the pin asks of
        // the right operand first, is none here: the prelude's `Symbol`
        // has no `hasInstance`, and the rule and the lowering run in
        // `submilli` mode only. The `any` clauses are the pin's, never met:
        // a value of `any` ends the chain before its place, and `Function`
        // is no type of Submilli's.)
        SyntaxKind::InstanceOfKeyword if left => {
            checker.ty(value).flags.intersects(TypeFlags::ANY)
                || !checker.all_types_assignable_to_kind(value, TypeFlags::PRIMITIVE)
        }
        SyntaxKind::InstanceOfKeyword => {
            let function = checker.global_function_type;
            checker.begin_query();
            checker.ty(value).flags.intersects(TypeFlags::ANY)
                || checker.type_has_call_or_construct_signatures(value)
                || checker.is_type_subtype_of(value, function)
        }
        // `checkInExpression`: no nullable operand (`checkNonNullType`), the
        // left one a key, the right one an object of no `{}` part.
        SyntaxKind::InKeyword if left => {
            let keys = checker.string_number_symbol_type;
            checker.begin_query();
            is_non_null(checker, value) && checker.is_type_assignable_to(value, keys)
        }
        SyntaxKind::InKeyword => {
            let non_primitive = checker.non_primitive_type;
            checker.begin_query();
            is_non_null(checker, value)
                && checker.is_type_assignable_to(value, non_primitive)
                && !checker.has_empty_object_intersection(value)
        }
        _ => return Step::Undecided,
    };
    if compound.is_some() {
        // (A write's target reads its property at its literal's base type:
        // `getFlowTypeOfAccessExpression`, of an element through
        // `getPropertyTypeForIndexType`; an index signature's element, of
        // no property, is the recorded one, where the chain ended.)
        let target = checker.get_base_type_of_literal_type(value);
        checker.begin_query();
        return Step::Decided(fits && checker.is_type_assignable_to(result, target));
    }
    Step::Decided(fits)
}

/// The operator a compound assignment `operator` applies (`+=` is `+`);
/// `None` for any other operator (`=`, the logical assignments).
fn compound_operator(operator: SyntaxKind) -> Option<SyntaxKind> {
    Some(match operator {
        SyntaxKind::PlusEqualsToken => SyntaxKind::PlusToken,
        SyntaxKind::MinusEqualsToken => SyntaxKind::MinusToken,
        SyntaxKind::AsteriskEqualsToken => SyntaxKind::AsteriskToken,
        SyntaxKind::AsteriskAsteriskEqualsToken => SyntaxKind::AsteriskAsteriskToken,
        SyntaxKind::SlashEqualsToken => SyntaxKind::SlashToken,
        SyntaxKind::PercentEqualsToken => SyntaxKind::PercentToken,
        SyntaxKind::LessThanLessThanEqualsToken => SyntaxKind::LessThanLessThanToken,
        SyntaxKind::GreaterThanGreaterThanEqualsToken => SyntaxKind::GreaterThanGreaterThanToken,
        SyntaxKind::GreaterThanGreaterThanGreaterThanEqualsToken => {
            SyntaxKind::GreaterThanGreaterThanGreaterThanToken
        }
        SyntaxKind::AmpersandEqualsToken => SyntaxKind::AmpersandToken,
        SyntaxKind::BarEqualsToken => SyntaxKind::BarToken,
        SyntaxKind::CaretEqualsToken => SyntaxKind::CaretToken,
        _ => return None,
    })
}

/// The operand, of `value`, of the prefix operator `unary`, by
/// TypeScript's criterion (`checkPrefixUnaryExpression`): `!` takes any
/// value; `+` any but a bigint or a symbol; `-` and `~` a number's (the
/// check recorded `number` with the read `any`: a bigint gives another
/// type).
fn prefix_step(checker: &mut Checker<'_>, ast: &Ast, unary: Node, value: TypeId) -> Step {
    match unary.operator(ast) {
        // (`checkPrefixUnaryExpression` asks `checkTruthinessOfType` alone:
        // the uncalled function's test, TS2774, is a condition's.)
        SyntaxKind::ExclamationToken => {
            if checker.ty(value).flags.intersects(TypeFlags::VOID) {
                Step::Rejected(Rejection::Void)
            } else {
                Step::Decided(true)
            }
        }
        SyntaxKind::PlusToken => Step::Decided(
            is_non_null(checker, value)
                && !checker.maybe_type_of_kind_considering_base_constraint(
                    value,
                    TypeFlags::BIG_INT_LIKE | TypeFlags::ES_SYMBOL_LIKE,
                ),
        ),
        // (`++` and `--` too: `checkArithmeticOperandType`, then a number's
        // result, `getUnaryResultType`.)
        SyntaxKind::MinusToken
        | SyntaxKind::TildeToken
        | SyntaxKind::PlusPlusToken
        | SyntaxKind::MinusMinusToken => Step::Decided(checker.is_type_assignable_to_kind_ex(
            value,
            TypeFlags::NUMBER_LIKE,
            true,
        )),
        _ => Step::Undecided,
    }
}
