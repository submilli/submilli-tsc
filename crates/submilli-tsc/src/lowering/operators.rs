//! The type operators that stay generic (CD-004, D-205): a mapped type
//! whose constraint names a type parameter (`Type::Mapped`), a conditional
//! type the checker defers (`Type::Conditional`), and an intersection that
//! normalizes to neither an object type nor a refinement
//! (`Type::Intersection`). Each is the checker's type as TypeScript keeps
//! it: the lowering evaluates nothing the checker left unevaluated.
//!
//! A mapped type's key and a conditional type's `infer` names are type
//! variables bound inside the type (`binders`): each is written by its
//! source name, or, where a type parameter of the script has that name, by
//! the first `<name>_<n>` none has, so that no type parameter in scope of a
//! use shares it (the contract's rule: substituting a scope's type
//! parameters passes through the bound names).

use std::collections::BTreeSet;

use rustc_hash::{FxHashMap, FxHashSet};
use submilli_front_end::Type;
use submilli_front_end::compiler_limits::MAX_TYPE_NODES;
use submilli_front_end::type_size::TypeTooLarge;
use submilli_front_end::types::MappedModifier;

use super::script::Lowerer;
use super::types::{Cause, Lowered, NotLowered, Outside, Walk};
use super::validate::Binders;
use crate::ast::{get_source_file_of_node, is_node_descendant_of};
use crate::global_scope::type_variables;
use crate::prelude::{
    MappedTypeModifiers, MapperId, Node, SymbolFlags, SyntaxKind, TypeData, TypeId,
};
use crate::sources::literal_text;

/// The most nodes of constraints that may be left out a program's types
/// may hold ([`Lowerer::charge_implied_constraint`]): as many as one
/// type may have.
pub(super) const MAX_IMPLIED_CONSTRAINT_NODES: u64 = MAX_TYPE_NODES;

impl Lowerer<'_, '_> {
    /// `{ [K in C as N]: X }` while its constraint names a type parameter
    /// (the checker's generic mapped type): its key, constraint, `as`
    /// clause, template as written (without the `undefined` the checker's
    /// template adds for a `?` modifier) and modifiers.
    pub(super) fn lower_mapped_type(&mut self, t: TypeId, depth: u32, walk: &mut Walk) -> Lowered {
        let (declaration, mapper) = match &self.checker.ty(t).data {
            TypeData::Mapped(mapped) => (mapped.declaration(), mapped.object.mapper),
            _ => return Err(Outside::Unexpressed(Cause::Unnamed).into()),
        };
        let ast = self.ast;
        let template_node = declaration.type_(ast);
        if template_node.is_nil() {
            // `{ [K in C] }`, of an error the checker reported.
            return Err(Outside::Unexpressed(Cause::Unnamed).into());
        }
        let parameter = self.checker.get_type_parameter_from_mapped_type(t);
        let key = self.binder_name(parameter);
        let constraint = self.checker.get_constraint_type_from_mapped_type(t);
        let name = self.checker.get_name_type_from_mapped_type(t);
        let written = self.checker.get_type_from_type_node(template_node);
        let template = self.checker.instantiate_type(written, mapper);
        let modifiers = self.checker.get_mapped_type_modifiers(t);
        let below = depth.saturating_add(1);
        self.charge_nodes(walk, 1)?;
        let constraint = self.lower_type_within(constraint, below, walk)?;
        let name = if name.is_nil() {
            None
        } else {
            Some(Box::new(self.lower_type_within(name, below, walk)?))
        };
        let template = self.lower_type_within(template, below, walk)?;
        Ok(Type::Mapped {
            key,
            constraint: Box::new(constraint),
            name,
            template: Box::new(template),
            optional: modifier(
                modifiers,
                MappedTypeModifiers::INCLUDE_OPTIONAL,
                MappedTypeModifiers::EXCLUDE_OPTIONAL,
            ),
            readonly: modifier(
                modifiers,
                MappedTypeModifiers::INCLUDE_READONLY,
                MappedTypeModifiers::EXCLUDE_READONLY,
            ),
        })
    }

