//! The copies of a value that TypeScript types as more than JavaScript makes
//! (PRF-061, D-1169): rules of the layer after the check (D-231), which only
//! add their errors in `submilli` mode, each with its repair. A spread into
//! an object literal (`{ ...v }`), an object rest (`const { a, ...r } = v`)
//! and `Object.assign` copy a value's own enumerable properties into a plain
//! object. TypeScript drops a class's methods and accessors from the copy of
//! a value of the class's own type, and of nothing else:
//!
//! - **O-118**, row `spread-built-in`, and **O-134**, row
//!   `spread-built-in-instance`: a spread of an array, a tuple or a value
//!   the runtime makes (`Map`, `RegExp`, `Error`), whose members are on its
//!   prototype or not enumerable (STC0173).
//! - **O-133**, row `generic-spread`, and **O-146**, row `generic-rest`: a
//!   spread or a rest of a value of a type parameter whose bound admits a
//!   primitive, an array or a function ([`bounds`]), which TypeScript types
//!   as the type parameter itself (STC0174).
//! - **O-158**, row `this-spread`, with **O-162**, row
//!   `this-mapped-spread`: a spread of a value of a class's `this` type,
//!   typed as `this`; or of a mapped type over `this` that keeps a member
//!   of the class that is not spreadable (`isSpreadableProperty`: a method
//!   or an accessor), not optional ([`instances`]). **O-181**, row
//!   `this-mapped-rest`: an object rest of such a type, but for the members
//!   its pattern reads (STC0037, as the rest of this family).
//! - **O-168**, row `generic-instance-spread`: a spread of a value of a type
//!   parameter, another generic type or a mapped type over one, whose bound
//!   is a class's instance, or a mapped type over `this` as above.
//! - **O-169**, row `interface-instance-spread`: a spread of a value whose
//!   type or bound is an interface that declares a method or an accessor,
//!   not optional; and an `Object.assign` of such a source, where the
//!   call's value is used and its target has no such member.
//! - **O-182**, row `object-instance-spread`: a spread of a value of another
//!   object type, where the value may be an instance of a class of the
//!   program whose method or accessor a property of the type takes.
//! - **O-579**, row `interface-function-property-spread`: O-182's rule for a
//!   value of an interface, whose property of a function type may be a
//!   class's method.
//! - **O-580**, row `built-in-subclass-spread`: a spread of an instance whose
//!   class extends a built-in (`class E2 extends Error`), typed with what the
//!   built-in declares and the class does not declare again (STC0173).
//! - **O-578**, row `instance-rest`: the rules of O-118, O-134, O-169 and
//!   O-182, with O-579's and O-580's, at an object rest, but for the members
//!   its pattern reads (D-1482).
//! - **O-582**, row `object-assign-held-instance`: O-182's rule at a source
//!   of `Object.assign` whose value is used.
//! - **O-174**, row `object-assign-member-type`: an `Object.assign` whose
//!   source's property the target's member of its name does not take
//!   ([`assign`]; STC0175). **O-581**, row `object-assign-index-source`: the
//!   same of a source's index signature and the members its key may name;
//!   **O-594**, row `object-assign-inferred-source`: of a property that a
//!   call gives and that may be `undefined` or `null`.
//!
//! - **O-638**, row `built-in-interface-copy`: a spread or an object rest of
//!   a value of an interface that extends a built-in's, or of a mapped type of
//!   a built-in's, of such an interface or of O-580's class (STC0173;
//!   [`built_ins`]).
//! - **O-637**, row `object-assign-parameter-built-in`: a source of
//!   `Object.assign` of a type parameter for which a call gives an array, a
//!   built-in's value or an instance of O-580's class ([`instantiations`]).
//!
//! What it does not own: the type of a call of `Object.assign` (the
//! checker's `hook_object_assign`, O-215 to O-217), a spread argument of a
//! call (`spread_rules`), and what the checker reports of the same copies.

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

mod assign;
mod bounds;
mod built_ins;
mod findings;
mod instances;
mod instantiations;
mod rests;

pub(crate) use assign::{Replaced, is_mistyped_at, replaced_method, replaced_methods};

use std::collections::VecDeque;
use std::rc::Rc;

use rustc_hash::{FxHashMap, FxHashSet};
use submilli_front_end::Span;
use submilli_front_end::compiler_error::CompilerFailure;

use crate::ast::{Ast, has_syntactic_modifier, skip_parentheses};
use crate::diagnostic::Diagnostic;
use crate::prelude::{
    Checker, ModifierFlags, Name, Node, ObjectFlags, SignatureId, SymbolFlags, SymbolId,
    SyntaxKind, TypeFlags, TypeId, is_numeric_literal_name, is_var_const,
};
use crate::program::{CheckerPool, Program};
use crate::quoting::shortened;
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::{Files, text_of};
use crate::span_sets::Inners;
use crate::type_parts::{recorded_type, union_members};
use built_ins::BuiltIns;
use findings::{Finding, misfit_finding};
use instances::{InstanceMember, Instances, enclosing_this_types};
use instantiations::{Given, Giving, Instantiations};

