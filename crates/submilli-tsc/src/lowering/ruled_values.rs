//! Where the value of `Array.from` or `Object.assign` loses the rules of
//! its calls (INT-125).
//!
//! What a call of either gives is not what the prelude's signature says of
//! every argument: the rules of rows `array-from-array-like` (O-124),
//! `object-assign-member-type` (O-174), `interface-instance-spread` (O-169)
//! and `builtin-namespace-write` (O-151), and the call's own type of rows
//! `object-assign-primitive-source`, `-nullish-source` and
//! `-instance-source` (O-215 to O-217). Each finds the call by the method's
//! declaration, which the value's type keeps (`const a = Object.assign`, a
//! `typeof Object.assign`), so a call of the value is ruled as the method's
//! is. Two places drop it, and the value is refused there (STC0025), as the
//! whole value was before it was lowered (owner PRF-185, which gives each
//! rule's own error):
//!
//! - **a function type of the program's** that receives it, where a caller
//!   of that type would get what a rule rejects or types otherwise
//!   ([`Lowerer::refuse_misruled_flow`]). At any other
//!   (`(values: Iterable<number>) => number[]`) it is converted as every
//!   overload set is (`overload_sets`). At one of type parameters of its
//!   own (`<T>(source: { length: number }) => T[]`), and at any from inside
//!   another value, it is refused whole, by the walk of the value's flow
//!   (`generic_conversions::Rule::ruled_set_received`). Its instantiation
//!   (`Array.from<number>`) is a set of no type parameters, which flows
//!   with no conversion, also from inside another value: it is refused
//!   where it is written ([`Lowerer::refuse_ruled_instantiation`]);
//! - **a package's declaration**, which writes the type as its function
//!   types alone: an exported value or type that holds it is refused
//!   ([`Lowerer::refuse_published_ruled_values`]).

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
use submilli_front_end::type_size::for_each_child;
use submilli_front_end::{MangledName, Type, TypeKind};

use super::declarations::types_named;
use super::exports::{Exported, Exports, Namespace, go_on};
use super::package_declaration::{ModuleSurface, value_types};
use super::script::{Lowerer, Step};
use crate::prelude::{Node, SignatureId, SignatureKind, SyntaxKind, TypeId};

/// A method whose calls have rules of their own.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Ruled {
    /// `Array.from`.
    From,
    /// `Object.assign`.
    Assign,
}

impl Ruled {
    const fn name(self) -> &'static str {
        match self {
            Ruled::From => "Array.from",
            Ruled::Assign => "Object.assign",
        }
    }

    /// What to write in the place of the value.
    const fn repair(self) -> &'static str {
        match self {
            Ruled::From => {
                "write the function that makes the call, whose own errors name what to change: \
                 `(source) => Array.from(source)`"
            }
            Ruled::Assign => {
                "write the function that makes the call, whose own errors name what to change: \
                 `(target, source) => Object.assign(target, source)`"
            }
        }
    }
}

impl Lowerer<'_, '_> {
    /// The method `signature` is one of, or an instance of one, where that
    /// is `Array.from` or `Object.assign` of the prelude.
    pub(super) fn ruled(&mut self, signature: SignatureId) -> Option<Ruled> {
        if self.checker.is_object_assign(signature) {
            return Some(Ruled::Assign);
        }
        crate::array_rules::is_array_from(self.checker, self.ast, signature).then_some(Ruled::From)
    }

    /// The refusal of the value `node`, received as its overload `overload`
    /// at the function type `member` of the one signature `target`, where a
    /// call through that type is one the rules of `overload`'s calls reject
    /// or type otherwise (see the module documentation).
    pub(super) fn refuse_misruled_flow(
        &mut self,
        node: Node,
        overload: SignatureId,
        (member, target): (TypeId, SignatureId),
    ) -> Step<()> {
        let Some(ruled) = self.ruled(overload) else {
            return Ok(());
        };
        self.checker.begin_query();
        let instance = self.checker.instantiate_signature_in_context_of(
            overload,
            target,
            crate::prelude::InferenceContextId::NIL,
            None,
        );
        let loses = match ruled {
            Ruled::From => crate::array_rules::is_misread_at(self.checker, instance, target),
            Ruled::Assign => {
                crate::copy_rules::is_mistyped_at(self.checker, self.ast, instance, target)
            }
        };
        if !loses {
            return Ok(());
        }
        let construct = format!(
            "the value of `{}` used as `{}`",
            ruled.name(),
            self.type_text(member),
        );
        let note = format!(
            "a call through that type gives a value that is not always of the type TypeScript \
             gives it, or writes one: {}",
            ruled.repair()
        );
        Err(self.refuse_with_note(node, &construct, note))
    }

