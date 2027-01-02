//! The member and container variance hooks of the strict check (PRF-020,
//! D-933): rows `array-invariance` (O-20), `writable-member-invariance`
//! (O-21), `readonly-member-view` (O-22), `index-variance` (O-47) and
//! `optional-member-width` (O-33), as hooks of PRF-004's strict
//! assignability (D-906).
//!
//! TypeScript relates a writable place covariantly: a value held at a
//! wider type than its own is written through that type with what its own
//! type excludes (`const wide: (string | number)[] = strs; wide.push(5);`).
//! So, where the pin relates a source to a target and the target's place
//! is writable, the strict assignability also relates the target's type
//! back to the source's ([`Checker::relate_back`]): the element types of a
//! mutable array, tuple or prelude container (`Map`, `Set`), the types of
//! a writable property, of a mutable index signature and of the members
//! it takes; a readonly source member does not relate to a writable one;
//! and a source must declare each optional member of the target, as the
//! pin's subtype relation requires (`requireOptionalProperties`), since a
//! member its type leaves out may hold a value of any type.
//!
//! A literal is held only where it is written (D-933): a fresh object
//! literal's type, an array literal's, a call's packed rest arguments,
//! relate as the pin's, since no other place holds their value; except
//! where the site's value passes through an assignment's value
//! (`const b: number[] = (a = [])`, I-766), which another place holds:
//! the value of an assignment the site's value is relates as the
//! assignment's target type, and any other the run relates holds no
//! literal's exemption (an aliased run, whose relations are held by keys
//! of their own, [`Checker::oriented_key`]).
//!
//! A relation a hook relates back resolves no members the pin's relation
//! has not (I-788, D-933): where it reaches an object type whose members
//! are unresolved, outside a deferred site's check, the run is undecided
//! and its site checked again as the source file's check ends, as O-26's
//! emptiness is.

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

use super::empty_arrays::{EmptyArrays, defaults_of_its_pattern};
use super::iterable_members::{ITERABLE, ITERATOR_METHOD};
use super::pattern_values::is_in_a_pattern;
use super::relations::{FiredArgs, Undecided};
use super::written_values::reads_a_literal;
use crate::prelude::*;

/// Row `array-invariance` (O-20).
pub(super) const ARRAY_INVARIANCE: &str = "array-invariance";
/// Row `writable-member-invariance` (O-21).
const WRITABLE_MEMBER_INVARIANCE: &str = "writable-member-invariance";
/// Row `readonly-member-view` (O-22).
pub(super) const READONLY_MEMBER_VIEW: &str = "readonly-member-view";

/// The row of a property with a setter alone at a readable one (O-120).
const SETTER_ONLY_READ: &str = "setter-only-read";
/// Row `index-variance` (O-47).
pub(super) const INDEX_VARIANCE: &str = "index-variance";
/// Row `optional-member-width` (O-33).
const OPTIONAL_MEMBER_WIDTH: &str = "optional-member-width";

/// The prelude's mutable generic containers besides arrays, by the names
/// of their global classes (O-20): the readonly views (`ReadonlyMap`,
/// `ReadonlySet`, `ReadonlyArray`) keep the pin's variances.
const CONTAINERS: [&str; 4] = ["Map", "Set", "WeakMap", "WeakSet"];

/// The prelude's array, by the name of its global type.
pub(super) const ARRAY: &str = "Array";

/// How many base types [`Checker::prelude_container_base`] follows from a
/// class or an interface to the prelude container it extends; past them it
/// relates structurally.
const MAX_BASE_CHAIN: usize = 64;

/// The flags of a class's instance member that may override a prelude
/// container's (I-805): a property, a method or an accessor.
const MEMBER_FLAGS: SymbolFlags = SymbolFlags::PROPERTY
    .union(SymbolFlags::METHOD)
    .union(SymbolFlags::ACCESSOR);

/// How far up its spine a node's values are told from the others there
/// ([`Checker::is_told_within`]).
#[derive(Clone, Copy, Debug)]
pub(super) enum ToldWithin {
    /// Within this node, at least.
    Node(Node),
    /// Not within this one, the nearest that may give a literal's type to
    /// another value.
    Not(Node),
}

/// The flags of an object literal's type that the pin has not widened: its
/// fresh type, or its regular type.
pub(super) const UNWIDENED_LITERAL: ObjectFlags =
    ObjectFlags::OBJECT_LITERAL.union(ObjectFlags::CONTAINS_OBJECT_OR_ARRAY_LITERAL);

/// How a site's value is held besides at the site (D-933, I-766).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ValueHold {
    /// Only at the site: a literal there relates as its own.
    Here,
    /// It is an assignment's value, also held at the assignment's target,
    /// of this type: the site relates that type.
    Assigned(TypeId),
    /// An assignment's value is part of it (a branch, an operand), or a
    /// read of a variable of the pin's automatic type: no literal the run
    /// relates is held at the site alone.
    Aliased,
    /// An assignment's value is a part below a literal it is written in
    /// (an element, a property's value; `[(a = [])]`, I-809): the
    /// enclosing literals are held at the site alone, those below the
    /// assignment at its target too.
    Below,
}

/// What a value's spine holds besides at its site
/// ([`Checker::spine_holds_elsewhere`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SpineHold {
    /// Nothing.
    Here,
    /// An assignment's value written as a part of a literal there (an
    /// element, a property's value).
    Assignment,
    /// An assignment's value elsewhere on the spine (a branch, an
    /// operand), or a read of a variable of the pin's automatic type.
    Automatic,
}

/// What of a source an index signature takes is readonly (O-22): a
/// property, or the source's own index signature.
#[derive(Clone, Copy, Debug)]
pub(crate) enum ReadonlyHeld {
    Property(SymbolId),
    IndexSignature,
}

/// Whether the member and container hooks run in the relation of a
/// member's types ([`Checker::enter_member_hooks`], D-933).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MemberHooks {
    held: HeldMember,
    /// What the member's relation replaced of `StrictCheck::known_function`,
    /// to give back.
    known: Option<TypeId>,
}

/// How a member is held where its types are related.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HeldMember {
    Run,
    /// A method of an array literal held at its site alone.
    Method,
    /// A member a class redeclares over a base class's (O-163).
    CheckedRedeclaration,
    /// A function expression written as a property of an object literal
    /// held at its site alone, held there as the literal is (I-799): the
    /// type held before, to give back.
    Function(Option<TypeId>),
}

/// How [`Checker::enter_assigned_hold`] holds an object literal written
/// as an assignment's value below a literal (I-809).
#[derive(Clone, Copy, Debug)]
pub(crate) enum AssignedHold {
    /// As any type of the run.
    None,
    /// At one type, the assignment target's and the slot's: the type held
    /// before, to give back.
    OneType(SavedHeld),
    /// At the slot's and at the assignment target's, this type.
    Views(TypeId),
}

/// What a site's run of the strict check held before
/// [`Checker::enter_value_hold`] set it, to give back to
/// [`Checker::leave_value_hold`].
#[derive(Clone, Copy, Debug)]
pub(super) struct SavedHold {
    aliased: bool,
    flowing: bool,
    below: bool,
}

/// What a site's spine holds ([`Checker::site_spine`]): each value with
/// its spine's top, where the empty array literals are written, and whether a
/// function written there has a return type the pin has not resolved.
struct SiteSpine {
    written: Vec<(Node, Node)>,
    empty_arrays: EmptyArrays,
    unresolved_function: bool,
}

/// The facts of the spine below a node ([`Checker::spine_facts`]):
/// whether it has the empty array literal and a value written elsewhere,
/// the syntax's alone.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct SpineFacts {
    empty_array: bool,
    opaque: bool,
    /// Whether it has a read of a member or an element of a literal written
    /// there.
    pub(super) reads_a_literal: bool,
}

impl SpineFacts {
    fn merge(&mut self, other: SpineFacts) {
        self.empty_array |= other.empty_array;
        self.opaque |= other.opaque;
        self.reads_a_literal |= other.reads_a_literal;
    }
}

/// What is kept of the spine below a node ([`Checker::spine_facts`]): its
/// facts, and the functions written there whose return type the pin had
/// not resolved when it was walked, its own and those of the kept spines
/// below it, each read from a cursor that only moves on, as the pin never
/// unresolves a return type ([`Checker::first_unresolved_function`]).
#[derive(Debug, Default)]
pub(super) struct SpineEntry {
    facts: SpineFacts,
    functions: Vec<Node>,
    /// The parts whose value is written elsewhere (`SpineFacts::opaque`), but those
    /// of `inner`.
    parts: Vec<Node>,
    inner: Vec<Node>,
    next_function: usize,
    next_inner: usize,
    /// The unresolved function last found below the node.
    witness: Option<Node>,
}

/// A step of [`Checker::first_unresolved_function`]'s walk.
enum Below {
    Found(Node),
    Resolved,
    Spine(Node),
    Exhausted,
}

/// The type held at the site alone that [`Checker::enter_held_regular`]
/// replaced, to give back.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SavedHeld(Option<TypeId>);

/// What [`Checker::enter_written_function`] replaced, to give back.
pub(crate) struct SavedFunction(Option<TypeId>);

/// What [`Checker::enter_held_return`] replaced, to give back: the type held
/// at the site alone, the function known (which what it returns, of the
/// same type, need not be), and how the run holds its value.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SavedReturn {
    held: Option<TypeId>,
    known: Option<TypeId>,
    hold: SavedHold,
}

/// What a site's written spine replaced ([`Checker::enter_written`]).
pub(super) struct SavedWritten {
    written: Vec<(Node, Node)>,
    empty_arrays: EmptyArrays,
}

