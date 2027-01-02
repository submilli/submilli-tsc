//! Binding patterns (INT-057, D-372, D-373): the names a destructuring
//! pattern declares, in a `let` or `const` (a local or a global), a
//! parameter, a `for…of`'s head or a catch clause's variable, each bound
//! from the value the pattern takes apart, in TypeScript's order; and the
//! reads an assignment pattern shares with them (`assignment_patterns`,
//! INT-059, D-378), whose elements [`PatternElement`] gives by the same
//! syntax.
//!
//! The contract has no pattern (upstream's parser lowers them before
//! inference, `lower_patterns`), so a pattern is the statements that
//! take its value apart, as JavaScript runs them:
//!
//! - the value is held once, in a temporary (`#pattern_<n>`: a `const`,
//!   or a global at the top level), or is the parameter or the loop's
//!   element that holds it;
//! - each element, in order, reads its property (an object pattern) or
//!   its element (an array pattern) of the held value, where TypeScript
//!   reads it: the read the plain read of the property or the element is
//!   where the value's type reads it one way (one group of `dispatch`'s
//!   groups: a field by name, or an interface's property; an array's or a
//!   tuple's element by its index). A value of another type TypeScript
//!   iterates (a string, a `Set`, a `Map`) is collected into an array
//!   first, as an array spread collects it (`literals`' `collected`), and
//!   its elements read from that array; where something of the pattern
//!   runs between the iterator's steps (a default, an assignment's
//!   property or element target), it is iterated a step at a time
//!   instead, each step's value pushed to an array the elements read
//!   (`pattern_steps`, INT-061, D-387);
//! - an element with a default holds its read (`#pattern_<n>`) and is
//!   `read === undefined ? default : read`, the read viewed as TypeScript's
//!   type of it less `undefined`, the default evaluated only where the
//!   read is `undefined`; an array element read past the end of an array
//!   reads `undefined` there (`index < length`), as JavaScript's iterator
//!   ends, and so does a key an index signature reads where the value has
//!   no such property (`"k" in value`); a read with no default that finds
//!   nothing is row `missing-value`'s (INT-010), as `xs[i]` is;
//! - a name is a `let` or `const` (a global at the top level) of the
//!   checker's type of its symbol; a nested pattern holds its value, of
//!   TypeScript's type of the element (`getBindingElementTypeFromParentType`
//!   of the held value's type, `getTypeForBindingElement` without computing
//!   the parent again up the pattern, I-291), and is
//!   taken apart in turn; a read whose type is not the binding's is viewed
//!   as the binding's (a `Narrowed`, of the read held) where it is no
//!   value of it, as a narrowed read is (`narrowing`);
//! - a rest element of an object pattern is an object literal of the
//!   rest's fields, each copied by name from the held value (TypeScript's
//!   rest type, `getRestType`: the value's properties less those the
//!   pattern names; of a union, its members' fields merged and checked,
//!   viewed as the union; a record's index signatures kept; a type
//!   parameter's value's built as `{}` and viewed as its type; beside a
//!   computed key of literal types, the name the key has at run time left
//!   out, a `Ternary` on its value, INT-061, D-389); of an array pattern,
//!   the array's elements from its position (`slice`, as `xs.slice(n)`
//!   is; of a tuple with optional elements or a union, viewed as the rest's
//!   type, D-388; of a `Uint8Array` or a match array, of its elements
//!   collected), or a tuple's remaining elements, a tuple literal.
//!
//! A computed key and a read the value decides (more than one group: a
//! union with primitives, a type parameter's value) are `pattern_reads`'
//! (INT-060, D-382); an object rest is `pattern_rests`' (INT-061, D-389,
//! D-393). The reads, the defaults and the nested patterns are
//! statements of the declaration's own level: a pattern nested deeper
//! makes no deeper tree, and its recursion takes a level of the tree's
//! bound at each pattern (`enter`).

use submilli_front_end::narrowing::{BindingId, ReferencePath, ScopeId};
use submilli_front_end::typed_ast::{
    GlobalKind, TypedExprKind, TypedGlobal, TypedObjectFieldOrigin, TypedObjectFieldSource,
    TypedObjectMember, TypedStmtKind,
};
use submilli_front_end::types::{IndexSignature, TupleType};
use submilli_front_end::{BinOp, ExprId, Ident, MangledName, ObjectField, Span, StmtId, Type};

use super::assignments::TargetForm;
use super::declared::MemberKind;
use super::dispatch::{Reading, Tag, Use};
use super::pattern_reads::ComputedKey;
use super::pattern_steps::Stepped;
use super::script::{Lowerer, Step, Stop, present};
use crate::ast::Ast;
use crate::prelude::{
    AccessFlags, CheckMode, IterationUse, Node, SymbolId, SyntaxKind, TypeData, TypeFlags, TypeId,
};

/// The role of the temporaries of a pattern (`#pattern_<n>`): a held
/// value, a held read.
pub(super) const PATTERN_TEMPORARY: &str = "pattern";

/// The role of a destructured parameter's name, `#pattern_p_<n>`, a
/// pattern's temporary ([`is_pattern_temporary`]) of the name upstream's
/// front end gives it (`lower_patterns.rs`, `PATTERN_PARAM`), by which the
/// engine's rules tell a destructured parameter (`is_pattern_param`: the
/// position of its `@param` documents it, `doc_consistency`, INT-118).
pub(super) const PARAMETER_TEMPORARY: &str = "pattern_p";

/// Where a pattern's names and temporaries are declared.
pub(super) enum Declared<'d> {
    /// Locals of the current scope, each a statement of `statements`; the
    /// names `let` or `const` as `kind` says.
    Locals {
        kind: GlobalKind,
        statements: &'d mut Vec<StmtId>,
    },
    /// Globals of the script, each with its `AssignGlobal`, in `globals`,
    /// bound as it is declared (each name's binding in `bound`); a
    /// statement of no global (an iteration's step, `pattern_steps`) is a
    /// top-level statement in its place.
    Globals {
        kind: GlobalKind,
        globals: &'d mut Vec<(Option<TypedGlobal>, StmtId)>,
        bound: &'d mut Vec<(SymbolId, MangledName)>,
    },
}

impl Declared<'_> {
    /// Adds `statement`, which declares nothing, in its place among the
    /// pattern's statements.
    pub(super) fn push_statement(&mut self, statement: StmtId) {
        match self {
            Declared::Locals { statements, .. } => statements.push(statement),
            Declared::Globals { globals, .. } => globals.push((None, statement)),
        }
    }
}

/// A value a pattern takes apart, held: in a temporary of its own, or in
/// the parameter or the loop's binding that holds it.
#[derive(Clone)]
pub(super) struct Held {
    pub(super) name: Ident,
    /// The type of the binding, which a read of it is of.
    pub(super) slot: Type,
    /// The type the pattern reads it at: its slot's, or, of a defaulted
    /// parameter, the slot less `undefined` once the default ran, a view
    /// of the read (`Narrowed`).
    pub(super) ty: Type,
    /// The checker's type of the value: TypeScript's type of what the
    /// pattern takes apart (`getTypeForBindingElementParent`).
    pub(super) checked: TypeId,
    /// The global it is, at the top level; else a local of `scope`.
    pub(super) global: Option<MangledName>,
    pub(super) scope: ScopeId,
}

/// The temporary of a pattern's value that is a `this` in a branch no value
/// reaches whose names no one candidate has (`receivers`'
/// `unreached_pattern_candidates`, I-448).
pub(super) struct UnreachedHeld {
    /// The checker's types each name is read off, the first that has it.
    pub(super) candidates: Vec<TypeId>,
    /// TypeScript's type of the value (`this & Other`).
    pub(super) checked: TypeId,
    /// Where the first candidate's name is not at TypeScript's type, the
    /// view its read is checked off (`receivers`' `UnreachedThis::Checked`,
    /// I-471).
    pub(super) checked_off: CheckedOff,
}

/// The `this` of a pattern's value in a branch no value reaches and the
/// part a name's checked read views it as ([`UnreachedHeld`]).
#[derive(Clone, Copy)]
pub(super) struct CheckedOff {
    /// The `this`.
    pub(super) this: Node,
    /// The checker's type of the part.
    pub(super) part: TypeId,
}

/// A read of a pattern's element, unpushed: what it is, its type, and the
/// checker's type of it.
pub(super) struct Read {
    pub(super) kind: TypedExprKind,
    pub(super) ty: Type,
    pub(super) checked: TypeId,
}

impl Lowerer<'_, '_> {
    /// The declarator `declaration` of a `let` or `const` whose name is a
    /// pattern: its initializer, as a declarator's is lowered, held in a
    /// temporary of TypeScript's type of what the pattern takes apart
    /// (`getTypeForBindingElementParent`: the annotation's, or the
    /// initializer's as the pattern types it), then the pattern's
    /// statements, each declared in `into`, at the current level.
    pub(super) fn lower_pattern_declaration(
        &mut self,
        declaration: Node,
        into: &mut Declared<'_>,
    ) -> Step<()> {
        let ast = self.ast;
        let pattern = declaration.name(ast);
        // A pattern of no initializer is the pin's error (TS1182), a
        // `for…of`'s or a `for…in`'s head's but those take theirs.
        let Some(initializer) = present(declaration.initializer(ast)) else {
            return Err(self.refuse_kind(declaration));
        };
        // A defence: `!` is the pin's error with a pattern (TS1264).
        if declaration.exclamation_token(ast).is_some() {
            return Err(self.refuse_kind(declaration));
        }
        let annotation = present(declaration.type_(ast));
        self.checker.begin_query();
        let checked = self
            .checker
            .get_type_for_binding_element_parent(declaration, CheckMode::NORMAL);
        if checked.is_nil() {
            return Err(self.refuse_kind(declaration));
        }
        // A narrowed `this` is read as the subclass's instance it is
        // narrowed to (`receivers`), as a narrowed variable is.
        // A getter's read is of its type before the test (`getter_reads`).
        let checked = match annotation {
            None => self
                .narrowed_this_part(initializer)
                .or_else(|| self.getter_reads.get(&initializer).map(|taken| taken.ty))
                .unwrap_or(checked),
            Some(_) => checked,
        };
        let checked = self.without_no_infer(checked);
        // In source order: an annotation, then the initializer (a value
        // the checker rejected is a placeholder, INT-026).
        let ty = match annotation {
            Some(annotation) => {
                Some(self.lower_annotated_type_at(checked, declaration, Some(annotation))?)
            }
            None => None,
        };
        let rejected = self.is_value_rejected_at_pattern(declaration, initializer)?;
        let mark = self.part_mark();
        let before = (self.refusal_mark(), self.rooted_search.plain_mark());
        let lowered = match &ty {
            _ if rejected => self.rejected_placeholder(initializer),
            Some(ty) if self.checker.hook_json_slot(declaration) => {
                self.lower_json_slot(declaration, checked, ty)
            }
            _ => self.lower_expression(initializer),
        };
        // A refused initializer hides nothing the pattern refuses for its
        // syntax: the pattern is searched (its defaults too).
        let (value, value_ty) = match lowered {
            Err(Stop::Refused) => {
                if self.is_rooted_since(mark) {
                    self.refuse_method_reads(pattern, checked)?;
                    self.report_in_covered_pattern(pattern)?;
                } else {
                    self.report_unlowered_in_pattern(pattern)?;
                }
                return Err(Stop::Refused);
            }
            // (So does a placeholder whose search refused a part of the value,
            // or met a read of a declaration refused for a part of its own: the
            // fixed program refuses it, and lowers no element.)
            Ok((_, ref placed))
                if (rejected || *placed == Type::Error)
                    && self.is_stopped_since(initializer, before)? =>
            {
                self.report_unlowered_in_pattern(pattern)?;
                return Err(Stop::Refused);
            }
            lowered => lowered?,
        };
        let ty = match ty {
            Some(ty) => ty,
            // Typed from a placeholder: where TypeScript's type has no
            // lowering, the value's (INT-026).
            None if value_ty == Type::Error => match self.lower_type(checked) {
                Ok(Some(ty)) => self.in_scope_or_error(checked, ty),
                Ok(None) => Type::Error,
                Err(exceeded) => {
                    let span = self.span(initializer)?;
                    return Err(Stop::Failed(exceeded.into_failure(Some(span))));
                }
            },
            None => self.lower_inferred_type_at(checked, declaration, initializer)?,
        };
        let held = self.hold(declaration, value, ty, checked, into)?;
        self.note_unreached_held(initializer, &held);
        self.destructure(pattern, &held, into)
    }

