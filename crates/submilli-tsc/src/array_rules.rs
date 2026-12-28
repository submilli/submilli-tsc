//! The rules of arrays: the calls of the array methods whose types
//! JavaScript does not keep (`methods`: `flat`, O-140, STC0089, and a
//! tuple's length-changing methods, O-123 and O-295, STC0092; PRF-007;
//! `Array.from` of an array-like, O-124, STC0128; PRF-009; those that move
//! or replace a tuple's elements, O-252, STC0156, and `concat` of an array
//! meant as one element, O-251, STC0155; PRF-052), and the
//! length form of the `Array` constructor (the operator's O-180,
//! D-676; INT-122): a rule of the layer after the check (D-231), which
//! only adds its errors (STC0040) in `submilli` mode, each with the
//! repair.
//!
//! JavaScript's `new Array(n)` and `Array(n)` of a single number make an
//! array of `n` holes (and throw a `RangeError` for an invalid length),
//! where Submilli has no holes (O-01); TypeScript types it `any[]` or
//! `T[]` (row `array-length-constructor`). The rule rejects a `new` or a
//! call of the prelude's `Array` (D-680):
//!
//! - whose callee the checker types as the prelude's `Array` value's own
//!   type, its `ArrayConstructor` (the global by its name, through
//!   parentheses, `!`, an import's alias or a `const A = Array`, and a
//!   parameter of `typeof Array`), or that type at the type arguments of an
//!   instantiation expression (`new (Array<string>)(n)`, PRF-065), as
//!   written, through a union's or an intersection's member or a type
//!   variable's base constraint: what the checker sees as the constructor (a
//!   program's own `Array` in a scope of its own has a type of its own);
//! - whose arguments may be one at run time (one written argument, or
//!   spreads that may give one element beside it or alone: a tuple's
//!   elements, an iterable's), where that one may be a number: of `any`,
//!   `unknown` or `void` (whose value may be anything), of a type
//!   comparable to `number` either way (a literal, a numeric enum, a
//!   branded number, `{}`, `Object`, a union with one of these), or of a
//!   type variable whose base constraint is one, or that has none.
//!
//! At the call, with the operator's message and repair; but for a `new
//! Array(n)` or an `Array(n)` of a number that `.fill(v)` fills at once,
//! which leaves no hole (D-1003; `filled_length`, which the lowering
//! reads too).
//!
//! What it does not own: the element form, two or more arguments or one
//! that cannot be a number (`new Array("s")`, `new Array(a, b)`), which
//! JavaScript makes the array of; a tagged template (`` Array`…` ``),
//! whose first argument is the template's strings; an argument of the
//! pin's error type (an unknown name, TS2304), which is that error's; a
//! callee of `any` (row `no-any`'s); and the pin's TS2348 of the call
//! `Array(n)`, for which the prelude's `ArrayConstructor` declares no
//! signature (I-908), and which stands beside the rule's error.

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

mod array_values;
mod concat;
mod flat;
mod from;
mod methods;
mod tuple_mutators;
mod tuple_order;

pub(crate) use from::{is_array_from, is_misread_at};
pub(crate) use methods::iterated_type;

use crate::diagnostic::{Diagnostic, Stc};
use rustc_hash::{FxHashMap, FxHashSet};
use submilli_front_end::compiler_error::CompilerFailure;

use crate::ast::Ast;
use crate::prelude::{
    Checker, ElementFlags, Node, ObjectFlags, SignatureKind, SyntaxKind, TypeFlags, TypeId,
};
use crate::program::{CheckerPool, Program};
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::Files;
use crate::span_sets::Inners;
use crate::type_parts::recorded_type;

/// The rule's message (the operator's words, D-676).
const MESSAGE: &str = "`new Array(n)` makes an array of `n` holes, which Submilli does not have";

/// The rule's help, the repair.
const REPAIR: &str = "`Array.from({ length: n }, (_, i) => …)` builds it with a value at each index; for one element, write `[x]`";

/// The errors of the array rules: the length form's (STC0040), then the
/// calls' of the array methods (`methods`: STC0089, STC0092, STC0128, STC0155, STC0156), each in the
/// caller's order and by position in each source.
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
    let mut diagnostics = length_forms(program, pool, files)?;
    diagnostics.extend(methods::check(program, pool, files, pin_errors)?);
    Ok(diagnostics)
}

