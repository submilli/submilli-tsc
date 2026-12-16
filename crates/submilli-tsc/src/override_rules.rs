//! Row `rest-and-overrides`, its override part (the operator's O-35;
//! PRF-018, D-918): this language profile requires a class's method that
//! overrides a method of its base to declare every parameter of it, where
//! TypeScript accepts an override of fewer parameters (`m(): number` over
//! `m(x: number, y: number)`, a function of fewer parameters assignable to
//! one of more). A rule of the layer after the check (D-231), STC0074, at
//! the name of each instance or static method a class declares (its
//! implementation, or of none, its declaration of the most parameters)
//! that declares fewer parameters (`this` aside) than the method of its
//! name the class inherits (of its base's instance type, or for a static
//! of its base's constructor), where neither has a rest parameter.
//!
//! What it does not own: an override of a rest parameter over a method of
//! none (`m(...xs: number[])` over `m(x: number)`), which declares every
//! parameter, and one of no rest parameter over a method of one, or of
//! another count, which the relation hook of the row's rest part rejects
//! at the class (the strict check of the class against its base, D-918);
//! an instance's method over a base's field or accessor (the pin's TS2423
//! to TS2426); a method over a member an interface merged with the base
//! declares, which defines nothing in JavaScript. A static method over a
//! base's static field or accessor of a function's type is compared with
//! the most parameters a call signature of its type declares.
//!
//! The lowering's refusal of a static copy's call of a method of fewer
//! parameters than the static the checker resolved (`static_copies`) is
//! covered by this error, at the class that redeclares it.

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

use rustc_hash::{FxHashMap, FxHashSet};

use submilli_front_end::compiler_error::CompilerFailure;

use crate::ast::{Ast, get_this_parameter, is_class_like};
use crate::diagnostic::{Diagnostic, Stc};
use crate::prelude::{
    Checker, ModifierFlags, Node, ObjectFlags, SignatureKind, SymbolId, SyntaxKind, TypeFlags,
};
use crate::program::{CheckerPool, Program};
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::Files;

/// The repair of an override of fewer parameters.
const REPAIR: &str = "declare in the override every parameter of the method it overrides, the ones it does not read too (`m(x: number, _y: number)`)";

/// The errors of the override part of row `rest-and-overrides` over the
/// caller's sources, by position in each, in the caller's order of the
/// files.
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
    // (Once for the rule: each question is of a class's declared type and
    // its base's, which the check made.)
    checker.begin_query();
    let mut diagnostics = Vec::new();
    // Each method once, whatever its count of declarations (overloads),
    // and each method's slot found once, however many overrides read it.
    let mut seen: FxHashSet<SymbolId> = FxHashSet::default();
    let mut slots: Slots = FxHashMap::default();
    for root in files.roots() {
        let mut found: Vec<(i32, i32, String)> = Vec::new();
        // An explicit stack: a source nests as deep as the parser allows.
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
            if node.kind(ast) != SyntaxKind::MethodDeclaration
                || !is_class_like(ast, node.parent(ast))
            {
                continue;
            }
            let symbol = checker.get_symbol_of_declaration(node);
            if symbol.is_nil() || !seen.insert(symbol) {
                continue;
            }
            let Some((method, message)) = fewer_than_overridden(checker, ast, &mut slots, symbol)
            else {
                continue;
            };
            let name = method.name(ast);
            let at = if name.is_some() { name } else { method };
            let start = get_token_pos_of_node(ast, at, root, false);
            found.push((start, at.end(ast), message));
        }
        found.sort_unstable_by_key(|(start, end, _)| (*start, *end));
        for (start, end, message) in found {
            diagnostics.push(
                Diagnostic::stc(
                    Stc::OverrideParameters,
                    files.span(root, start, end)?,
                    message,
                )
                .with_note(REPAIR),
            );
        }
    }
    Ok(diagnostics)
}

/// The slot of each method met ([`slot`]).
type Slots = FxHashMap<SymbolId, Option<Node>>;

