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
//! - **O-174**, row `object-assign-member-type`: an `Object.assign` whose
//!   source's property the target's member of its name does not take
//!   ([`assign`]; STC0175).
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
mod instances;
mod rests;

pub(crate) use assign::is_mistyped_at;

use rustc_hash::FxHashSet;
use submilli_front_end::Span;
use submilli_front_end::compiler_error::CompilerFailure;

use crate::ast::{Ast, skip_parentheses};
use crate::diagnostic::{Diagnostic, Stc};
use crate::prelude::{
    Checker, Name, Node, ObjectFlags, SignatureId, SymbolFlags, SymbolId, SyntaxKind, TypeFlags,
    TypeId, is_var_const,
};
use crate::program::{CheckerPool, Program};
use crate::quoting::{quoted_source, shortened};
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::{Files, text_of};
use crate::span_sets::Inners;
use crate::type_parts::{recorded_type, union_members};
use instances::{InstanceMember, Instances, enclosing_this_types};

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

/// An error of a copy.
struct Finding {
    code: Stc,
    row: &'static str,
    message: String,
    help: String,
}

impl Finding {
    /// An error of the family of a class's instance.
    fn class_form(row: &'static str, message: String, help: &str) -> Self {
        Self {
            code: Stc::ClassForm,
            row,
            message,
            help: help.to_string(),
        }
    }
}

/// The repair of a copy of `this`.
const FIELDS_BY_INTERFACE: &str =
    "copy the fields by name, or spread a value typed by an interface of the fields";

/// The repair of a copy of a value of a wider type.
const FIELDS_BY_TYPE: &str =
    "copy the fields by name, or spread a value of an object type of the fields alone";

/// Why the copy of a value is not of the type TypeScript gives it.
enum Lost {
    /// The value is of a class's `this` type (`mapped`: of a mapped type
    /// over it), typed so.
    This { mapped: bool },
    /// The value is one the runtime makes, or an array.
    BuiltIn(TypeId),
    /// The value is of an interface that declares `member`.
    Interface { interface: TypeId, member: SymbolId },
    /// The value is of an object type and may be an instance.
    Instance(InstanceMember),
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

/// A part of a copied value's type.
#[derive(Clone, Copy)]
struct Part {
    ty: TypeId,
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
        let lost = self.lost(ty, value)?;
        Some(self.spread_finding(ty, lost))
    }

    /// The error of the spread of a value of the type `ty`.
    fn spread_finding(&mut self, ty: TypeId, lost: Lost) -> Finding {
        match lost {
            Lost::This { mapped } => Finding::class_form(
                if mapped {
                    "this-mapped-spread"
                } else {
                    "this-spread"
                },
                "a spread of `this` copies its own fields only, not its class's methods"
                    .to_string(),
                FIELDS_BY_INTERFACE,
            ),
            Lost::BuiltIn(built_in) => {
                let name = self.text(built_in);
                let is_array = self.checker.is_array_or_tuple_type(built_in);
                // (`Uint8Array`, `RegExpExecArray`: their elements are their
                // own.)
                let number = self.checker.number_type;
                let has_elements = is_array
                    || self
                        .checker
                        .get_index_type_of_type(built_in, number)
                        .is_some();
                let lost = if has_elements {
                    "the copy has its elements, and no `length` nor method, which its type gives it"
                } else {
                    "the copy has none of the members its type gives it"
                };
                Finding {
                    code: Stc::SpreadBuiltIn,
                    row: if is_array || self.is_collection(built_in) {
                        "spread-built-in"
                    } else {
                        "spread-built-in-instance"
                    },
                    message: format!("cannot spread `{name}`, which is no plain object: {lost}"),
                    help: if is_array {
                        "copy an array with `[...xs]`, or the needed properties by name".to_string()
                    } else {
                        "copy the needed properties explicitly, by name".to_string()
                    },
                }
            }
            Lost::Interface { interface, member } => {
                let (name, member) = (self.text(interface), self.name(member));
                Finding::class_form(
                    "interface-instance-spread",
                    format!(
                        "a spread of a value of the interface `{name}` copies its own fields only: the method or accessor `{member}` that `{name}` declares may be its class's"
                    ),
                    FIELDS_BY_TYPE,
                )
            }
            Lost::Instance(InstanceMember { class, member }) => {
                let (name, member) = (self.text(ty), self.name(member));
                let class = self.name(class);
                Finding::class_form(
                    "object-instance-spread",
                    format!(
                        "a spread of a value of type `{name}` copies its own fields only: the value may be a `{class}`, whose `{member}` is its class's"
                    ),
                    FIELDS_BY_TYPE,
                )
            }
            Lost::BoundInstance { bound } => {
                let (name, bound) = (self.text(ty), self.text(bound));
                Finding::class_form(
                    "generic-instance-spread",
                    format!(
                        "a spread of a value of type `{name}` copies its own fields only, and is no `{bound}`, which TypeScript types it as"
                    ),
                    FIELDS_BY_TYPE,
                )
            }
            Lost::Bound {
                parameter,
                admitted,
            } => self.generic(("generic-spread", "spread"), parameter, admitted),
        }
    }