/// The errors of the caller's sources, in the caller's order and by
/// position in each; none of a copy the pin reports an error within
/// (`pin_errors`).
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
    let mut rules = Rules {
        checker,
        ast,
        roots: files.roots().collect(),
        instances: Instances::default(),
        built_ins: BuiltIns::default(),
        instantiations: None,
        given: FxHashMap::default(),
        lists_left: MAX_LISTS_WITHIN,
        unsure: FxHashMap::default(),
    };
    let mut diagnostics = Vec::new();
    for root in files.roots() {
        let mut found: Vec<(Span, Finding)> = Vec::new();
        // An explicit stack: a source nests as deep as the parser allows.
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
            for (at, finding) in rules.findings(root, node) {
                let start = get_token_pos_of_node(ast, at, root, false);
                let span = files.span(root, start, at.end(ast))?;
                if !pin_errors.any_within(span) {
                    found.push((span, finding));
                }
            }
        }
        found.sort_by_key(|(span, _)| (span.start, span.end));
        diagnostics.extend(found.into_iter().map(|(span, finding)| {
            Diagnostic::stc(finding.code, span, finding.message)
                .with_rule(finding.row)
                .with_note(finding.help)
        }));
    }
    Ok(diagnostics)
}

/// How a value is copied.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Form {
    /// A spread into an object literal.
    Spread,
    /// An object rest.
    Rest,
    /// A source of `Object.assign`.
    Assign,
}

/// A copy that the rules judge.
struct Copied<'n> {
    form: Form,
    /// The node of the copy, by which the classes around it are found.
    at: Node,
    /// The value copied, where one expression gives it.
    value: Option<Node>,
    /// The names that the copy's type does not have from the value: those a
    /// rest's pattern reads, and an assign's target has.
    left_out: &'n FxHashSet<Name>,
    /// Whether the value is what a call gives a type parameter: of an
    /// interface's, a class's instance alone is looked for (O-582), and its
    /// methods tell of none (O-169, `Proposed`, O-671).
    is_given: bool,
}

impl<'n> Copied<'n> {
    /// The source `at` of an `Object.assign` whose target has the members
    /// `of_target`.
    fn source(at: Node, of_target: &'n FxHashSet<Name>) -> Self {
        Self {
            form: Form::Assign,
            at,
            value: Some(at),
            left_out: of_target,
            is_given: false,
        }
    }
}

/// Why the copy of a value is not of the type TypeScript gives it.
enum Lost {
    /// The value is of a class's `this` type (`mapped`: of a mapped type
    /// over it), typed so.
    This { mapped: bool },
    /// The value is one the runtime makes, or an array.
    BuiltIn(TypeId),
    /// The value is an instance whose class extends a built-in, which
    /// declares `member`.
    Inherited { instance: TypeId, member: SymbolId },
    /// The value is of the type `held`, an interface that extends a built-in's
    /// or a mapped type of one, which has `member`.
    OfBuiltIn { held: TypeId, member: SymbolId },
    /// The value is of an interface that declares `member`.
    Interface { interface: TypeId, member: SymbolId },
    /// The value is of an object type, or of an interface of no method
    /// (`of_interface`), and may be an instance.
    Instance {
        found: InstanceMember,
        of_interface: bool,
    },
    /// The value is of a generic type whose bound is `bound`, a class's
    /// instance or a mapped type over one.
    BoundInstance { bound: TypeId },
    /// The value is of the type parameter `parameter`, which may be
    /// `admitted`.
    Bound {
        parameter: TypeId,
        admitted: &'static str,
    },
}

impl Lost {
    /// The member that the copy may lack, where one is named.
    fn member(&self) -> Option<SymbolId> {
        match *self {
            Self::Inherited { member, .. }
            | Self::OfBuiltIn { member, .. }
            | Self::Interface { member, .. } => Some(member),
            Self::Instance { found, .. } => Some(found.member),
            Self::This { .. }
            | Self::BuiltIn(_)
            | Self::BoundInstance { .. }
            | Self::Bound { .. } => None,
        }
    }
}

/// The member that a copy lacks of a value that a call gives a type parameter.
#[derive(Clone, Copy)]
enum GivenMember {
    /// The value is a class's instance.
    OfInstance(InstanceMember),
    /// The value is of the type `held`, an interface or an object type that an
    /// instance is of, and no literal makes it.
    OfHeld { held: TypeId, member: SymbolId },
    /// The runtime makes the value, of the type `built_in`, or what it extends.
    OfBuiltIn { built_in: TypeId, member: SymbolId },
}

/// The generic calls within one another that a type is followed through at
/// most: a function that gives itself a type of its own type parameter would
/// have no end.
const MAX_CALLS_WITHIN: usize = 32;

/// The lists of types that the calls within one another give a source and the
/// arguments beside it, of which a method is looked for at most: two calls in
/// each function of a chain double them. Past it the source is TypeScript's.
const MAX_GIVEN_LISTS: usize = 256;

/// The lists that calls within calls give, of all sources of a program at
/// most: each `Object.assign` of a chain of functions asks for its own.
const MAX_LISTS_WITHIN: usize = 2048;

/// The arguments of an `Object.assign` beside one of its sources: the target
/// first, then the other sources.
#[derive(Default)]
struct Beside {
    types: Vec<TypeId>,
    /// Whether an object literal makes the value of each, which is then no
    /// instance.
    made: Vec<bool>,
}