    /// The refusal of the instantiation expression `node` of a value of the
    /// type `ty`, where that is `Array.from` or `Object.assign` (see the
    /// module documentation).
    pub(super) fn refuse_ruled_instantiation(
        &mut self,
        node: Node,
        ty: Option<TypeId>,
    ) -> Step<()> {
        let signature = ty.and_then(|ty| {
            let present = self.checker.get_non_nullable_type(ty);
            let signatures = self
                .checker
                .get_signatures_of_type(present, SignatureKind::CALL);
            signatures.first().copied()
        });
        let Some(ruled) = signature.and_then(|signature| self.ruled(signature)) else {
            return Ok(());
        };
        let construct = format!("an instantiation expression of `{}`", ruled.name());
        let note = format!(
            "a call of its value gives one that is not always of the type TypeScript gives it: \
             pass the type arguments where the function is called, or {}",
            ruled.repair()
        );
        Err(self.refuse_with_note(node, &construct, note))
    }

    /// Notes `ty`, the type of the overload set `signatures` of a package,
    /// where the set is `Array.from`'s or `Object.assign`'s, for
    /// [`Self::refuse_published_ruled_values`].
    pub(super) fn note_ruled_set(&mut self, signatures: &[SignatureId], ty: &Type) {
        if self.modules.root_module().is_none() {
            return;
        }
        let ruled = signatures.first().and_then(|first| self.ruled(*first));
        if let Some(ruled) = ruled
            && !self.ruled_sets.iter().any(|(_, noted)| noted == ty)
        {
            self.ruled_sets.push((ruled, ty.clone()));
        }
    }

    /// The refusals of the names of `exported` whose value or type in
    /// `surface`, or a type of the package that it names, holds the value
    /// of `Array.from` or `Object.assign`: at each first name that reaches
    /// one. Each type of the package is read once. A value exported as a
    /// type alone is left out of `surface` instead: no program reads it, and
    /// a package may export every name of a module so (`export type *`).
    pub(super) fn refuse_published_ruled_values(
        &mut self,
        exported: &[Exported],
        surface: &mut ModuleSurface,
    ) -> Step<()> {
        if self.ruled_sets.is_empty() {
            return Ok(());
        }
        for name in self.type_only_ruled_values(exported, surface) {
            surface.leave_out_value(&name);
        }
        let mut read: FxHashSet<MangledName> = FxHashSet::default();
        let mut found: Vec<(Node, Ruled, String)> = Vec::new();
        for name in exported {
            if is_type_only_value(name) {
                continue;
            }
            let types = match name.namespace {
                Namespace::Value => surface.exported_value(&name.public).map(value_types),
                Namespace::Type => None,
            };
            let named = match name.namespace {
                Namespace::Value => None,
                Namespace::Type => surface.exported_type(&name.public),
            };
            let named = named.map(|entry| entry.mangled_name.clone());
            let roots = (types.unwrap_or_default(), named.into_iter().collect());
            if let Some(ruled) = self.ruled_set_in(roots, &mut read) {
                found.push((name.node, ruled, name.public.clone()));
            }
        }
        for (node, ruled, name) in found {
            let construct = format!(
                "the export `{name}`, whose type holds that of `{}`",
                ruled.name()
            );
            let note = format!(
                "a package that imports it would read a value whose type is not always the one \
                 TypeScript gives it: {}",
                ruled.repair()
            );
            let stop = self.refuse_with_note(node, &construct, note);
            go_on(stop)?;
        }
        Ok(())
    }