    /// `C extends E ? X : Y` that the checker defers (its check type names
    /// a type parameter): its check and `extends` types as the checker
    /// instantiates them, the names `infer` declares in `extends` with
    /// their constraints, and its branches.
    pub(super) fn lower_conditional_type(
        &mut self,
        t: TypeId,
        depth: u32,
        walk: &mut Walk,
    ) -> Lowered {
        if let Some((alias, arguments)) = self.utility_of_conditional(t) {
            let below = depth.saturating_add(1);
            self.charge_nodes(walk, 1)?;
            let arguments = self.lower_types_within(&arguments, below, walk)?;
            return Ok(Type::alias_ref(
                submilli_front_end::Package::prelude(),
                alias.name.clone(),
                alias.mangled_name.clone(),
                arguments,
            ));
        }
        let (check, extends, mapper, parameters, node) = match &self.checker.ty(t).data {
            TypeData::Conditional(conditional) => {
                // A defence: the checker never holds a root borrowed
                // across a query.
                let Ok(root) = conditional.root.try_borrow() else {
                    return Err(Outside::Unexpressed(Cause::Unnamed).into());
                };
                (
                    conditional.check_type,
                    conditional.extends_type,
                    conditional.mapper,
                    root.infer_type_parameters.clone(),
                    root.node,
                )
            }
            _ => return Err(Outside::Unexpressed(Cause::Unnamed).into()),
        };
        let infers: Vec<String> = parameters
            .iter()
            .map(|parameter| self.binder_name(*parameter))
            .collect();
        let true_ty = self.checker.get_true_type_from_conditional_type(t);
        let false_ty = self.checker.get_false_type_from_conditional_type(t);
        let below = depth.saturating_add(1);
        self.charge_nodes(walk, 1)?;
        let check = self.lower_type_within(check, below, walk)?;
        let extends = self.lower_type_within(extends, below, walk)?;
        let infer_constraints =
            self.lower_infer_constraints(&parameters, (node, mapper), &extends, below, walk)?;
        let true_ty = self.lower_type_within(true_ty, below, walk)?;
        let false_ty = self.lower_type_within(false_ty, below, walk)?;
        Ok(Type::Conditional {
            check: Box::new(check),
            extends: Box::new(extends),
            infers,
            infer_constraints,
            true_ty: Box::new(true_ty),
            false_ty: Box::new(false_ty),
        })
    }

