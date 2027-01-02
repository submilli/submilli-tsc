//! Types by the members TypeScript knows: the form the run-time tests are
//! written in.
//!
//! The tree writes an intersection with a generic mapped type
//! (`Partial<T> & { x: 1 }`) as TypeScript has it (`structures`, I-613), and
//! the back end's test of a mapped type passes every value. So what a value
//! is tested against has each such intersection as the object type of the
//! members TypeScript knows: the target of a checked cast, and the members
//! of the interfaces and the classes it refers to, whose tests are written
//! from their declarations (D-1182).

use std::collections::BTreeMap;
use std::rc::Rc;

use rustc_hash::FxHashMap;
use submilli_front_end::{MangledName, Type, TypeKind, TypeSymbol, mangle};

use super::elements::holds_mapped_intersection;
use super::script::Lowerer;
use super::structures::without_undefined;
use super::types::TypeLimit;
use crate::prelude::{SymbolId, TypeData, TypeId};
use crate::sources::literal_text;

/// What a declaration's types are by the members TypeScript knows, of each
/// that holds an intersection with a generic mapped type.
#[derive(Debug, Default)]
pub(super) struct KnownMembers {
    /// Its properties, or its fields, by their names.
    pub(super) properties: BTreeMap<String, Type>,
    /// The values of its index signatures, by their keys.
    pub(super) indexes: BTreeMap<Type, Type>,
    /// The bases of an interface, every one, where one of them holds such an
    /// intersection.
    pub(super) bases: Option<Vec<Type>>,
    /// The type arguments of a class's base, where one of them holds such an
    /// intersection.
    pub(super) base_arguments: Option<Vec<Type>>,
}

/// The interfaces and the classes whose members were asked for.
#[derive(Default)]
pub(super) struct KnownDeclarations {
    /// The symbol of each declaration of the global scope a type of the
    /// program refers to.
    symbols: FxHashMap<MangledName, SymbolId>,
    members: FxHashMap<MangledName, Rc<KnownMembers>>,
}

impl Lowerer<'_, '_> {
    /// Notes that `symbol` is the interface or the class `entry`.
    pub(super) fn note_declaration(&mut self, entry: &TypeSymbol, symbol: SymbolId) {
        if !self
            .known_declarations
            .symbols
            .contains_key(&entry.mangled_name)
        {
            self.known_declarations
                .symbols
                .insert(entry.mangled_name.clone(), symbol);
        }
    }

    /// `t` lowered with each intersection with a generic mapped type in it
    /// written as the object type of the members TypeScript knows: what a
    /// cast to `t` tests of its value.
    pub(super) fn lower_by_members(&mut self, t: TypeId) -> Result<Option<Type>, TypeLimit> {
        self.by_members(|lowerer| lowerer.lower_type(t))
    }

    /// `t` as a run-time test compares a value with it: lowered, and by the
    /// members TypeScript knows where that holds an intersection with a
    /// generic mapped type.
    pub(super) fn lower_tested(&mut self, t: TypeId) -> Result<Option<Type>, TypeLimit> {
        let lowered = self.lower_type(t)?;
        match &lowered {
            Some(written) if holds_mapped_intersection(written) => self.lower_by_members(t),
            _ => Ok(lowered),
        }
    }

    /// What `lower` gives with each intersection with a generic mapped type
    /// written by the members TypeScript knows.
    pub(super) fn by_members<T>(&mut self, lower: impl FnOnce(&mut Self) -> T) -> T {
        // (Of forms of their own: none is kept with the program's.)
        let types = std::mem::take(&mut self.lowered_types);
        let labels = std::mem::take(&mut self.lowered_labels);
        let synthesized = std::mem::take(&mut self.synthesized_by_type);
        let around = std::mem::replace(&mut self.members_only, true);
        let lowered = lower(self);
        self.members_only = around;
        self.take_types_back(types);
        self.lowered_labels = labels;
        self.synthesized_by_type = synthesized;
        lowered
    }

    /// The types of the declaration of the interface or the class `mangled`
    /// that hold an intersection with a generic mapped type, by the members
    /// TypeScript knows; read once. A type that has no such form is left
    /// out: it stays as the declaration writes it.
    pub(super) fn known_members_of(&mut self, mangled: &MangledName) -> Rc<KnownMembers> {
        if let Some(known) = self.known_declarations.members.get(mangled) {
            return Rc::clone(known);
        }
        // (A declaration of the script being built has no members yet.)
        let is_built = self
            .library
            .script()
            .and_then(|script| script.of_mangled(mangled))
            .is_none_or(|script_type| script_type.built().is_some());
        let known = Rc::new(self.read_known_members(mangled));
        if !is_built {
            return known;
        }
        self.known_declarations
            .members
            .insert(mangled.clone(), Rc::clone(&known));
        known
    }