    /// The error of a spread or a rest (`row`, `what`) of a value of the type
    /// parameter `parameter`.
    fn generic(
        &mut self,
        (row, what): (&'static str, &str),
        parameter: TypeId,
        admitted: &str,
    ) -> Finding {
        let name = self.text(parameter);
        Finding {
            code: Stc::GenericCopy,
            row,
            message: format!(
                "TypeScript types this {what} as `{name}`, but it is a plain object, and `{name}` may be {admitted}"
            ),
            help: format!(
                "bound `{name}` by an object type of named fields (`{name} extends {{ id: string }}`)"
            ),
        }
    }

    /// The error of the object rest `node`, if it is one.
    fn rest(&mut self, node: Node) -> Option<Finding> {
        let ast = self.ast;
        let rests::Rest { source, left_out } = rests::rest(self.checker, ast, node)?;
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
        None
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
            found.extend(self.assigned_interfaces(node, signature));
        }
        found
    }

    /// The errors of the sources of the call `node` of `Object.assign`,
    /// resolved to `signature`, that are held at an interface of a method
    /// its target has not: the call's value is typed with it.
    fn assigned_interfaces(&mut self, node: Node, signature: SignatureId) -> Vec<(Node, Finding)> {
        let target = self.checker.get_type_at_position(signature, 0);
        let mut found = Vec::new();
        for position in 1..self.checker.get_parameter_count(signature) {
            let source = self.checker.get_type_at_position(signature, position);
            let at = usize::try_from(position)
                .ok()
                .and_then(|position| assign::argument_at(self.ast, node, position));
            let Some(at) = at else {
                break;
            };
            let Some(Lost::Interface { interface, member }) = self.lost(source, at) else {
                continue;
            };
            let name = self.checker.sym(member).name;
            if self.checker.get_property_of_type(target, &name).is_some() {
                continue;
            }
            let (interface, member) = (self.text(interface), self.name(member));
            found.push((
                at,
                Finding::class_form(
                    "interface-instance-spread",
                    format!(
                        "`Object.assign` copies the own fields only of a value of the interface `{interface}`: the method or accessor `{member}` that `{interface}` declares may be its class's"
                    ),
                    "copy the fields by name, or assign a value of an object type of the fields alone",
                ),
            ));
        }
        found
    }