    /// The constraint of each of the `infer` names `parameters` of the
    /// conditional type written at `node`, by position
    /// (`Conditional.infer_constraints`, CD-031), at the instance `mapper`
    /// gives; empty where none has one to write.
    ///
    /// It is the constraint TypeScript gives the name, written (`infer N
    /// extends C`) or implied by the place that holds it (a template, a
    /// rest element, `Box<infer N>` of a `Box<X extends string>`), unless
    /// `extends`, the type as lowered, keeps that place
    /// ([`Self::keeps_places`]). A name with no constraint that `extends`
    /// does not hold at all has `unknown`, which says so.
    ///
    /// A written constraint with no form is the type's. An implied one with
    /// none (it holds an `any` or a symbol) is left out (I-1764), and so is
    /// each that may be where the program meets a limit with them (`states_implied_constraints`, I-1767). One that names a
    /// type variable bound inside the `extends` type has no form (CD-163,
    /// I-1765).
    fn lower_infer_constraints(
        &mut self,
        parameters: &[TypeId],
        (node, mapper): (Node, MapperId),
        extends: &Type,
        depth: u32,
        walk: &mut Walk,
    ) -> Result<Vec<Option<Type>>, NotLowered> {
        let mut held: Option<BTreeSet<&str>> = None;
        let mut constraints = Vec::with_capacity(parameters.len());
        for parameter in parameters {
            let constraint = self.checker.get_constraint_of_type_parameter(*parameter);
            if constraint.is_nil() {
                let name = self.binder_name(*parameter);
                let held = held.get_or_insert_with(|| type_variables(extends));
                constraints.push((!held.contains(name.as_str())).then_some(Type::Unknown));
                continue;
            }
            let written = self.checker.get_constraint_declaration(*parameter);
            // One a dependency's declaration writes may be its author's or
            // only have been implied there. A script may leave out both, as
            // no caller reads its types; a package keeps it (I-1767).
            let may_leave_out = written.is_nil()
                || self.modules.root_module().is_none()
                    && !self
                        .modules
                        .is_root(get_source_file_of_node(self.ast, written));
            if may_leave_out {
                let is_kept = written.is_nil() && self.keeps_places(*parameter, node);
                if !self.states_implied_constraints || is_kept {
                    constraints.push(None);
                    continue;
                }
                self.charge_implied_constraint(1)?;
            }
            let nodes_before = walk.nodes();
            let constraint = if mapper.is_some() {
                self.checker.instantiate_type(constraint, mapper)
            } else {
                constraint
            };
            let lowered = self
                .lower_type_within(constraint, depth, walk)
                .and_then(|lowered| {
                    if self.names_a_binder_within_extends(&lowered, parameters, node) {
                        Err(Outside::Unexpressed(Cause::InferConstraint).into())
                    } else {
                        Ok(lowered)
                    }
                })
                // (A type parameter of a function type inside the `extends`
                // type is not in scope at all.)
                .map_err(|stopped| match stopped {
                    NotLowered::Outside(Outside::Unexpressed(Cause::Unnamed)) => {
                        Outside::Unexpressed(Cause::InferConstraint).into()
                    }
                    stopped => stopped,
                });
            if may_leave_out {
                self.charge_implied_constraint(walk.nodes().saturating_sub(nodes_before))?;
            }
            constraints.push(match lowered {
                Ok(lowered) => Some(lowered),
                Err(NotLowered::Outside(_)) if written.is_nil() => None,
                Err(stopped) => return Err(stopped),
            });
        }
        if constraints.iter().all(Option::is_none) {
            constraints.clear();
        }
        Ok(constraints)
    }

    /// Charges `nodes` of a constraint that may be left out:
    /// past [`MAX_IMPLIED_CONSTRAINT_NODES`] over the whole program, it is
    /// lowered again without them (`script`'s
    /// `Walked::WithoutImpliedConstraints`), so that their copies neither
    /// take the parts of the types that hold them nor grow a package's
    /// declaration past what a caller's scope may be.
    fn charge_implied_constraint(&mut self, nodes: u64) -> Result<(), NotLowered> {
        self.implied_constraint_nodes = self.implied_constraint_nodes.saturating_add(nodes);
        if self.implied_constraint_nodes > MAX_IMPLIED_CONSTRAINT_NODES {
            return Err(NotLowered::Limit(TypeTooLarge::Nodes.into()));
        }
        Ok(())
    }