impl Checker<'_> {
    /// Whether the relater `r` runs the strict assignability's member and
    /// container hooks: the strict check's assignability, outside a cast's
    /// proof (which keeps the pin's answer but for O-23, O-24 and O-121,
    /// D-919). A relater borrowed elsewhere (none is at the hooks' calls)
    /// keeps the pin's answer.
    pub(super) fn member_hooks_run(&self, r: &Rc<RefCell<Relater>>) -> bool {
        r.try_borrow().is_ok_and(|relater| {
            relater.strictness == Strictness::Strict && relater.kind == RelationKind::Assignable
        }) && !self.strict_check.proving_cast
            && !self.strict_check.unhooked
    }

    /// Before the pin relates `source_prop`, a member of `source`, to
    /// `target_prop` (D-933), whether the member and container hooks run
    /// in the relation of their types: not where `source` is an array
    /// literal held at its site alone and the member a method (the
    /// prelude's `concat`, `map`, a tuple's), as the method's types read
    /// and return the literal's elements, which its index signature
    /// relates with the hooks (a structural comparison: an intersection's
    /// properties as one object); nor where the member redeclares a base
    /// class's (`is_checked_redeclaration`, O-163). The caller leaves with
    /// [`Checker::leave_member_hooks`].
    pub(crate) fn enter_member_hooks(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        (source_prop, target_prop): (SymbolId, SymbolId),
    ) -> MemberHooks {
        let known = self.strict_check.known_function;
        if !self.member_hooks_run(r) {
            return MemberHooks {
                held: HeldMember::Run,
                known,
            };
        }
        // (D-1006: a class's method, on a value of the class.)
        self.strict_check.known_function = self.class_member_function(source, source_prop);
        let held = if self
            .ty(source)
            .object_flags
            .intersects(ObjectFlags::ARRAY_LITERAL)
            && self.is_held_here(source)
            && self.sym(source_prop).flags.intersects(SymbolFlags::METHOD)
        {
            HeldMember::Method
        } else if self.is_checked_redeclaration(source_prop, target_prop) {
            HeldMember::CheckedRedeclaration
        } else if let Some(function) = self.held_member_function(source, source_prop) {
            HeldMember::Function(self.strict_check.held_source.replace(function))
        } else {
            HeldMember::Run
        };
        self.strict_check.unhooked =
            matches!(held, HeldMember::Method | HeldMember::CheckedRedeclaration);
        MemberHooks { held, known }
    }

    /// The type of the function expression or arrow that the property
    /// `source_prop` of `source`, an object literal held at its site alone,
    /// is initialized with (through parentheses), where the property is of
    /// that type, or of the method the literal declares as `source_prop`:
    /// no other place holds its value, which lists the members
    /// it has, as a function written as the site's value does
    /// (`held_literal_source`, I-799).
    fn held_member_function(&mut self, source: TypeId, source_prop: SymbolId) -> Option<TypeId> {
        if !self
            .ty(source)
            .object_flags
            .intersects(ObjectFlags::OBJECT_LITERAL)
            || !self.is_held_here(source)
        {
            return None;
        }
        let declaration = self.sym(source_prop).value_declaration;
        // (A member the literal writes itself: a spread's copies the
        // value another literal holds, `{ ...lit }`.)
        let literal = self.ty(source).symbol;
        if declaration.is_nil()
            || literal.is_nil()
            || declaration.parent(self.ast) != self.sym(literal).value_declaration
        {
            return None;
        }
        match declaration.kind(self.ast) {
            SyntaxKind::PropertyAssignment => {
                let initializer = skip_parentheses(self.ast, declaration.initializer(self.ast));
                if !is_function_expression_or_arrow_function(self.ast, initializer) {
                    return None;
                }
                let ty = self.get_type_of_symbol(source_prop);
                (self.function_expression_of(ty) == Some(initializer)).then_some(ty)
            }
            // (A method the literal declares is its own function too.)
            SyntaxKind::MethodDeclaration => {
                let ty = self.get_type_of_symbol(source_prop);
                let symbol = self.ty(ty).symbol;
                (symbol.is_some() && self.sym(symbol).value_declaration == declaration)
                    .then_some(ty)
            }
            _ => None,
        }
    }

    /// Whether the site reported at `error_node` relates a declaration's
    /// initializer to the declaration's type the pin widened from it (a
    /// variable, a parameter or a property of no written type,
    /// `checkVariableLikeDeclaration`): the type is TypeScript's view of
    /// the value itself (its literals' types widened, a union of object
    /// literals' normalized with each other's members as optional
    /// `undefined`, an evolving array's final type made a declared one), no
    /// other place's, so the member and container hooks do not run there
    /// (D-933); the other rows' do.
    pub(super) fn is_widening_site(&self, error_node: Node) -> bool {
        let ast = self.ast;
        if error_node.is_nil() {
            return false;
        }
        // (The pin reports at the declaration, or at its name.)
        let is_declaration = |node: Node| {
            matches!(
                node.kind(ast),
                SyntaxKind::VariableDeclaration
                    | SyntaxKind::Parameter
                    | SyntaxKind::PropertyDeclaration
            )
        };
        let declaration = if is_declaration(error_node) {
            error_node
        } else {
            let parent = error_node.parent(ast);
            if parent.is_nil() || !is_declaration(parent) || parent.name(ast) != error_node {
                return false;
            }
            parent
        };
        if declaration.type_(ast).is_some() || declaration.initializer(ast).is_nil() {
            return false;
        }
        // (A parameter of a function the pin may type by its context, a
        // function expression's or an object literal's method's, has the
        // contextual parameter type, and a set accessor's the get
        // accessor's return type (`getTypeForVariableLikeDeclaration`):
        // the initializer is held at a type it was not widened to.)
        if declaration.kind(ast) == SyntaxKind::Parameter {
            let function = declaration.parent(ast);
            let contextual = match function.kind(ast) {
                SyntaxKind::FunctionExpression
                | SyntaxKind::ArrowFunction
                | SyntaxKind::SetAccessor => true,
                SyntaxKind::MethodDeclaration => {
                    function.parent(ast).kind(ast) == SyntaxKind::ObjectLiteralExpression
                }
                _ => false,
            };
            return !contextual;
        }
        true
    }

    /// After [`Checker::enter_member_hooks`].
    pub(crate) fn leave_member_hooks(&mut self, hooks: MemberHooks) {
        self.strict_check.known_function = hooks.known;
        match hooks.held {
            HeldMember::Run => {}
            HeldMember::Function(saved) => self.strict_check.held_source = saved,
            HeldMember::Method | HeldMember::CheckedRedeclaration => {
                self.strict_check.unhooked = false;
            }
        }
    }

    /// Whether a value of `source` is held only where the relation holds
    /// it (D-933): an object literal's fresh type, an array literal's (a
    /// call's packed rest arguments are one), outside an aliased run; and
    /// the type of an object literal written in the site's value that the
    /// pin no longer marks fresh, as it relates the regular type of a
    /// literal, and of each literal in it, to a union's members (I-855).
    pub(super) fn is_held_here(&mut self, source: TypeId) -> bool {
        if self.strict_check.aliased {
            return false;
        }
        if self.is_of_held_source(source) {
            return true;
        }
        let flags = self.ty(source).object_flags;
        flags.intersects(ObjectFlags::HELD_HERE)
            || flags.intersects(ObjectFlags::FRESH_LITERAL | ObjectFlags::ARRAY_LITERAL)
                && !self.is_below_assignment(source)
                && !self.is_empty_array_elsewhere(source)
            || self.is_literal_value_type(source)
    }

    /// Whether `source` is the type held alone (`held_source`), or a member
    /// of it where a function returns one of several literals
    /// ([`Checker::enter_held_return`]).
    pub(super) fn is_of_held_source(&self, source: TypeId) -> bool {
        self.strict_check.held_source.is_some_and(|held| {
            held == source
                || self.ty(held).flags.intersects(TypeFlags::UNION)
                    && self.ty(held).types().contains(&source)
        })
    }

    /// Whether, in a run whose value has an assignment's value below a
    /// literal (`StrictCheck::below`, I-809), `source` is a literal's type
    /// held at the assignment's target too: an object literal's written
    /// in the site's value below an assignment there (its nearest above it,
    /// [`Checker::nearest_assignment`], within the value), or one that is
    /// not written there, which a variable read in it holds;
    /// an array literal's, which no node names (the empty one's is
    /// shared), but the site's own value's (`StrictCheck::held_source`).
    fn is_below_assignment(&mut self, source: TypeId) -> bool {
        if !self.strict_check.below {
            return false;
        }
        let Some(literal) = self.object_literal_of(source) else {
            return true;
        };
        // (One that a variable read there holds.)
        if !self.is_written_literal(literal) {
            return true;
        }
        let Some(assignment) = self.nearest_assignment(literal) else {
            return false;
        };
        let ast = self.ast;
        let (pos, end) = (assignment.pos(ast), assignment.end(ast));
        self.strict_check
            .written
            .iter()
            .any(|&(value, _)| value.pos(ast) <= pos && end <= value.end(ast))
    }

    /// The nearest aliasing assignment whose value `node` is part of, on its
    /// spine ([`Checker::spine_parent`]) or by a read of a member or an
    /// element of a value there (`l = [{ v: "a" }][0]`); none where there is
    /// none above it. Kept for each node the walk up
    /// meets below the assignment, so each is walked once.
    fn nearest_assignment(&mut self, node: Node) -> Option<Node> {
        let mut path = Vec::new();
        let mut current = node;
        let found = loop {
            if let Some(&known) = self.strict_check.nearest_assignments.get(&current) {
                break known;
            }
            path.push(current);
            let read = current.parent(self.ast);
            let is_read = read.is_some()
                && matches!(
                    read.kind(self.ast),
                    SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
                )
                && read.expression(self.ast) == current;
            let above = self.spine_parent(current);
            let Some(parent) = above.or(is_read.then_some(read)) else {
                break None;
            };
            if self.is_aliasing_assignment(parent) && parent.right(self.ast) == current {
                break Some(parent);
            }
            current = parent;
        };
        for visited in path {
            self.strict_check.nearest_assignments.insert(visited, found);
        }
        found
    }

    /// Whether no value that the site's value gives but the object literal
    /// `literal`, written there, may have the literal's type: no node above it
    /// within the site's value gives it to another
    /// ([`Checker::gives_type_to_another`]).
    pub(super) fn is_told_from_others(&mut self, literal: Node) -> bool {
        let ast = self.ast;
        let (pos, end) = (literal.pos(ast), literal.end(ast));
        let value = self
            .strict_check
            .written
            .iter()
            .map(|&(value, _)| value)
            .find(|value| value.pos(ast) <= pos && end <= value.end(ast));
        value.is_some_and(|value| self.is_told_within(literal, value))
    }

    /// [`Checker::is_told_from_others`] within `value`, on whose spine
    /// `literal` is. The walk up goes no further, as the spine is noted below
    /// a site's value alone ([`Checker::spine_facts`]): what each node it
    /// meets is told within is kept, and the walk of a site around this one
    /// goes on from there.
    fn is_told_within(&mut self, literal: Node, value: Node) -> bool {
        let ast = self.ast;
        let (start, end) = (value.pos(ast), value.end(ast));
        let is_within = |node: Node| start <= node.pos(ast) && node.end(ast) <= end;
        let mut path = Vec::new();
        let mut current = literal;
        let told = loop {
            match self.strict_check.told_within.get(&current) {
                Some(&ToldWithin::Not(mixing)) => {
                    break if is_within(mixing) {
                        ToldWithin::Not(mixing)
                    } else {
                        // (It may be above `value`: a kept node is always
                        // above the one it is kept for, so a walk ends.)
                        ToldWithin::Node(current)
                    };
                }
                Some(&ToldWithin::Node(above)) if above != current => {
                    path.push(current);
                    current = above;
                    continue;
                }
                _ => {}
            }
            if current == value {
                break ToldWithin::Node(value);
            }
            let Some(parent) = self.spine_parent(current) else {
                break ToldWithin::Node(current);
            };
            if !is_within(parent) {
                break ToldWithin::Node(current);
            }
            path.push(current);
            if self.gives_type_to_another(parent, current) {
                break ToldWithin::Not(parent);
            }
            current = parent;
        };
        let is_told = matches!(told, ToldWithin::Node(_));
        for visited in path {
            self.strict_check.told_within.insert(visited, told);
        }
        is_told
    }

    /// Whether `parent` may give the type of a literal at or below `node`, its
    /// part on the spine, to another value. TypeScript keeps one of two types
    /// of the same members, and so the literal's for a `{}` beside it:
    ///
    /// - an assignment: its target is read with the type, or written through,
    ///   and a logical one's keeps its own value (`h.n ??= {}`);
    /// - a spread: what it gives is beside what another part does;
    /// - an object literal where a spread or a computed name after `node` may
    ///   replace its value (`{ q: {}, ...s }` of an `s: { q?: {} }`);
    /// - a union of values (a conditional, a logical operator, an array
    ///   literal, the computed names of an object literal) with one of these
    ///   below it. Without one its operands are told apart (`values_apart`).
    fn gives_type_to_another(&mut self, parent: Node, node: Node) -> bool {
        let ast = self.ast;
        match parent.kind(ast) {
            SyntaxKind::SpreadElement | SyntaxKind::SpreadAssignment => true,
            SyntaxKind::BinaryExpression => {
                self.is_aliasing_assignment(parent)
                    || parent.operator_token(ast).kind(ast) != SyntaxKind::CommaToken
                        && self.strict_check.mixed.contains(&parent)
            }
            SyntaxKind::ConditionalExpression | SyntaxKind::ArrayLiteralExpression => {
                self.strict_check.mixed.contains(&parent)
            }
            SyntaxKind::ObjectLiteralExpression => {
                self.last_override(parent)
                    .is_some_and(|last| node.pos(ast) < last)
                    || is_computed_property_name(ast, node.name(ast))
                        && self.strict_check.mixed.contains(&parent)
            }
            _ => false,
        }
    }

    /// The start of the last spread or property of a computed name of the
    /// object literal `literal`, looked for once.
    fn last_override(&mut self, literal: Node) -> Option<i32> {
        if let Some(&known) = self.strict_check.last_overrides.get(&literal) {
            return known;
        }
        let ast = self.ast;
        let last = literal
            .properties(ast)
            .iter()
            .filter(|property| {
                property.kind(ast) == SyntaxKind::SpreadAssignment
                    || is_computed_property_name(ast, property.name(ast))
            })
            .map(|property| property.pos(ast))
            .last();
        self.strict_check.last_overrides.insert(literal, last);
        last
    }

    /// Whether a value at or below `node` may have the type of a literal that
    /// it is not ([`Checker::gives_type_to_another`]): an assignment's; a
    /// spread's in an array literal; that of an object literal's part before
    /// a spread or a computed name; what a spread there gives, but where it
    /// reads a value (`{ ...r, q: {} }`), which has a type of its own.
    fn is_mixing(&mut self, node: Node) -> bool {
        let ast = self.ast;
        match node.kind(ast) {
            SyntaxKind::SpreadElement => true,
            SyntaxKind::SpreadAssignment => !matches!(
                skip_parentheses(ast, node.expression(ast)).kind(ast),
                SyntaxKind::Identifier
                    | SyntaxKind::ThisKeyword
                    | SyntaxKind::PropertyAccessExpression
                    | SyntaxKind::ElementAccessExpression
                    | SyntaxKind::CallExpression
            ),
            SyntaxKind::ObjectLiteralExpression => {
                let first = node.properties(ast).iter().next();
                self.last_override(node)
                    .zip(first)
                    .is_some_and(|(last, first)| first.pos(ast) < last)
            }
            _ => self.is_aliasing_assignment(node),
        }
    }

    /// Notes `node` ([`Checker::is_mixing`]), met on a spine, on each node
    /// above it there, up to one that has another noted: each is noted once.
    fn note_mixing(&mut self, node: Node) {
        let mut current = Some(node);
        while let Some(at) = current {
            if !self.strict_check.mixed.insert(at) {
                return;
            }
            current = self.spine_parent(at);
        }
    }

    /// The type of the array literal a site's value is (through
    /// parentheses), held at the site alone where an assignment's value is
    /// below it (I-809, `StrictCheck::below`); none where the value is no
    /// array literal.
    pub(super) fn held_array_literal_source(
        &self,
        values: &[Node],
        source: TypeId,
    ) -> Option<TypeId> {
        let [only] = values else {
            return None;
        };
        (only.is_some()
            && skip_parentheses(self.ast, *only).kind(self.ast)
                == SyntaxKind::ArrayLiteralExpression)
            .then_some(source)
    }

    /// Before a relation of `source` to `target` in a run whose value has
    /// an assignment's value below a literal (I-809): where `source` is
    /// the type of an object literal written in the site's value as the
    /// value of an assignment (through parentheses) whose target's type
    /// the check noted, the literal is held by that target and by the
    /// slot it is written in, `target`. The assignment's own site holds
    /// it there alone, as the literal's site relates it here
    /// ([`Checker::is_flowing_assignment_value`]): where the two types are
    /// one but for `undefined` and `null` (values the slot holds in the
    /// literal's place), the literal is held at one type, as at its site alone
    /// (`StrictCheck::held_source`); else it is related here as held at
    /// both, and at the target's type too, as the assignment's value
    /// whose own value flows on (aliased, flowing:
    /// [`Checker::relate_assigned_view`]). To give back to
    /// [`Checker::leave_assigned_hold`].
    pub(crate) fn enter_assigned_hold(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        target: TypeId,
    ) -> AssignedHold {
        if !self.strict_check.below
            || self.strict_check.aliased
            || self.strict_check.held_source == Some(source)
            || !self.member_hooks_run(r)
        {
            return AssignedHold::None;
        }
        let Some(literal) = self.object_literal_of(source) else {
            return AssignedHold::None;
        };
        if !self.is_written_literal(literal) {
            return AssignedHold::None;
        }
        let Some(assignment) = self.assignment_of_value(literal) else {
            return AssignedHold::None;
        };
        let Some(&assigned) = self.strict_check.assignment_targets.get(&assignment) else {
            return AssignedHold::None;
        };
        // (An optional member's or a nullable slot's `undefined` and `null`
        // are values the slot holds in the literal's place, which views
        // the literal at the rest.)
        if self.get_non_nullable_type(assigned) == self.get_non_nullable_type(target) {
            return AssignedHold::OneType(SavedHeld(self.strict_check.held_source.replace(source)));
        }
        AssignedHold::Views(assigned)
    }

    /// After [`Checker::enter_assigned_hold`], the relation of `source`,
    /// `related`: where the literal is held at another type by the
    /// assignment's target, `source` related to it too.
    pub(crate) fn leave_assigned_hold(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        hold: AssignedHold,
        source: TypeId,
        related: Ternary,
        (report_errors, intersection_state): (bool, IntersectionState),
    ) -> Ternary {
        match hold {
            AssignedHold::None => related,
            AssignedHold::OneType(saved) => {
                self.leave_held_regular(Some(saved));
                related
            }
            AssignedHold::Views(_) if related == Ternary::FALSE => related,
            AssignedHold::Views(assigned) => {
                related
                    & self.relate_assigned_view(
                        r,
                        source,
                        assigned,
                        report_errors,
                        intersection_state,
                    )
            }
        }
    }

    /// The relation of `source`, an assignment's value written below a
    /// literal, at `assigned`, its target's type, as the assignment's site
    /// relates a value whose own value flows on (aliased, flowing, D-933):
    /// its pairs held by those keys.
    fn relate_assigned_view(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        assigned: TypeId,
        report_errors: bool,
        intersection_state: IntersectionState,
    ) -> Ternary {
        let saved = self.enter_value_hold(true, true, false);
        let related = self.is_related_to_ex(
            r,
            source,
            assigned,
            RecursionFlags::BOTH,
            report_errors,
            None,
            intersection_state,
        );
        self.leave_value_hold(saved);
        related
    }

    /// The aliasing assignment whose value `value` is, through parentheses.
    fn assignment_of_value(&self, value: Node) -> Option<Node> {
        let ast = self.ast;
        let mut child = value;
        let mut parent = child.parent(ast);
        while parent.is_some() && parent.kind(ast) == SyntaxKind::ParenthesizedExpression {
            child = parent;
            parent = parent.parent(ast);
        }
        (parent.is_some() && self.is_aliasing_assignment(parent) && parent.right(ast) == child)
            .then_some(parent)
    }

    /// Whether `prop`, readonly, is a property an object literal writes
    /// (no accessor), which only a const assertion makes readonly
    /// (`{ a: 1 } as const`): a field JavaScript writes, where a getter
    /// alone or a primitive's member is not writable (D-933 (9)).
    pub(super) fn is_readonly_by_assertion(&self, prop: SymbolId) -> bool {
        let symbol = self.sym(prop);
        if symbol.flags.intersects(SymbolFlags::ACCESSOR) {
            return false;
        }
        let declaration = symbol.value_declaration;
        declaration.is_some()
            && matches!(
                declaration.kind(self.ast),
                SyntaxKind::PropertyAssignment | SyntaxKind::ShorthandPropertyAssignment
            )
            && declaration.parent(self.ast).kind(self.ast) == SyntaxKind::ObjectLiteralExpression
    }

    /// Whether `source` is the type of object literal values the pin has
    /// not widened (`ObjectLiteral` and `ContainsObjectOrArrayLiteral`: a
    /// literal's fresh type or its regular type, an evolving array's
    /// element of a written literal), outside an aliased run: a value of
    /// it is a literal written in the program, which holds exactly the
    /// members its type lists (the pin's normalization of a union of them
    /// adds the others as optional `undefined`, `getWidenedTypeWithContext`),
    /// so it declares every optional member of row `optional-member-width`
    /// (O-33, D-933). A declared type, a widened one, has neither flag.
    fn is_literal_value_type(&mut self, source: TypeId) -> bool {
        !self.strict_check.aliased
            && (self.strict_check.held_source == Some(source) || !self.is_below_assignment(source))
            && self.ty(source).object_flags.contains(UNWIDENED_LITERAL)
            && self
                .object_literal_of(source)
                .is_some_and(|literal| self.is_written_literal(literal))
    }

    /// Whether the object or array literal `literal` is written in the
    /// site's value (D-933): on the spine of one of its values
    /// ([`Checker::spine_parent`]), below it. A literal's spine top is
    /// kept as a walk meets it ([`Checker::site_spine`]), so the answer
    /// reads two entries and compares spans.
    pub(super) fn is_written_literal(&self, literal: Node) -> bool {
        let check = &self.strict_check;
        if check.written.is_empty() {
            return false;
        }
        let Some(&top) = check.spine_tops.get(&literal) else {
            return false;
        };
        let ast = self.ast;
        let (pos, end) = (literal.pos(ast), literal.end(ast));
        // (Two nodes of one spine are nested or apart: a branch's or an
        // element's span is outside its siblings'.)
        check.written.iter().any(|&(value, value_top)| {
            value_top == top && value.pos(ast) <= pos && end <= value.end(ast)
        })
    }

    /// The node whose spine `node` is part of, as a site's walk of its
    /// value takes it ([`Checker::site_spine`]): a parenthesized
    /// expression's, an assertion's, a `!`'s, a spread's operand; a
    /// conditional's branch; a logical operator's operand (a logical
    /// assignment's too); a comma's or an assignment's right operand; an
    /// array literal's element; a property assignment's initializer, and
    /// the property assignment or spread of an object literal. `None`
    /// elsewhere.
    fn spine_parent(&self, node: Node) -> Option<Node> {
        let ast = self.ast;
        let parent = node.parent(ast);
        if parent.is_nil() {
            return None;
        }
        let on_spine = match parent.kind(ast) {
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::AsExpression
            | SyntaxKind::SatisfiesExpression
            | SyntaxKind::TypeAssertionExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::SpreadElement
            | SyntaxKind::SpreadAssignment => parent.expression(ast) == node,
            SyntaxKind::ConditionalExpression => {
                parent.when_true(ast) == node || parent.when_false(ast) == node
            }
            SyntaxKind::BinaryExpression => match parent.operator_token(ast).kind(ast) {
                SyntaxKind::AmpersandAmpersandToken
                | SyntaxKind::BarBarToken
                | SyntaxKind::QuestionQuestionToken
                | SyntaxKind::AmpersandAmpersandEqualsToken
                | SyntaxKind::BarBarEqualsToken
                | SyntaxKind::QuestionQuestionEqualsToken => true,
                SyntaxKind::CommaToken | SyntaxKind::EqualsToken => parent.right(ast) == node,
                _ => false,
            },
            SyntaxKind::ArrayLiteralExpression => true,
            SyntaxKind::PropertyAssignment => parent.initializer(ast) == node,
            SyntaxKind::ObjectLiteralExpression => matches!(
                node.kind(ast),
                SyntaxKind::PropertyAssignment | SyntaxKind::SpreadAssignment
            ),
            _ => false,
        };
        on_spine.then_some(parent)
    }

    /// The top of the spine `node` is part of ([`Checker::spine_parent`]),
    /// kept for each node the walk up meets, so each is walked once.
    pub(super) fn spine_top(&mut self, node: Node) -> Node {
        let mut path = Vec::new();
        let mut current = node;
        let top = loop {
            if let Some(&top) = self.strict_check.spine_tops.get(&current) {
                break top;
            }
            path.push(current);
            match self.spine_parent(current) {
                Some(parent) => current = parent,
                None => break current,
            }
        };
        for visited in path {
            self.strict_check.spine_tops.insert(visited, top);
        }
        top
    }

    /// The spine of a site's value, `values` (D-933): the value, through
    /// parentheses, assertions, `!`, spreads, a conditional's branches, a
    /// logical operator's operands, a comma's last, an assignment's value,
    /// an array literal's elements and an object literal's property values
    /// ([`Checker::spine_parent`]). Its object and array literals are the
    /// site's written ones ([`Checker::is_written_literal`]); it writes
    /// the empty array literals where one is there and no value of the spine
    /// that is written elsewhere (a name, a call, a member, a getter) holds one,
    /// of the shared type of empty array literals too (`empty_arrays`).
    /// A literal type a variable holds (an evolving array's element, an
    /// auto-typed variable's) is the type of a literal written elsewhere,
    /// held there too. And whether a function written there (an arrow, a
    /// function expression, an object literal's method or accessor) has a
    /// return type the pin has not resolved yet
    /// ([`Checker::is_unresolved_function`]).
    fn site_spine(&mut self, values: &[Node]) -> SiteSpine {
        let mut spine = SiteSpine {
            written: Vec::with_capacity(values.len()),
            empty_arrays: EmptyArrays::Elsewhere,
            unresolved_function: false,
        };
        let mut facts = SpineFacts::default();
        for &value in values.iter().filter(|value| value.is_some()) {
            let top = self.spine_top(value);
            facts.merge(self.spine_facts(value, top));
            spine.unresolved_function |= self.first_unresolved_function(value).is_some();
            spine.written.push((value, top));
        }
        if facts.empty_array {
            spine.empty_arrays = if facts.opaque {
                self.empty_arrays_beside(values)
            } else {
                EmptyArrays::Here
            };
        }
        spine
    }

    /// The parts of the kept spine below `root` whose value is written elsewhere.
    pub(super) fn parts_elsewhere(&self, root: Node) -> Vec<Node> {
        let mut parts = Vec::new();
        let mut pending = vec![root];
        while let Some(node) = pending.pop() {
            if let Some(entry) = self.strict_check.spine_facts.get(&node) {
                parts.extend_from_slice(&entry.parts);
                pending.extend_from_slice(&entry.inner);
            }
        }
        parts
    }

    /// The facts of the spine below `root`, whose spine top is `top`
    /// ([`Checker::site_spine`]), kept by the node with the functions met
    /// ([`SpineEntry`]): a site met inside another's value (a `satisfies`
    /// of a `satisfies`, an assertion's operand, a nested literal's) gives
    /// the enclosing one its entry, so each node is walked once. Each
    /// literal met is noted on `top`.
    pub(super) fn spine_facts(&mut self, root: Node, top: Node) -> SpineFacts {
        if let Some(known) = self.strict_check.spine_facts.get(&root) {
            return known.facts;
        }
        let ast = self.ast;
        let mut entry = SpineEntry::default();
        let mut pending = vec![root];
        while let Some(node) = pending.pop() {
            if node != root
                && let Some(known) = self.strict_check.spine_facts.get(&node)
            {
                entry.facts.merge(known.facts);
                if !known.functions.is_empty() || !known.parts.is_empty() || !known.inner.is_empty()
                {
                    entry.inner.push(node);
                }
                continue;
            }
            if self.is_mixing(node) {
                self.note_mixing(node);
            }
            match node.kind(ast) {
                SyntaxKind::ParenthesizedExpression
                | SyntaxKind::AsExpression
                | SyntaxKind::SatisfiesExpression
                | SyntaxKind::TypeAssertionExpression
                | SyntaxKind::NonNullExpression
                | SyntaxKind::SpreadElement
                | SyntaxKind::SpreadAssignment => pending.push(node.expression(ast)),
                SyntaxKind::ConditionalExpression => {
                    pending.push(node.when_true(ast));
                    pending.push(node.when_false(ast));
                }
                SyntaxKind::BinaryExpression => match node.operator_token(ast).kind(ast) {
                    SyntaxKind::AmpersandAmpersandToken
                    | SyntaxKind::BarBarToken
                    | SyntaxKind::QuestionQuestionToken
                    | SyntaxKind::AmpersandAmpersandEqualsToken
                    | SyntaxKind::BarBarEqualsToken
                    | SyntaxKind::QuestionQuestionEqualsToken => {
                        pending.push(node.left(ast));
                        pending.push(node.right(ast));
                    }
                    SyntaxKind::CommaToken | SyntaxKind::EqualsToken => {
                        pending.push(node.right(ast));
                    }
                    // (The other operators' values are primitives.)
                    _ => {}
                },
                SyntaxKind::ArrayLiteralExpression => {
                    self.strict_check.spine_tops.insert(node, top);
                    let elements = node.elements(ast);
                    entry.facts.empty_array |= elements.is_empty();
                    pending.extend(elements.iter());
                }
                SyntaxKind::ObjectLiteralExpression => {
                    self.strict_check.spine_tops.insert(node, top);
                    pending.extend(defaults_of_its_pattern(ast, node));
                    for property in node.properties(ast).iter() {
                        match property.kind(ast) {
                            SyntaxKind::PropertyAssignment => {
                                pending.push(property.initializer(ast));
                            }
                            SyntaxKind::SpreadAssignment => pending.push(property),
                            SyntaxKind::MethodDeclaration => {
                                self.note_function(&mut entry, property)
                            }
                            SyntaxKind::GetAccessor => {
                                self.note_function(&mut entry, property);
                                entry.facts.opaque = true;
                                entry.parts.push(property);
                            }
                            SyntaxKind::ShorthandPropertyAssignment => {
                                entry.facts.opaque = true;
                                entry.parts.push(property.name(ast));
                            }
                            _ => {}
                        }
                    }
                }
                SyntaxKind::FunctionExpression | SyntaxKind::ArrowFunction => {
                    self.note_function(&mut entry, node);
                }
                SyntaxKind::NumericLiteral
                | SyntaxKind::BigIntLiteral
                | SyntaxKind::StringLiteral
                | SyntaxKind::NoSubstitutionTemplateLiteral
                | SyntaxKind::TemplateExpression
                | SyntaxKind::RegularExpressionLiteral
                | SyntaxKind::TrueKeyword
                | SyntaxKind::FalseKeyword
                | SyntaxKind::NullKeyword
                | SyntaxKind::PrefixUnaryExpression
                | SyntaxKind::PostfixUnaryExpression
                | SyntaxKind::TypeOfExpression
                | SyntaxKind::VoidExpression
                | SyntaxKind::ClassExpression
                | SyntaxKind::OmittedExpression => {}
                kind => {
                    entry.facts.opaque = true;
                    entry.parts.push(node);
                    entry.facts.reads_a_literal |= matches!(
                        kind,
                        SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
                    ) && reads_a_literal(ast, node);
                }
            }
        }
        let facts = entry.facts;
        self.strict_check.spine_facts.insert(root, entry);
        facts
    }

    /// Notes the function `declaration` on `entry` where its return type
    /// is unresolved (once resolved, it stays so).
    fn note_function(&self, entry: &mut SpineEntry, declaration: Node) {
        if self.is_unresolved_function(declaration) {
            entry.functions.push(declaration);
        }
    }

    /// A function written on the kept spine below `root`
    /// ([`Checker::spine_facts`]) whose return type the pin has not
    /// resolved yet, if any. The function last found is asked first; past
    /// it, each entry's cursors move over the functions resolved since and
    /// the spines below with none left, so each is passed once, and each
    /// entry the walk went down keeps the function found.
    fn first_unresolved_function(&mut self, root: Node) -> Option<Node> {
        let mut path = vec![root];
        let found = loop {
            let &node = path.last()?;
            let below = match self.strict_check.spine_facts.get(&node) {
                None => Below::Exhausted,
                Some(entry) => {
                    if let Some(witness) = entry.witness.filter(|&w| self.is_unresolved_function(w))
                    {
                        Below::Found(witness)
                    } else if let Some(&function) = entry.functions.get(entry.next_function) {
                        if self.is_unresolved_function(function) {
                            Below::Found(function)
                        } else {
                            Below::Resolved
                        }
                    } else {
                        entry
                            .inner
                            .get(entry.next_inner)
                            .map_or(Below::Exhausted, |&inner| Below::Spine(inner))
                    }
                }
            };
            match below {
                Below::Found(function) => break function,
                Below::Resolved => {
                    if let Some(entry) = self.strict_check.spine_facts.get_mut(&node) {
                        entry.witness = None;
                        entry.next_function = entry.next_function.saturating_add(1);
                    }
                }
                // (A kept spine below is inside the node's: the path
                // descends.)
                Below::Spine(inner) => {
                    if let Some(entry) = self.strict_check.spine_facts.get_mut(&node) {
                        entry.witness = None;
                    }
                    path.push(inner);
                }
                Below::Exhausted => {
                    if let Some(entry) = self.strict_check.spine_facts.get_mut(&node) {
                        entry.witness = None;
                    }
                    path.pop();
                    let parent = path.last().copied()?;
                    if let Some(entry) = self.strict_check.spine_facts.get_mut(&parent) {
                        entry.next_inner = entry.next_inner.saturating_add(1);
                    }
                }
            }
        };
        for node in path {
            if let Some(entry) = self.strict_check.spine_facts.get_mut(&node) {
                entry.witness = Some(found);
            }
        }
        Some(found)
    }

    /// Whether the function `declaration` has a return type the pin has
    /// not resolved (no signature made, or its return type not asked):
    /// the strict check's relation or its report would resolve it out of
    /// the pin's order, where its contextual type may not be the one the
    /// pin's deferred check gives (`function () { return 123; }` of a
    /// `const` type parameter, `() => 123`, would be `() => number`).
    /// Reads the links alone.
    fn is_unresolved_function(&self, declaration: Node) -> bool {
        self.signature_links
            .try_get(declaration)
            .map(|links| links.resolved_signature)
            .filter(|signature| signature.is_some())
            .is_none_or(|signature| self.sig(signature).resolved_return_type.is_nil())
    }

    /// A site whose value is `values` begins: its spine
    /// ([`Checker::site_spine`]) is noted. The state to give back to
    /// [`Checker::leave_written`].
    /// Undecided where a function written there has a return type the pin
    /// has not resolved, outside a deferred site's check: the site is
    /// checked again as the source file's check ends (D-933 (9)).
    pub(super) fn enter_written(
        &mut self,
        values: &[Node],
    ) -> (SavedWritten, Result<(), Undecided>) {
        let spine = self.site_spine(values);
        let saved = SavedWritten {
            written: std::mem::replace(&mut self.strict_check.written, spine.written),
            empty_arrays: std::mem::replace(
                &mut self.strict_check.empty_arrays,
                spine.empty_arrays,
            ),
        };
        let decided = if spine.unresolved_function && !self.strict_check.deciding {
            Err(Undecided)
        } else {
            Ok(())
        };
        (saved, decided)
    }

    /// After [`Checker::enter_written`].
    pub(super) fn leave_written(&mut self, saved: SavedWritten) {
        self.strict_check.written = saved.written;
        self.strict_check.empty_arrays = saved.empty_arrays;
    }

    /// Whether `error_node`, where a site reports, is a `satisfies`
    /// expression's (`checkSatisfiesExpression`): its value is of the
    /// operand's own type, held at the target's at no place, and the
    /// expression is checked as TypeScript checks it (O-67), with no
    /// member or container hook (D-933).
    pub(super) fn is_satisfies_site(&self, error_node: Node) -> bool {
        error_node.is_some() && error_node.kind(self.ast) == SyntaxKind::SatisfiesExpression
    }

    /// The type of the object literal or the function expression a site's
    /// value is, written there (through parentheses), held there alone as
    /// a fresh literal's is (D-933): a literal's type the pin no longer
    /// marks fresh, as one a union absorbed (PRF-019) is related at the
    /// union; a function expression's or an arrow's type, which lists the
    /// members its value has (none of its own). None where the site's
    /// value is neither of type `source`.
    pub(super) fn held_literal_source(&self, values: &[Node], source: TypeId) -> Option<TypeId> {
        let [only] = values else {
            return None;
        };
        if only.is_nil() {
            return None;
        }
        let value = skip_parentheses(self.ast, *only);
        (self.object_literal_of(source) == Some(value)
            || self.function_expression_of(source) == Some(value))
        .then_some(source)
    }

    /// The function expression or arrow function whose type `ty` is.
    fn function_expression_of(&self, ty: TypeId) -> Option<Node> {
        let symbol = self.ty(ty).symbol;
        if symbol.is_nil() || !self.sym(symbol).flags.intersects(SymbolFlags::FUNCTION) {
            return None;
        }
        let declaration = self.sym(symbol).value_declaration;
        (!declaration.is_nil() && is_function_expression_or_arrow_function(self.ast, declaration))
            .then_some(declaration)
    }

    /// Before the pin relates `regular`, the regular type of `source`, to
    /// the members of a union target (`unionOrIntersectionRelatedTo`):
    /// where `source` is a fresh literal held at its site alone, so is its
    /// regular type, which the pin relates in its place (D-933). Returns
    /// the held type to restore, for [`Checker::leave_held_regular`].
    pub(crate) fn enter_held_regular(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        regular: TypeId,
    ) -> Option<SavedHeld> {
        if regular == source || !self.member_hooks_run(r) || !self.is_held_here(source) {
            return None;
        }
        Some(SavedHeld(self.strict_check.held_source.replace(regular)))
    }

    /// Before the pin relates `source_return`, the return type of the
    /// signature `source`, to a target signature's (D-933): in the strict
    /// assignability (`hooks`), where every return of the function
    /// `source` declares is an object or array literal written there
    /// (an arrow's body, each `return`), each call returns a value no
    /// other place holds, so `source_return` is held as a fresh literal
    /// is (`() => ({ a: 1 })` at `() => { a?: number }`). A written return
    /// type is a view of the literals, which may leave out members they
    /// hold (`function f(): {} { return { b: 5 }; }` at `() => { b?:
    /// string }`): held only where it is a mutable array's, whose members
    /// are an array literal's (D-933 (14)); and only where the value surely
    /// is that function ([`Checker::returns_its_own`], D-1006). A value a
    /// call makes is held by its caller alone in an aliased run too, whose
    /// other place holds the function (I-825). The caller leaves with
    /// [`Checker::leave_held_return`].
    pub(crate) fn enter_held_return(
        &mut self,
        hooks: SignatureHooks,
        source: SignatureId,
        source_return: TypeId,
    ) -> SavedReturn {
        let saved = SavedReturn {
            held: self.strict_check.held_source,
            known: self.strict_check.known_function,
            hold: SavedHold {
                aliased: self.strict_check.aliased,
                flowing: self.strict_check.flowing,
                below: self.strict_check.below,
            },
        };
        if self.may_hold_a_return(hooks) {
            let declaration = self.declared_as(source);
            if declaration.is_some()
                && self.returns_only_literals(declaration)
                && self.returns_its_own(declaration, false)
                && (declaration.type_(self.ast).is_nil()
                    || self.is_array_type(source_return)
                        && !self.is_readonly_array_type(source_return))
            {
                self.strict_check.held_source = Some(source_return);
            }
            // (The type [`Checker::fresh_return`] built tells each part the
            // call makes.)
            if self.strict_check.held_source == Some(source_return)
                || self.union_members(source_return).into_iter().any(|member| {
                    self.ty(member)
                        .object_flags
                        .intersects(ObjectFlags::HELD_HERE)
                })
            {
                (self.strict_check.aliased, self.strict_check.flowing) = (false, false);
            }
        }
        self.strict_check.known_function = None;
        saved
    }

    /// After [`Checker::enter_held_return`].
    pub(crate) fn leave_held_return(&mut self, saved: SavedReturn) {
        self.strict_check.held_source = saved.held;
        self.strict_check.known_function = saved.known;
        self.leave_value_hold(saved.hold);
    }

    /// Whether an error at a function of the signature `source`, written at the
    /// site, is of the function and not of what its call returns: what a call
    /// makes ([`Checker::fresh_return`]) is told where the files are checked,
    /// and a failure met before is another's (a return that a hook turned
    /// false is undecided until then, [`Checker::relate_fresh_return`]).
    pub(crate) fn is_no_error_of_the_return(&mut self, source: SignatureId) -> bool {
        self.strict_check.elaborating
            && !self.strict_check.deciding
            && self.returns_a_made_value(self.declared_as(source))
    }

    /// While an error in the function written at a site is elaborated, of the
    /// type `source`: the value is that function. The caller leaves with
    /// [`Checker::leave_written_function`].
    pub(crate) fn enter_written_function(&mut self, source: TypeId) -> SavedFunction {
        SavedFunction(self.strict_check.known_function.replace(source))
    }

    /// After [`Checker::enter_written_function`].
    pub(crate) fn leave_written_function(&mut self, saved: SavedFunction) {
        self.strict_check.known_function = saved.0;
    }

    /// Whether, in a relation of signatures under `hooks`, a source's return
    /// may be a value its call alone holds.
    pub(super) fn may_hold_a_return(&self, hooks: SignatureHooks) -> bool {
        matches!(
            hooks,
            SignatureHooks::Assignable | SignatureHooks::AssignableUnderPreludeMethod
        ) && !self.strict_check.proving_cast
            && !self.strict_check.unhooked
    }

    /// Whether every return of the function `declaration` (not a
    /// generator's nor an async function's) is an object or array literal
    /// written there, through parentheses, a comma's last operand and both
    /// branches of a conditional: an arrow's expression body, or
    /// each `return` of its body, one at least. Each declaration's answer
    /// is found once (its returns walked once).
    pub(super) fn returns_only_literals(&mut self, declaration: Node) -> bool {
        if let Some(&known) = self.strict_check.literal_returns.get(&declaration) {
            return known;
        }
        let ast = self.ast;
        let is_literal = |node: Node| {
            let mut pending = vec![node];
            while let Some(node) = pending.pop() {
                if node.is_nil() {
                    return false;
                }
                let node = skip_parentheses(ast, node);
                match node.kind(ast) {
                    SyntaxKind::ObjectLiteralExpression | SyntaxKind::ArrayLiteralExpression => {}
                    SyntaxKind::BinaryExpression
                        if node.operator_token(ast).kind(ast) == SyntaxKind::CommaToken =>
                    {
                        pending.push(node.right(ast));
                    }
                    SyntaxKind::ConditionalExpression => {
                        pending.push(node.when_true(ast));
                        pending.push(node.when_false(ast));
                    }
                    _ => return false,
                }
            }
            true
        };
        let body = is_function_like_declaration(ast, declaration)
            .then(|| declaration.body(ast))
            .filter(|body| body.is_some());
        let answer = match body {
            Some(body)
                if !get_function_flags(ast, declaration)
                    .intersects(FunctionFlags::ASYNC | FunctionFlags::GENERATOR) =>
            {
                if body.kind(ast) == SyntaxKind::Block {
                    let mut returns = 0usize;
                    let other = for_each_return_statement(ast, body, |statement| {
                        returns = returns.saturating_add(1);
                        !is_literal(statement.expression(ast))
                    });
                    !other && returns > 0
                } else {
                    is_literal(body)
                }
            }
            _ => false,
        };
        self.strict_check
            .literal_returns
            .insert(declaration, answer);
        answer
    }

    /// After [`Checker::enter_held_regular`].
    pub(crate) fn leave_held_regular(&mut self, saved: Option<SavedHeld>) {
        if let Some(SavedHeld(saved)) = saved {
            self.strict_check.held_source = saved;
        }
    }

    /// Row `array-invariance` (O-20): the pin related the type arguments
    /// of `source` to those of `target`, two references to the generic
    /// type `generic`, by its variances (`related`). Where `generic` is a
    /// mutable array or a prelude container (`Map`, `Set`, `WeakMap`,
    /// `WeakSet`) and the strict assignability relates them, each type
    /// argument of `target` is related back to `source`'s: a mutable
    /// container is invariant, as a value written through `target` is
    /// held at `source`. A literal's own array is exempt (D-933).
    pub(crate) fn hook_container_invariance(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        (source, target): (TypeId, TypeId),
        generic: TypeId,
        related: Ternary,
        report_errors: bool,
        intersection_state: IntersectionState,
    ) -> Ternary {
        if related == Ternary::FALSE
            || !self.member_hooks_run(r)
            || self.is_held_here(source)
            || !self.is_invariant_container(generic)
        {
            return related;
        }
        let source_arguments = self.get_type_arguments(source);
        let target_arguments = self.get_type_arguments(target);
        let mut result = related;
        for (&held, &view) in source_arguments.iter().zip(target_arguments.iter()) {
            result &= self.relate_back(
                r,
                held,
                view,
                ARRAY_INVARIANCE,
                report_errors,
                intersection_state,
            );
            if result == Ternary::FALSE {
                return result;
            }
        }
        result
    }

    /// Row `array-invariance` (O-20) at a readonly view: where the strict
    /// assignability relates a prelude container (`Map`, `Set`) to its
    /// readonly view (`ReadonlyMap`, `ReadonlySet`), whose members only
    /// read, it relates their type arguments covariantly, as an array's
    /// to `ReadonlyArray` (the pin's array path) and as the row words it,
    /// in place of the structural comparison, whose iterators' results
    /// (the entries' tuples, which the runtime makes at each step) would
    /// relate invariantly (D-933). So it relates a `Map` to the prelude's
    /// `Iterable`, whose one member `iterator(): Iterator<T>` gives those
    /// entries: `[K, V]`, made at each step and held nowhere else, at `T`
    /// as an array literal's type is (I-805); and an array or a tuple, whose
    /// elements it gives, at `T` as at `ReadonlyArray<T>` (I-769). A class
    /// whose base chain reaches such a container (`class M extends
    /// Map<string, number>`) relates by that base, as its members are the
    /// container's, their types the same (the pin checks an override's). So
    /// does an interface over one, and an interface or a class over an array (`interface N
    /// extends Array<string> { tag?: number }`, the prelude's array of a
    /// regex match) at `ReadonlyArray`: the array itself is the pin's own
    /// path (I-926). `None` for any other pair.
    pub(crate) fn hook_readonly_container_view(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        (source, target): (TypeId, TypeId),
        report_errors: bool,
        intersection_state: IntersectionState,
    ) -> Option<Ternary> {
        const VIEWS: [(&str, &str); 4] = [
            ("Map", "ReadonlyMap"),
            ("Set", "ReadonlySet"),
            (ARRAY, "ReadonlyArray"),
            ("Map", ITERABLE),
        ];
        if !self.member_hooks_run(r)
            || !self.ty(source).flags.intersects(TypeFlags::OBJECT)
            || !self
                .ty(target)
                .object_flags
                .intersects(ObjectFlags::REFERENCE)
        {
            return None;
        }
        let view = self.reference_target(target)?;
        let view_symbol = self.ty(view).symbol;
        if view_symbol.is_nil() {
            return None;
        }
        // (By the name's text, with no copy: the hook runs at each strict
        // relation of an object type to a reference.)
        let (container_name, view_name) = {
            let view_name = self.ast.names.text(&self.sym(view_symbol).name);
            *VIEWS.iter().find(|&&(_, read)| read == view_name)?
        };
        if self.get_global_symbol(view_name, SymbolFlags::TYPE, None) != view_symbol
            || !self.declared_by_the_prelude(view_symbol)
            || container_name == ARRAY && (self.is_array_type(source) || self.is_tuple_type(source))
        {
            return None;
        }
        let target_arguments = self.own_type_arguments(target)?;
        if view_name == ITERABLE {
            let iterated = target_arguments.first().copied()?;
            let (given, made) = match self.given_at_iterable(source, target) {
                Ok(given) => given?,
                // (No answer: a relation that holds is kept.)
                Err(Undecided) => {
                    self.abandon_undecided();
                    return Some(Ternary::FALSE);
                }
            };
            // (An entry is made at each step, wherever else the map is held.)
            let saved = made.then(|| {
                let flowing = self.strict_check.flowing;
                self.enter_value_hold(false, flowing, false)
            });
            let related = self.is_related_to_ex(
                r,
                given,
                iterated,
                RecursionFlags::BOTH,
                report_errors,
                None,
                intersection_state,
            );
            if let Some(saved) = saved {
                self.leave_value_hold(saved);
            }
            return Some(related);
        }
        let container = self.prelude_container_base(source, container_name)?;
        // (A base class's reference holds the class's `this` too, past
        // the container's own type parameters.)
        let source_arguments = self.own_type_arguments(container)?;
        if source_arguments.len() != target_arguments.len() {
            return None;
        }
        let mut result = Ternary::TRUE;
        for (&held, &read) in source_arguments.iter().zip(target_arguments.iter()) {
            result &= self.is_related_to_ex(
                r,
                held,
                read,
                RecursionFlags::BOTH,
                report_errors,
                None,
                intersection_state,
            );
            if result == Ternary::FALSE {
                break;
            }
        }
        Some(result)
    }

    /// The type of what `source` gives at the prelude's `Iterable`
    /// `target` ([`Checker::hook_readonly_container_view`]): an array's or a
    /// tuple's element, which the array holds; of a `Map<K, V>` the entry
    /// `[K, V]`, as an array literal's type; and whether it is made as it is
    /// given. `None` for any other source, and where `Iterable` has another
    /// member than `iterator`, which the structural comparison then relates.
    fn given_at_iterable(
        &mut self,
        source: TypeId,
        target: TypeId,
    ) -> Result<Option<(TypeId, bool)>, Undecided> {
        let members = self.get_properties_of_type(target);
        let only = matches!(members.as_ref(), [only]
            if self.ast.names.text(&self.sym(*only).name) == ITERATOR_METHOD);
        if !only {
            return Ok(None);
        }
        if let Some(element) = self.iterated_of_array(source) {
            return Ok(Some((element, false)));
        }
        let Some(entry) = self.entry_of_map(source) else {
            return Ok(None);
        };
        // (Whose entries a subclass may hold.)
        if !self.gives_made_entries("Map", ITERATOR_METHOD)? {
            return Ok(None);
        }
        Ok(Some((self.create_array_literal_type(entry), true)))
    }

    /// The type `[K, V]` of the entries of `source`, a `Map` of the prelude's or
    /// its read-only view.
    pub(super) fn entry_of_map(&mut self, source: TypeId) -> Option<TypeId> {
        let map = self.map_like(source)?;
        let &[key, value] = self.own_type_arguments(map)?.as_slice() else {
            return None;
        };
        Some(self.create_tuple_type(&[key, value]))
    }

    /// `source` where it is the prelude's `ReadonlyMap`, whose values are
    /// maps alone: a script declares no `[Symbol.iterator]`, which it asks.
    pub(super) fn readonly_map(&mut self, source: TypeId) -> Option<TypeId> {
        let view = self.get_global_symbol("ReadonlyMap", SymbolFlags::TYPE, None);
        let generic = self.reference_target(source)?;
        (view.is_some() && self.ty(generic).symbol == view && self.declared_by_the_prelude(view))
            .then_some(source)
    }

    /// The reference a relation of `source` to a container's view reads
    /// (I-805, I-926): `source` itself where it is a reference to the
    /// prelude's container `name` ([`Checker::is_container_of`]); else,
    /// where `source` is a class's instance type, an interface or a
    /// reference to a generic one, whose base types are resolved, the base
    /// that one of them gives, instantiated as the pin's
    /// `resolveTypeReferenceMembers` instantiates it, and so on along the
    /// bases, at most [`MAX_BASE_CHAIN`] types. `None` where they reach
    /// none but through a type that declares an instance member of a name
    /// the container declares ([`Checker::overrides_container_member`]): an
    /// override's results are its own (an `iterator()` that gives a
    /// stored tuple), not the container's.
    pub(super) fn prelude_container_base(&mut self, source: TypeId, name: &str) -> Option<TypeId> {
        let container = self.get_global_symbol(name, SymbolFlags::TYPE, None);
        if container.is_nil() {
            return None;
        }
        self.container_base(source, name, |c, class| {
            !c.overrides_container_member(class, container)
        })
    }

    /// Whether `source` is a reference to the prelude's container `name`, or a
    /// class's instance type or an interface whose base types reach one, whatever
    /// members they declare.
    pub(super) fn extends_container(&mut self, source: TypeId, name: &str) -> bool {
        self.container_base(source, name, |_, _| true).is_some()
    }

    /// See [`Checker::prelude_container_base`]: along the bases of the classes
    /// and the interfaces that `follows` takes.
    fn container_base(
        &mut self,
        source: TypeId,
        name: &str,
        follows: impl Fn(&mut Self, SymbolId) -> bool,
    ) -> Option<TypeId> {
        let mut seen: FxHashSet<TypeId> = FxHashSet::default();
        let mut pending = vec![source];
        while let Some(current) = pending.pop() {
            if !seen.insert(current) {
                continue;
            }
            if seen.len() > MAX_BASE_CHAIN {
                return None;
            }
            let object_flags = self.ty(current).object_flags;
            let is_reference = object_flags.intersects(ObjectFlags::REFERENCE);
            let generic = if is_reference {
                self.reference_target(current)?
            } else {
                current
            };
            if self.is_container_of(generic, name) {
                return Some(current);
            }
            // (A class's base types are resolved before the pin relates
            // its instances, through its members; the strict check
            // resolves none, I-788. An instantiated base of a base is a
            // reference whose own members nothing resolved: its class's
            // base types are read.)
            let resolved = self
                .ty(generic)
                .data
                .as_interface_type()
                .is_some_and(|interface| interface.base_types_resolved);
            let declares = self.ty(generic).symbol;
            if !self
                .ty(generic)
                .object_flags
                .intersects(ObjectFlags::CLASS_OR_INTERFACE)
                || !resolved
                || declares.is_nil()
                || !follows(self, declares)
            {
                continue;
            }
            let bases = self.get_base_types_shared(generic);
            if !is_reference {
                pending.extend(bases.iter().rev().copied());
                continue;
            }
            let parameters = self
                .ty(generic)
                .data
                .as_interface_type()?
                .all_type_parameters
                .clone();
            let mut arguments = self.type_arguments_of(current).into_owned();
            if arguments.len() == parameters.len().saturating_sub(1) {
                arguments.push(current);
            }
            let mapper = self.new_type_mapper(&parameters, &arguments);
            for &base in bases.iter().rev() {
                let instantiated = self.instantiate_type(base, mapper);
                pending.push(self.get_type_with_this_argument(instantiated, current, false));
            }
        }
        None
    }

    /// Whether the generic type `generic` is the prelude's container `name`:
    /// a mutable one ([`Checker::is_invariant_container`]), or, of an
    /// array, the readonly one too, whose elements a view reads alike.
    fn is_container_of(&mut self, generic: TypeId, name: &str) -> bool {
        if name == ARRAY {
            return generic == self.global_array_type || generic == self.global_readonly_array_type;
        }
        if generic == self.global_array_type || !self.is_invariant_container(generic) {
            return false;
        }
        let symbol = self.ty(generic).symbol;
        symbol.is_some() && self.ast.names.text(&self.sym(symbol).name) == name
    }

    /// Whether the class or the interface `class` declares an instance
    /// member of a name the prelude's container `container` declares one of
    /// (I-805): by the binder's tables, which nothing resolves. One that
    /// declares a member of a computed name (bound late, past the tables) is
    /// taken to declare one. Kept per class and container.
    fn overrides_container_member(&mut self, class: SymbolId, container: SymbolId) -> bool {
        if let Some(&known) = self
            .strict_check
            .container_overrides
            .get(&(class, container))
        {
            return known;
        }
        let ast = self.ast;
        let late = self.sym(class).declarations.iter().any(|&declaration| {
            (is_class_like(ast, declaration)
                || declaration.kind(ast) == SyntaxKind::InterfaceDeclaration)
                && declaration.members(ast).iter().any(|member| {
                    let name = member.name(ast);
                    name.is_some() && name.kind(ast) == SyntaxKind::ComputedPropertyName
                })
        });
        let overrides = late || {
            // (A member's own, not a type parameter's or the
            // constructor's, which the tables hold too.)
            let declared = self.sym(container).members;
            self.symbols
                .iter(self.sym(class).members)
                .any(|(name, member)| {
                    self.sym(member).flags.intersects(MEMBER_FLAGS)
                        && self.symbols.get(declared, &name).is_some()
                })
        };
        self.strict_check
            .container_overrides
            .insert((class, container), overrides);
        overrides
    }

    /// The type arguments of the reference `t` for its generic type's own
    /// type parameters, without the `this` argument a base type's
    /// reference holds past them.
    fn own_type_arguments(&mut self, t: TypeId) -> Option<Vec<TypeId>> {
        let generic = self.reference_target(t)?;
        let interface = self.ty(generic).data.as_interface_type()?;
        let count = interface
            .all_type_parameters
            .len()
            .saturating_sub(usize::from(interface.this_type.is_some()));
        let arguments = self.get_type_arguments(t);
        arguments.get(..count).map(<[TypeId]>::to_vec)
    }

    /// The generic type the reference `t` instantiates.
    pub(super) fn reference_target(&self, t: TypeId) -> Option<TypeId> {
        self.ty(t)
            .data
            .as_type_reference()
            .map(|reference| reference.object.target)
            .filter(|target| target.is_some())
    }

    /// Whether the generic type `generic` is a mutable container whose
    /// type arguments relate invariantly (O-20): the global `Array`, or a
    /// global class of the prelude named in [`CONTAINERS`]. Kept per type.
    pub(super) fn is_invariant_container(&mut self, generic: TypeId) -> bool {
        if generic == self.global_array_type {
            return true;
        }
        if let Some(&known) = self.strict_check.containers.get(&generic) {
            return known;
        }
        let symbol = self.ty(generic).symbol;
        let invariant = symbol.is_some() && {
            let name = self.ast.names.text(&self.sym(symbol).name).to_string();
            CONTAINERS.contains(&name.as_str())
                && self.get_global_symbol(&name, SymbolFlags::TYPE, None) == symbol
                && self.declared_by_the_prelude(symbol)
        };
        self.strict_check.containers.insert(generic, invariant);
        invariant
    }

    /// Whether `source` is the apparent type of a primitive (`String`,
    /// `Number`, `Boolean`, `BigInt`, `Symbol` of the global scope), which
    /// the pin relates in a primitive's place (D-933): a primitive holds no
    /// member its type leaves out (it reads `undefined`), so it declares
    /// every optional member of row `optional-member-width` (O-33), as the
    /// brand pattern `string & { tag?: 1 }` relies on; and no write
    /// through an object view changes it (a write of a primitive's
    /// property throws a `TypeError` in a module), so rows
    /// `writable-member-invariance`, `readonly-member-view` and
    /// `index-variance` hold nothing of it (`"ab"` at `{ length: number }`).
    pub(super) fn is_primitive_apparent_type(&mut self, source: TypeId) -> bool {
        if source == self.global_string_type
            || source == self.global_number_type
            || source == self.global_boolean_type
        {
            return true;
        }
        let symbol = self.ty(source).symbol;
        if symbol.is_nil() {
            return false;
        }
        let name = match self.ast.names.text(&self.sym(symbol).name) {
            "BigInt" => "BigInt",
            "Symbol" => "Symbol",
            _ => return false,
        };
        self.get_global_symbol(name, SymbolFlags::TYPE, None) == symbol
    }

    /// Whether every declaration of `symbol` is the prelude's.
    pub(super) fn declared_by_the_prelude(&mut self, symbol: SymbolId) -> bool {
        let count = self.sym(symbol).declarations.len();
        count > 0
            && (0..count).all(|index| {
                let declaration = self
                    .sym(symbol)
                    .declarations
                    .get(index)
                    .copied()
                    .unwrap_or(Node::NIL);
                self.is_prelude_declaration(declaration)
            })
    }

    /// Row `array-invariance` (O-20) for a tuple's element: the pin
    /// related `held`, the element of `source` at a position, to `view`,
    /// the type of the mutable tuple `target` there (`related`). The
    /// strict assignability relates `view` back to `held`; a readonly
    /// tuple, and a literal's own array (D-933), relate as the pin's.
    pub(crate) fn hook_tuple_element_invariance(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        (source, target): (TypeId, TypeId),
        (held, view): (TypeId, TypeId),
        related: Ternary,
        (report_errors, intersection_state): (bool, IntersectionState),
    ) -> Ternary {
        if related == Ternary::FALSE
            || !self.member_hooks_run(r)
            || self.is_held_here(source)
            || self.is_readonly_tuple_target(target)
        {
            return related;
        }
        related
            & self.relate_back(
                r,
                held,
                view,
                ARRAY_INVARIANCE,
                report_errors,
                intersection_state,
            )
    }

    /// Row `array-invariance` (O-20) for tuples at a mutable array: the
    /// pin related `held`, the element type of the tuples `source`, to
    /// `view`, that of the array `target` (`related`). The strict
    /// assignability relates `view` back to `held`, unless `target` is
    /// readonly or `source` a literal's own array (D-933).
    pub(crate) fn hook_array_of_tuples_invariance(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        (source, target): (TypeId, TypeId),
        (held, view): (TypeId, TypeId),
        related: Ternary,
        report_errors: bool,
    ) -> Ternary {
        if related == Ternary::FALSE
            || !self.member_hooks_run(r)
            || self.is_readonly_array_type(target)
            || self.every_held_here(source)
        {
            return related;
        }
        related
            & self.relate_back(
                r,
                held,
                view,
                ARRAY_INVARIANCE,
                report_errors,
                IntersectionState::NONE,
            )
    }

    /// Whether `source`, or each member of a union `source`, is held only
    /// where the relation holds it ([`Checker::is_held_here`]).
    fn every_held_here(&mut self, source: TypeId) -> bool {
        let members = match &self.ty(source).data {
            TypeData::Union(union) => union.union_or_intersection.types.clone(),
            _ => return self.is_held_here(source),
        };
        members.iter().all(|&member| self.is_held_here(member))
    }

    /// Whether `prop` has a setter and no getter, so a read of it gives
    /// `undefined` (O-120): `prop` itself, or an intersection's where every
    /// part declares it so. A mapped type's member (`Readonly<T>`, `Pick`)
    /// is an ordinary property, which any value may give.
    fn has_setter_alone(&mut self, prop: SymbolId) -> bool {
        if self.is_setter_alone(prop) {
            return true;
        }
        let of = self
            .value_symbol_links
            .get_by_id(&self.symbols, prop)
            .containing_type;
        if of.is_nil() || !self.ty(of).flags.intersects(TypeFlags::INTERSECTION) {
            return false;
        }
        let parts = self.ty(of).types().to_vec();
        let name = self.sym(prop).name;
        let mut found = false;
        for part in parts {
            let member = self.get_property_of_type(part, &name);
            if member.is_nil() {
                continue;
            }
            if !self.is_setter_alone(member) {
                return false;
            }
            found = true;
        }
        found
    }

    /// Whether `prop` itself is an accessor with a setter and no getter.
    fn is_setter_alone(&self, prop: SymbolId) -> bool {
        let flags = self.sym(prop).flags;
        flags.intersects(SymbolFlags::SET_ACCESSOR)
            && !flags.intersects(SymbolFlags::GET_ACCESSOR | SymbolFlags::PROPERTY)
    }

    /// Whether `undefined` is not assignable to the type of `prop`.
    fn excludes_undefined(&mut self, prop: SymbolId) -> bool {
        let undefined = self.undefined_type;
        let read = self.get_type_of_symbol(prop);
        !self.is_type_assignable_to(undefined, read)
    }

    /// Row `setter-only-read` (O-120): whether `source_prop`, a property
    /// with a setter alone, is at a `target_prop` that reads (any other,
    /// readonly or a method too) at a type that holds no `undefined`,
    /// which the read gives. Not where a class redeclares a member a class
    /// it derives from defines, whose setter the class rules reject
    /// (O-156, O-159, O-166; an abstract auto-accessor too) or the pin does
    /// (TS2610); an abstract property defines nothing, and is this row's.
    fn is_unreadable_at(&mut self, source_prop: SymbolId, target_prop: SymbolId) -> bool {
        if !self.has_setter_alone(source_prop) || self.has_setter_alone(target_prop) {
            return false;
        }
        let declaration = self.sym(target_prop).value_declaration;
        let abstract_property = declaration.is_some()
            && is_property_declaration(self.ast, declaration)
            && has_abstract_modifier(self.ast, declaration)
            && !is_auto_accessor_property_declaration(self.ast, declaration);
        if !abstract_property {
            if self.is_redeclaration(source_prop, target_prop) {
                return false;
            }
        }
        self.excludes_undefined(target_prop)
    }

    /// The failure of [`Checker::is_unreadable_at`], or of its like at an
    /// index signature, at the type `view`: `undefined` is not assignable
    /// to it, under the property `prop` where the caller names none.
    fn report_unreadable(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        prop: Option<SymbolId>,
        view: TypeId,
        report_errors: bool,
    ) -> Ternary {
        let undefined = self.undefined_type;
        let args = FiredArgs::Types(undefined, view);
        // (A type's text only where it is reported.)
        if report_errors {
            let texts = self.fired_texts(&args);
            self.report_error(r, diag::Type_0_is_not_assignable_to_type_1, texts);
            if let Some(prop) = prop {
                let name = self.symbol_to_string(prop);
                self.report_error(r, diag::Types_of_property_0_are_incompatible, args![name]);
            }
        }
        self.fire(
            SETTER_ONLY_READ,
            diag::Type_0_is_not_assignable_to_type_1,
            args,
            report_errors,
        );
        Ternary::FALSE
    }

    /// Row `setter-only-read` (O-120) at an index signature, `target_info`,
    /// readonly or not, that takes the member `prop` of the source, whose
    /// type the pin related to the signature's (`related`): a property with
    /// a setter alone reads `undefined` through it. The caller reports the
    /// member's place.
    pub(crate) fn hook_setter_only_index(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        prop: SymbolId,
        target_info: IndexInfoId,
        related: Ternary,
        report_errors: bool,
    ) -> Ternary {
        if related == Ternary::FALSE || !self.member_hooks_run(r) || !self.has_setter_alone(prop) {
            return related;
        }
        let undefined = self.undefined_type;
        let view = self.index_info(target_info).value_type;
        if self.is_type_assignable_to(undefined, view) {
            return related;
        }
        self.report_unreadable(r, None, view, report_errors)
    }

    /// Rows `readonly-member-view` (O-22) and `writable-member-invariance`
    /// (O-21): the pin related the property `source_prop` of `source` to
    /// `target_prop`, the target's (`related`). In the strict assignability,
    /// where `target_prop` is writable: a readonly `source_prop` does not
    /// relate (a write through `target` would write it), and the type of
    /// `target_prop` is related back to `source_prop`'s (by
    /// `type_of_source`, the pin's reading of it there), as a value
    /// written through `target` is held at `source`. Before them, row
    /// `setter-only-read` (O-120, [`Checker::is_unreadable_at`]). A method is no
    /// writable place (its calls dispatch, D-933), and a fresh object
    /// literal's property is held there alone.
    pub(crate) fn hook_member_variance(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        (source_prop, target_prop): (SymbolId, SymbolId),
        type_of_source: &mut dyn FnMut(&mut Checker, SymbolId) -> TypeId,
        (related, hooks): (Ternary, MemberHooks),
        (report_errors, intersection_state): (bool, IntersectionState),
    ) -> Ternary {
        if related == Ternary::FALSE || !self.member_hooks_run(r) {
            return related;
        }
        if self.is_unreadable_at(source_prop, target_prop) {
            let view = self.get_type_of_symbol(target_prop);
            return self.report_unreadable(r, Some(target_prop), view, report_errors);
        }
        let later = self.hook_later_values(
            r,
            source,
            (source_prop, target_prop),
            report_errors,
            intersection_state,
        );
        if later == Ternary::FALSE {
            return later;
        }
        if self.sym(target_prop).flags.intersects(SymbolFlags::METHOD)
            || self.is_readonly_symbol(target_prop)
        {
            return related;
        }
        // (A readonly member is so wherever the value is held, a getter
        // alone of a literal written at the site, or a primitive's,
        // `length` of a string: O-22 before the exemptions of the
        // variance, D-933 (9); but a literal's own property that a const
        // assertion made readonly is a field no other place holds.)
        if !self.is_only_read()
            && self.is_readonly_symbol(source_prop)
            && !(self.is_held_here(source) && self.is_readonly_by_assertion(source_prop))
            && !self.is_a_copy(source)
        {
            // (A name's text only where it is reported, as a type's.)
            if report_errors {
                let name = self.symbol_to_string(target_prop);
                self.report_error(
                    r,
                    diag::Cannot_assign_to_0_because_it_is_a_read_only_property,
                    args![name],
                );
            }
            self.fire(
                READONLY_MEMBER_VIEW,
                diag::Cannot_assign_to_0_because_it_is_a_read_only_property,
                FiredArgs::Symbol(target_prop),
                report_errors,
            );
            return Ternary::FALSE;
        }
        if hooks.held == HeldMember::CheckedRedeclaration
            || self.is_held_here(source) && !self.may_keep_its_object(source)
            || self.is_primitive_apparent_type(source)
        {
            return related;
        }
        // (A value written through the target's place is of its write
        // type, and is held at the source's: an accessor pair's setter
        // may take more than its getter gives, `getWriteTypeOfSymbol`.)
        let held = match self.distinct_write_type(source_prop) {
            Some(write) => write,
            None => type_of_source(self, source_prop),
        };
        let partial = self.strict_null_checks
            && self
                .sym(target_prop)
                .check_flags
                .intersects(CheckFlags::PARTIAL);
        let declared = match self.distinct_write_type(target_prop) {
            Some(write) => write,
            None => self.get_non_missing_type_of_symbol(target_prop),
        };
        let view = self.add_optionality_ex(declared, false, partial);
        let back = self.relate_back(
            r,
            held,
            view,
            WRITABLE_MEMBER_INVARIANCE,
            report_errors,
            intersection_state,
        );
        if back == Ternary::FALSE && report_errors {
            let name = self.symbol_to_string(target_prop);
            self.report_error(r, diag::Types_of_property_0_are_incompatible, args![name]);
        }
        related & back
    }

    /// Whether `target`, a reference to a tuple type, is a readonly
    /// tuple's (the pin's tuple branch calls the hook; any other type is
    /// no readonly tuple).
    fn is_readonly_tuple_target(&self, target: TypeId) -> bool {
        self.ty(target)
            .data
            .as_type_reference()
            .map(|reference| reference.object.target)
            .filter(|tuple| tuple.is_some())
            .is_some_and(
                |tuple| matches!(&self.ty(tuple).data, TypeData::Tuple(tuple) if tuple.readonly),
            )
    }

    /// The write type of `prop`, an accessor pair's (its setter's
    /// parameter), where it differs from the type a read gives; else none.
    fn distinct_write_type(&mut self, prop: SymbolId) -> Option<TypeId> {
        if !self.sym(prop).flags.intersects(SymbolFlags::SET_ACCESSOR) {
            return None;
        }
        let write = self.get_write_type_of_symbol(prop);
        (write != self.get_type_of_symbol(prop)).then_some(write)
    }

    /// Whether `source_prop` redeclares `target_prop`, a member of the
    /// same name that a class it derives from declares, as row
    /// `field-redeclaration-narrowing` (O-163) checks it: a data field
    /// (a property or a parameter property, of an instance or static),
    /// whose read is checked at run time (`FieldNarrowingCheck`), or a
    /// static method, of a static side whose writes through a base's code
    /// the lowering refuses where they write a value the redeclaration
    /// excludes (I-577, INT-178). The operator decided such a program
    /// stays accepted, so the member's type relates as the pin's (D-933).
    /// A member of one class at the same class's (a generic class's
    /// instances) is no redeclaration; an accessor or an auto-accessor
    /// is none either (it is no storage O-163 checks).
    fn is_checked_redeclaration(&mut self, source_prop: SymbolId, target_prop: SymbolId) -> bool {
        let declaration = self.sym(source_prop).value_declaration;
        if declaration.is_nil() {
            return false;
        }
        let ast = self.ast;
        let field = is_property_declaration(ast, declaration)
            && !has_accessor_modifier(ast, declaration)
            || is_parameter_property_declaration(ast, declaration, declaration.parent(ast));
        let static_method = is_method_declaration(ast, declaration) && is_static(ast, declaration);
        if !field && !static_method {
            return false;
        }
        self.is_redeclaration(source_prop, target_prop)
    }

    /// Whether a class redeclares in `source_prop` the member `target_prop`
    /// of a class it derives from: one of the program, or one of the global
    /// scope, which may be rendered as an interface beside the value of its
    /// name (`Error`'s `message`, `RegExp`'s `source`).
    fn is_redeclaration(&mut self, source_prop: SymbolId, target_prop: SymbolId) -> bool {
        let source_class = self.get_declaring_class(source_prop);
        if source_class.is_nil() {
            return false;
        }
        let holder = self.get_parent_of_symbol(target_prop);
        let target_class = if self.is_class_symbol(holder) {
            self.get_declared_type_of_symbol(holder)
        } else {
            self.get_declaring_class(target_prop)
        };
        target_class.is_some()
            && source_class != target_class
            && self.has_base_type(source_class, target_class)
    }

    /// Rows `index-variance` (O-47) and `readonly-member-view` (O-22) at
    /// a mutable index signature of the target, `target_info`: the pin
    /// related `held`, of `source` (a member's type the signature takes,
    /// or an index signature's), to its type (`related`). In the strict
    /// assignability a readonly one (`readonly`) does not relate, as a
    /// write through the signature would write it, and the signature's
    /// type is related back to `held`, as a value written through it is
    /// held at the source. A readonly signature, and a fresh object
    /// literal's members (D-933), relate as the pin's. The caller reports
    /// the place (the member's, or the signatures') over the reason.
    pub(crate) fn hook_index_variance(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        (held, readonly): (TypeId, Option<ReadonlyHeld>),
        target_info: IndexInfoId,
        related: Ternary,
        (report_errors, intersection_state): (bool, IntersectionState),
    ) -> Ternary {
        if related == Ternary::FALSE
            || !self.member_hooks_run(r)
            || self.index_info(target_info).is_readonly
        {
            return related;
        }
        // (O-22 before the variance's exemptions, as in
        // [`Checker::hook_member_variance`].)
        let readonly = readonly.filter(|held| match held {
            ReadonlyHeld::Property(prop) => {
                !(self.is_held_here(source) && self.is_readonly_by_assertion(*prop))
            }
            ReadonlyHeld::IndexSignature => true,
        });
        if let Some(readonly) = readonly.filter(|_| !self.is_only_read()) {
            // (A type's text only where it is reported, as in
            // [`Checker::hook_optional_member_width`].)
            let (message, args) = match readonly {
                ReadonlyHeld::Property(prop) => (
                    diag::Cannot_assign_to_0_because_it_is_a_read_only_property,
                    FiredArgs::Symbol(prop),
                ),
                ReadonlyHeld::IndexSignature => (
                    diag::Index_signature_in_type_0_only_permits_reading,
                    FiredArgs::Type(source),
                ),
            };
            if report_errors {
                let texts = self.fired_texts(&args);
                self.report_error(r, message, texts);
            }
            self.fire(READONLY_MEMBER_VIEW, message, args, report_errors);
            return Ternary::FALSE;
        }
        if self.is_held_here(source) && !self.may_hold_unlisted(source, false)
            || self.is_primitive_apparent_type(source)
        {
            return related;
        }
        let view = self.index_info(target_info).value_type;
        // (A match array's `string` index signature is how a read by an index
        // is typed: an array of its elements is a view of it as its base
        // is, row `match-array-elements`, O-122.)
        if self.match_array_base(source).is_some_and(|base| {
            !self.is_readonly_array_type(base)
                && self.get_type_arguments(base).first() == Some(&view)
        }) {
            return related;
        }
        // (A tuple's elements are O-20's, the number index signature they
        // make too: `[number]` at `[number, string?]`.)
        let row = if self.is_tuple_type(source) {
            ARRAY_INVARIANCE
        } else {
            INDEX_VARIANCE
        };
        related & self.relate_back(r, held, view, row, report_errors, intersection_state)
    }

    /// [`Checker::hook_index_variance`] of the generic mapped type
    /// `source`, whose template `template` the pin related to the type of
    /// `target_info` (`related`): readonly where its declaration adds
    /// `readonly`, or where it maps the members of a type of its own
    /// (homomorphic) whose readonly modifiers it does not remove, as a
    /// member of that type may be readonly.
    pub(crate) fn hook_mapped_index_variance(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        (source, template): (TypeId, TypeId),
        target_info: IndexInfoId,
        related: Ternary,
        (report_errors, intersection_state): (bool, IntersectionState),
    ) -> Ternary {
        if related == Ternary::FALSE || !self.member_hooks_run(r) {
            return related;
        }
        let modifiers = self.get_mapped_type_modifiers(source);
        let readonly = modifiers.intersects(MappedTypeModifiers::INCLUDE_READONLY)
            || !modifiers.intersects(MappedTypeModifiers::EXCLUDE_READONLY)
                && self.get_homomorphic_type_variable(source).is_some();
        self.hook_index_variance(
            r,
            source,
            (template, readonly.then_some(ReadonlyHeld::IndexSignature)),
            target_info,
            related,
            (report_errors, intersection_state),
        )
    }

    /// Row `optional-member-width` (O-33): where the pin's relation of
    /// `source` to `target` does not require the target's optional
    /// members (`requireOptionalProperties`, the subtype relation's), the
    /// strict assignability does, as a member the source's type leaves
    /// out may hold a value of any type: a property of `target` that
    /// `source` lacks, reported (TS2324's reason), else none. A fresh
    /// object literal or an array literal held at the site (D-933), an
    /// object literal's type written in the site's value, the empty array
    /// literal the site writes and a primitive are exempt, but for a literal
    /// known by a name or a written type that may hold members its own does
    /// not list ([`Checker::may_hold_unlisted`]); a tuple is not
    /// (the pin's subtype relation exempts it, but a tuple at a tuple is
    /// the pin's arity check, and at an object type a view's write of an
    /// element it lacks is held past its length, D-933 (8)).
    pub(crate) fn hook_optional_member_width(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        target: TypeId,
        report_errors: bool,
    ) -> bool {
        if !self.member_hooks_run(r)
            || !self.may_hold_unlisted(source, true)
                && (self.is_held_here(source) || self.is_literal_value_type(source))
            || (self.strict_check.flowing
                || !self.strict_check.aliased
                    && !self.strict_check.below
                    && self.strict_check.empty_arrays == EmptyArrays::Here)
                && self.is_empty_array_literal_type(source)
        {
            return false;
        }
        let missing = self.get_unmatched_property(source, target, true, false);
        if missing.is_nil() || self.is_primitive_apparent_type(source) {
            return false;
        }
        // (A type's text is made where it is reported alone: printing it
        // resolves what the pin may not have, a function's return type.)
        if report_errors {
            let name = self.symbol_to_string(missing);
            let (source_text, _) = self.get_type_names_for_error_display(source, target);
            self.report_error(
                r,
                diag::Property_0_is_missing_in_type_1,
                args![name, source_text],
            );
        }
        self.fire(
            OPTIONAL_MEMBER_WIDTH,
            diag::Property_0_is_missing_in_type_1,
            FiredArgs::MissingIn(missing, source, target),
            report_errors,
        );
        true
    }

    /// Row `optional-member-width` (O-33, D-1210): whether the pin's shortcut
    /// that relates an empty object type to any mapped type of optional
    /// members (`Partial<Options>`) is not taken: in the strict assignability,
    /// where `source` lacks one of `target`'s members, which are then related
    /// as the same members written out are
    /// ([`Checker::hook_optional_member_width`]). A generic mapped type
    /// (`Partial<T>`) has none that are known, and an index signature
    /// (`Partial<Record<string, number>>`) none to lack, but takes no type that
    /// may hold a primitive ([`Checker::hook_empty_object_at_index`]).
    /// Nor is it taken in a cast's proof
    /// ([`Checker::hook_members_a_cast_adds`], D-1892).
    /// Where the members may not be resolved yet
    /// ([`Checker::hook_unresolved_members`]) the run is undecided.
    pub(crate) fn hook_partial_mapped_members(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        target: TypeId,
    ) -> bool {
        if !self.member_hooks_run(r) && !self.proves_a_cast(r)
            || self.is_generic_mapped_type(target)
        {
            return false;
        }
        self.hook_unresolved_members(Strictness::Strict, target, target)
            || self
                .get_unmatched_property(source, target, true, false)
                .is_some()
            || !self.get_index_infos_of_type(target).is_empty()
    }

    /// Whether the pin's shortcut for an empty array literal's type
    /// (`isEmptyArrayLiteralType`, related to any array) is not taken of
    /// `source`: in the strict assignability, in an aliased run (D-933, I-766) or
    /// where the site does not write the literal (`empty_arrays`, I-3538),
    /// where it is held at another place too.
    pub(crate) fn hook_aliased_empty_array(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
    ) -> bool {
        !self.strict_check.flowing
            && self.member_hooks_run(r)
            && (self.strict_check.aliased
                || self.strict_check.below
                || self.is_empty_array_elsewhere(source))
    }

    /// I-788 (D-933): whether a relation of the strict relater
    /// (`strictness`; a relation of the pin's own that one of its steps
    /// starts, a variance measure, is the pin's) that a hook relates back
    /// ([`Checker::relate_back`]) meets, for the structural comparison of
    /// `source` to `target`, an object type whose members are unresolved,
    /// outside a deferred site's check: resolving them where the pin's
    /// relation does not may change what the pin computes or reports, so
    /// the run is undecided and its site checked again as the source
    /// file's check ends.
    pub(crate) fn hook_unresolved_members(
        &mut self,
        strictness: Strictness,
        source: TypeId,
        target: TypeId,
    ) -> bool {
        if strictness != Strictness::Strict
            || self.strict_check.relating_back == 0
            || self.strict_check.deciding
        {
            return false;
        }
        let unresolved = |checker: &Self, t: TypeId| {
            !checker
                .ty(t)
                .object_flags
                .intersects(ObjectFlags::MEMBERS_RESOLVED)
        };
        if !unresolved(self, source) && !unresolved(self, target) {
            return false;
        }
        self.abandon_undecided();
        true
    }

    /// Before the pin's relation of `source` to `target` normalizes them
    /// (`isRelatedToEx`), in a relation of the strict relater
    /// (`strictness`, as [`Checker::hook_unresolved_members`]) the strict
    /// check relates back
    /// (`relate_back`, D-933) outside a deferred site's check: where
    /// either, or a member of either's union or intersection, is a class
    /// or an interface (or a reference to one) whose base types are not
    /// resolved yet, the run is undecided, as for unresolved members
    /// ([`Checker::hook_unresolved_members`], I-788): the normalization, a
    /// weak type's check or the members' resolution would resolve them,
    /// out of the pin's order, and could report a circularity the pin
    /// does not (TS2310). True where it is.
    pub(crate) fn hook_unresolved_bases(
        &mut self,
        strictness: Strictness,
        source: TypeId,
        target: TypeId,
    ) -> bool {
        if strictness != Strictness::Strict
            || self.strict_check.relating_back == 0
            || self.strict_check.deciding
        {
            return false;
        }
        let unresolved = |checker: &Self, t: TypeId| {
            let ty = checker.ty(t);
            if !ty.flags.intersects(TypeFlags::OBJECT) {
                return false;
            }
            let interface = if ty.object_flags.intersects(ObjectFlags::CLASS_OR_INTERFACE) {
                Some(t)
            } else if ty.object_flags.intersects(ObjectFlags::REFERENCE) {
                ty.data
                    .as_type_reference()
                    .map(|reference| reference.object.target)
            } else {
                return false;
            };
            interface
                .filter(|interface| interface.is_some())
                .is_some_and(|interface| {
                    checker
                        .ty(interface)
                        .data
                        .as_interface_type()
                        .is_some_and(|data| !data.base_types_resolved)
                })
        };
        // (A union's or an intersection's members whose bases are all
        // resolved stay so: the answer is kept, as the pin relates each
        // member of a union to the whole of another.)
        let mut any_unresolved = |checker: &mut Self, t: TypeId| {
            let members = match &checker.ty(t).data {
                TypeData::Union(union) => &union.union_or_intersection.types,
                TypeData::Intersection(intersection) => &intersection.union_or_intersection.types,
                _ => return unresolved(checker, t),
            };
            if checker.strict_check.bases_resolved.contains(&t) {
                return false;
            }
            let any = members.iter().any(|&member| unresolved(checker, member));
            if !any {
                checker.strict_check.bases_resolved.insert(t);
            }
            any
        };
        if !any_unresolved(self, source) && !any_unresolved(self, target) {
            return false;
        }
        self.abandon_undecided();
        true
    }

    /// How the value of a site, whose expressions are `values` (the
    /// relation's source is their type), is held besides at the site
    /// (D-933, I-766): one value that is an assignment's (through
    /// parentheses), whose target's type the strict check noted
    /// ([`Checker::note_assignment_target`]), is held at that type; a
    /// value an assignment's value is part of (through parentheses, a
    /// conditional's branches, a logical operator's operands, a comma's
    /// last, an assertion's operand, a spread), or of an assignment whose
    /// target the check did not note, is aliased; so is one that reads a
    /// variable of the pin's automatic type (an evolving array, `let
    /// x;`), whose flow gives it the type of a literal written at its
    /// assignment, fresh, that the variable holds too
    /// ([`Checker::reads_automatic_variable`]). A value of which an
    /// assignment's value is only an element or a property's value of a
    /// literal written there (`[(a = [])]`, `{ q: (o = { p: 2 }) }`), is
    /// held below the assignment alone (I-809): the enclosing literal is
    /// the site's, as a write through its slot replaces the slot and
    /// never reaches the assignment's target. The walk visits each node of
    /// the value's literal structure once, and stops at an assignment.
    pub(super) fn value_hold(&mut self, values: &[Node]) -> ValueHold {
        let ast = self.ast;
        // (A call's `this` of no argument, as `g()` of a `g(this: T)`,
        // has no value node.)
        let values: Vec<Node> = values.iter().copied().filter(|v| v.is_some()).collect();
        if let [only] = values[..] {
            let value = skip_parentheses(ast, only);
            if self.is_aliasing_assignment(value) {
                return self
                    .strict_check
                    .assignment_targets
                    .get(&value)
                    .map_or(ValueHold::Aliased, |&target| ValueHold::Assigned(target));
            }
        }
        let mut hold = ValueHold::Here;
        for value in values {
            match self.spine_holds_elsewhere(value) {
                SpineHold::Here => {}
                SpineHold::Assignment => hold = ValueHold::Below,
                SpineHold::Automatic => return ValueHold::Aliased,
            }
        }
        hold
    }

    /// What the spine below `root` holds besides at its site
    /// ([`Checker::value_hold`]): an assignment's value written as a part
    /// of a literal (an element, a property's value, through parentheses)
    /// that no member read of the value may select, or one elsewhere or a
    /// read of a variable of the pin's automatic
    /// type; kept by the node: a site met inside another's value gives the
    /// enclosing one its answer, so each node is walked once.
    fn spine_holds_elsewhere(&mut self, root: Node) -> SpineHold {
        if let Some(&known) = self.strict_check.spine_holds.get(&root) {
            return known;
        }
        let ast = self.ast;
        // (Each node with whether it is a literal's part, an element of an
        // array literal or a property's value, through parentheses; and
        // whether a member read of the value holds it, which may read that
        // part, `[(o = { p: 1 })][0]`: a part's assignment there is the
        // value's own.)
        let mut pending = vec![(root, false, false)];
        let mut held = SpineHold::Here;
        while let Some((node, part, read)) = pending.pop() {
            if node != root
                && let Some(&known) = self.strict_check.spine_holds.get(&node)
            {
                match known {
                    SpineHold::Here => continue,
                    SpineHold::Assignment if !read => {
                        held = SpineHold::Assignment;
                        continue;
                    }
                    SpineHold::Assignment | SpineHold::Automatic => {
                        held = SpineHold::Automatic;
                        break;
                    }
                }
            }
            match node.kind(ast) {
                SyntaxKind::ParenthesizedExpression => {
                    pending.push((node.expression(ast), part, read));
                }
                SyntaxKind::AsExpression
                | SyntaxKind::SatisfiesExpression
                | SyntaxKind::TypeAssertionExpression
                | SyntaxKind::NonNullExpression
                | SyntaxKind::SpreadElement
                | SyntaxKind::SpreadAssignment => pending.push((node.expression(ast), false, read)),
                // (A member read of a value is part of it: of a literal an
                // assignment's value is, or one is part of, `(o = { q: {
                // p: 1 } }).q`, held there too.)
                // (A primitive read of it is a copy.)
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                    if !self.reads_a_primitive(node) {
                        pending.push((node.expression(ast), false, true));
                    }
                }
                SyntaxKind::ConditionalExpression => {
                    pending.push((node.when_true(ast), false, read));
                    pending.push((node.when_false(ast), false, read));
                }
                SyntaxKind::BinaryExpression => {
                    if self.is_aliasing_assignment(node) {
                        if part && !read {
                            held = SpineHold::Assignment;
                            continue;
                        }
                        held = SpineHold::Automatic;
                        break;
                    }
                    match node.operator_token(ast).kind(ast) {
                        SyntaxKind::AmpersandAmpersandToken
                        | SyntaxKind::BarBarToken
                        | SyntaxKind::QuestionQuestionToken => {
                            pending.push((node.left(ast), false, read));
                            pending.push((node.right(ast), false, read));
                        }
                        SyntaxKind::CommaToken => pending.push((node.right(ast), false, read)),
                        _ => {}
                    }
                }
                SyntaxKind::ArrayLiteralExpression => {
                    pending.extend(
                        node.elements(ast)
                            .iter()
                            .map(|element| (element, true, read)),
                    );
                }
                SyntaxKind::ObjectLiteralExpression => {
                    for property in node.properties(ast).iter() {
                        match property.kind(ast) {
                            SyntaxKind::PropertyAssignment => {
                                pending.push((property.initializer(ast), true, read));
                            }
                            SyntaxKind::SpreadAssignment => pending.push((property, false, read)),
                            SyntaxKind::ShorthandPropertyAssignment => {
                                pending.push((property.name(ast), false, read));
                            }
                            _ => {}
                        }
                    }
                }
                _ => {
                    if self.reads_automatic_variable(node) {
                        held = SpineHold::Automatic;
                        break;
                    }
                }
            }
        }
        self.strict_check.spine_holds.insert(root, held);
        held
    }

    /// Whether the member that `node`, a member read, resolved to is declared of
    /// primitives alone, whose read is a copy that nothing else holds. By the
    /// type the pin resolved for it (a resolution here could report a
    /// circularity the pin does not).
    fn reads_a_primitive(&self, node: Node) -> bool {
        self.symbol_node_links
            .try_get(node)
            .map(|links| links.resolved_symbol)
            .filter(|member| member.is_some())
            .and_then(|member| self.value_symbol_links.try_get_without_id(member))
            .map(|links| links.resolved_type)
            .is_some_and(|ty| ty.is_some() && self.is_all_primitive(ty))
    }

    /// Whether `node` reads a variable of the pin's automatic type (`let
    /// x;`, an evolving array's `const xs = [];`), through property and
    /// element accesses: its flow type is its assignment's, a fresh
    /// literal's or an array literal's, which the variable holds.
    pub(super) fn reads_automatic_variable(&self, node: Node) -> bool {
        let ast = self.ast;
        let mut root = node;
        loop {
            match root.kind(ast) {
                SyntaxKind::PropertyAccessExpression
                | SyntaxKind::ElementAccessExpression
                | SyntaxKind::ParenthesizedExpression
                | SyntaxKind::NonNullExpression => root = root.expression(ast),
                SyntaxKind::Identifier => break,
                _ => return false,
            }
            if root.is_nil() {
                return false;
            }
        }
        let Some(symbol) = self
            .symbol_node_links
            .try_get(root)
            .map(|links| links.resolved_symbol)
            .filter(|symbol| {
                symbol.is_some() && self.sym(*symbol).flags.intersects(SymbolFlags::VARIABLE)
            })
        else {
            return false;
        };
        // (The type the pin resolved for the variable, as it read it: a
        // resolution here could report a circularity the pin does not.)
        self.value_symbol_links
            .try_get_without_id(symbol)
            .map(|links| links.resolved_type)
            .is_some_and(|declared| {
                declared.is_some()
                    && (declared == self.auto_type || declared == self.auto_array_type)
            })
    }

    /// Whether `node` is an assignment whose value is a value it stores
    /// (`=`, `&&=`, `||=`, `??=`): held by its target as by the place its
    /// value is held at (I-766).
    pub(super) fn is_aliasing_assignment(&self, node: Node) -> bool {
        let ast = self.ast;
        node.kind(ast) == SyntaxKind::BinaryExpression
            && matches!(
                node.operator_token(ast).kind(ast),
                SyntaxKind::EqualsToken
                    | SyntaxKind::AmpersandAmpersandEqualsToken
                    | SyntaxKind::BarBarEqualsToken
                    | SyntaxKind::QuestionQuestionEqualsToken
            )
    }

    /// The relation of a site reported at `error_node`, to `target`: where
    /// `error_node` is the target of an assignment (`checkAssignmentOperator`
    /// relates its value there), the assignment's value is held at
    /// `target` too, noted for a site whose value it is
    /// ([`Checker::value_hold`]).
    pub(super) fn note_assignment_target(&mut self, error_node: Node, target: TypeId) {
        let ast = self.ast;
        let assignment = error_node.parent(ast);
        // (A target of `any`, an evolving variable's, holds no type the
        // value is checked by, and a destructuring pattern holds its
        // value's parts at the types of its own targets: the value is
        // aliased.)
        if assignment.is_some()
            && self.is_aliasing_assignment(assignment)
            && assignment.left(ast) == error_node
            && !matches!(
                error_node.kind(ast),
                SyntaxKind::ArrayLiteralExpression | SyntaxKind::ObjectLiteralExpression
            )
            && !self.ty(target).flags.intersects(TypeFlags::ANY)
        {
            self.strict_check
                .assignment_targets
                .insert(assignment, target);
        }
    }

    /// A site's runs of the strict check begin: an aliased value's run
    /// (`aliased`) holds no literal's exemption. The state to give back to
    /// [`Checker::leave_value_hold`].
    pub(super) fn enter_value_hold(
        &mut self,
        aliased: bool,
        flowing: bool,
        below: bool,
    ) -> SavedHold {
        let saved = SavedHold {
            aliased: self.strict_check.aliased,
            flowing: self.strict_check.flowing,
            below: self.strict_check.below,
        };
        self.strict_check.aliased = aliased;
        self.strict_check.flowing = flowing;
        self.strict_check.below = below;
        saved
    }

    /// The runs [`Checker::enter_value_hold`] began end.
    pub(super) fn leave_value_hold(&mut self, saved: SavedHold) {
        self.strict_check.aliased = saved.aliased;
        self.strict_check.flowing = saved.flowing;
        self.strict_check.below = saved.below;
    }

    /// Whether `values`, a site's, is the value of an assignment whose
    /// own value is used on where no site holds it (D-933, I-766): the
    /// literal is held at the target and by the use, as `[(o = { p: 1
    /// })]`, `(o = { q: { p: 1 } }).q`, `const v = (o = { p: 1 })` or `()
    /// => (o = { p: 1 })`, so the assignment's site holds no literal's
    /// exemption. Fail-safe: every use but those that discard the value
    /// (an expression statement, a comma's left operand, a `for`'s
    /// clauses, `void`, `typeof`, a prefix operator, a condition, an
    /// operand of an operator that reads it) and those of a site whose
    /// hold relates the assignment's target type
    /// ([`Checker::decided_hold`]): a declaration's of a written type, a
    /// call's argument, the return of a function of a written return type,
    /// another assignment's to a place of no automatic type. The walk
    /// climbs the parents of the value, each once.
    pub(super) fn is_flowing_assignment_value(&self, values: &[Node]) -> bool {
        let ast = self.ast;
        let [value] = values else {
            return false;
        };
        let mut child = *value;
        if child.is_nil() {
            return false;
        }
        let mut parent = child.parent(ast);
        while parent.is_some() && parent.kind(ast) == SyntaxKind::ParenthesizedExpression {
            child = parent;
            parent = parent.parent(ast);
        }
        if parent.is_nil() || !self.is_aliasing_assignment(parent) || parent.right(ast) != child {
            return false;
        }
        // (A default of a pattern's target is held there alone: the pattern's
        // own value is what it takes apart.)
        if is_in_a_pattern(ast, parent) {
            return false;
        }
        let object_value =
            skip_parentheses(ast, child).kind(ast) == SyntaxKind::ObjectLiteralExpression;
        child = parent;
        loop {
            let parent = child.parent(ast);
            if parent.is_nil() {
                return false;
            }
            return match parent.kind(ast) {
                SyntaxKind::ParenthesizedExpression => {
                    child = parent;
                    continue;
                }
                SyntaxKind::ExpressionStatement
                | SyntaxKind::VoidExpression
                | SyntaxKind::TypeOfExpression
                | SyntaxKind::PrefixUnaryExpression
                | SyntaxKind::IfStatement
                | SyntaxKind::WhileStatement
                | SyntaxKind::DoStatement
                | SyntaxKind::ForStatement => false,
                SyntaxKind::ConditionalExpression => parent.condition(ast) != child,
                // (A comma's last and a logical operator's operands are its
                // value; another assignment's site holds it, unless its
                // place is of the pin's automatic type, which takes the
                // value's own; any other operator reads it.)
                SyntaxKind::BinaryExpression => match parent.operator_token(ast).kind(ast) {
                    SyntaxKind::CommaToken => parent.right(ast) == child,
                    SyntaxKind::AmpersandAmpersandToken
                    | SyntaxKind::BarBarToken
                    | SyntaxKind::QuestionQuestionToken => true,
                    _ => {
                        self.is_aliasing_assignment(parent)
                            && self.reads_automatic_variable(parent.left(ast))
                    }
                },
                SyntaxKind::VariableDeclaration
                | SyntaxKind::Parameter
                | SyntaxKind::PropertyDeclaration => {
                    parent.initializer(ast) != child || parent.type_(ast).is_nil()
                }
                SyntaxKind::CallExpression | SyntaxKind::NewExpression => {
                    parent.expression(ast) == child
                }
                SyntaxKind::ReturnStatement => {
                    let function = get_containing_function(ast, parent);
                    function.is_nil() || function.type_(ast).is_nil()
                }
                SyntaxKind::ArrowFunction => {
                    parent.body(ast) != child || parent.type_(ast).is_nil()
                }
                // (An object literal written as an element of an array
                // literal, or as a property's value of an object literal, is
                // held as the enclosing literal is: the use is its, whose
                // own site relates the object literal below the assignment
                // at its slot and at its target's type, as here,
                // `enter_assigned_hold`, I-809. An array literal's type
                // names no node there: its site is aliased.)
                SyntaxKind::ArrayLiteralExpression if object_value => {
                    child = parent;
                    continue;
                }
                SyntaxKind::PropertyAssignment
                    if object_value && parent.initializer(ast) == child =>
                {
                    child = parent.parent(ast);
                    if child.is_nil() {
                        return true;
                    }
                    continue;
                }
                _ => true,
            };
        }
    }
}