    /// Notes the temporary `held` of the value `value` where it is a `this`
    /// in a branch no value reaches whose pattern's names no one candidate
    /// has (`receivers`' `unreached_pattern_candidates`, I-448): each name
    /// is read off its own ([`Self::unreached_pattern_view`]).
    pub(super) fn note_unreached_held(&mut self, value: Node, held: &Held) {
        if let Some(candidates) = self.unreached_pattern_candidates(value) {
            self.unreached_held
                .insert(held.name.name.clone(), candidates);
        }
    }

    /// The value `held` viewed as the candidate the name `name` of its
    /// pattern is read off, where it holds a `this` in a branch no value
    /// reaches whose names no one candidate has
    /// ([`Self::note_unreached_held`]): the first that has the name, the
    /// instance first, which the pattern read TypeScript's type of it there
    /// (`receivers`' `unreached_view`).
    /// `None` where the instance has it (the value read as it is), and for
    /// any other value.
    fn unreached_pattern_view(&mut self, at: Node, held: &Held, name: &str) -> Step<Option<Held>> {
        let Some(candidates) = self
            .unreached_held
            .get(&held.name.name)
            .map(|unreached| unreached.candidates.clone())
        else {
            return Ok(None);
        };
        let Some(part) = candidates.into_iter().find(|candidate| {
            !self
                .checker
                .get_property_of_type_exported(*candidate, &crate::sources::port_text(name))
                .is_nil()
        }) else {
            return Ok(None);
        };
        // (Of the candidate the value is held as, the value as it is: the
        // instance, or the view this gave, which reads it so.)
        let ty = self.lower_type_at(part, at)?;
        if ty == held.ty {
            return Ok(None);
        }
        Ok(Some(Held {
            ty,
            checked: part,
            ..held.clone()
        }))
    }

    /// The read of the name `name` of `held` for the element `at` where
    /// it holds a `this` in a branch no value reaches whose names no one
    /// candidate has ([`Self::note_unreached_held`]) and the first
    /// candidate that has the name has it at another type than
    /// TypeScript's of it: the view of `this` as a part no value of the
    /// class is, cast to TypeScript's type (`receivers`'
    /// `lower_unreached_checked`).
    /// `None` for any other name or value.
    fn unreached_checked_read(&mut self, at: Node, held: &Held, name: &str) -> Step<Option<Read>> {
        let Some((candidates, checked, CheckedOff { this, part })) =
            self.unreached_held.get(&held.name.name).map(|unreached| {
                (
                    unreached.candidates.clone(),
                    unreached.checked,
                    unreached.checked_off,
                )
            })
        else {
            return Ok(None);
        };
        let Some(first) = candidates.into_iter().find(|candidate| {
            !self
                .checker
                .get_property_of_type_exported(*candidate, &crate::sources::port_text(name))
                .is_nil()
        }) else {
            return Ok(None);
        };
        let own = self
            .checker
            .get_type_of_property_of_type_exported(checked, &crate::sources::port_text(name));
        if own.is_nil() || self.has_at_type(first, name, own) {
            return Ok(None);
        }
        let (kind, ty) = self.lower_unreached_checked(at, this, part, Some(own))?;
        Ok(Some(Read {
            kind,
            ty,
            checked: own,
        }))
    }

    /// The statements of the pattern `pattern` (an object or an array
    /// binding pattern) that take apart the value `held`, at the current
    /// level, each name and temporary declared in `into`. Each element is
    /// lowered whatever another gives (its names refused with it), so each
    /// refusal is reported.
    pub(super) fn destructure(
        &mut self,
        pattern: Node,
        held: &Held,
        into: &mut Declared<'_>,
    ) -> Step<()> {
        let ast = self.ast;
        let elements = pattern_elements(ast, pattern);
        // A value the checker typed by its error recovery (a name that
        // resolves to nothing, a part of one): what the error covers, with
        // no error of the lowering's at the pattern's reads (INT-026),
        // its names refused with it; what the pattern refuses for its
        // syntax is reported beside the error.
        if self.is_error_value(held) {
            self.refuse_method_reads(pattern, held.checked)?;
            self.report_in_covered_pattern(pattern)?;
            return Err(Stop::Covered);
        }
        let mut stopped = false;
        let array = match pattern.kind(ast) {
            SyntaxKind::ObjectBindingPattern | SyntaxKind::ObjectLiteralExpression => None,
            SyntaxKind::ArrayBindingPattern | SyntaxKind::ArrayLiteralExpression => {
                Some(self.indexed_value(pattern, held, into)?)
            }
            // A defence: a declaration's name is a name or a pattern, and
            // an assignment's target a pattern here.
            _ => return Err(self.refuse_kind(pattern)),
        };
        // The computed keys held so far, which an object rest leaves out.
        let mut keys: Vec<(Node, Held)> = Vec::new();
        for (index, element) in elements.iter().enumerate() {
            // A hole (`[, b]`) reads nothing of an array, and takes its
            // step of an iterator.
            let Some(element) = element else {
                if let Some(Indexed::Stepped(stepped)) = &array {
                    // (At the hole's own node: each step's call is kept by
                    // its span.)
                    let hole = pattern.elements(ast).iter().nth(index).unwrap_or(pattern);
                    self.take_step(hole, stepped, false, into)?;
                }
                continue;
            };
            let refusals = self.refusal_mark();
            let bound = match &array {
                None if element.rest => self.bind_object_rest(element, held, &keys, into),
                None => self.bind_property(element, held, &mut keys, into),
                Some(Indexed::Whole(indexed)) if element.rest => {
                    self.bind_array_rest(element, indexed, index, into)
                }
                Some(Indexed::Whole(indexed)) => {
                    self.bind_array_element(element, indexed, index, into)
                }
                Some(Indexed::Stepped(stepped)) => {
                    self.bind_stepped_element(element, stepped, index, into)
                }
            };
            match bound {
                Ok(()) => {}
                Err(stop @ (Stop::Refused | Stop::Covered)) => {
                    // A read of one of its names is its error; what an
                    // error covers is searched for what the walk refuses
                    // for its syntax (its default, its nested pattern),
                    // as a covered statement is.
                    // (One of a name whose own type the fixed program refuses
                    // is refused so, I-543.)
                    // (A method's read, whatever an error makes of the class,
                    // `{ m } = t` of a `T extends C`, I-2307.)
                    if array.is_none()
                        && (matches!(stop, Stop::Covered) || self.refusal_mark() == refusals)
                    {
                        self.refuse_method_reads(pattern, held.checked)?;
                    }
                    if matches!(stop, Stop::Covered) {
                        if !self.typed_out_elements.contains(&element.node)
                            && !self.refuse_mixed_elements(element)?
                        {
                            self.report_unlowered_in_elements(vec![*element])?;
                        }
                    }
                    self.refuse_element_names(element);
                    stopped = true;
                }
                Err(failure) => return Err(failure),
            }
        }
        if stopped {
            return Err(Stop::Refused);
        }
        Ok(())
    }

    /// Notes the names a binding pattern's element `element` declares
    /// refused: a read of one is the element's error. An assignment
    /// pattern's element declares none.
    fn refuse_element_names(&mut self, element: &PatternElement) {
        if element.node.kind(self.ast) == SyntaxKind::BindingElement {
            self.refuse_declarations(element.node);
        }
    }

    /// Whether `held` is a value of the checker's error type, or a
    /// placeholder's (`Type::Error`), in a program with errors.
    fn is_error_value(&self, held: &Held) -> bool {
        self.covering().has_errors()
            && (matches!(held.ty.peel(), Type::Error) || held.checked == self.checker.error_type)
    }

    /// The value `held` as an array pattern `pattern` reads its elements by
    /// their index: itself, where it is an array or a tuple (or a union of
    /// them); any other value TypeScript iterates collected into an array
    /// first, held (`literals`' `collected`), where nothing of the pattern
    /// runs between the iterator's steps ([`between_steps`]: a default, an
    /// assignment's property or element target), which the collection
    /// runs first, and the iterator is the host's; else iterated a step at
    /// a time (`pattern_steps`, INT-061, D-387; an interface's value,
    /// whose iterator may be the script's, [`Self::steps_may_be_authored`],
    /// D-798).
    fn indexed_value(
        &mut self,
        pattern: Node,
        held: &Held,
        into: &mut Declared<'_>,
    ) -> Step<Indexed> {
        let ast = self.ast;
        if is_read_by_element(&held.ty) {
            return Ok(Indexed::Whole(held.clone()));
        }
        // (A string's steps observe nothing a default or a target runs:
        // its code points are taken first as JavaScript takes them; a type
        // parameter's value of a string's bound too.)
        let string = held.ty.is_string_shaped() || self.bound_is_string(pattern, held)?;
        let between = between_steps(ast, pattern).filter(|_| !string);
        // (The steps of an interface's value may be the program's own
        // `next()`, which a collection would run to the end: the pattern
        // takes only its steps, PRF-012. A string's type, or a string
        // bound, is no interface's instance, so a string is collected.)
        if (between.is_some() || self.steps_may_be_authored(held))
            && let Some(stepped) = self.stepped_value(pattern, held, into)?
        {
            return Ok(Indexed::Stepped(stepped));
        }
        // (An interface over an array, `interface J extends Array<number>`: its
        // values are arrays, read by index as one of the base.)
        let base = self.array_base(held.checked);
        if between.is_some() && base != held.checked {
            let ty = self.lower_type_at(base, pattern)?;
            if is_read_by_element(&ty) {
                let value = self.below(pattern, 1, |lowerer| {
                    lowerer.read_pattern_value(pattern, held)
                })?;
                return Ok(Indexed::Whole(self.hold(pattern, value, ty, base, into)?));
            }
        }
        if let Some(between) = between {
            let text = self.type_text(held.checked);
            let construct = match between {
                BetweenSteps::Default => "a default",
                BetweenSteps::Target => "a property or an element as a target",
                BetweenSteps::Key => "a computed key",
            };
            return Err(self.refuse(
                pattern,
                &format!("{construct} in an array pattern of a value of the type `{text}`"),
            ));
        }
        Ok(Indexed::Whole(self.collected_value(pattern, held, into)?))
    }