    /// Whether the `extends` type of the conditional type at `node` keeps,
    /// as lowered, each place that declares the `infer` name `parameter`:
    /// between the two are only types the lowering writes as they are. An
    /// alias may forget its argument, or be its argument alone; a union, an
    /// operator and a mapped type may reduce to a type without the place.
    fn keeps_places(&mut self, parameter: TypeId, node: Node) -> bool {
        let ast = self.ast;
        let extends = node.extends_type(ast);
        let symbol = self.checker.ty(parameter).symbol;
        if symbol.is_nil() {
            return false;
        }
        let declarations = self.checker.sym(symbol).declarations.clone();
        for declaration in declarations {
            // (The type parameter's `infer` type, whose place is its
            // parent.)
            let mut place = declaration.parent(ast);
            while place != extends {
                place = place.parent(ast);
                let is_kept = match place.kind(ast) {
                    SyntaxKind::ParenthesizedType
                    | SyntaxKind::ArrayType
                    | SyntaxKind::TupleType
                    | SyntaxKind::NamedTupleMember
                    | SyntaxKind::OptionalType
                    | SyntaxKind::RestType
                    | SyntaxKind::TemplateLiteralType
                    | SyntaxKind::TemplateLiteralTypeSpan
                    | SyntaxKind::TypeLiteral
                    | SyntaxKind::PropertySignature
                    | SyntaxKind::MethodSignature
                    | SyntaxKind::FunctionType
                    | SyntaxKind::Parameter => true,
                    SyntaxKind::TypeReference => {
                        let referenced = self.checker.get_symbol_from_type_reference(place);
                        !referenced.is_nil()
                            && self
                                .checker
                                .sym(referenced)
                                .flags
                                .intersects(SymbolFlags::INTERFACE | SymbolFlags::CLASS)
                    }
                    _ => false,
                };
                if !is_kept {
                    return false;
                }
            }
        }
        true
    }

    /// Whether `constraint` names a type variable that something inside the
    /// `extends` type of the conditional type at `node` binds, other than
    /// its own `infer` names `parameters`: a mapped type's key (`{ [P in
    /// keyof T as infer U extends P]: … }`). The contract holds a
    /// constraint beside the clause's names, outside that binder. By the
    /// declaration, as an instance's `extends` type binds a copy.
    fn names_a_binder_within_extends(
        &self,
        constraint: &Type,
        parameters: &[TypeId],
        node: Node,
    ) -> bool {
        let extends = node.extends_type(self.ast);
        let mut binders = Binders::default();
        let mut pending = vec![(constraint, 0)];
        while let Some((ty, scope)) = pending.pop() {
            if let Type::TypeVar(name) = ty
                && !binders.binds(scope, name)
                && let Some(binder) = self.binders.get(name)
                && !parameters.contains(binder)
                && self.is_declared_within(*binder, extends)
            {
                return true;
            }
            binders.push_children(ty, scope, &mut pending);
        }
        false
    }

    /// Whether a declaration of the type parameter `parameter` is inside
    /// `node`.
    fn is_declared_within(&self, parameter: TypeId, node: Node) -> bool {
        let symbol = self.checker.ty(parameter).symbol;
        !symbol.is_nil()
            && self
                .checker
                .sym(symbol)
                .declarations
                .iter()
                .any(|declaration| is_node_descendant_of(self.ast, *declaration, node))
    }

    /// An intersection of `members` that normalizes to neither an object
    /// type nor a refinement (`T & U`, `string & { brand: true }`, an array
    /// or a function with members): its members, each lowered, in the
    /// contract's canonical form (`Type::intersection`: the checker's
    /// operand order, which a callable intersection resolves overloads by).
    pub(super) fn lower_generic_intersection(
        &mut self,
        members: &[TypeId],
        depth: u32,
        walk: &mut Walk,
    ) -> Lowered {
        let lowered = self.lower_types_within(members, depth.saturating_add(1), walk)?;
        let intersection = Type::intersection(lowered);
        // A defence: the checker has already reduced an intersection of
        // no common value to `never`.
        if matches!(intersection, Type::Error) {
            return Err(Outside::Unexpressed(Cause::Unnamed).into());
        }
        Ok(intersection)
    }

