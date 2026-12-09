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

use rustc_hash::{FxHashMap, FxHashSet};
use submilli_front_end::Type;
use submilli_front_end::types::MappedModifier;

use super::script::Lowerer;
use super::types::{Lowered, Outside, Walk};
use crate::prelude::{MappedTypeModifiers, SyntaxKind, TypeData, TypeId};
use crate::sources::literal_text;

impl Lowerer<'_, '_> {
    /// `{ [K in C as N]: X }` while its constraint names a type parameter
    /// (the checker's generic mapped type): its key, constraint, `as`
    /// clause, template as written (without the `undefined` the checker's
    /// template adds for a `?` modifier) and modifiers.
    pub(super) fn lower_mapped_type(&mut self, t: TypeId, depth: u32, walk: &mut Walk) -> Lowered {
        let (declaration, mapper) = match &self.checker.ty(t).data {
            TypeData::Mapped(mapped) => (mapped.declaration(), mapped.object.mapper),
            _ => return Err(Outside::Unexpressed.into()),
        };
        let ast = self.ast;
        let template_node = declaration.type_(ast);
        if template_node.is_nil() {
            // `{ [K in C] }`, of an error the checker reported.
            return Err(Outside::Unexpressed.into());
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
    /// instantiates them, the names `infer` declares in `extends`, and its
    /// branches.
    pub(super) fn lower_conditional_type(
        &mut self,
        t: TypeId,
        depth: u32,
        walk: &mut Walk,
    ) -> Lowered {
        let (check, extends, infers) = match &self.checker.ty(t).data {
            TypeData::Conditional(conditional) => {
                // A defence: the checker never holds a root borrowed
                // across a query.
                let Ok(root) = conditional.root.try_borrow() else {
                    return Err(Outside::Unexpressed.into());
                };
                (
                    conditional.check_type,
                    conditional.extends_type,
                    root.infer_type_parameters.clone(),
                )
            }
            _ => return Err(Outside::Unexpressed.into()),
        };
        // An `infer N extends C`: its constraint is the contract's
        // `Conditional.infer_constraints` at the pin (CD-031, SUB-2508),
        // which INT-079 writes; until then refused, as dropping it changes
        // the type (`infer U extends string` matches fewer types).
        let ast = self.ast;
        let constrained = infers.iter().any(|parameter| {
            let symbol = self.checker.ty(*parameter).symbol;
            !symbol.is_nil()
                && self
                    .checker
                    .sym(symbol)
                    .declarations
                    .iter()
                    .any(|declaration| {
                        declaration.kind(ast) == SyntaxKind::TypeParameter
                            && !declaration.constraint(ast).is_nil()
                    })
        });
        if constrained {
            return Err(Outside::ConstrainedInfer.into());
        }
        let infers: Vec<String> = infers
            .iter()
            .map(|parameter| self.binder_name(*parameter))
            .collect();
        let true_ty = self.checker.get_true_type_from_conditional_type(t);
        let false_ty = self.checker.get_false_type_from_conditional_type(t);
        let below = depth.saturating_add(1);
        self.charge_nodes(walk, 1)?;
        let check = self.lower_type_within(check, below, walk)?;
        let extends = self.lower_type_within(extends, below, walk)?;
        let true_ty = self.lower_type_within(true_ty, below, walk)?;
        let false_ty = self.lower_type_within(false_ty, below, walk)?;
        Ok(Type::Conditional {
            infer_constraints: Vec::new(),
            check: Box::new(check),
            extends: Box::new(extends),
            infers,
            true_ty: Box::new(true_ty),
            false_ty: Box::new(false_ty),
        })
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
            return Err(Outside::Unexpressed.into());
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