    /// Whether the iterator of `held` may be the program's own, whose
    /// steps a program observes: `held` (or its bound, a type parameter's
    /// value), or a member of its union, is an instance of an interface
    /// (the global scope's `Iterable`, which a script's class implements,
    /// or one extending it), not of a class of the global scope, whose
    /// iterator is the host's.
    fn steps_may_be_authored(&mut self, held: &Held) -> bool {
        let mut ty = held.checked;
        if self
            .checker
            .ty(ty)
            .flags
            .intersects(TypeFlags::INSTANTIABLE)
        {
            self.checker.begin_query();
            ty = self.checker.get_base_constraint_of_type(ty);
            if ty.is_nil() {
                return false;
            }
        }
        let members = match &self.checker.ty(ty).data {
            TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
            _ => vec![ty],
        };
        members
            .into_iter()
            .any(|member| self.interface_entry_of(member).is_some())
    }

    /// Whether `held` is a type parameter's value whose bound is a
    /// string's type.
    fn bound_is_string(&mut self, at: Node, held: &Held) -> Step<bool> {
        if !self
            .checker
            .ty(held.checked)
            .flags
            .intersects(TypeFlags::TYPE_PARAMETER)
        {
            return Ok(false);
        }
        self.checker.begin_query();
        let bound = self.checker.get_base_constraint_of_type(held.checked);
        if bound.is_nil() {
            return Ok(false);
        }
        Ok(self.lower_type_at(bound, at)?.is_string_shaped())
    }

    /// The elements TypeScript iterates `held` by, collected into an array
    /// (`literals`' `collected`, `Array.from`) and held in `into`, for the
    /// pattern or the rest at `at`.
    fn collected_value(&mut self, at: Node, held: &Held, into: &mut Declared<'_>) -> Step<Held> {
        let span = self.span(at)?;
        let collected = self.below(at, 1, |lowerer| {
            let value = lowerer.below(at, 1, |lowerer| lowerer.read_pattern_value(at, held))?;
            lowerer.collected(at, value, held.checked, IterationUse::DESTRUCTURING, span)
        })?;
        // A defence: TypeScript iterates what an array pattern takes apart
        // (TS2488 otherwise).
        let Some((value, element)) = collected else {
            return Err(self.refuse_kind(at));
        };
        let checked = self.checker.create_array_type(element);
        let ty = self.expression_type(value)?;
        self.hold(at, value, ty, checked, into)
    }

    /// The element `element`, at `index`, of an array pattern iterated a
    /// step at a time (`pattern_steps`): an assignment's property or
    /// element target's receiver and key held first, then its step (or,
    /// of the rest, every step left), then its read of the steps' array,
    /// bound.
    fn bind_stepped_element(
        &mut self,
        element: &PatternElement,
        stepped: &Stepped,
        index: usize,
        into: &mut Declared<'_>,
    ) -> Step<()> {
        let mark = self.held_operands.len();
        let bound = self.bind_stepped_element_held(element, stepped, index, into);
        self.held_operands.truncate(mark);
        bound
    }

    /// [`Self::bind_stepped_element`] with its target's operands held
    /// until its write is lowered.
    fn bind_stepped_element_held(
        &mut self,
        element: &PatternElement,
        stepped: &Stepped,
        index: usize,
        into: &mut Declared<'_>,
    ) -> Step<()> {
        let ast = self.ast;
        let mut element = *element;
        if element.node.kind(ast) != SyntaxKind::BindingElement
            && super::assignments::target_form(ast, element.target) == TargetForm::Member
        {
            let target = super::assignments::written_reference(ast, element.target);
            // (An assignment pattern's statements are locals'.)
            let Declared::Locals { statements, .. } = into else {
                return Err(self.refuse_kind(target));
            };
            self.hold_operands(target, statements)?;
            element.operands_held = true;
        }
        self.take_step(element.node, stepped, element.rest, into)?;
        if element.rest {
            self.bind_array_rest(&element, &stepped.steps, index, into)
        } else {
            self.bind_array_element(&element, &stepped.steps, index, into)
        }
    }

    /// The element `element` of an object pattern: the read of its
    /// property of `held`, bound.
    fn bind_property(
        &mut self,
        element: &PatternElement,
        held: &Held,
        keys: &mut Vec<(Node, Held)>,
        into: &mut Declared<'_>,
    ) -> Step<()> {
        let ast = self.ast;
        let computed = element
            .key
            .filter(|key| key.kind(ast) == SyntaxKind::ComputedPropertyName);
        let name = match computed {
            // A computed key, evaluated first (`pattern_reads`), held for
            // an object rest after it.
            Some(key) => match self.computed_key(element, key, held, into)? {
                ComputedKey::Named(name) => name,
                ComputedKey::Read {
                    read,
                    key: held_key,
                } => {
                    keys.push((key, held_key));
                    return self.bind_read(element, read, held.checked, into);
                }
            },
            // (A method or an accessor in an assignment pattern is the
            // pin's TS1312, which covers it; elsewhere, refused.)
            None => match self.key_text(element) {
                Some(name) => name,
                None => return Err(self.refuse_kind(element.node)),
            },
        };
        let defaulted = element.default.is_some();
        let is_held = computed.is_none() && self.note_held_pattern(element.node)?;
        let (read, reached) =
            self.reach(|lowerer| lowerer.named_read(element.node, held, &name, defaulted))?;
        if is_held {
            self.sink_carried(element.node, reached)?;
        }
        // (A nested pattern's element of a value read off several
        // candidates is typed of TypeScript's type of the value, I-448.)
        let parent = self
            .unreached_held
            .get(&held.name.name)
            .map_or(held.checked, |unreached| unreached.checked);
        self.bind_read(element, read, parent, into)
    }

    /// The read of the property `name` of `held` for the element `at` of
    /// an object pattern, its parts two levels below the current one. A
    /// key that names an array index, of an array or a tuple: its element,
    /// as an array pattern reads it (`{ 0: first } = xs`); a string's too,
    /// by its UTF-16 unit, as `s[0]` reads it. Any other, the property.
    pub(super) fn named_read(
        &mut self,
        at: Node,
        held: &Held,
        name: &str,
        defaulted: bool,
    ) -> Step<Read> {
        let index = crate::element_keys::array_index(name)
            .filter(|_| is_read_by_element(&held.ty) || held.ty.is_string_shaped())
            .and_then(|_| name.parse::<usize>().ok());
        match index {
            Some(index) => self.pattern_element_read(at, held, index, defaulted),
            None => self.property_read(at, held, name, defaulted),
        }
    }

    /// The text of the key of the object pattern's element `element`, as
    /// TypeScript names the property it reads: a binding element's
    /// (`getPropertyNameFromBindingElement`), or an assignment's, from the
    /// literal type of its name (`checkObjectLiteralDestructuringPropertyAssignment`).
    /// `None` for an assignment pattern's member of no key (a method or
    /// an accessor, the pin's TS1312) or of a key that names no property.
    pub(super) fn key_text(&mut self, element: &PatternElement) -> Option<String> {
        if element.node.kind(self.ast) == SyntaxKind::BindingElement {
            return Some(crate::sources::literal_text(
                &self
                    .checker
                    .get_property_name_from_binding_element(element.node),
            ));
        }
        let key = element.key?;
        let key_type = self.checker.get_literal_type_from_property_name(key);
        self.checker
            .is_type_usable_as_property_name(key_type)
            .then(|| {
                crate::sources::literal_text(&self.checker.get_property_name_from_type(key_type))
            })
    }

    /// Whether the checker's type `ty` is an indexed access (`I[K]`) whose base
    /// constraint holds primitives alone: no value of it is an object, though
    /// its own type does not say so (I-3335).
    fn is_access_of_primitives(&mut self, ty: TypeId) -> bool {
        let access = TypeFlags::INDEXED_ACCESS;
        if !self.checker.ty(ty).flags.intersects(access) {
            return false;
        }
        let bound = self.checker.get_base_constraint_of_type(ty);
        if bound.is_nil() {
            return false;
        }
        let values = match &self.checker.ty(bound).data {
            TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
            _ => vec![bound],
        };
        values.into_iter().all(|value| {
            self.checker
                .ty(value)
                .flags
                .intersects(super::dispatch::PRIMITIVE_FLAGS)
        })
    }