    /// The name the type variable `parameter`, a mapped type's key or a
    /// name `infer` declares, is written by: its own where no type
    /// parameter of the script, no other such variable and no type
    /// parameter of the inherited method being lowered has it, else a
    /// fresh one ([`Self::fresh_type_variable_name`]). The same for every
    /// use of the type variable, and no two of them share a name, so a
    /// binder written inside another (an alias's body instantiated inside
    /// a mapped type, `Record<K, P>` in `{ [P in keyof T]: … }`) never
    /// captures a name the outer one binds.
    pub(super) fn binder_name(&mut self, parameter: TypeId) -> String {
        if let Some(name) = self.binder_names.get(&parameter) {
            return name.clone();
        }
        let symbol = self.checker.ty(parameter).symbol;
        let own = if symbol.is_nil() {
            "K".to_string()
        } else {
            literal_text(self.ast.names.text(&self.checker.sym(symbol).name))
        };
        let declared = self.script_names().declared.contains(&own);
        let name = if declared
            || self.generated_names.contains(&own)
            || self.inherited_names.contains(&own)
        {
            let inherited = self.inherited_names.clone();
            self.fresh_type_variable_name(&own, &inherited)
        } else {
            self.generated_names.insert(own.clone());
            own
        };
        self.binder_names.insert(parameter, name.clone());
        self.binders.insert(name.clone(), parameter);
        name
    }

    /// A name for a type variable of the name `own` that the lowering
    /// writes by another: `<own>_<n>` for the first `n` (from the last one
    /// given for `own`) that no type parameter or type variable the script
    /// writes has, no name given before has, and `also` does not hold.
    /// Each name tried is tried once per `own`: linear in what it gives.
    pub(super) fn fresh_type_variable_name(
        &mut self,
        own: &str,
        also: &FxHashSet<String>,
    ) -> String {
        let mut next = self.next_name_suffix.get(own).copied().unwrap_or(1);
        loop {
            let candidate = format!("{own}_{next}");
            next = next.saturating_add(1);
            let taken = self.script_names().written.contains(&candidate)
                || self.generated_names.contains(&candidate)
                || also.contains(&candidate);
            if !taken {
                self.next_name_suffix.insert(own.to_string(), next);
                self.generated_names.insert(candidate.clone());
                return candidate;
            }
        }
    }

    /// The names of the type parameters the script declares (of its
    /// functions, type declarations and their methods: `declared`) and of
    /// every type variable it writes (those too, and the keys of its mapped
    /// types and its `infer` names: `written`), found once, by a walk of
    /// the script with a work list.
    pub(super) fn script_names(&mut self) -> &ScriptNames {
        let ast = self.ast;
        let roots: Vec<crate::prelude::Node> = self.modules.roots().collect();
        self.script_type_parameters.get_or_init(|| {
            let mut names = ScriptNames::default();
            let mut pending = roots;
            while let Some(node) = pending.pop() {
                if node.kind(ast) == SyntaxKind::TypeParameter {
                    let name = literal_text(node.name(ast).text(ast));
                    if !matches!(
                        node.parent(ast).kind(ast),
                        SyntaxKind::MappedType | SyntaxKind::InferType
                    ) {
                        names.declared.insert(name.clone());
                        names
                            .declarations
                            .entry(name.clone())
                            .and_modify(|only| *only = None)
                            .or_insert(Some(node));
                    }
                    names.written.insert(name);
                }
                node.for_each_child(ast, |child| {
                    pending.push(child);
                    false
                });
            }
            names
        })
    }
}

/// The script's type variable names (`Lowerer::script_names`).
#[derive(Default)]
pub(super) struct ScriptNames {
    /// Of its type parameters.
    pub(super) declared: FxHashSet<String>,
    /// Of every type variable it writes.
    pub(super) written: FxHashSet<String>,
    /// Of each name of `declared`, the script's one type parameter of it,
    /// or `None` where it declares more than one.
    pub(super) declarations: FxHashMap<String, Option<crate::prelude::Node>>,
}

/// A mapped type's `?` or `readonly` modifier of the checker's `modifiers`,
/// whose flags for `+` and `-` are `include` and `exclude`.
fn modifier(
    modifiers: MappedTypeModifiers,
    include: MappedTypeModifiers,
    exclude: MappedTypeModifiers,
) -> MappedModifier {
    if modifiers.intersects(include) {
        MappedModifier::Add
    } else if modifiers.intersects(exclude) {
        MappedModifier::Remove
    } else {
        MappedModifier::Keep
    }
}