/// `values` but for the one at `position`.
fn without<T: Copy>(values: &[T], position: usize) -> Vec<T> {
    (0..)
        .zip(values)
        .filter(|&(at, _)| at != position)
        .map(|(_, &value)| value)
        .collect()
}

/// `first` and `rest`, one after the other.
fn with_first(first: TypeId, rest: &[TypeId]) -> Vec<TypeId> {
    std::iter::once(first).chain(rest.iter().copied()).collect()
}

/// A part of a copied value's type.
#[derive(Clone, Copy)]
struct Part {
    ty: TypeId,
    /// The intersection that it is a part of, or itself: the type that a value
    /// must be of to be held at it.
    within: TypeId,
    /// Whether it is reached through a generic type's bound.
    bound: bool,
    /// Whether the copy keeps its type whole, as TypeScript types the copy
    /// of a generic value.
    whole: bool,
}

/// The rules' state over one program.
struct Rules<'r, 'c, 'a> {
    checker: &'r mut Checker<'c>,
    ast: &'a Ast,
    /// The caller's files.
    roots: Vec<Node>,
    instances: Instances,
    built_ins: BuiltIns,
    /// What the caller's calls give for a type parameter, once asked for.
    instantiations: Option<Instantiations>,
    /// The member that the copy of what a call gives lacks, by the types of a
    /// source and of the arguments beside it, with which of these a literal
    /// makes ([`Rules::member_given`]).
    given: FxHashMap<(Vec<TypeId>, Vec<bool>), Option<GivenMember>>,
    /// What is left of [`MAX_LISTS_WITHIN`].
    lists_left: usize,
    /// By the type of a source, [`Rules::unsure_names`].
    unsure: FxHashMap<TypeId, Rc<FxHashSet<Name>>>,
}