    /// The read of the property `name` of the value `held` at `at`, its
    /// receiver two levels below the current one (a statement's value's):
    /// as the plain read of it reads, where the value's values read it
    /// one way (`dispatch`'s one group): by name, as a field, or through
    /// the interface of the global scope that declares it. A read the
    /// value decides is `pattern_reads`' (`decided_read`).
    pub(super) fn property_read(
        &mut self,
        at: Node,
        held: &Held,
        name: &str,
        defaulted: bool,
    ) -> Step<Read> {
        // A name of a `this` in a branch no value reaches whose first
        // candidate has it at another type than TypeScript's (`j: number`
        // and `j: string`, `never`): the checked view of `this` at it
        // (I-471).
        if let Some(read) = self.unreached_checked_read(at, held, name)? {
            return Ok(read);
        }
        // Any other read off the candidate that has it (I-448).
        if let Some(viewed) = self.unreached_pattern_view(at, held, name)? {
            return self.property_read(at, &viewed, name, defaulted);
        }
        self.checker.begin_query();
        let groups = self.member_groups_of(held.checked, name, Use::Read);
        // (The objects' group beside the primitive's holds no value, and its
        // view is none the validator takes.)
        if groups.as_ref().is_some_and(|groups| groups.len() > 1)
            && self.is_access_of_primitives(held.checked)
        {
            return Err(self.refuse_unread(at, held, name));
        }
        let span = self.span(at)?;
        let ident = Ident {
            name: name.to_string(),
            span,
        };
        // A class's member of its instance refined by an object type (a
        // value of `this & { … }`, I-341), by name, as its read by name.
        if let Some(read) = self.refined_class_pattern_read(at, held, &ident)? {
            return Ok(read);
        }
        // The one plain read: a field by name of a value that reads it so
        // (or of a union of objects that each do), or an interface's
        // property; any other is decided by the value (`pattern_reads`).
        let by_name = self.reads_by_name(&held.ty) || matches!(held.ty.peel(), Type::Union(_));
        let plain = match groups.as_deref() {
            Some(
                [
                    group @ super::dispatch::Group {
                        tag: Tag::Object,
                        reading: Reading::Field,
                        ..
                    },
                ],
            ) if by_name => Some((None, group.types.clone())),
            Some(
                [
                    group @ super::dispatch::Group {
                        reading: Reading::Interface(found),
                        ..
                    },
                ],
            ) if matches!(found.kind, MemberKind::Property(_)) => {
                Some((Some(found.owner), group.types.clone()))
            }
            _ => None,
        };
        let Some((reading, types)) = plain else {
            return self.decided_read(at, held, ident, groups, defaulted);
        };
        let checked = self.group_member_checker_type(at, &types, name)?;
        let mut ty = self.lower_type_at(checked, at)?;
        // A key that an index signature reads may name no property, where
        // JavaScript reads `undefined`, which a default replaces: `name in
        // value ? read : undefined`, as an array's element is guarded.
        let by_index = defaulted
            && !ty.holds_undefined()
            && types.iter().any(|ty| {
                let apparent = self.checker.get_apparent_type_exported(*ty);
                self.checker
                    .get_property_of_type_exported(apparent, &crate::sources::port_text(name))
                    .is_nil()
            });
        let levels = if by_index { 3 } else { 2 };
        // A value of a union of classes' instances is viewed as the
        // instance of the class that declares the field, as the field's
        // read by name is (`classes`' `view_class_receiver`): the view a
        // level above the value.
        let view = match reading {
            None => self.pattern_class_view(at, held, name)?,
            Some(_) => None,
        };
        let receiver = match view {
            None => self.below(at, levels, |lowerer| lowerer.read_pattern_value(at, held))?,
            Some(view) => {
                let below = levels.saturating_add(1);
                let value =
                    self.below(at, below, |lowerer| lowerer.read_pattern_value(at, held))?;
                let span = self.span(at)?;
                self.below(at, levels, |lowerer| {
                    lowerer.push_expr(
                        TypedExprKind::Cast {
                            value,
                            target_ty: view.clone(),
                            check: None,
                        },
                        span,
                        view,
                    )
                })?
            }
        };
        let kind = match reading {
            // As the plain read of a field: of a value that reads it by
            // name, or of a union of objects that each do.
            None => {
                self.note_interface_field(&held.ty, &ident);
                self.externals.fields.insert(name.to_string());
                TypedExprKind::FieldAccess {
                    private_name: None,
                    receiver,
                    name: ident,
                }
            }
            Some(owner) => match self.interface_property_of(receiver, owner, ident) {
                Some(kind) => {
                    ty = super::members::declared_where_generic(owner, name, ty);
                    kind
                }
                // A defence: a group's interface is an interface.
                None => return Err(self.refuse_kind(at)),
            },
        };
        if !by_index {
            return Ok(Read { kind, ty, checked });
        }
        let span = self.span(at)?;
        self.guarded_by_in(
            at,
            held,
            &mut |lowerer| {
                lowerer.push_expr(TypedExprKind::String(name.to_string()), span, Type::String)
            },
            kind,
            (ty, checked),
        )
    }

    /// `name in #p ? read : undefined` of the read `read` (of the type `ty`,
    /// the checker's `checked`) of `held` at `at`, its parts two levels
    /// below the current one: JavaScript finds no property where an index
    /// signature reads the key, `undefined`, which a default replaces.
    /// `name` builds the key's name, three levels below; the value is no
    /// primitive (`in` of a primitive throws: the callers refuse one).
    pub(super) fn guarded_by_in(
        &mut self,
        at: Node,
        held: &Held,
        name: &mut dyn FnMut(&mut Self) -> Step<ExprId>,
        read: TypedExprKind,
        (ty, checked): (Type, TypeId),
    ) -> Step<Read> {
        let span = self.span(at)?;
        let (test, read, undefined) = self.below(at, 2, |lowerer| {
            let (key, object) = lowerer.below(at, 1, |lowerer| {
                let key = name(lowerer)?;
                Ok((key, lowerer.read_pattern_value(at, held)?))
            })?;
            let test = lowerer.push_expr(
                TypedExprKind::Binary {
                    op: BinOp::In,
                    lhs: key,
                    rhs: object,
                },
                span,
                Type::Boolean,
            )?;
            let read = lowerer.push_expr(read, span, ty.clone())?;
            let undefined = lowerer.push_expr(TypedExprKind::Undefined, span, Type::Undefined)?;
            Ok((test, read, undefined))
        })?;
        let undefined_type = self.checker.undefined_type;
        let checked = self.checker.get_union_type(&[checked, undefined_type]);
        let guarded = self.lower_type_at(checked, at)?;
        Ok(Read {
            kind: TypedExprKind::Ternary {
                cond: test,
                then_: read,
                else_: undefined,
            },
            ty: guarded,
            checked,
        })
    }

    /// The element `element`, at `index`, of an array pattern: the read of
    /// its element of `held` (an array, a tuple, or a union of them),
    /// bound.
    fn bind_array_element(
        &mut self,
        element: &PatternElement,
        held: &Held,
        index: usize,
        into: &mut Declared<'_>,
    ) -> Step<()> {
        let defaulted = element.default.is_some();
        let read = self.pattern_element_read(element.node, held, index, defaulted)?;
        self.bind_read(element, read, held.checked, into)
    }

    /// The read of the element at `index` of `held` for the element `at`
    /// of an array pattern, its parts two levels below the current one:
    /// TypeScript's type of it (`getIndexedAccessType` of the index, past
    /// the end of a tuple too where the element is `defaulted`); `undefined`
    /// past the end of a tuple; and, of an element with a default, where
    /// the read may find no element (an array's), `index < length ? read :
    /// undefined`, as JavaScript's iterator ends there.
    fn pattern_element_read(
        &mut self,
        at: Node,
        held: &Held,
        index: usize,
        defaulted: bool,
    ) -> Step<Read> {
        let position = u32::try_from(index).map_err(|_| self.refuse_kind(at))?;
        let span = self.span(at)?;
        self.checker.begin_query();
        let index_type = self
            .checker
            .get_number_literal_type(crate::jsnum::Number(f64::from(position)));
        let flags = if defaulted {
            AccessFlags::EXPRESSION_POSITION | AccessFlags::ALLOW_MISSING
        } else {
            AccessFlags::EXPRESSION_POSITION
        };
        let checked = self.checker.get_indexed_access_type_or_undefined(
            held.checked,
            index_type,
            flags,
            Node::NIL,
            None,
        );
        // The pin's error (TS2493) where a tuple has no element there.
        if checked.is_nil() {
            return Err(self.refuse_kind(at));
        }
        let tuple = match held.ty.peel() {
            Type::Tuple(tuple) => Some(tuple.clone()),
            _ => None,
        };
        // Past a tuple's end: nothing to read. (A tuple of a variadic
        // element has no end its type fixes, INT-091.)
        if tuple
            .as_ref()
            .is_some_and(|tuple| tuple.variadic.is_none() && index >= tuple.elements.len())
        {
            let undefined = self.checker.undefined_type;
            return Ok(Read {
                kind: TypedExprKind::Undefined,
                ty: Type::Undefined,
                checked: undefined,
            });
        }
        let ty = self.lower_type_at(checked, at)?;
        // A tuple's element is there, or, optional, of a type with
        // `undefined`, which reads `undefined` where it is not; one at or
        // past a variadic element may be missing, as an array's may.
        let may_miss = defaulted
            && tuple
                .as_ref()
                .is_none_or(|tuple| tuple.is_variadic() && index >= tuple.fixed_prefix_len())
            && !ty.holds_undefined();
        let levels = if may_miss { 3 } else { 2 };
        let (receiver, number) = self.below(at, levels, |lowerer| {
            let receiver = lowerer.read_pattern_value(at, held)?;
            let number = lowerer.push_expr(
                TypedExprKind::Number(f64::from(position)),
                span,
                Type::Number,
            )?;
            Ok((receiver, number))
        })?;
        let access = TypedExprKind::IndexAccess {
            receiver,
            index: number,
        };
        if !may_miss {
            return Ok(Read {
                kind: access,
                ty,
                checked,
            });
        }
        let length = self.property_read_below(at, held, "length")?;
        let (test, access, undefined) = self.below(at, 2, |lowerer| {
            let bound = lowerer.below(at, 1, |lowerer| {
                lowerer.push_expr(
                    TypedExprKind::Number(f64::from(position)),
                    span,
                    Type::Number,
                )
            })?;
            let test = lowerer.push_expr(
                TypedExprKind::Binary {
                    op: BinOp::Lt,
                    lhs: bound,
                    rhs: length,
                },
                span,
                Type::Boolean,
            )?;
            let access = lowerer.push_expr(access, span, ty.clone())?;
            let undefined = lowerer.push_expr(TypedExprKind::Undefined, span, Type::Undefined)?;
            Ok((test, access, undefined))
        })?;
        let undefined_type = self.checker.undefined_type;
        let checked = self.checker.get_union_type(&[checked, undefined_type]);
        let guarded = self.lower_type_at(checked, at)?;
        Ok(Read {
            kind: TypedExprKind::Ternary {
                cond: test,
                then_: access,
                else_: undefined,
            },
            ty: guarded,
            checked,
        })
    }

    /// The read of the property `name` of `held` (an array's `length`),
    /// pushed three levels below the current one: the operand of a test
    /// of a read's choice.
    fn property_read_below(&mut self, at: Node, held: &Held, name: &str) -> Step<ExprId> {
        let span = self.span(at)?;
        self.below(at, 2, |lowerer| {
            let Read { kind, ty, .. } = lowerer.property_read(at, held, name, false)?;
            lowerer.below(at, 1, |lowerer| lowerer.push_expr(kind, span, ty))
        })
    }