/// Of the class's method `symbol`, its slot (the declaration the class's
/// method is: [`slot`]) and the message of its error where the slot
/// declares fewer parameters than the slot of the method of its name the
/// class inherits, neither of a rest parameter; `None` otherwise.
fn fewer_than_overridden(
    checker: &mut Checker<'_>,
    ast: &Ast,
    slots: &mut Slots,
    symbol: SymbolId,
) -> Option<(Node, String)> {
    let method = slot_of(checker, ast, slots, symbol)?;
    let class = checker.get_symbol_of_declaration(method.parent(ast));
    if class.is_nil() {
        return None;
    }
    let declared = checker.get_declared_type_of_symbol(class);
    if !checker
        .ty(declared)
        .object_flags
        .intersects(ObjectFlags::CLASS)
    {
        return None;
    }
    let is_static = method.modifier_flags(ast).intersects(ModifierFlags::STATIC);
    let base = if is_static {
        let constructor = checker.get_base_constructor_type_of_class(declared);
        if !checker.ty(constructor).flags.intersects(TypeFlags::OBJECT) {
            return None;
        }
        constructor
    } else {
        *checker.get_base_types(declared).first()?
    };
    let name = checker.sym(symbol).name.clone();
    let inherited = checker.get_property_of_type(base, &name);
    if inherited.is_nil() || inherited == symbol {
        return None;
    }
    let (overridden_count, overridden_rest) = match slot_of(checker, ast, slots, inherited) {
        Some(overridden) => parameters(ast, overridden),
        // (A static over a base's static property of a function's type,
        // which a static member's `this` calls with as many arguments,
        // `static_copies`; an instance's is the pin's TS2425.)
        None if is_static => function_parameters(checker, inherited)?,
        None => return None,
    };
    let (count, rest) = parameters(ast, method);
    if rest || overridden_rest || count >= overridden_count {
        return None;
    }
    let kind = if is_static { "static method" } else { "method" };
    let message = format!(
        "The {kind} '{}' declares {} where '{}', which it overrides, declares {}; this language profile requires an override to declare every parameter of the member it overrides.",
        member_name(checker, class, symbol),
        count_words(count),
        member_name(checker, checker.sym(inherited).parent, inherited),
        count_words(overridden_count),
    );
    Some((method, message))
}

/// [`slot`], kept in `slots`.
fn slot_of(checker: &Checker<'_>, ast: &Ast, slots: &mut Slots, symbol: SymbolId) -> Option<Node> {
    *slots
        .entry(symbol)
        .or_insert_with(|| slot(checker, ast, symbol))
}

/// The declaration a class's method `symbol` is: of the method
/// declarations a class declares of it, its implementation (of a body),
/// or of none (an abstract method, a declaration file's class), the one of
/// the most parameters, the first of them; `None` where a class declares
/// none (an interface merged with the class declares it, or it is no
/// method).
fn slot(checker: &Checker<'_>, ast: &Ast, symbol: SymbolId) -> Option<Node> {
    let mut best: Option<(Node, usize)> = None;
    for &declaration in &checker.sym(symbol).declarations {
        if declaration.kind(ast) != SyntaxKind::MethodDeclaration
            || !is_class_like(ast, declaration.parent(ast))
        {
            continue;
        }
        if declaration.body(ast).is_some() {
            return Some(declaration);
        }
        let (count, _) = parameters(ast, declaration);
        if best.is_none_or(|(_, most)| count > most) {
            best = Some((declaration, count));
        }
    }
    best.map(|(declaration, _)| declaration)
}

/// Of the property `symbol` (a field, an accessor), the most parameters a
/// call signature of its type declares, and whether one has a rest
/// parameter; `None` where its type has no call signature.
fn function_parameters(checker: &mut Checker<'_>, symbol: SymbolId) -> Option<(usize, bool)> {
    let ty = checker.get_type_of_symbol(symbol);
    let signatures = checker.get_signatures_of_type(ty, SignatureKind::CALL);
    let mut most: Option<(usize, bool)> = None;
    for signature in signatures.iter().copied() {
        let count = usize::try_from(checker.get_parameter_count(signature)).unwrap_or(0);
        let rest = checker.signature_has_rest_parameter(signature);
        let (most_count, any_rest) = most.unwrap_or((0, false));
        most = Some((most_count.max(count), any_rest || rest));
    }
    most
}

/// The count of parameters the method declaration `method` declares, a
/// `this` parameter aside, and whether its last is a rest parameter.
fn parameters(ast: &Ast, method: Node) -> (usize, bool) {
    let parameters = method.parameters(ast);
    let this = get_this_parameter(ast, method);
    let count = parameters
        .iter()
        .filter(|parameter| *parameter != this)
        .count();
    let rest = parameters
        .last()
        .is_some_and(|last| last.dot_dot_dot_token(ast).is_some());
    (count, rest)
}

/// The member `member` of the class `class` as a message names it:
/// `D.m` (the class as the checker writes it, by the variable that holds a
/// class expression or `(Anonymous class)`), `D[Symbol.iterator]` of a
/// computed name, as an element access writes it; the member alone where
/// its class is unknown.
fn member_name(checker: &mut Checker<'_>, class: SymbolId, member: SymbolId) -> String {
    let member = checker.symbol_to_string(member);
    if class.is_nil() {
        return member;
    }
    let dot = if member.starts_with('[') { "" } else { "." };
    format!("{}{dot}{member}", checker.symbol_to_string(class))
}

/// `count` parameters in words: "no parameter", "1 parameter", "2
/// parameters".
fn count_words(count: usize) -> String {
    match count {
        0 => "no parameter".to_string(),
        1 => "1 parameter".to_string(),
        _ => format!("{count} parameters"),
    }
}