impl Rules<'_, '_, '_> {
    /// The errors of `node`, of the source `root`, each with the node it is
    /// at.
    fn findings(&mut self, root: Node, node: Node) -> Vec<(Node, Finding)> {
        let ast = self.ast;
        match node.kind(ast) {
            SyntaxKind::SpreadAssignment if !rests::is_assigned_pattern(ast, node.parent(ast)) => {
                let spread = self.spread(node.expression(ast));
                spread.map(|finding| (node, finding)).into_iter().collect()
            }
            SyntaxKind::SpreadAssignment | SyntaxKind::BindingElement => {
                let rest = self.rest(node);
                rest.map(|finding| (node, finding)).into_iter().collect()
            }
            SyntaxKind::CallExpression => self.assign(root, node),
            _ => Vec::new(),
        }
    }

    /// The error of the spread of `value` into an object literal.
    fn spread(&mut self, value: Node) -> Option<Finding> {
        let ty = recorded_type(self.checker, value)?;
        self.checker.begin_query();
        let lost = self.lost(
            ty,
            &Copied {
                form: Form::Spread,
                at: value,
                value: Some(value),
                left_out: &FxHashSet::default(),
                is_given: false,
            },
        )?;
        Some(self.spread_finding(ty, lost))
    }

    /// The error of the object rest `node`, if it is one.
    fn rest(&mut self, node: Node) -> Option<Finding> {
        let ast = self.ast;
        let rests::Rest {
            source,
            value,
            left_out,
        } = rests::rest(self.checker, ast, node)?;
        self.checker.begin_query();
        for part in self.parts(source) {
            if self.is_type_parameter(part) {
                let bound = self.bound_of(part);
                // (A rest of `undefined` or `null` throws: it gives no copy.)
                if let Some(admitted) = bounds::admitted(self.checker, self.ast, bound, true) {
                    return Some(self.generic(("generic-rest", "rest"), part, admitted));
                }
            } else if self.is_mapped_over_this(part, node, &left_out) {
                return Some(Finding::class_form(
                    "this-mapped-rest",
                    "an object rest of `this` copies its own fields only, not its class's methods"
                        .to_string(),
                    "copy the fields by name, or take the rest of a value typed by an interface of the fields",
                ));
            }
        }
        let lost = self.lost(
            source,
            &Copied {
                form: Form::Rest,
                at: node,
                value,
                left_out: &left_out,
                is_given: false,
            },
        )?;
        self.rest_finding(source, lost)
    }

    /// The errors of the call `node`, of the source `root`, where it is one
    /// of `Object.assign`.
    fn assign(&mut self, root: Node, node: Node) -> Vec<(Node, Finding)> {
        let ast = self.ast;
        let Some(signature) = self
            .checker
            .typed_facts()
            .expression(node)
            .and_then(|facts| facts.signature)
        else {
            return Vec::new();
        };
        if !self.checker.is_object_assign(signature) {
            return Vec::new();
        }
        self.checker.begin_query();
        let mut found: Vec<(Node, Finding)> = assign::misfits(self.checker, ast, node, signature)
            .into_iter()
            .map(|misfit| (misfit.at, misfit_finding(ast, root, &misfit)))
            .collect();
        if !self.checker.signature_has_rest_parameter(signature)
            && !crate::lowering::is_dropped(ast, node)
        {
            found.extend(self.held_sources(node, signature));
        }
        found
    }

    /// The errors of the sources of the call `node` of `Object.assign`,
    /// resolved to `signature`, each held at a type of a method that is its
    /// class's and that no other argument gives the value: the call's value is
    /// typed with it.
    fn held_sources(&mut self, node: Node, signature: SignatureId) -> Vec<(Node, Finding)> {
        let arguments: Vec<TypeId> = (0..self.checker.get_parameter_count(signature))
            .map(|position| self.checker.get_type_at_position(signature, position))
            .collect();
        let made: Vec<bool> = (0..arguments.len())
            .map(|position| {
                assign::argument_at(self.ast, node, position)
                    .is_some_and(|at| is_made_by_literal(self.checker, self.ast, at))
            })
            .collect();
        let mut found = Vec::new();
        for (position, &source) in arguments.iter().enumerate().skip(1) {
            let Some(at) = assign::argument_at(self.ast, node, position) else {
                break;
            };
            self.checker.begin_query();
            let none = FxHashSet::default();
            let beside = Beside {
                types: without(&arguments, position),
                made: without(&made, position),
            };
            // (What the others give is asked for only here, as each call would
            // list its target's members.)
            let lost = if self.lost(source, &Copied::source(at, &none)).is_some() {
                let kept = self.given_beside(&beside);
                self.lost(source, &Copied::source(at, &kept))
            } else {
                None
            };
            let finding = if let Some(lost) = lost {
                self.source_finding(source, &lost)
            } else {
                let given = self.member_given(source, &beside);
                given.map(|given| self.given_finding(source, given))
            };
            found.extend(finding.map(|finding| (at, finding)));
        }
        found
    }

    /// The names of the members that the value of an `Object.assign` has for
    /// sure from its other arguments: its target, which it is, and the other
    /// sources, whose own properties alone are copied.
    fn given_beside(&mut self, beside: &Beside) -> FxHashSet<Name> {
        let mut names = FxHashSet::default();
        for (at, &argument) in beside.types.iter().enumerate() {
            let is_target = at == 0;
            let is_made = beside.made.get(at).copied().unwrap_or(false);
            let unsure = if is_target || is_made {
                Rc::default()
            } else {
                self.unsure_names(argument)
            };
            for &member in &self.checker.get_properties_of_type(argument) {
                let symbol = self.checker.sym(member);
                let name = symbol.name;
                if !symbol.flags.intersects(SymbolFlags::OPTIONAL)
                    && (is_target
                        || self.checker.is_spreadable_property(member)
                            && (is_made || !self.checker.is_declared_by_prelude(member)))
                    && !unsure.contains(&name)
                {
                    names.insert(name);
                }
            }
        }
        names
    }

    /// The names of the members of a source of the type `source`, which no
    /// object literal makes, that its copy may lack: the value may be a
    /// class's instance.
    fn unsure_names(&mut self, source: TypeId) -> Rc<FxHashSet<Name>> {
        if let Some(known) = self.unsure.get(&source) {
            return Rc::clone(known);
        }
        let mut names = FxHashSet::default();
        loop {
            let copied = Copied {
                form: Form::Assign,
                at: Node::NIL,
                value: None,
                left_out: &names,
                is_given: false,
            };
            let member = self.lost(source, &copied).and_then(|lost| lost.member());
            let name = member.map(|member| self.checker.sym(member).name);
            if !name.is_some_and(|name| names.insert(name)) {
                break;
            }
        }
        let names = Rc::new(names);
        self.unsure.insert(source, Rc::clone(&names));
        names
    }

    /// The member of a value that a call of the program gives where a source of
    /// an `Object.assign` is of a type parameter, in the type `source`, that
    /// its copy lacks, and that none of the arguments `beside` gives the value
    /// in that call.
    fn member_given(&mut self, source: TypeId, beside: &Beside) -> Option<GivenMember> {
        // (Whether a call gives such a value at all is asked once for the
        // assigns of a source: their other arguments are each of its own type.)
        self.member_given_beside(source, &Beside::default())?;
        self.member_given_beside(source, beside)
    }

    /// [`Self::member_given`], for one list of other arguments.
    fn member_given_beside(&mut self, source: TypeId, beside: &Beside) -> Option<GivenMember> {
        let mut pending: VecDeque<(Given, usize)> = VecDeque::new();
        for part in self.parts(source) {
            if self.parameter_of(part).is_some() {
                let given = Given {
                    types: with_first(part, &beside.types),
                    giving: Giving::Held,
                };
                pending.push_back((given, 0));
            }
        }
        if pending.is_empty() {
            return None;
        }
        let asked = (with_first(source, &beside.types), beside.made.clone());
        if let Some(&known) = self.given.get(&asked) {
            return known;
        }
        let mut found = None;
        let mut seen = FxHashSet::default();
        // (The nearest calls first: past the bound none is followed.)
        while found.is_none()
            && seen.len() < MAX_GIVEN_LISTS
            && let Some((given, depth)) = pending.pop_front()
        {
            let parameter = given
                .types
                .first()
                .and_then(|&part| self.parameter_of(part));
            let Some(parameter) = parameter.filter(|_| seen.insert(given.clone())) else {
                continue;
            };
            for Given { types, giving } in self.given_for(parameter, &given) {
                let Some((&source, types)) = types.split_first() else {
                    continue;
                };
                if giving == Giving::Literal {
                    continue;
                }
                let beside = Beside {
                    types: types.to_vec(),
                    made: beside.made.clone(),
                };
                let mut is_told = true;
                for part in self.parts(source) {
                    if self.parameter_of(part).is_some() {
                        is_told = false;
                        if depth < MAX_CALLS_WITHIN
                            && pending.len() < MAX_GIVEN_LISTS
                            && self.lists_left > 0
                        {
                            self.lists_left = self.lists_left.saturating_sub(1);
                            let given = Given {
                                types: with_first(part, types),
                                giving,
                            };
                            pending.push_back((given, depth.saturating_add(1)));
                        }
                    } else if found.is_none() {
                        found = self.member_of_given(&beside, |rules, kept| {
                            rules.member_lacked_by(part, kept)
                        });
                    }
                }
                if found.is_none() && is_told && giving == Giving::Held {
                    found = self
                        .member_of_given(&beside, |rules, kept| rules.member_of_held(source, kept));
                }
            }
        }
        self.given.insert(asked, found);
        found
    }

    /// The member that `lacked` finds of a value given by a call, whose copy
    /// lacks it, and which none of the arguments `beside` gives the value.
    fn member_of_given(
        &mut self,
        beside: &Beside,
        lacked: impl Fn(&mut Self, &FxHashSet<Name>) -> Option<GivenMember>,
    ) -> Option<GivenMember> {
        lacked(self, &FxHashSet::default())?;
        let kept = self.given_beside(beside);
        lacked(self, &kept)
    }

    /// The member, of none of the names `kept`, that the copy of a value of
    /// the type `part` lacks whatever makes the value: a method or an accessor
    /// of the instance that it is (`P`, `Readonly<P>`), or what the prelude
    /// declares of a value the runtime makes.
    fn member_lacked_by(&mut self, part: TypeId, kept: &FxHashSet<Name>) -> Option<GivenMember> {
        let instance = self
            .method_of_instance(part, kept)
            .or_else(|| self.mapped_instance(part, kept));
        if let Some(instance) = instance {
            return Some(GivenMember::OfInstance(instance));
        }
        let (built_in, member) = self
            .built_ins
            .first_given(self.checker, self.ast, part, kept)?;
        Some(GivenMember::OfBuiltIn { built_in, member })
    }

    /// The member, of none of the names `kept`, that the copy of a value of
    /// the type `held` may lack, which no literal makes: that of a class's
    /// instance that a source of `Object.assign` of that type is an error for.
    fn member_of_held(&mut self, held: TypeId, kept: &FxHashSet<Name>) -> Option<GivenMember> {
        let copied = Copied {
            form: Form::Assign,
            at: Node::NIL,
            value: None,
            left_out: kept,
            is_given: true,
        };
        let member = self.lost(held, &copied)?.member()?;
        Some(GivenMember::OfHeld { held, member })
    }

    /// [`Instances::mapped_instance`].
    fn mapped_instance(
        &mut self,
        ty: TypeId,
        left_out: &FxHashSet<Name>,
    ) -> Option<InstanceMember> {
        self.instances.mapped_instance(self.checker, ty, left_out)
    }

    /// The type parameter that the source type `part` is, or is a mapped type
    /// of each member of (`Readonly<T>`), where the value of an
    /// `Object.assign` is typed with all of it.
    fn parameter_of(&mut self, part: TypeId) -> Option<TypeId> {
        let parameter = if self
            .checker
            .ty(part)
            .object_flags
            .intersects(ObjectFlags::MAPPED)
        {
            self.checker.get_homomorphic_type_variable(part)
        } else {
            part
        };
        (parameter.is_some() && self.is_type_parameter(parameter) && self.is_added_whole(parameter))
            .then_some(parameter)
    }

    /// Whether the value of an `Object.assign` of a source of the type
    /// parameter `parameter` is typed with all of it: one bounded by a class's
    /// instance, an array or a primitive the checker's hook reads by its bound
    /// (O-215 to O-217).
    fn is_added_whole(&mut self, parameter: TypeId) -> bool {
        let bound = self.bound_of(parameter);
        union_members(self.checker, bound).into_iter().all(|part| {
            !self.checker.adds_nothing(part) && !self.checker.is_more_than_its_properties(part)
        })
    }

    /// What each type of `given` is in the caller's calls that give a type for
    /// the type parameter `parameter`.
    fn given_for(&mut self, parameter: TypeId, given: &Given) -> Vec<Given> {
        let instantiations = self
            .instantiations
            .take()
            .unwrap_or_else(|| Instantiations::of(self.checker, self.ast, &self.roots));
        let given = instantiations.given_for(self.checker, parameter, &given.types, given.giving);
        self.instantiations = Some(instantiations);
        given.into_iter().collect()
    }

    /// The first method or accessor of the instances of the class type `ty`
    /// that a reader of a value typed so may use, of none of the names
    /// `left_out`.
    fn method_of_instance(
        &mut self,
        ty: TypeId,
        left_out: &FxHashSet<Name>,
    ) -> Option<InstanceMember> {
        if !self.checker.is_class_instance(ty) || self.checker.is_built_in_value(ty) {
            return None;
        }
        let members = self.checker.get_properties_of_type(ty);
        let member = members.iter().copied().find(|&member| {
            let hidden = ModifierFlags::PRIVATE | ModifierFlags::PROTECTED;
            let modifiers = self
                .checker
                .get_declaration_modifier_flags_from_symbol(member);
            let symbol = self.checker.sym(member);
            !symbol.flags.intersects(SymbolFlags::OPTIONAL)
                && !left_out.contains(&symbol.name)
                && !modifiers.intersects(hidden)
                && !self.checker.is_private_identifier_symbol(member)
                && !self.checker.is_spreadable_property(member)
        })?;
        Some(InstanceMember {
            class: self.checker.ty(ty).symbol,
            member,
        })
    }

    /// Why the copy `copied` of a value of the type `ty` is not of the type
    /// TypeScript gives it; the first reason by its type's parts.
    fn lost(&mut self, ty: TypeId, copied: &Copied<'_>) -> Option<Lost> {
        let mut seen = FxHashSet::default();
        for member in union_members(self.checker, ty) {
            // (`T & {}`, a value tested, is not `undefined`.)
            let present = self.is_present(member);
            let mut pending = vec![Part {
                ty: member,
                within: member,
                bound: false,
                whole: self.checker.is_generic_object_type(member),
            }];
            while let Some(part) = pending.pop() {
                if !seen.insert((part.ty, part.bound)) {
                    continue;
                }
                if let Some(lost) = self.lost_part(part, present, copied, &mut pending) {
                    return Some(lost);
                }
            }
        }
        None
    }

    /// Why a copy of a value of `part` is not of its type; the parts it is
    /// made of go onto `pending`.
    fn lost_part(
        &mut self,
        part: Part,
        present: bool,
        copied: &Copied<'_>,
        pending: &mut Vec<Part>,
    ) -> Option<Lost> {
        let Part {
            ty,
            within,
            bound,
            whole,
        } = part;
        let form = copied.form;
        let flags = self.checker.ty(ty).flags;
        if flags.intersects(TypeFlags::UNION_OR_INTERSECTION) {
            // (What a type parameter in an intersection holds, no class's
            // instance is known to be of.)
            let is_whole = flags.intersects(TypeFlags::INTERSECTION)
                && !self.checker.is_generic_object_type(ty);
            let parts = self.checker.ty(ty).types().to_vec();
            pending.extend(parts.into_iter().rev().map(|member| Part {
                ty: member,
                within: if is_whole { ty } else { member },
                ..part
            }));
            return None;
        }
        if self.checker.is_this_type_parameter(ty) {
            // (TypeScript drops the methods of `this` from a rest, and the
            // checker's hook from an assign's value.)
            return (form == Form::Spread).then_some(if bound {
                Lost::BoundInstance { bound: ty }
            } else {
                Lost::This { mapped: false }
            });
        }
        if flags.intersects(TypeFlags::INSTANTIABLE) {
            let constraint = self.bound_of(ty);
            if form == Form::Spread
                && flags.intersects(TypeFlags::TYPE_PARAMETER)
                && let Some(admitted) =
                    bounds::admitted(self.checker, self.ast, constraint, present)
            {
                return Some(Lost::Bound {
                    parameter: ty,
                    admitted,
                });
            }
            if constraint != ty {
                pending.push(Part {
                    ty: constraint,
                    within: constraint,
                    bound: true,
                    whole: true,
                });
            }
            return None;
        }
        if !flags.intersects(TypeFlags::OBJECT) {
            return None;
        }
        if self.checker.is_class_instance(ty) && (bound || whole) {
            return (form == Form::Spread).then_some(Lost::BoundInstance { bound: ty });
        }
        if self.checker.is_array_or_tuple_type(ty) || self.checker.is_built_in_value(ty) {
            let is_lost = match form {
                Form::Spread => true,
                Form::Rest => self.keeps_member(ty, copied.left_out),
                Form::Assign => false,
            };
            return is_lost.then_some(Lost::BuiltIn(ty));
        }
        if self.checker.is_class_instance(ty) {
            let member = (form != Form::Assign)
                .then(|| self.lacked_member(ty, copied.left_out))
                .flatten()?;
            return Some(Lost::Inherited {
                instance: ty,
                member,
            });
        }
        if self.is_interface(ty) {
            if !copied.is_given
                && let Some(member) = self.kept_method(ty, whole, copied.left_out)
            {
                return Some(Lost::Interface {
                    interface: ty,
                    member,
                });
            }
            return self
                .made_from_built_in(ty, copied)
                .or_else(|| self.held_instance(within, copied, true));
        }
        if form == Form::Spread && self.is_mapped_over_this(ty, copied.at, copied.left_out) {
            return Some(if bound {
                Lost::BoundInstance { bound: ty }
            } else {
                Lost::This { mapped: true }
            });
        }
        if let Some(found) = self.mapped_instance(ty, copied.left_out) {
            return Some(if whole && form == Form::Spread {
                Lost::BoundInstance { bound: ty }
            } else {
                Lost::Instance {
                    found,
                    of_interface: false,
                }
            });
        }
        if self
            .checker
            .ty(ty)
            .object_flags
            .intersects(ObjectFlags::MAPPED)
            && let Some(lost) = self.made_from_built_in(ty, copied)
        {
            return Some(lost);
        }
        if !self.is_written_object_type(ty) {
            return None;
        }
        self.held_instance(within, copied, false)
    }

    /// Why a spread or a rest of a value of the type `ty`, an interface or a
    /// mapped type, is not of it: it is made from a built-in's (O-638), and no
    /// object literal makes the value.
    fn made_from_built_in(&mut self, ty: TypeId, copied: &Copied<'_>) -> Option<Lost> {
        if copied.form == Form::Assign {
            return None;
        }
        let member = self.lacked_member(ty, copied.left_out)?;
        (!self.is_made_by_literal(copied)).then_some(Lost::OfBuiltIn { held: ty, member })
    }

    /// Whether an object literal makes the value that `copied` copies.
    fn is_made_by_literal(&mut self, copied: &Copied<'_>) -> bool {
        copied
            .value
            .is_some_and(|value| is_made_by_literal(self.checker, self.ast, value))
    }

    /// [`BuiltIns::first_lacked`].
    fn lacked_member(&mut self, ty: TypeId, left_out: &FxHashSet<Name>) -> Option<SymbolId> {
        self.built_ins
            .first_lacked(self.checker, self.ast, ty, left_out)
    }

    /// Why the copy of a value of the type `ty`, of an object type or an
    /// interface (`of_interface`), is not of it: the value may be a class's
    /// instance, and no object literal makes it.
    fn held_instance(
        &mut self,
        ty: TypeId,
        copied: &Copied<'_>,
        of_interface: bool,
    ) -> Option<Lost> {
        if self.is_made_by_literal(copied) {
            return None;
        }
        self.instances
            .instance_at(self.checker, (self.ast, &self.roots), ty, copied.left_out)
            .map(|found| Lost::Instance {
                found,
                of_interface,
            })
    }

    /// The parts of the type `ty` of a value a rest copies.
    fn parts(&mut self, ty: TypeId) -> Vec<TypeId> {
        let mut found = Vec::new();
        for member in union_members(self.checker, ty) {
            let data = self.checker.ty(member);
            if data.flags.intersects(TypeFlags::INTERSECTION) {
                found.extend(data.types().iter().copied());
            } else {
                found.push(member);
            }
        }
        found
    }

    /// Whether `ty` is an intersection with an object type, whose value is
    /// neither `undefined` nor `null`.
    fn is_present(&mut self, ty: TypeId) -> bool {
        self.checker
            .ty(ty)
            .flags
            .intersects(TypeFlags::INTERSECTION)
            && {
                let parts = self.checker.ty(ty).types().to_vec();
                parts
                    .into_iter()
                    .any(|part| self.checker.ty(part).flags.intersects(TypeFlags::OBJECT))
            }
    }

    /// The base constraint of the generic type `ty`: `unknown` for none.
    fn bound_of(&mut self, ty: TypeId) -> TypeId {
        let bound = self.checker.get_base_constraint_of_type(ty);
        if bound.is_nil() {
            self.checker.unknown_type
        } else {
            bound
        }
    }

    /// Whether `ty` is a type parameter, but a class's `this`.
    fn is_type_parameter(&self, ty: TypeId) -> bool {
        self.checker
            .ty(ty)
            .flags
            .intersects(TypeFlags::TYPE_PARAMETER)
            && !self.checker.is_this_type_parameter(ty)
    }

    /// Whether `ty` is a mapped type over the `this` of a class around `at`
    /// that keeps a member that is not spreadable, but for the names
    /// `left_out`.
    fn is_mapped_over_this(&mut self, ty: TypeId, at: Node, left_out: &FxHashSet<Name>) -> bool {
        if !self
            .checker
            .ty(ty)
            .object_flags
            .intersects(ObjectFlags::MAPPED)
        {
            return false;
        }
        let this_types = enclosing_this_types(self.checker, self.ast, at);
        self.instances
            .keeps_unspreadable(self.checker, ty, &this_types, left_out)
    }

    /// Whether `ty` is an interface whose values may be of a class.
    fn is_interface(&mut self, ty: TypeId) -> bool {
        let symbol = self.checker.ty(ty).symbol;
        self.checker
            .ty(ty)
            .object_flags
            .intersects(ObjectFlags::CLASS_OR_INTERFACE | ObjectFlags::REFERENCE)
            && symbol.is_some()
            && self
                .checker
                .sym(symbol)
                .flags
                .intersects(SymbolFlags::INTERFACE)
            && !self.checker.is_class_instance(ty)
            && !self.checker.is_plain_in_prelude(ty)
    }

    /// The first method or accessor of the interface `ty`, not optional,
    /// that TypeScript keeps in a copy's type: of one that extends a class,
    /// the class's own are dropped, but where the type is kept `whole`.
    /// None of the names `left_out`.
    fn kept_method(
        &mut self,
        ty: TypeId,
        whole: bool,
        left_out: &FxHashSet<Name>,
    ) -> Option<SymbolId> {
        let members = self.checker.get_properties_of_type(ty);
        members.iter().copied().find(|&member| {
            let symbol = self.checker.sym(member);
            symbol
                .flags
                .intersects(SymbolFlags::METHOD | SymbolFlags::ACCESSOR)
                && !symbol.flags.intersects(SymbolFlags::OPTIONAL)
                && !left_out.contains(&symbol.name)
                && (whole || self.checker.is_spreadable_property(member))
        })
    }

    /// Whether a rest of a value of the built-in's type `ty` is typed with a
    /// member that it may not lack, but for the names `left_out`.
    fn keeps_member(&mut self, ty: TypeId, left_out: &FxHashSet<Name>) -> bool {
        let members = self.checker.get_properties_of_type(ty);
        members
            .iter()
            .any(|&member| self.is_kept(member, left_out) && !self.is_element(ty, member))
    }

    /// Whether the type of a copy has `member`, and not as an optional one,
    /// but for the names `left_out`.
    fn is_kept(&self, member: SymbolId, left_out: &FxHashSet<Name>) -> bool {
        let symbol = self.checker.sym(member);
        !symbol.flags.intersects(SymbolFlags::OPTIONAL)
            && !left_out.contains(&symbol.name)
            && self.checker.is_spreadable_property(member)
    }

    /// Whether `member`, of the array's or tuple's type `ty`, is one of its
    /// elements, which are its own.
    fn is_element(&self, ty: TypeId, member: SymbolId) -> bool {
        self.checker.is_tuple_type(ty)
            && is_numeric_literal_name(self.ast.names.text(&self.checker.sym(member).name))
    }

    /// Whether `ty` is an object type that is written: a type literal or a
    /// mapped type, by an alias or not, and none the checker gives an object
    /// literal, a function or a module.
    fn is_written_object_type(&self, ty: TypeId) -> bool {
        let data = self.checker.ty(ty);
        let symbol = data.symbol;
        data.object_flags.intersects(ObjectFlags::MAPPED)
            || data.object_flags.intersects(ObjectFlags::ANONYMOUS)
                && !data.object_flags.intersects(ObjectFlags::OBJECT_LITERAL)
                && symbol.is_some()
                && self
                    .checker
                    .sym(symbol)
                    .flags
                    .intersects(SymbolFlags::TYPE_LITERAL)
    }

    /// Whether `ty` is one of the prelude's collections or a `RegExp`, which
    /// O-118 names.
    fn is_collection(&mut self, ty: TypeId) -> bool {
        let symbol = self.checker.ty(ty).symbol;
        symbol.is_some() && matches!(self.name(symbol).as_str(), "Map" | "Set" | "RegExp")
    }

    /// The type `ty` as a message writes it.
    fn text(&mut self, ty: TypeId) -> String {
        shortened(&self.checker.type_to_string(ty))
    }

    /// The name of `symbol` as a message writes it.
    fn name(&mut self, symbol: SymbolId) -> String {
        if symbol.is_nil() {
            return String::new();
        }
        // (`[Symbol.iterator]` and a class of no name, whose own names are the
        // checker's.)
        let is_internal =
            self.checker.is_known_symbol(symbol) || self.checker.sym(symbol).name.is_internal();
        if is_internal {
            return shortened(&self.checker.symbol_to_string(symbol));
        }
        shortened(&text_of(
            self.ast.names.text(&self.checker.sym(symbol).name),
        ))
    }
}