    /// The rest element `element` of an array pattern, from `index`: the
    /// elements of `held` from there, a tuple's remaining elements as a
    /// tuple literal, an array's as `slice` gives them.
    fn bind_array_rest(
        &mut self,
        pattern_element: &PatternElement,
        held: &Held,
        index: usize,
        into: &mut Declared<'_>,
    ) -> Step<()> {
        let element = pattern_element.node;
        let span = self.span(element)?;
        let read = match held.ty.peel() {
            // (A tuple's optional element past the value's own length is
            // no element of the rest, which a literal would hold.)
            // (One of a variadic element is read as an array, below, and so is
            // one whose last elements take `void`, which the call that made it
            // may have left out, D-1846.)
            Type::Tuple(tuple)
                if tuple.optional == 0
                    && !tuple.is_variadic()
                    && super::spreads::required_arguments(tuple) == tuple.elements.len() =>
            {
                let remaining: Vec<Type> = tuple.elements.iter().skip(index).cloned().collect();
                let mut elements = Vec::with_capacity(remaining.len());
                for (offset, ty) in remaining.iter().enumerate() {
                    let position = index.saturating_add(offset);
                    let position =
                        u32::try_from(position).map_err(|_| self.refuse_kind(element))?;
                    let read = self.below(element, 2, |lowerer| {
                        let receiver = lowerer.below(element, 1, |lowerer| {
                            lowerer.read_pattern_value(element, held)
                        })?;
                        let number = lowerer.below(element, 1, |lowerer| {
                            lowerer.push_expr(
                                TypedExprKind::Number(f64::from(position)),
                                span,
                                Type::Number,
                            )
                        })?;
                        lowerer.push_expr(
                            TypedExprKind::IndexAccess {
                                receiver,
                                index: number,
                            },
                            span,
                            ty.clone(),
                        )
                    })?;
                    elements.push(read);
                }
                let ty = Type::Tuple(TupleType {
                    variadic: None,
                    elements: remaining.clone(),
                    optional: 0,
                });
                let checked = self.rest_type(pattern_element, held, index)?;
                Read {
                    kind: TypedExprKind::TupleLiteral {
                        elements,
                        element_types: remaining,
                    },
                    ty,
                    checked,
                }
            }
            Type::Array(_) => {
                let checked = self.rest_type(pattern_element, held, index)?;
                self.slice_read(element, held, index, checked)?
            }
            // A tuple with optional elements or last ones of `void` (whose
            // value may hold fewer) or a variadic element, a union of arrays and tuples: the
            // elements from the position
            // as `slice` gives them, an array of the value's elements,
            // which the binding views as TypeScript's rest type (INT-061,
            // D-388).
            Type::Tuple(_) | Type::Union(_) if is_read_by_element(&held.ty) => {
                self.checker.begin_query();
                let undefined = self.checker.undefined_type;
                let iterated = self.checker.get_iterated_type_or_element_type(
                    IterationUse::DESTRUCTURING,
                    held.checked,
                    undefined,
                    Node::NIL,
                    false,
                );
                // A defence: TypeScript iterates what an array pattern
                // takes apart (TS2488 otherwise).
                if iterated.is_nil() {
                    return Err(self.refuse_kind(element));
                }
                let array = self.checker.create_array_type(iterated);
                let sliced = self.slice_read(element, held, index, array)?;
                let rest = self.rest_type(pattern_element, held, index)?;
                self.read_as(element, sliced, rest, into)?
            }
            // Another value read by index (a `Uint8Array`, a match array):
            // its elements collected into an array, as an array pattern of
            // another iterable collects them, and that array's from the
            // position (a rest takes the steps left, after every other
            // element's read).
            _ if is_read_by_element(&held.ty) => {
                let collected = self.collected_value(element, held, into)?;
                let checked = self.rest_type(pattern_element, held, index)?;
                self.slice_read(element, &collected, index, checked)?
            }
            _ => {
                let text = self.type_text(held.checked);
                return Err(self.refuse(
                    element,
                    &format!("a rest element of an array pattern of a value of the type `{text}`"),
                ));
            }
        };
        self.bind_read(pattern_element, read, held.checked, into)
    }

    /// The read `read` (its parts below the current level, unpushed) as
    /// TypeScript's type `checked` of it: itself where that is its type,
    /// else held in `into` and viewed as that type (a `Narrowed`, which
    /// TypeScript's type says it is), its parts below the current level.
    pub(super) fn read_as(
        &mut self,
        at: Node,
        read: Read,
        checked: TypeId,
        into: &mut Declared<'_>,
    ) -> Step<Read> {
        let ty = self.lower_type_at(checked, at)?;
        if ty == read.ty {
            return Ok(Read {
                kind: read.kind,
                ty,
                checked,
            });
        }
        let span = self.span(at)?;
        let pushed = self.below(at, 1, |lowerer| {
            lowerer.push_expr(read.kind, span, read.ty.clone())
        })?;
        let held = Held {
            ty: ty.clone(),
            checked,
            ..self.hold(at, pushed, read.ty, read.checked, into)?
        };
        let (kind, _) = self.below(at, 1, |lowerer| lowerer.viewed_kind(at, &held, ty.clone()))?;
        Ok(Read { kind, ty, checked })
    }

    /// TypeScript's type of the rest element `element`, at `index` of a
    /// pattern of `held`: a binding element's (`getTypeForBindingElement`),
    /// or an assignment's (`assignment_patterns`).
    pub(super) fn rest_type(
        &mut self,
        element: &PatternElement,
        held: &Held,
        index: usize,
    ) -> Step<TypeId> {
        if element.node.kind(self.ast) != SyntaxKind::BindingElement {
            return self.assigned_rest_type(element, held, index);
        }
        self.checker.begin_query();
        let checked = self.checker.get_type_for_binding_element(element.node);
        if checked.is_nil() {
            return Err(self.refuse_kind(element.node));
        }
        Ok(checked)
    }

    /// `held.slice(index)` for the rest element `at`, its parts two levels
    /// below the current one: the prelude's `Array#slice`, called as a
    /// call of it in the source is (its `end` the declaration's default),
    /// of TypeScript's type of the rest, `checked`.
    fn slice_read(&mut self, at: Node, held: &Held, index: usize, checked: TypeId) -> Step<Read> {
        let position = u32::try_from(index).map_err(|_| self.refuse_kind(at))?;
        let span = self.span(at)?;
        let Some(owner) = self.library.prelude_type("Array") else {
            return Err(self.refuse_syntax(
                at,
                "a rest element with no `Array#slice` in the global scope",
            ));
        };
        let submilli_front_end::TypeKind::Interface { methods, .. } = &owner.kind else {
            return Err(self.refuse_kind(at));
        };
        let Some(sig) = methods.get("slice") else {
            return Err(self.refuse_syntax(
                at,
                "a rest element with no `Array#slice` in the global scope",
            ));
        };
        let [start, end] = sig.params.as_slice() else {
            return Err(self.refuse_kind(at));
        };
        let (Some(submilli_front_end::DefaultValue::Number(_)), Some(end_default)) =
            (start.default.as_ref(), end.default.as_ref())
        else {
            return Err(self.refuse_kind(at));
        };
        let end_value = match end_default {
            submilli_front_end::DefaultValue::Number(number)
            | submilli_front_end::DefaultValue::OmittedNumber {
                omitted: number, ..
            } => *number,
            _ => return Err(self.refuse_kind(at)),
        };
        let ty = self.lower_type_at(checked, at)?;
        let (receiver, args) = self.below(at, 2, |lowerer| {
            let receiver = lowerer.read_pattern_value(at, held)?;
            let from = lowerer.push_expr(
                TypedExprKind::Number(f64::from(position)),
                span,
                Type::Number,
            )?;
            let to = lowerer.push_expr(TypedExprKind::Number(end_value), span, Type::Number)?;
            Ok((receiver, vec![from, to]))
        })?;
        let facts = self.parameter_facts(&sig.params);
        let method = super::calls::Method {
            owner,
            key: submilli_front_end::MemberKey::Named("slice"),
            sig,
            overload: None,
            at,
        };
        let kind = self.method_call(
            at,
            &method,
            None,
            receiver,
            args,
            &facts,
            (Vec::new(), ty.clone()),
        )?;
        Ok(Read { kind, ty, checked })
    }

    /// Binds the element `element` of a pattern of the value of the
    /// checker's type `parent` to its read `read` (its parts below the
    /// current level, unpushed): its default where it has one, then its
    /// name, of the checker's type of its symbol, or its nested pattern, of
    /// TypeScript's type of the element, held and taken apart.
    pub(super) fn bind_read(
        &mut self,
        pattern_element: &PatternElement,
        read: Read,
        parent: TypeId,
        into: &mut Declared<'_>,
    ) -> Step<()> {
        let ast = self.ast;
        // An assignment pattern's element writes what it reads.
        if pattern_element.node.kind(ast) != SyntaxKind::BindingElement {
            return self.write_read(pattern_element, read, into);
        }
        let element = pattern_element.node;
        let name = element.name(ast);
        let leaf = name.kind(ast) == SyntaxKind::Identifier;
        let symbol = leaf.then(|| self.checker.get_symbol_of_declaration(element));
        self.checker.begin_query();
        // A nested pattern's of the held value's type, the pattern's
        // parent's: TypeScript's `getTypeForBindingElement` with the parent
        // type it would compute again up the whole pattern (a rest's is
        // of a parent computed otherwise, `CheckMode.RestBindingElement`).
        let target_checked = match symbol {
            Some(symbol) => self.checker.get_type_of_symbol(symbol),
            None if element.dot_dot_dot_token(ast).is_some() => {
                self.checker.get_type_for_binding_element(element)
            }
            None => {
                let of_parent = self
                    .checker
                    .get_binding_element_type_from_parent_type(element, parent, false);
                // (Of a property the held value's type has none of, which
                // TypeScript asked of the object literal, the type its read
                // is at, its default's: `unknown_property_read`.)
                if of_parent.is_some()
                    && self.checker.ty(of_parent).flags.intersects(TypeFlags::ANY)
                {
                    self.checker.get_non_undefined_type(read.checked)
                } else {
                    of_parent
                }
            }
        };
        if target_checked.is_nil() {
            return Err(self.refuse_kind(element));
        }
        let target = self.lower_type_at(target_checked, element)?;
        let value = match present(element.initializer(ast)) {
            Some(default) => self.defaulted(
                element,
                read,
                default,
                (&target, target_checked),
                None,
                into,
            )?,
            None => self.viewed(element, read, (&target, target_checked), into)?,
        };
        let span = self.span(element)?;
        match symbol {
            Some(symbol) => {
                let ident = self.ident(name)?;
                self.declare_bound(into, ident, Some((symbol, name)), target, value, span)?;
                Ok(())
            }
            None => {
                let held = self.hold(element, value, target, target_checked, into)?;
                self.enter(name)?;
                let destructured = self.destructure(name, &held, into);
                self.leave();
                destructured
            }
        }
    }

    /// The value of `read` as the binding of the type `target` takes it,
    /// pushed at the value's level (a level below the current one): the
    /// read where it is of the binding's type or a value of it; else held
    /// and viewed as the binding's type (`Narrowed`, which TypeScript's
    /// type of it says it is).
    pub(super) fn viewed(
        &mut self,
        at: Node,
        read: Read,
        (target, target_checked): (&Type, TypeId),
        into: &mut Declared<'_>,
    ) -> Step<ExprId> {
        let span = self.span(at)?;
        if read.ty == *target
            || self.is_value_of(at, (&read.ty, read.checked), (target, target_checked))?
        {
            return self.below(at, 1, |lowerer| lowerer.push_expr(read.kind, span, read.ty));
        }
        let pushed = self.below(at, 1, |lowerer| {
            lowerer.push_expr(read.kind, span, read.ty.clone())
        })?;
        let held = self.hold(at, pushed, read.ty, read.checked, into)?;
        self.below(at, 1, |lowerer| {
            lowerer.read_viewed(at, &held, target.clone())
        })
    }

    /// Whether a read of the type `ty` (the checker's `checked`) is a value
    /// of the binding's type `target` (the checker's relation), written
    /// there as it is; a value that may hold a generic function, of another
    /// type than the binding's, is refused: the write converts none (D-339).
    pub(super) fn is_value_of(
        &mut self,
        at: Node,
        (ty, checked): (&Type, TypeId),
        (target, target_checked): (&Type, TypeId),
    ) -> Step<bool> {
        self.checker.begin_query();
        if !self.checker.is_type_assignable_to(checked, target_checked) {
            return Ok(false);
        }
        self.refuse_generic_flow(at, (ty, checked), (target, target_checked))?;
        Ok(true)
    }