    /// The names of the values `exported` as a type alone whose type holds
    /// a noted set, itself or through the types it names. Each type is read
    /// once, whatever the values that name it.
    fn type_only_ruled_values(
        &self,
        exported: &[Exported],
        surface: &ModuleSurface,
    ) -> Vec<String> {
        let mut ruled = Vec::new();
        let mut naming: Vec<(&str, Vec<MangledName>)> = Vec::new();
        for name in exported.iter().filter(|name| is_type_only_value(name)) {
            let Some(value) = surface.exported_value(&name.public) else {
                continue;
            };
            match self.noted_in(value_types(value)) {
                Ok(_) => ruled.push(name.public.clone()),
                Err(names) => naming.push((&name.public, names)),
            }
        }
        // The types of the package that the values reach: which name each,
        // and which hold a set themselves.
        let mut named_by: FxHashMap<MangledName, Vec<MangledName>> = FxHashMap::default();
        let mut holding: Vec<MangledName> = Vec::new();
        let mut read: FxHashSet<MangledName> = FxHashSet::default();
        let mut pending: Vec<MangledName> = naming
            .iter()
            .flat_map(|(_, names)| names.iter().cloned())
            .collect();
        while let Some(name) = pending.pop() {
            if !read.insert(name.clone()) {
                continue;
            }
            let Some(types) = self.types_of(&name) else {
                continue;
            };
            match self.noted_in(types.0) {
                Ok(_) => holding.push(name),
                Err(names) => {
                    for named in names.into_iter().chain(types.1) {
                        pending.push(named.clone());
                        named_by.entry(named).or_default().push(name.clone());
                    }
                }
            }
        }
        // And back, from those to each that reaches one.
        let mut held: FxHashSet<MangledName> = FxHashSet::default();
        while let Some(name) = holding.pop() {
            if let Some(by) = named_by.remove(&name) {
                holding.extend(by);
            }
            held.insert(name);
        }
        ruled.extend(
            naming
                .into_iter()
                .filter(|(_, names)| names.iter().any(|name| held.contains(name)))
                .map(|(name, _)| name.to_string()),
        );
        ruled
    }

    /// The first of the noted sets that `types` hold, else the types they
    /// name. An explicit stack: a type nests as deep as its limits allow.
    fn noted_in(&self, mut types: Vec<&Type>) -> Result<Ruled, Vec<MangledName>> {
        let mut names = Vec::new();
        while let Some(ty) = types.pop() {
            if let Some((ruled, _)) = self
                .ruled_sets
                .iter()
                .find(|(_, noted)| holds_set(ty, noted))
            {
                return Ok(*ruled);
            }
            if let Type::InterfaceRef { mangled, .. }
            | Type::ClassRef { mangled, .. }
            | Type::Alias { mangled, .. }
            | Type::AliasRef { mangled, .. } = ty
            {
                names.push(mangled.clone());
            }
            for_each_child(ty, |child| types.push(child));
        }
        Err(names)
    }

    /// The types that the package's type `name` is written with, and the
    /// class it extends; `None` for a type of no declaration of the package.
    fn types_of(&self, name: &MangledName) -> Option<(Vec<&Type>, Option<MangledName>)> {
        let entry = self
            .library
            .script()
            .and_then(|script| script.of_mangled(name))
            .and_then(super::declarations::ScriptType::built)?;
        let parent = match &entry.kind {
            TypeKind::Class {
                extends: Some(extends),
                ..
            } => Some(extends.parent.clone()),
            _ => None,
        };
        Some((types_named(entry), parent))
    }

    /// The first of the noted sets that a type of `types`, or of the
    /// package's types these and `names` name, holds; `read` the types read
    /// before.
    fn ruled_set_in(
        &self,
        (types, names): (Vec<&Type>, Vec<MangledName>),
        read: &mut FxHashSet<MangledName>,
    ) -> Option<Ruled> {
        let (mut types, mut names) = (types, names);
        loop {
            match self.noted_in(types) {
                Ok(ruled) => return Some(ruled),
                Err(named) => names.extend(named),
            }
            types = Vec::new();
            let name = names.pop()?;
            if !read.insert(name.clone()) {
                continue;
            }
            if let Some((named, parent)) = self.types_of(&name) {
                types = named;
                names.extend(parent);
            }
        }
    }
}

/// Whether `name` is a value's, exported as a type alone.
fn is_type_only_value(name: &Exported) -> bool {
    name.namespace == Namespace::Value && name.what == Exports::TypeOnly
}

/// Whether `ty` is the overload set `noted`, or an intersection it is
/// written into with other types (`typeof Array.from & typeof
/// Object.assign`, whose parts are both sets').
fn holds_set(ty: &Type, noted: &Type) -> bool {
    match (ty, noted) {
        (Type::Intersection(parts), Type::Intersection(of_set)) => {
            of_set.iter().all(|part| parts.contains(part))
        }
        _ => ty == noted,
    }
}