/// The STC0040 errors of the caller's sources, in the caller's order and
/// by position in each.
///
/// # Errors
///
/// An internal failure when a finding's range is outside its file.
fn length_forms(
    program: &Program,
    pool: &mut CheckerPool<'_>,
    files: &Files<'_>,
) -> Result<Vec<Diagnostic>, CompilerFailure> {
    let ast = program.ast();
    let checker = pool.checker();
    checker.begin_query();
    // (A defence: `submilli` mode's prelude declares `Array`.)
    let Some(array) = crate::namespace_rules::global_value(checker, "Array") else {
        return Ok(Vec::new());
    };
    let constructor = checker.get_type_of_symbol(array);
    let constructing = checker
        .get_signatures_of_type(constructor, SignatureKind::CONSTRUCT)
        .to_vec()
        .into_iter()
        .map(|signature| checker.sig(signature).declaration)
        .collect();
    let mut rules = Rules {
        checker,
        ast,
        constructor,
        constructing,
        constructors: FxHashMap::default(),
        numbers: FxHashMap::default(),
        spreads: FxHashMap::default(),
    };
    let mut diagnostics = Vec::new();
    for root in files.roots() {
        let mut found: Vec<(i32, i32)> = Vec::new();
        // An explicit stack: a source nests as deep as the parser allows.
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
            if rules.is_length_form(node)
                && crate::filled_length::filled_receiver(rules.checker, ast, node).is_none()
            {
                found.push((get_token_pos_of_node(ast, node, root, false), node.end(ast)));
            }
        }
        found.sort_unstable();
        for (start, end) in found {
            diagnostics.push(
                Diagnostic::stc(
                    Stc::ArrayLengthConstructor,
                    files.span(root, start, end)?,
                    MESSAGE,
                )
                .with_note(REPAIR),
            );
        }
    }
    Ok(diagnostics)
}

/// The rule's state over one program.
struct Rules<'r, 'c, 'a> {
    checker: &'r mut Checker<'c>,
    ast: &'a Ast,
    /// The type of the prelude's `Array` value, its `ArrayConstructor`.
    constructor: TypeId,
    /// The declarations of that type's construct signatures.
    constructing: FxHashSet<Node>,
    /// Whether a callee of each type may be the constructor
    /// ([`Self::is_constructor_type`]), each asked once.
    constructors: FxHashMap<TypeId, bool>,
    /// Whether a value of each type may be a number
    /// ([`Self::may_be_number`]), each asked once.
    numbers: FxHashMap<TypeId, bool>,
    /// What a spread of a value of each type may give
    /// ([`Self::spread`]), each read once.
    spreads: FxHashMap<TypeId, Argument>,
}

/// What one written argument may give a call at run time, over the
/// alternatives of its value (a spread of a union of tuples, or of a type
/// variable whose constraint is one, gives one member's elements).
#[derive(Clone, Copy, Default)]
struct Argument {
    /// An alternative gives no required value (a spread of an array, of an
    /// empty tuple, of optional or rest elements alone).
    may_give_none: bool,
    /// Of such an alternative, a value it may give may be a number.
    none_but_number: bool,
    /// An alternative gives exactly one required value, which may be a
    /// number.
    one_number: bool,
}