    /// Refuses a read of the type `ty` (the checker's `checked`) written to
    /// a pattern's name or target of the type `target` (the checker's
    /// `target_checked`) where the two differ and the read may hold a
    /// generic function: a defence (D-339's fail-safe), as the write
    /// converts none (a name's type is its element's read, or that read
    /// narrowed, a view).
    pub(super) fn refuse_generic_flow(
        &mut self,
        at: Node,
        (ty, checked): (&Type, TypeId),
        (target, target_checked): (&Type, TypeId),
    ) -> Step<()> {
        // (A value of a generic type whose every instance is a primitive,
        // `T["w"]` of a `T extends { w: number }` through a utility type,
        // I-429, holds no function.)
        if *ty != *target
            && self.value_may_hold_generic(ty, checked)
            && !self.is_primitive_bounded(checked)
            // (One type the tree writes twice: a mapped type written out at
            // each place, whose keys it names apart.)
            && !self.checker.is_type_identical_to(checked, target_checked)
        {
            let text = self.type_text(checked);
            // A binding pattern's element binds a name; an assignment
            // pattern's writes a target (a name, a property, an element).
            let slot = if at.kind(self.ast) == SyntaxKind::BindingElement {
                "name"
            } else {
                "target"
            };
            return Err(self.refuse(
                at,
                &format!("a value of the type `{text}`, which may hold a generic function, flowing into a pattern's {slot}"),
            ));
        }
        Ok(())
    }

    /// `#pattern_n === undefined ? default : #pattern_n` of the element
    /// `at` whose read `read` is held in `#pattern_n` (declared in `into`),
    /// pushed at the value's level: the default where the read is
    /// `undefined`, else the read viewed as TypeScript's type of it less
    /// `undefined` (`present`, where TypeScript gives it: an assignment's
    /// flow type of the element; or the binding's, where that is no type
    /// of it). The choice is of the binding's type `target`.
    pub(super) fn defaulted(
        &mut self,
        at: Node,
        read: Read,
        default: Node,
        (target, target_checked): (&Type, TypeId),
        present: Option<TypeId>,
        into: &mut Declared<'_>,
    ) -> Step<ExprId> {
        let span = self.span(at)?;
        // Past a tuple's end there is nothing to read: the default.
        if matches!(read.kind, TypedExprKind::Undefined) {
            let rejected = self.is_rejected_value(at, default)?;
            let (value, _) = if rejected {
                self.rejected_placeholder(default)?
            } else {
                self.lower_expression(default)?
            };
            return Ok(value);
        }
        let pushed = self.below(at, 1, |lowerer| {
            lowerer.push_expr(read.kind, span, read.ty.clone())
        })?;
        let held = self.hold(at, pushed, read.ty.clone(), read.checked, into)?;
        self.checker.begin_query();
        let present_checked =
            present.unwrap_or_else(|| self.checker.get_non_undefined_type(read.checked));
        let present_checked = if self
            .checker
            .is_type_assignable_to(present_checked, target_checked)
        {
            present_checked
        } else {
            target_checked
        };
        let present_ty = self.lower_type_at(present_checked, at)?;
        // The read flows into the binding where it is present: a value that
        // may hold a generic function, of another type, is refused, as a
        // read with no default is (D-339's fail-safe, I-293).
        self.refuse_generic_flow(at, (&present_ty, present_checked), (target, target_checked))?;
        let rejected = self.is_rejected_value(at, default)?;
        self.below(at, 1, |lowerer| {
            let cond = lowerer.below(at, 1, |lowerer| {
                let (read, undefined) = lowerer.below(at, 1, |lowerer| {
                    let read = lowerer.read_pattern_value(at, &held)?;
                    let undefined =
                        lowerer.push_expr(TypedExprKind::Undefined, span, Type::Undefined)?;
                    Ok((read, undefined))
                })?;
                lowerer.push_expr(
                    TypedExprKind::Binary {
                        op: BinOp::Eq,
                        lhs: read,
                        rhs: undefined,
                    },
                    span,
                    Type::Boolean,
                )
            })?;
            let (then_, _) = if rejected {
                lowerer.rejected_placeholder(default)?
            } else {
                lowerer.lower_expression(default)?
            };
            let else_ = lowerer.below(at, 1, |lowerer| {
                if present_ty == held.ty {
                    lowerer.read_pattern_value(at, &held)
                } else {
                    lowerer.read_viewed(at, &held, present_ty.clone())
                }
            })?;
            lowerer.push_expr(
                TypedExprKind::Ternary { cond, then_, else_ },
                span,
                target.clone(),
            )
        })
    }

    /// Holds `value` (pushed a level below the current one), of the type
    /// `ty` and the checker's `checked`, in a temporary of its own,
    /// declared in `into` at `at`.
    pub(super) fn hold(
        &mut self,
        at: Node,
        value: ExprId,
        ty: Type,
        checked: TypeId,
        into: &mut Declared<'_>,
    ) -> Step<Held> {
        let span = self.span(at)?;
        let name = self.temporary(PATTERN_TEMPORARY, span);
        let global = self.declare_bound(into, name.clone(), None, ty.clone(), value, span)?;
        Ok(Held {
            name,
            slot: ty.clone(),
            ty,
            checked,
            global,
            scope: self.current_scope(),
        })
    }

    /// Declares `name` of the type `ty`, holding `value`, in `into`: a
    /// name of the source (`symbol`, at its node), bound from here on, or
    /// a temporary (a `const`). Gives the global it is at the top level.
    pub(super) fn declare_bound(
        &mut self,
        into: &mut Declared<'_>,
        name: Ident,
        symbol: Option<(SymbolId, Node)>,
        ty: Type,
        value: ExprId,
        span: Span,
    ) -> Step<Option<MangledName>> {
        match into {
            // A name a case block of the shared form declares: the write
            // of its slot, declared around the `switch`, then its flag
            // (`guarded`).
            Declared::Locals { statements, .. }
                if let Some((symbol, node)) = symbol
                    && self.is_hoisted(symbol) =>
            {
                let slot = match self.binding(symbol) {
                    Some(super::script::Binding::Local(slot, _)) => Type::clone(slot),
                    // A defence: a hoisted name is bound where its
                    // `switch` starts.
                    _ => return Err(self.refuse_kind(node)),
                };
                statements.push(self.push_stmt(
                    TypedStmtKind::AssignLocal {
                        ident: name,
                        target_ty: slot,
                        value,
                        boxed: false,
                        narrowed_shadow_ty: None,
                    },
                    span,
                )?);
                statements.extend(self.set_ready(symbol, node)?);
                Ok(None)
            }
            Declared::Locals { kind, statements } => {
                let kind = if symbol.is_some() {
                    *kind
                } else {
                    GlobalKind::Const
                };
                let doc = match symbol {
                    Some((_, node)) => self.binding_doc(node.parent(self.ast))?,
                    None => None,
                };
                let statement = match kind {
                    GlobalKind::Let => TypedStmtKind::Let {
                        name,
                        ty: ty.clone(),
                        value,
                        boxed: false,
                        doc,
                    },
                    GlobalKind::Const => TypedStmtKind::Const {
                        name,
                        ty: ty.clone(),
                        value,
                        doc,
                    },
                };
                statements.push(self.push_stmt(statement, span)?);
                if let Some((symbol, _)) = symbol {
                    self.bind_local(symbol, ty);
                }
                Ok(None)
            }
            Declared::Globals {
                kind,
                globals,
                bound,
            } => {
                let kind = if symbol.is_some() {
                    *kind
                } else {
                    GlobalKind::Const
                };
                let mangled =
                    self.declare_global(kind, (name, symbol), (ty, value), span, globals)?;
                if let Some((symbol, _)) = symbol {
                    bound.push((symbol, mangled.clone()));
                }
                Ok(Some(mangled))
            }
        }
    }

    /// A read of the held value `held`, at the current level: of its slot.
    pub(super) fn read_pattern_value(&mut self, at: Node, held: &Held) -> Step<ExprId> {
        if held.ty != held.slot {
            return self.read_viewed(at, held, held.ty.clone());
        }
        self.read_slot(at, held)
    }

    /// A read of the binding of `held` at its slot's type, at the current
    /// level.
    fn read_slot(&mut self, at: Node, held: &Held) -> Step<ExprId> {
        let span = self.span(at)?;
        let kind = slot_read(held, span);
        self.push_expr(kind, span, held.slot.clone())
    }

    /// The read of `held` viewed as `ty` (a `Narrowed` of its slot's read,
    /// which TypeScript's type of it says it is), at the current level,
    /// its parts a level below.
    fn read_viewed(&mut self, at: Node, held: &Held, ty: Type) -> Step<ExprId> {
        let span = self.span(at)?;
        let (kind, viewed) = self.viewed_kind(at, held, ty)?;
        self.push_expr(kind, span, viewed)
    }

    /// The read of `held` viewed as `ty`, unpushed, its parts a level
    /// below the current one ([`Self::read_viewed`]).
    fn viewed_kind(&mut self, at: Node, held: &Held, ty: Type) -> Step<(TypedExprKind, Type)> {
        let span = self.span(at)?;
        let path = ReferencePath::root(match &held.global {
            Some(mangled) => BindingId::Global(mangled.clone()),
            None => BindingId::Local {
                name: held.name.name.clone(),
                decl_scope: held.scope,
            },
        });
        let name = Ident {
            name: held.name.name.clone(),
            span,
        };
        let read = match &held.global {
            Some(mangled) => TypedExprKind::GlobalRef {
                mangled: mangled.clone(),
                name,
            },
            None => TypedExprKind::LocalRef {
                ident: name,
                boxed: false,
            },
        };
        self.below(at, 1, |lowerer| {
            lowerer.wrap_narrowed(at, read, held.slot.clone(), ty, path)
        })
    }
}

impl Lowerer<'_, '_> {
    /// Whether the checker rejected `value` as what the pattern of
    /// `declaration` takes apart ([`Self::is_rejected_value`]): an error in a
    /// default or a computed key of the pattern (`const [a = nope] = …`)
    /// rejects nothing of the value, which the fixed program lowers.
    fn is_value_rejected_at_pattern(&mut self, declaration: Node, value: Node) -> Step<bool> {
        if !self.is_rejected_value(declaration, value)? {
            return Ok(false);
        }
        let elements = pattern_elements(self.ast, declaration.name(self.ast));
        let operands = self.pattern_operands(elements.into_iter().flatten().collect())?;
        let mut holes = Vec::with_capacity(operands.len().saturating_add(1));
        for operand in operands {
            holes.push(self.span(operand)?);
        }
        holes.push(self.span(value)?);
        holes.sort_unstable_by_key(|hole| (hole.start, hole.end));
        let span = self.span(declaration)?;
        Ok(self.covering().is_within_outside(span, &holes, false))
    }

    /// Reports what in the pattern `pattern`, left out as covered with
    /// nothing of it in the tree, the walk refuses for its syntax (a
    /// computed key), and searches its defaults, in order: a work list
    /// over the patterns it nests. Its names are refused with it, first: a
    /// default's read of one before it is no error of its own (D-1056).
    pub(super) fn report_unlowered_in_pattern(&mut self, pattern: Node) -> Step<()> {
        let elements: Vec<PatternElement> = pattern_elements(self.ast, pattern)
            .into_iter()
            .flatten()
            .collect();
        for element in &elements {
            self.refuse_element_names(element);
        }
        self.report_unlowered_in_elements(elements)
    }