/// Whether `value` is an object literal, or a `const` that one initializes:
/// a value that is no class's instance, whatever its type is.
fn is_made_by_literal(checker: &mut Checker<'_>, ast: &Ast, value: Node) -> bool {
    let mut value = value;
    // (A `const` of another's value: each step is to one declared elsewhere.)
    let mut seen = FxHashSet::default();
    loop {
        value = skip_parentheses(ast, value);
        match value.kind(ast) {
            SyntaxKind::ObjectLiteralExpression => return true,
            SyntaxKind::AsExpression
            | SyntaxKind::TypeAssertionExpression
            | SyntaxKind::SatisfiesExpression
            | SyntaxKind::NonNullExpression => value = value.expression(ast),
            SyntaxKind::Identifier => {
                let Some((symbol, initializer)) = const_value(checker, ast, value) else {
                    return false;
                };
                if !seen.insert(symbol) {
                    return false;
                }
                value = initializer;
            }
            _ => return false,
        }
    }
}

/// The variable that `name` reads and its initializer, where it is a `const`
/// of its own name.
pub(crate) fn const_value(
    checker: &mut Checker<'_>,
    ast: &Ast,
    name: Node,
) -> Option<(SymbolId, Node)> {
    let symbol = checker.get_resolved_symbol(name);
    if symbol.is_nil() {
        return None;
    }
    let declaration = checker.sym(symbol).value_declaration;
    if declaration.is_nil()
        || declaration.kind(ast) != SyntaxKind::VariableDeclaration
        || declaration.name(ast).kind(ast) != SyntaxKind::Identifier
        || !is_var_const(ast, declaration)
    {
        return None;
    }
    let initializer = declaration.initializer(ast);
    initializer.is_some().then_some((symbol, initializer))
}