    /// Why the copy of `value`, of the type `ty`, is not of the type
    /// TypeScript gives it; the first reason by its type's parts.
    fn lost(&mut self, ty: TypeId, value: Node) -> Option<Lost> {
        let mut seen = FxHashSet::default();
        for member in union_members(self.checker, ty) {
            // (`T & {}`, a value tested, is not `undefined`.)
            let present = self.is_present(member);
            let mut pending = vec![Part {
                ty: member,
                bound: false,
                whole: self.checker.is_generic_object_type(member),
            }];
            while let Some(part) = pending.pop() {
                if !seen.insert((part.ty, part.bound)) {
                    continue;
                }
                if let Some(lost) = self.lost_part(part, present, value, &mut pending) {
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
        value: Node,
        pending: &mut Vec<Part>,
    ) -> Option<Lost> {
        let Part { ty, bound, whole } = part;
        let flags = self.checker.ty(ty).flags;
        if flags.intersects(TypeFlags::UNION_OR_INTERSECTION) {
            let parts = self.checker.ty(ty).types().to_vec();
            pending.extend(parts.into_iter().rev().map(|ty| Part { ty, ..part }));
            return None;
        }
        if self.checker.is_this_type_parameter(ty) {
            return Some(if bound {
                Lost::BoundInstance { bound: ty }
            } else {
                Lost::This { mapped: false }
            });
        }
        if flags.intersects(TypeFlags::INSTANTIABLE) {
            let constraint = self.bound_of(ty);
            if flags.intersects(TypeFlags::TYPE_PARAMETER)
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
            return Some(Lost::BoundInstance { bound: ty });
        }
        if self.checker.is_array_or_tuple_type(ty) || self.checker.is_built_in_value(ty) {
            return Some(Lost::BuiltIn(ty));
        }
        if self.is_interface(ty) {
            let member = self.kept_method(ty, whole)?;
            return Some(Lost::Interface {
                interface: ty,
                member,
            });
        }
        if self.is_mapped_over_this(ty, value, &FxHashSet::default()) {
            return Some(if bound {
                Lost::BoundInstance { bound: ty }
            } else {
                Lost::This { mapped: true }
            });
        }
        if let Some(found) = self.instances.mapped_instance(self.checker, ty) {
            return Some(if whole {
                Lost::BoundInstance { bound: ty }
            } else {
                Lost::Instance(found)
            });
        }
        if !self.is_written_object_type(ty) || is_made_by_literal(self.checker, self.ast, value) {
            return None;
        }
        self.instances
            .instance_at(self.checker, self.ast, &self.roots, ty)
            .map(Lost::Instance)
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
    fn kept_method(&mut self, ty: TypeId, whole: bool) -> Option<SymbolId> {
        let members = self.checker.get_properties_of_type(ty);
        members.iter().copied().find(|&member| {
            let flags = self.checker.sym(member).flags;
            flags.intersects(SymbolFlags::METHOD | SymbolFlags::ACCESSOR)
                && !flags.intersects(SymbolFlags::OPTIONAL)
                && (whole || self.checker.is_spreadable_property(member))
        })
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
    fn is_collection(&self, ty: TypeId) -> bool {
        let symbol = self.checker.ty(ty).symbol;
        symbol.is_some() && matches!(self.name(symbol).as_str(), "Map" | "Set" | "RegExp")
    }

    /// The type `ty` as a message writes it.
    fn text(&mut self, ty: TypeId) -> String {
        shortened(&self.checker.type_to_string(ty))
    }

    /// The name of `symbol` as a message writes it.
    fn name(&self, symbol: SymbolId) -> String {
        if symbol.is_nil() {
            return String::new();
        }
        shortened(&text_of(
            self.ast.names.text(&self.checker.sym(symbol).name),
        ))
    }
}

/// The error of what a source of `Object.assign`, of the source `root`,
/// writes and its target does not take.
fn misfit_finding(ast: &Ast, root: Node, misfit: &assign::Misfit) -> Finding {
    let assign::Misfit {
        at,
        onto,
        property,
        written,
        member,
        is_union,
        can_spread,
    } = misfit;
    let (source, target) = (
        quoted_source(ast, root, *at),
        quoted_source(ast, root, *onto),
    );
    let typed = if *is_union {
        format!("onto `{target}`, of a union, of which one member's {property} is `{member}`")
    } else {
        format!("onto `{target}`, whose {property} TypeScript goes on typing as `{member}`")
    };
    let help = if *is_union {
        "assign a value of a whole member of the union, or narrow the target to one member first"
            .to_string()
    } else if *can_spread {
        format!(
            "assign a value of type `{member}`, or build a new object that TypeScript types by both: `{{ ...target, ...source }}`"
        )
    } else {
        format!("assign a value of type `{member}`")
    };
    Finding {
        code: Stc::ObjectAssignMember,
        row: "object-assign-member-type",
        message: format!(
            "`Object.assign` writes {property} of `{source}`, of type `{written}`, {typed}"
        ),
        help,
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