    /// [`Self::report_unlowered_in_pattern`] of the pattern `pattern` of a
    /// value an error covers, which the fixed program lowers and takes apart:
    /// an element of a name whose own type it refuses is refused so
    /// ([`Self::refuse_mixed_elements`], I-543); not where the pin rejects the
    /// value at the pattern, TS2488, which the fixed program keeps.
    pub(super) fn report_in_covered_pattern(&mut self, pattern: Node) -> Step<()> {
        let span = self.span(pattern)?;
        if self.covering().is_at(span) {
            return self.report_unlowered_in_pattern(pattern);
        }
        let elements = pattern_elements(self.ast, pattern);
        for element in elements.iter().flatten() {
            self.refuse_element_names(element);
        }
        for element in elements.into_iter().flatten() {
            if self.typed_out_elements.contains(&element.node)
                || !self.refuse_mixed_elements(&element)?
            {
                self.report_unlowered_in_elements(vec![element])?;
            }
        }
        Ok(())
    }

    /// [`Self::report_in_covered_pattern`] of the binding pattern the
    /// declaration, the parameter or the loop's variable `holder` names, with
    /// the elements that read a method off a class
    /// ([`Self::refuse_method_reads`]).
    pub(super) fn report_in_pattern_of(&mut self, holder: Node) -> Step<()> {
        let pattern = holder.name(self.ast);
        self.checker.begin_query();
        let checked = self
            .checker
            .get_type_for_binding_element_parent(holder, CheckMode::NORMAL);
        if !checked.is_nil() {
            self.refuse_method_reads(pattern, checked)?;
        }
        self.report_in_covered_pattern(pattern)
    }

    /// Refuses each element of the pattern `pattern`, of a value of the
    /// checker's type `checked` refused for a covered or rooted stop alone,
    /// that reads a method off a class's prototype: the fixed program lowers
    /// the value and refuses the element ([`Self::bind_property`]), before
    /// its default, whatever an error covers of it (I-546, I-551). A
    /// field's read lowers there. A work list over the patterns it nests;
    /// an element past a rest or of a default that nests one is of a type
    /// not asked.
    pub(super) fn refuse_method_reads(&mut self, pattern: Node, checked: TypeId) -> Step<()> {
        let ast = self.ast;
        let mut pending = vec![(pattern, checked)];
        while let Some((pattern, checked)) = pending.pop() {
            // (A pattern a declaration's nests is of the type its elements are
            // taken of, its default's among it.)
            let nested = |lowerer: &mut Self, element: &PatternElement| {
                if element.node.kind(ast) != SyntaxKind::BindingElement
                    || !is_any_pattern(ast, element.target)
                {
                    return None;
                }
                lowerer.checker.begin_query();
                let ty = lowerer
                    .checker
                    .get_type_for_binding_element_parent(element.node, CheckMode::NORMAL);
                (!ty.is_nil()).then_some((element.target, ty))
            };
            if !matches!(
                pattern.kind(ast),
                SyntaxKind::ObjectBindingPattern | SyntaxKind::ObjectLiteralExpression
            ) {
                for element in pattern_elements(ast, pattern).into_iter().flatten() {
                    pending.extend(nested(self, &element));
                }
                continue;
            }
            for element in pattern_elements(ast, pattern).into_iter().flatten() {
                if element.rest {
                    break;
                }
                let Some(name) = self.key_text(&element) else {
                    continue;
                };
                let key = crate::sources::port_text(&name);
                let of = self.checker.get_apparent_type(checked);
                let member = self.checker.get_property_of_type_exported(of, &key);
                if member.is_nil() {
                    continue;
                }
                if self.is_prototype_method(member) && self.is_of_class(checked) {
                    let text = self.type_text(checked);
                    let construct = format!(
                        "the method `{name}` of a value of the type `{text}` read as a value"
                    );
                    if let Stop::Failed(failure) = self.refuse_syntax(element.node, &construct) {
                        return Err(Stop::Failed(failure));
                    }
                    self.typed_out_elements.insert(element.node);
                } else if element.node.kind(ast) == SyntaxKind::BindingElement {
                    pending.extend(nested(self, &element));
                } else if element.default.is_none() && is_any_pattern(ast, element.target) {
                    let of_member = self
                        .checker
                        .get_type_of_property_of_type_exported(checked, &key);
                    if !of_member.is_nil() {
                        pending.push((element.target, of_member));
                    }
                }
            }
        }
        Ok(())
    }

    /// Whether a value of the type `ty` is an instance of a class, whose
    /// methods a read finds on its prototype: not one of a type built of a
    /// class's (`Readonly<C>`, `C & { z: number }`), an object of fields.
    fn is_of_class(&mut self, ty: TypeId) -> bool {
        use crate::prelude::{ObjectFlags, TypeData};
        let data = self.checker.ty(ty);
        let class = match &data.data {
            TypeData::TypeReference(reference) => reference.object.target,
            _ => ty,
        };
        data.flags.intersects(TypeFlags::TYPE_PARAMETER)
            || (!class.is_nil()
                && self
                    .checker
                    .ty(class)
                    .object_flags
                    .intersects(ObjectFlags::CLASS))
    }

    /// [`Self::report_unlowered_in_pattern`] of the elements `elements`, in
    /// order, and of the patterns they nest: a work list. An assignment
    /// pattern's target that is a property or an element has its receiver
    /// and key searched, and one of another kind is reported, as the
    /// search of an assignment's target does (`expressions`).
    pub(super) fn report_unlowered_in_elements(
        &mut self,
        elements: Vec<PatternElement>,
    ) -> Step<()> {
        for operand in self.pattern_operands(elements)? {
            self.report_unlowered_under(operand)?;
        }
        Ok(())
    }

    /// [`Self::refuse_mixed_element`] of `element` and, where it is not
    /// refused, of the elements of the pattern it nests: whether `element`
    /// itself was. A work list.
    fn refuse_mixed_elements(&mut self, element: &PatternElement) -> Step<bool> {
        if self.refuse_mixed_element(element)? {
            return Ok(true);
        }
        let ast = self.ast;
        let mut pending = vec![*element];
        while let Some(element) = pending.pop() {
            // (A pattern of a default is of a value that may be the default.)
            if element.default.is_some() || !is_any_pattern(ast, element.target) {
                continue;
            }
            for inner in pattern_elements(ast, element.target).into_iter().flatten() {
                if !self.refuse_mixed_element(&inner)? {
                    pending.push(inner);
                }
            }
        }
        Ok(false)
    }

    /// Whether the binding element `element`, whose read of a
    /// covered value an error covers, was refused for its own
    /// type as the fixed program refuses it: a type of no lowering whose
    /// refusal no error covers, for it holds a part of its own
    /// (`covering`'s `Mixed`: `const [a = s] = [f(1)]`, whose `a` is of
    /// `number | symbol` once fixed, I-543). The fixed program lowers the
    /// value and refuses the element's type before its default.
    fn refuse_mixed_element(&mut self, element: &PatternElement) -> Step<bool> {
        let ast = self.ast;
        if element.node.kind(ast) != SyntaxKind::BindingElement
            || (element.target.kind(ast) != SyntaxKind::Identifier && element.default.is_none())
            || !self.covering().has_errors()
        {
            return Ok(false);
        }
        // (Of a part of its own, not a type the error's `any` makes, which
        // the fixed program may lower.)
        let default = element
            .default
            .map(|default| super::expressions::skip_parentheses(ast, default));
        if !self.is_mixed_node(element.node)? || self.is_of_written_error(element.node)? {
            return Ok(false);
        }
        // (Nor of a default whose own type lowers: a part of its own
        // within it decides nothing of the element's type, the default's
        // type being written or made of it, `a = s as unknown as number`
        // of a `number` once fixed, whose `s` the search refuses.)
        if let Some(default) = default
            && let Some(written) = self
                .checker
                .typed_facts()
                .expression(default)
                .map(|facts| facts.ty)
        {
            match self.lowers(written) {
                Ok(true) => return Ok(false),
                Ok(false) => {}
                Err(limit) => {
                    let span = self.span(element.node)?;
                    return Err(Stop::Failed(limit.into_failure(Some(span))));
                }
            }
        }
        let ty = if element.target.kind(ast) == SyntaxKind::Identifier {
            let symbol = self.checker.get_symbol_of_declaration(element.node);
            if symbol.is_nil() {
                return Ok(false);
            }
            self.checker.get_type_of_symbol(symbol)
        } else {
            // (One that names a pattern has no symbol: the type its elements
            // are taken of.)
            self.checker.begin_query();
            self.checker
                .get_type_for_binding_element_parent(element.node, CheckMode::NORMAL)
        };
        if ty.is_nil() {
            return Ok(false);
        }
        // (The error type, of a value of it, lowers as the contract's `Error`.)
        let of_error = super::covering::holds_error_type(self.checker, ty) == Some(true);
        match self.lowers(ty) {
            Ok(true) if !of_error => return Ok(false),
            Ok(_) => {}
            Err(limit) => {
                let span = self.span(element.node)?;
                return Err(Stop::Failed(limit.into_failure(Some(span))));
            }
        }
        if self.covers_type_refusal(element.node, ty)? {
            return Ok(false);
        }
        let refused = if of_error {
            self.refuse_type_for_itself(element.node, ty)
        } else {
            self.refuse_type(element.node, ty)
        };
        match refused {
            Stop::Failed(failure) => Err(Stop::Failed(failure)),
            Stop::Refused | Stop::Covered => {
                self.typed_out_elements.insert(element.node);
                Ok(true)
            }
        }
    }

    /// The operands the walk lowers as values of the pattern's elements
    /// `elements` and of the patterns they nest, in the order it lowers
    /// them: an assignment pattern's target's receiver and key
    /// ([`Self::target_operands`]), then each default (a nested
    /// pattern's before its own elements), a computed key's expression
    /// first of its element. A work list.
    pub(super) fn pattern_operands(&mut self, elements: Vec<PatternElement>) -> Step<Vec<Node>> {
        let ast = self.ast;
        let mut operands = Vec::new();
        let mut pending: Vec<PatternElement> = elements.into_iter().rev().collect();
        while let Some(element) = pending.pop() {
            // A computed key's expression runs first (`pattern_reads`).
            if let Some(key) = element.key
                && key.kind(ast) == SyntaxKind::ComputedPropertyName
            {
                operands.push(key.expression(ast));
            }
            // (One refused for its own type reaches no default, I-543.)
            if self.typed_out_elements.contains(&element.node) {
                continue;
            }
            let target = element.target;
            if is_any_pattern(ast, target) {
                operands.extend(element.default);
                pending.extend(pattern_elements(ast, target).into_iter().flatten().rev());
                continue;
            }
            if element.node.kind(ast) != SyntaxKind::BindingElement {
                operands.extend(self.target_operands(target)?);
            }
            operands.extend(element.default);
        }
        Ok(operands)
    }