impl Rules<'_, '_, '_> {
    /// Whether `node` is the length form of the prelude's `Array`
    /// constructor: a `new` or a call of it whose one argument at run time
    /// may be a number.
    fn is_length_form(&mut self, node: Node) -> bool {
        let ast = self.ast;
        if !matches!(
            node.kind(ast),
            SyntaxKind::NewExpression | SyntaxKind::CallExpression
        ) {
            return false;
        }
        if !self.is_array_constructor(node.expression(ast)) {
            return false;
        }
        let arguments: Vec<Argument> = node
            .arguments(ast)
            .iter()
            .map(|argument| self.argument(argument))
            .collect();
        single_may_be_number(&arguments)
    }

    /// Whether the callee `callee` may be the prelude's `Array` value, by
    /// the type the checker recorded for it: the value's own type, the
    /// prelude's `ArrayConstructor`, which every name of it has (the
    /// global itself, through parentheses, `!`, an import's alias or a
    /// `const`), and a program's own `Array` has not; or an instantiation
    /// expression's of it.
    fn is_array_constructor(&mut self, callee: Node) -> bool {
        // The checker records no callee in a file it does not check
        // (`// @ts-nocheck`) nor in a decorator (R-12), each of which the
        // lowering refuses.
        recorded_type(self.checker, callee).is_some_and(|ty| self.is_constructor_type(ty))
    }

    /// Whether `ty` is the type of an instantiation expression of the
    /// prelude's `Array` (`Array<string>`): of a construct signature of its
    /// `ArrayConstructor`, that makes an array (a subclass has the signature,
    /// and makes its own instance).
    fn is_instantiated_constructor(&mut self, ty: TypeId) -> bool {
        if !self
            .checker
            .ty(ty)
            .object_flags
            .intersects(ObjectFlags::INSTANTIATION_EXPRESSION_TYPE)
        {
            return false;
        }
        self.checker.begin_query();
        let signatures = self
            .checker
            .get_signatures_of_type(ty, SignatureKind::CONSTRUCT)
            .to_vec();
        signatures.into_iter().any(|signature| {
            let declaration = self.checker.sig(signature).declaration;
            self.constructing.contains(&declaration) && {
                let made = self.checker.get_return_type_of_signature(signature);
                self.checker.is_array_type(made)
            }
        })
    }

    /// Whether a callee of `ty` may be the prelude's `Array`: the type of
    /// its `ArrayConstructor`, that type at written type arguments, a union
    /// or an intersection with a member that is, or a type variable whose
    /// base constraint is. A walk over the type's members and constraints,
    /// each visited once.
    fn is_constructor_type(&mut self, ty: TypeId) -> bool {
        if let Some(&known) = self.constructors.get(&ty) {
            return known;
        }
        let mut seen: FxHashSet<TypeId> = FxHashSet::default();
        let mut pending = vec![ty];
        let mut found = false;
        while let Some(at) = pending.pop() {
            if !seen.insert(at) {
                continue;
            }
            if at == self.constructor || self.is_instantiated_constructor(at) {
                found = true;
                break;
            }
            let flags = self.checker.ty(at).flags;
            if flags.intersects(TypeFlags::UNION | TypeFlags::INTERSECTION) {
                pending.extend_from_slice(self.checker.ty(at).types());
            } else if flags.intersects(TypeFlags::INSTANTIABLE) {
                self.checker.begin_query();
                let constraint = self.checker.get_base_constraint_of_type_exported(at);
                if !constraint.is_nil() {
                    pending.push(constraint);
                }
            }
        }
        // A walk that ends with no constructor found it in no type it
        // visited: each verdict is kept.
        if found {
            self.constructors.insert(ty, true);
        } else {
            for at in seen {
                self.constructors.insert(at, false);
            }
        }
        found
    }

    /// What the written argument `argument` may give, as the checker types
    /// it: its value, or a spread's elements ([`Self::spread`]).
    fn argument(&mut self, argument: Node) -> Argument {
        let ast = self.ast;
        // (A defence: the checker records each argument of a call it
        // records the callee of, with a type.)
        let spread = argument.kind(ast) == SyntaxKind::SpreadElement;
        let at = if spread {
            argument.expression(ast)
        } else {
            argument
        };
        let Some(ty) = recorded_type(self.checker, at) else {
            return Argument::default();
        };
        if spread {
            self.spread(ty)
        } else {
            Argument {
                one_number: self.may_be_number(ty),
                ..Argument::default()
            }
        }
    }

    /// What a spread of a value of `ty` may give: over the members of a
    /// union (of a type variable's base constraint, where it has one), a
    /// tuple's required elements and the rest (optional, rest and variadic
    /// elements), and any other value's iterated elements, none required.
    /// Each type is read once ([`Rules::spreads`]).
    fn spread(&mut self, ty: TypeId) -> Argument {
        if let Some(&known) = self.spreads.get(&ty) {
            return known;
        }
        let mut read = ty;
        if self
            .checker
            .ty(read)
            .flags
            .intersects(TypeFlags::INSTANTIABLE)
        {
            self.checker.begin_query();
            let constraint = self.checker.get_base_constraint_of_type_exported(read);
            if !constraint.is_nil() {
                read = constraint;
            }
        }
        let alternatives = if self.checker.ty(read).flags.intersects(TypeFlags::UNION) {
            self.checker.ty(read).types().to_vec()
        } else {
            vec![read]
        };
        let mut argument = Argument::default();
        for alternative in alternatives {
            let (required, others) = self.spread_elements(alternative);
            match required.as_slice() {
                [] => {
                    argument.may_give_none = true;
                    if !argument.none_but_number
                        && others.into_iter().any(|other| self.may_be_number(other))
                    {
                        argument.none_but_number = true;
                    }
                }
                [one] => {
                    if !argument.one_number && self.may_be_number(*one) {
                        argument.one_number = true;
                    }
                }
                [_, _, ..] => {}
            }
        }
        self.spreads.insert(ty, argument);
        argument
    }

    /// The elements a spread of a value of `alternative` gives: a tuple's
    /// required elements, then the others' types (an optional element's,
    /// a rest element's, a variadic element's iterated type); another
    /// value's iterated type, none required (none where the checker
    /// iterates no element, the pin's TS2488).
    fn spread_elements(&mut self, alternative: TypeId) -> (Vec<TypeId>, Vec<TypeId>) {
        let mut required = Vec::new();
        let mut others = Vec::new();
        let flags = if self.checker.is_tuple_type(alternative) {
            crate::pattern_rules::tuple_element_flags(self.checker, alternative)
        } else {
            None
        };
        let elements = match flags {
            Some(flags) => {
                let elements = self.checker.get_element_types(alternative).to_vec();
                // (A defence: a tuple's target has a flag per element.)
                (flags.len() == elements.len()).then(|| elements.into_iter().zip(flags))
            }
            None => None,
        };
        let Some(elements) = elements else {
            others.extend(methods::iterated_type(self.checker, alternative));
            return (required, others);
        };
        for (element, flags) in elements {
            if flags.intersects(ElementFlags::REQUIRED) {
                required.push(element);
            } else if flags.intersects(ElementFlags::OPTIONAL | ElementFlags::REST) {
                // A rest element's type is its elements' (`...T[]`'s `T`).
                others.push(element);
            } else {
                // A variadic element is an array or a tuple of a type
                // variable (`...T`), whose elements it gives.
                others.extend(methods::iterated_type(self.checker, element));
            }
        }
        (required, others)
    }

    /// Whether a value of `ty` may be a number: `any`, `unknown` and
    /// `void` (whose value may be anything); a member of a union that
    /// may; a type variable (or an intersection with one) whose base
    /// constraint may, or that has none; any other type comparable to
    /// `number` either way. The pin's error type is that error's. A walk
    /// over the type's members and constraints, each visited once; each
    /// type's own verdict is kept, so a member many unions share is asked
    /// once ([`Rules::numbers`]).
    fn may_be_number(&mut self, ty: TypeId) -> bool {
        if let Some(&known) = self.numbers.get(&ty) {
            return known;
        }
        let number = self.checker.number_type;
        let mut seen: FxHashSet<TypeId> = FxHashSet::default();
        let mut pending = vec![ty];
        let mut found = false;
        while let Some(at) = pending.pop() {
            if self.checker.is_error_type(at) || !seen.insert(at) {
                continue;
            }
            if let Some(&known) = self.numbers.get(&at) {
                if known {
                    found = true;
                    break;
                }
                continue;
            }
            let flags = self.checker.ty(at).flags;
            if flags.intersects(TypeFlags::ANY | TypeFlags::UNKNOWN | TypeFlags::VOID) {
                found = true;
                break;
            }
            if flags.intersects(TypeFlags::NEVER) {
                continue;
            }
            if flags.intersects(TypeFlags::UNION) {
                pending.extend_from_slice(self.checker.ty(at).types());
                continue;
            }
            if self.is_generic(at) {
                self.checker.begin_query();
                let constraint = self.checker.get_base_constraint_of_type_exported(at);
                if constraint.is_nil() {
                    // No constraint: a value of any type.
                    found = true;
                    break;
                }
                pending.push(constraint);
                continue;
            }
            self.checker.begin_query();
            let comparable = self.checker.are_types_comparable(number, at);
            self.numbers.insert(at, comparable);
            if comparable {
                found = true;
                break;
            }
        }
        // A walk that ends with no number found every type it visited
        // with none: each verdict is kept.
        if found {
            self.numbers.insert(ty, true);
        } else {
            for at in seen {
                self.numbers.insert(at, false);
            }
        }
        found
    }

    /// Whether `ty` is a type variable or another type whose base
    /// constraint the checker computes (a type parameter, an indexed
    /// access, a conditional type, `keyof T`, a template literal type), or
    /// an intersection with one.
    fn is_generic(&self, ty: TypeId) -> bool {
        let data = self.checker.ty(ty);
        if data.flags.intersects(TypeFlags::INSTANTIABLE) {
            return true;
        }
        data.flags.intersects(TypeFlags::INTERSECTION)
            && data.types().iter().any(|&member| {
                self.checker
                    .ty(member)
                    .flags
                    .intersects(TypeFlags::INSTANTIABLE)
            })
    }
}

/// Whether the call of `arguments` may have one argument at run time that
/// may be a number: where exactly one written argument must give a value,
/// one alternative of it giving exactly that one, a number, and the others
/// none; where none must, one of them giving exactly one required number
/// or, of no required value, a number, and the others none.
fn single_may_be_number(arguments: &[Argument]) -> bool {
    let mut required = arguments.iter().filter(|argument| !argument.may_give_none);
    match (required.next(), required.next()) {
        (Some(_), Some(_)) => false,
        (Some(one), None) => one.one_number,
        (None, _) => arguments
            .iter()
            .any(|argument| argument.one_number || argument.none_but_number),
    }
}