    fn read_known_members(&mut self, mangled: &MangledName) -> KnownMembers {
        let mut known = KnownMembers::default();
        let Some((entry, package)) = self.library.type_by_mangled(mangled) else {
            return known;
        };
        // (The prelude's declarations are its own, none with a mapped type.)
        if package == mangle::PRELUDE_PACKAGE {
            return known;
        }
        let script = self
            .library
            .script()
            .and_then(|script| script.of_mangled(mangled))
            .map(|script_type| script_type.symbol);
        if script.is_some() && !declares_mapped_intersection(entry) {
            return known;
        }
        let Some(symbol) = script.or_else(|| self.known_declarations.symbols.get(mangled).copied())
        else {
            return known;
        };
        self.checker.begin_query();
        let declared = self.checker.get_declared_type_of_symbol(symbol);
        // A type parameter of another package's declaration is none of this
        // program's: it has the name the package gives it.
        let named = match (script, &entry.kind) {
            (None, TypeKind::Interface { generics, .. } | TypeKind::Class { generics, .. }) => {
                self.name_type_parameters(declared, &generics.names)
            }
            _ => Vec::new(),
        };
        self.by_members(|lowerer| lowerer.read_declared_members(entry, declared, &mut known));
        for parameter in named {
            self.renamed_type_parameters.remove(&parameter);
        }
        known
    }

    /// The types of the declaration `entry`, whose declared type is
    /// `declared`, that hold an intersection with a generic mapped type,
    /// lowered by the members TypeScript knows into `known`. Another
    /// package's others are lowered too: the declarations they refer to are
    /// then known by their symbols.
    fn read_declared_members(
        &mut self,
        entry: &TypeSymbol,
        declared: TypeId,
        known: &mut KnownMembers,
    ) {
        for property in self.checker.get_properties_of_type(declared).iter() {
            let name = literal_text(self.ast.names.text(&self.checker.sym(*property).name));
            let Some((written, optional)) = declared_property(entry, &name) else {
                continue;
            };
            let ty = self.checker.get_type_of_symbol(*property);
            if let Ok(Some(tested)) = self.lower_type(ty)
                && holds_mapped_intersection(written)
            {
                let tested = if optional {
                    without_undefined(tested)
                } else {
                    tested
                };
                known.properties.insert(name, tested);
            }
        }
        let (index, more_indexes, extends) = match &entry.kind {
            TypeKind::Interface {
                index,
                more_indexes,
                extends,
                ..
            } => (index, more_indexes, extends),
            TypeKind::Class {
                extends: Some(extends),
                ..
            } => {
                let base = self.checker.get_base_types(declared).first().copied();
                if let Some(base) = base
                    && let Ok(Some(Type::ClassRef { args, .. })) = self.lower_type(base)
                    && extends.args.iter().any(holds_mapped_intersection)
                {
                    known.base_arguments = Some(args);
                }
                return;
            }
            _ => return,
        };
        for info in self.checker.get_index_infos_of_type(declared).iter() {
            let info = self.checker.index_info(*info);
            let (key, value) = (info.key_type, info.value_type);
            if let (Ok(Some(key)), Ok(Some(tested))) =
                (self.lower_type(key), self.lower_type(value))
                && submilli_front_end::stored_index_signatures(index, more_indexes).any(
                    |signature| {
                        *signature.key == key && holds_mapped_intersection(&signature.value)
                    },
                )
            {
                known.indexes.insert(key, tested);
            }
        }
        // (A class is no base of the entry's: D-420.)
        let mut bases = Vec::with_capacity(extends.len());
        for base in self.checker.get_base_types(declared) {
            let Ok(Some(base)) = self.lower_type(base) else {
                return;
            };
            if !matches!(base.peel(), Type::ClassRef { .. }) {
                bases.push(base);
            }
        }
        if extends.iter().any(holds_mapped_intersection) {
            known.bases = Some(bases);
        }
    }

    /// Names the type parameters of the interface or the class `declared` by
    /// `names`, in their order, and gives those it named.
    fn name_type_parameters(&mut self, declared: TypeId, names: &[String]) -> Vec<TypeId> {
        let parameters = match &self.checker.ty(declared).data {
            TypeData::Interface(interface) => interface.type_parameters().to_vec(),
            _ => Vec::new(),
        };
        let mut named = Vec::with_capacity(parameters.len());
        for (parameter, name) in parameters.into_iter().zip(names) {
            if !self.renamed_type_parameters.contains_key(&parameter) {
                self.renamed_type_parameters.insert(parameter, name.clone());
                named.push(parameter);
            }
        }
        named
    }
}

/// The type of the property or the field `name` that `entry` declares, and
/// whether it is optional.
fn declared_property<'e>(entry: &'e TypeSymbol, name: &str) -> Option<(&'e Type, bool)> {
    match &entry.kind {
        TypeKind::Interface { properties, .. } => properties
            .get(name)
            .map(|property| (&property.ty, property.optional)),
        TypeKind::Class { fields, .. } => fields.get(name).map(|field| (&field.ty, field.optional)),
        TypeKind::Alias { .. } | TypeKind::NumberEnum { .. } | TypeKind::StringEnum { .. } => None,
    }
}

/// Whether a member, an index signature or a base of `entry` holds an
/// intersection with a generic mapped type.
fn declares_mapped_intersection(entry: &TypeSymbol) -> bool {
    match &entry.kind {
        TypeKind::Interface {
            properties,
            index,
            more_indexes,
            extends,
            ..
        } => properties
            .values()
            .map(|property| &property.ty)
            .chain(
                submilli_front_end::stored_index_signatures(index, more_indexes)
                    .map(|signature| signature.value.as_ref()),
            )
            .chain(extends)
            .any(holds_mapped_intersection),
        TypeKind::Class {
            fields, extends, ..
        } => fields
            .values()
            .map(|field| &field.ty)
            .chain(extends.iter().flat_map(|base| &base.args))
            .any(holds_mapped_intersection),
        TypeKind::Alias { .. } | TypeKind::NumberEnum { .. } | TypeKind::StringEnum { .. } => false,
    }
}