    /// The operands of the assignment target `target` (a name, a property
    /// or an element, in parentheses or not) that its write lowers as
    /// values: a property's or an element's receiver and key
    /// (`member_writes`); none of a name. A target of another kind, the
    /// pin's error, is reported.
    pub(super) fn target_operands(&mut self, target: Node) -> Step<Vec<Node>> {
        let ast = self.ast;
        match super::assignments::target_form(ast, target) {
            TargetForm::Name => Ok(Vec::new()),
            TargetForm::Member => {
                let target = super::assignments::written_reference(ast, target);
                // (A static's class is named, with no value: `classes`.)
                let mut operands = Vec::with_capacity(2);
                if !self.names_class(target.expression(ast)) {
                    operands.push(target.expression(ast));
                }
                if target.kind(ast) == SyntaxKind::ElementAccessExpression {
                    operands.push(target.argument_expression(ast));
                }
                Ok(operands)
            }
            TargetForm::Pattern | TargetForm::Other => {
                self.report_unlowered_target(target)?;
                Ok(Vec::new())
            }
        }
    }
}

/// An element of a pattern, by its syntax: a binding pattern's
/// `BindingElement` (INT-057), or an assignment pattern's property or
/// element (INT-059): the key it reads, what it binds or writes, its
/// default, and whether it is a rest.
#[derive(Clone, Copy)]
pub(super) struct PatternElement {
    /// The element: a `BindingElement`; an object literal's
    /// `PropertyAssignment`, `ShorthandPropertyAssignment` or
    /// `SpreadAssignment` (or a member TypeScript rejects there); an
    /// array literal's element (its target, its target `=` its default,
    /// or its `SpreadElement`).
    pub(super) node: Node,
    /// The key of an object pattern's element that is no rest.
    pub(super) key: Option<Node>,
    /// What it binds (a name, a nested pattern) or writes (a name, a
    /// property, an element, a nested pattern; any other expression
    /// TypeScript rejects there).
    pub(super) target: Node,
    pub(super) default: Option<Node>,
    pub(super) rest: bool,
    /// Whether its target's receiver and key are held already: before
    /// the iterator's step it takes (`pattern_steps`), which JavaScript
    /// takes after them.
    pub(super) operands_held: bool,
}

/// The elements of the pattern `pattern` (a binding pattern, or an object
/// or an array literal that is an assignment's target), in order, `None`
/// for a hole (a binding element of no name, an omitted expression).
pub(super) fn pattern_elements(ast: &Ast, pattern: Node) -> Vec<Option<PatternElement>> {
    match pattern.kind(ast) {
        SyntaxKind::ObjectBindingPattern | SyntaxKind::ArrayBindingPattern => {
            let object = pattern.kind(ast) == SyntaxKind::ObjectBindingPattern;
            pattern
                .elements(ast)
                .iter()
                .map(|element| {
                    let name = element.name(ast);
                    if element.kind(ast) != SyntaxKind::BindingElement || name.is_nil() {
                        return None;
                    }
                    let rest = element.dot_dot_dot_token(ast).is_some();
                    Some(PatternElement {
                        node: element,
                        key: (object && !rest).then(|| element.property_name_or_name(ast)),
                        target: name,
                        default: present(element.initializer(ast)),
                        rest,
                        operands_held: false,
                    })
                })
                .collect()
        }
        SyntaxKind::ObjectLiteralExpression => pattern
            .properties(ast)
            .iter()
            .map(|property| Some(assigned_property(ast, property)))
            .collect(),
        SyntaxKind::ArrayLiteralExpression => pattern
            .elements(ast)
            .iter()
            .map(|element| match element.kind(ast) {
                SyntaxKind::OmittedExpression => None,
                SyntaxKind::SpreadElement => Some(PatternElement {
                    node: element,
                    key: None,
                    target: element.expression(ast),
                    default: None,
                    rest: true,
                    operands_held: false,
                }),
                _ => {
                    let (target, default) = target_and_default(ast, element);
                    Some(PatternElement {
                        node: element,
                        key: None,
                        target,
                        default,
                        rest: false,
                        operands_held: false,
                    })
                }
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// The element of an object assignment pattern that its property
/// `property` is.
fn assigned_property(ast: &Ast, property: Node) -> PatternElement {
    match property.kind(ast) {
        SyntaxKind::PropertyAssignment => {
            let (target, default) = target_and_default(ast, property.initializer(ast));
            PatternElement {
                node: property,
                key: Some(property.name(ast)),
                target,
                default,
                rest: false,
                operands_held: false,
            }
        }
        SyntaxKind::ShorthandPropertyAssignment => PatternElement {
            node: property,
            key: Some(property.name(ast)),
            target: property.name(ast),
            default: present(property.object_assignment_initializer(ast)),
            rest: false,
            operands_held: false,
        },
        SyntaxKind::SpreadAssignment => PatternElement {
            node: property,
            key: None,
            target: property.expression(ast),
            default: None,
            rest: true,
            operands_held: false,
        },
        // A method or an accessor, which TypeScript rejects in a pattern
        // (TS1312): a target of no kind the lowering writes.
        _ => PatternElement {
            node: property,
            key: None,
            target: property,
            default: None,
            rest: false,
            operands_held: false,
        },
    }
}

/// The target and the default of an assignment pattern's element whose
/// value is `value`: `target = default`, or the target alone.
fn target_and_default(ast: &Ast, value: Node) -> (Node, Option<Node>) {
    if value.kind(ast) == SyntaxKind::BinaryExpression
        && value.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
    {
        return (value.left(ast), Some(value.right(ast)));
    }
    (value, None)
}

/// Whether `node` is an assignment's target that is a pattern: an object
/// or an array literal (not in parentheses, which TypeScript rejects).
pub(super) fn is_assignment_pattern(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::ObjectLiteralExpression | SyntaxKind::ArrayLiteralExpression
    )
}

/// Whether `node` is a binding pattern or an assignment pattern.
fn is_any_pattern(ast: &Ast, node: Node) -> bool {
    is_pattern(ast, node) || is_assignment_pattern(ast, node)
}

/// An array pattern's value as its elements read it.
enum Indexed {
    /// Read by index: an array, a tuple, or the array of the value's
    /// elements collected first.
    Whole(Held),
    /// Iterated a step at a time (`pattern_steps`).
    Stepped(Stepped),
}

/// What of an array pattern runs between an iterator's steps, which a
/// collection of the value runs first.
enum BetweenSteps {
    /// A default.
    Default,
    /// An assignment pattern's target that is a property or an element,
    /// whose receiver and key run before its step.
    Target,
    /// A computed key of a nested pattern's element, whose expression runs
    /// before the element's read.
    Key,
}

/// What of the array pattern `pattern` JavaScript runs between the
/// iterator's steps, if anything: of an element that takes a step, a
/// default, a computed key's expression or a property or an element as
/// its target, at any depth of its
/// own nested patterns (each runs before the next step); of the rest, its
/// own property or element target, whose reference runs before the steps
/// left (a rest's pattern takes them all first, so what is in it runs
/// after them). A work list.
fn between_steps(ast: &Ast, pattern: Node) -> Option<BetweenSteps> {
    let elements: Vec<PatternElement> = pattern_elements(ast, pattern)
        .into_iter()
        .flatten()
        .collect();
    let is_member = |element: &PatternElement| {
        element.node.kind(ast) != SyntaxKind::BindingElement
            && super::assignments::target_form(ast, element.target) == TargetForm::Member
    };
    if elements
        .iter()
        .any(|element| element.rest && is_member(element))
    {
        return Some(BetweenSteps::Target);
    }
    let mut pending: Vec<PatternElement> = elements
        .into_iter()
        .filter(|element| !element.rest)
        .collect();
    while let Some(element) = pending.pop() {
        if element.default.is_some() {
            return Some(BetweenSteps::Default);
        }
        // (A key written as a literal runs nothing.)
        if let Some(key) = element.key
            && key.kind(ast) == SyntaxKind::ComputedPropertyName
            && !crate::element_keys::is_literal_key(ast, key.expression(ast))
        {
            return Some(BetweenSteps::Key);
        }
        if is_member(&element) {
            return Some(BetweenSteps::Target);
        }
        if is_any_pattern(ast, element.target) {
            pending.extend(pattern_elements(ast, element.target).into_iter().flatten());
        }
    }
    None
}

/// Whether a value of `ty` is read by its index as an array pattern reads
/// it: an array, a tuple or a union of them (a string is iterated by its
/// code points, which an index does not read).
pub(super) fn is_read_by_element(ty: &Type) -> bool {
    matches!(
        super::elements::indexing(ty),
        Some(super::elements::Indexing::ByElement)
    ) && !ty.is_string_shaped()
}

/// Whether the name `name` of a declaration is a binding pattern.
pub(super) fn is_pattern(ast: &Ast, name: Node) -> bool {
    matches!(
        name.kind(ast),
        SyntaxKind::ObjectBindingPattern | SyntaxKind::ArrayBindingPattern
    )
}

/// The declarations of the names the declaration list `list` declares,
/// in source order: each declarator of a name, and each element of a
/// name of each pattern, as deep as the patterns nest (a work list).
pub(super) fn named_declarations(ast: &Ast, list: Node) -> Vec<Node> {
    named_in(
        ast,
        list.declarations(ast).nodes(ast).iter().rev().collect(),
    )
}

/// The declarations of the names the pattern `pattern` declares, in
/// source order ([`named_declarations`]).
pub(super) fn pattern_names(ast: &Ast, pattern: Node) -> Vec<Node> {
    named_in(ast, pattern.elements(ast).iter().rev().collect())
}

/// The declarations of names among `pending` (in reverse source order) and
/// the patterns they nest.
fn named_in(ast: &Ast, mut pending: Vec<Node>) -> Vec<Node> {
    let mut named = Vec::new();
    while let Some(declaration) = pending.pop() {
        let name = declaration.name(ast);
        if name.is_nil() {
            continue;
        }
        if is_pattern(ast, name) {
            pending.extend(name.elements(ast).iter().rev());
        } else {
            named.push(declaration);
        }
    }
    named
}

/// The declaration of the first name the declarator `declarator`
/// declares, in source order ([`named_declarations`]): itself, of a
/// name, or the first element of a name of its pattern, as deep as the
/// patterns nest (a work list); none of a pattern of no name.
pub(super) fn first_named(ast: &Ast, declarator: Node) -> Option<Node> {
    let mut pending = vec![declarator];
    while let Some(declaration) = pending.pop() {
        let name = declaration.name(ast);
        if name.is_nil() {
            continue;
        }
        if is_pattern(ast, name) {
            pending.extend(name.elements(ast).iter().rev());
        } else {
            return Some(declaration);
        }
    }
    None
}

/// Whether `name` is a pattern's temporary (`#pattern_<n>`).
pub(super) fn is_pattern_temporary(name: &str) -> bool {
    name.strip_prefix('#')
        .and_then(|rest| rest.strip_prefix(PATTERN_TEMPORARY))
        .is_some_and(|rest| rest.starts_with('_'))
}

/// The read of the binding of `held` at `span`, unpushed: its global's,
/// or its local's.
pub(super) fn slot_read(held: &Held, span: Span) -> TypedExprKind {
    let name = Ident {
        name: held.name.name.clone(),
        span,
    };
    match &held.global {
        Some(mangled) => TypedExprKind::GlobalRef {
            mangled: mangled.clone(),
            name,
        },
        None => TypedExprKind::LocalRef {
            ident: name,
            boxed: false,
        },
    }
}
