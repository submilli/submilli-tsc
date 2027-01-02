//! The typed AST's `runtime_type_tests` (`docs/runtime-contract.md` §2.1):
//! for the type of every expression the lowering pushes, the test the back
//! end reads where it tests a value against the type, with the tests of
//! the types that type holds, as upstream's `record_runtime_type_test`
//! (`infer/classes.rs`) fills the table:
//!
//! - an enum's test is the union of its members' values, a member's its
//!   own value;
//! - a reference to an interface, alone or with `null` or `undefined`,
//!   has the interface's `InterfaceNarrowingTest` (`interfaces`), and the
//!   tests of its members' types;
//! - a type the back end can test structurally (upstream's
//!   `runtime_type_is_testable`) is its own `Shape`;
//! - any other is known by its `Representation` (a type parameter).
//!
//! A type that another holds (an element, a member, a parameter) is
//! tested in a second mode, where a reference to an interface or to an
//! alias inside an array, tuple, union or object is testable too
//! (upstream's `field_runtime_type_is_testable`). A class's fields along
//! its `extends` chain go to the class tables (`runtime_class_fields`,
//! `runtime_class_contexts`, `runtime_field_guards`), as upstream's
//! `record_runtime_class_fields` fills them.
//!
//! The recursion follows a type into the types it holds and an interface
//! into its members, never into an interface or a class that is being
//! recorded around it; it is bounded by [`MAX_TEST_DEPTH`].

use std::collections::BTreeMap;
use std::rc::Rc;

use submilli_front_end::compiler_error::{CompilerFailure, CompilerStage};
use submilli_front_end::compiler_limits::MAX_TYPE_DEPTH;
use submilli_front_end::package_declaration::is_internal_slot;
use submilli_front_end::typed_ast::{
    FieldNarrowingTest, InstanceTypeContext, InstantiatedFieldGuard, InterfaceNarrowingTest,
};
use submilli_front_end::types::LiteralF64;
use submilli_front_end::{FieldSig, MangledName, ObjectField, Span, Type, TypeKind, TypeSymbol};

use super::declared::TypeEntry;
use super::kept_memory::bytes_of;
use super::script::{Lowerer, Step, Stop};
use super::structures::without_undefined;
use super::types::TypeLimit;
use crate::prelude::TypeId;

/// Where a type is tested.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// The type of an expression.
    General,
    /// A type another holds: a reference to an interface or to an alias
    /// is testable there (upstream's `AllowAliasRefs`).
    Held,
    /// A narrowed field's type ([`is_field_testable`]).
    Field,
}

/// The deepest `record_test` recurses, counted from 0 at an expression's
/// type: a type of the tree nests `MAX_TYPE_DEPTH` levels, and an
/// interface or a class in it adds its members' types, each within the
/// type limits too, which may name the next. Past it the compile fails
/// with a limit: declarations that chain this deep are no ordinary
/// program's. Chosen for the documented 16 MiB stack: a level is three
/// frames at its heaviest (a class with a guarded field of the next
/// class, about 4 KB), down to a type as deep as a type may be. The
/// tests are built once the script is lowered, so no expression's
/// recursion is under them (measured in a release build: between 7 and
/// 8 MiB at this bound; `lowering::tests::the_recursions_at_their_bounds_
/// fit_the_documented_stack`).
const MAX_TEST_DEPTH: u32 = MAX_TYPE_DEPTH.saturating_mul(2);

impl<'l> Lowerer<'l, '_> {
    /// Notes that `ty`, the type of an expression at `span`, needs its
    /// runtime test and those of the types it holds; once per type. The
    /// tests are built when the script is lowered
    /// ([`build_runtime_tests`](Self::build_runtime_tests)).
    pub(super) fn record_runtime_type_test(&mut self, ty: &Type, span: Span) -> Step<()> {
        let key = ty.peel();
        // Most expressions have a type met before.
        if self.tested_types.contains_key(key) {
            return Ok(());
        }
        let shared = match self.shaped.get(key) {
            Some(shaped) => Rc::clone(shaped),
            None => {
                self.charge_bytes(bytes_of(key));
                Rc::new(key.clone())
            }
        };
        self.tested_types.insert(shared, span);
        Ok(())
    }

    /// Builds the runtime tests and the class tables of the tree: of each
    /// type an expression has, in the order of the types themselves, with
    /// every instance the program's types bring known. So no statement's
    /// place decides a test, the kind of test a type has, or what the
    /// tables hold.
    pub(super) fn build_runtime_tests(&mut self) -> Step<()> {
        let tested = std::mem::take(&mut self.tested_types);
        for (key, span) in &tested {
            let mut active = Vec::new();
            match self.record_test(key, Mode::General, &mut active, 0) {
                // A limit of the tests is located at the first expression
                // of the type it was met in.
                Err(Stop::Failed(CompilerFailure::Limit {
                    stage,
                    span: None,
                    message,
                    help,
                })) => {
                    return Err(Stop::Failed(CompilerFailure::Limit {
                        stage,
                        span: Some(*span),
                        message,
                        help,
                    }));
                }
                other => other?,
            }
        }
        Ok(())
    }

    fn record_test(
        &mut self,
        ty: &Type,
        mode: Mode,
        active: &mut Vec<MangledName>,
        depth: u32,
    ) -> Step<()> {
        if depth > MAX_TEST_DEPTH {
            return Err(Stop::Failed(CompilerFailure::Limit {
                stage: CompilerStage::Infer,
                span: None,
                message: format!(
                    "runtime type tests nest deeper than the compiler limit of {MAX_TEST_DEPTH} levels"
                ),
                help: vec!["declare fewer types that hold one another in a chain".into()],
            }));
        }
        // The table's key is the type without its aliases and refinements
        // (upstream also erases the body form of a type parameter, which
        // the lowering never produces).
        let key = ty.peel();
        if let Some(existing) = self.typed_ast.runtime_type_tests.get(key) {
            // A reference first met inside a test of its own interface or
            // class, where what it holds is not followed, and met now
            // outside one: what it holds is followed here, so that what
            // the tables hold of a type does not depend on which type
            // that holds it comes first.
            if self.unfollowed_tests.contains(key)
                && identity_of(key).is_some_and(|identity| !active.contains(identity))
            {
                self.unfollowed_tests.remove(key);
                return self.follow(key, active, depth.saturating_add(1));
            }
            // A type first met as an expression's and known by its
            // representation there is tested structurally where another
            // holds it.
            if mode == Mode::Held
                && matches!(existing, FieldNarrowingTest::Representation)
                && is_testable(key, Mode::Held)
            {
                self.typed_ast
                    .runtime_type_tests
                    .insert(key.clone(), FieldNarrowingTest::Shape(key.clone()));
            }
            return Ok(());
        }
        // (Its key: a test that reads the type's parts holds them again.)
        self.charge_bytes(bytes_of(key));
        self.check_budget()?;
        // Upstream's placeholder, which ends the recursion of a type that
        // holds itself; it is replaced below.
        self.typed_ast
            .runtime_type_tests
            .insert(key.clone(), FieldNarrowingTest::Representation);
        let below = depth.saturating_add(1);
        self.record_held_tests(key, active, below)?;
        self.record_class_fields(key, active, below)?;
        let test = if let Some(members) = self.enum_members(key)? {
            FieldNarrowingTest::Shape(super::casts::named_values(key, members))
        } else if let Some(interface) = self.limited(|lowerer| lowerer.interface_test(key))? {
            self.record_interface_members(key, &interface, active, below)?;
            FieldNarrowingTest::Interface(interface)
        } else if is_testable(key, mode) {
            self.charge_bytes(bytes_of(key));
            FieldNarrowingTest::Shape(key.clone())
        } else {
            FieldNarrowingTest::Representation
        };
        match self.typed_ast.runtime_type_tests.get_mut(key) {
            Some(placeholder) => *placeholder = test,
            None => {
                self.typed_ast.runtime_type_tests.insert(key.clone(), test);
            }
        }
        Ok(())
    }

    /// What the reference `key` holds, whose test was recorded inside a
    /// test of its own interface or class: the tests of its interface's
    /// members, or its class's fields in the class tables.
    fn follow(&mut self, key: &Type, active: &mut Vec<MangledName>, depth: u32) -> Step<()> {
        if matches!(key, Type::ClassRef { .. }) {
            return self.record_class_fields(key, active, depth);
        }
        // The test's members are read from a copy of it.
        let mut held: Vec<Type> = Vec::new();
        if let Some(FieldNarrowingTest::Interface(interface)) =
            self.typed_ast.runtime_type_tests.get(key)
        {
            held.extend(interface.index.iter().map(|index| (*index.value).clone()));
            held.extend(interface.members.values().map(|member| member.ty.clone()));
        }
        let Some(identity) = identity_of(key) else {
            return Ok(());
        };
        active.push(identity.clone());
        let recorded = held
            .iter()
            .try_for_each(|ty| self.record_test(ty, Mode::Held, active, depth));
        active.pop();
        recorded
    }

    /// The tests of the types `key` holds (upstream's
    /// `record_runtime_test_dependencies`).
    fn record_held_tests(
        &mut self,
        key: &Type,
        active: &mut Vec<MangledName>,
        depth: u32,
    ) -> Step<()> {
        match key {
            Type::Array(element) => self.record_test(element, Mode::Held, active, depth)?,
            Type::Tuple(elements) => {
                for element in elements {
                    self.record_test(element, Mode::Held, active, depth)?;
                }
            }
            Type::Union(members) | Type::ClassRef { args: members, .. } => {
                for member in members {
                    self.record_test(member, Mode::Held, active, depth)?;
                }
            }
            Type::Object {
                fields,
                index,
                more_indexes,
            } => {
                for index in submilli_front_end::stored_index_signatures(index, more_indexes) {
                    self.record_test(&index.value, Mode::Held, active, depth)?;
                }
                for field in fields.values() {
                    self.record_test(&field.ty, Mode::Held, active, depth)?;
                }
            }
            Type::Function { params, ret, .. } => {
                for param in params {
                    self.record_test(param, Mode::Held, active, depth)?;
                }
                self.record_test(ret, Mode::Held, active, depth)?;
            }
            Type::Number
            | Type::NumberLiteral(_)
            | Type::BigInt
            | Type::BigIntLiteral(_)
            | Type::String
            | Type::StringLiteral(_)
            | Type::TemplateLiteral { .. }
            | Type::Uint8Array
            | Type::Boolean
            | Type::BooleanLiteral(_)
            | Type::Null
            | Type::Undefined
            | Type::Void
            | Type::Unknown
            | Type::Readonly(_)
            | Type::Error
            | Type::Never
            | Type::TypeVar(_)
            | Type::GenericParam { .. }
            | Type::Refined { .. }
            | Type::InterfaceRef { .. }
            | Type::NumberEnum { .. }
            | Type::StringEnum { .. }
            | Type::Alias { .. }
            | Type::AliasRef { .. }
            | Type::NonPrimitive
            | Type::KeyOf(_)
            | Type::IndexedAccess { .. }
            | Type::Mapped { .. }
            | Type::Conditional { .. }
            | Type::Intersection(_) => {}
        }
        Ok(())
    }

    /// The tests of the members of the interface that `key` refers to,
    /// whose test is `interface`. An interface being recorded around this
    /// reference (at other type arguments) is not followed again: the
    /// test of the interface at its own type parameters stands for its
    /// instantiations (upstream's `record_generic_interface_validators`).
    fn record_interface_members(
        &mut self,
        key: &Type,
        interface: &InterfaceNarrowingTest,
        active: &mut Vec<MangledName>,
        depth: u32,
    ) -> Step<()> {
        // A defence: a test of an interface is a reference's.
        let Some(identity) = identity_of(key) else {
            return Ok(());
        };
        if active.contains(identity) {
            self.unfollowed_tests.insert(key.clone());
            return self.record_generic_form(identity, depth);
        }
        active.push(identity.clone());
        let recorded = self.record_members(interface, active, depth);
        active.pop();
        recorded
    }

    fn record_members(
        &mut self,
        interface: &InterfaceNarrowingTest,
        active: &mut Vec<MangledName>,
        depth: u32,
    ) -> Step<()> {
        if let Some(index) = &interface.index {
            self.record_test(&index.value, Mode::Held, active, depth)?;
        }
        for member in interface.members.values() {
            self.record_test(&member.ty, Mode::Held, active, depth)?;
        }
        Ok(())
    }

    /// The test of the generic interface `identity` at its own type
    /// parameters, recorded on its own.
    fn record_generic_form(&mut self, identity: &MangledName, depth: u32) -> Step<()> {
        let Some((entry, package)) = self.library.type_by_mangled(identity) else {
            return Ok(());
        };
        let TypeKind::Interface { generics, .. } = &entry.kind else {
            return Ok(());
        };
        if generics.is_empty() {
            return Ok(());
        }
        let key = Type::interface_ref(
            submilli_front_end::Package(package.to_string()),
            entry.name.clone(),
            entry.mangled_name.clone(),
            generics.iter().cloned().map(Type::TypeVar).collect(),
        );
        self.record_test(&key, Mode::Held, &mut Vec::new(), depth)
    }

    /// What a value of the enum type `key` is: a member's own value, or
    /// one of the values of the enum's members (upstream's
    /// `enum_runtime_members`); `None` for a type that is no enum, and
    /// for an enum no declaration of the scope stands behind.
    pub(super) fn enum_members(&mut self, key: &Type) -> Step<Option<Type>> {
        let (Type::NumberEnum { mangled, .. } | Type::StringEnum { mangled, .. }) = key else {
            return Ok(None);
        };
        if let Some(value) = key.enum_member_value() {
            return Ok(Some(value.literal_type()));
        }
        let Some((entry, _)) = self.library.type_by_mangled(mangled) else {
            return Ok(None);
        };
        let members: Vec<Type> = match &entry.kind {
            TypeKind::NumberEnum { variants, .. } => variants
                .iter()
                .map(|(_, value)| Type::NumberLiteral(LiteralF64(*value)))
                .collect(),
            TypeKind::StringEnum { variants, .. } => variants
                .iter()
                .map(|(_, value)| Type::StringLiteral(value.clone()))
                .collect(),
            TypeKind::Interface { .. } | TypeKind::Alias { .. } | TypeKind::Class { .. } => {
                return Ok(None);
            }
        };
        // The union of an enum's values is a type of the tree: within the
        // type limits, as every type is.
        let members = Type::union(members);
        self.limited(|_| Ok(submilli_front_end::type_size::check(&members)?))?;
        Ok(Some(members))
    }

    /// The fields of the class that `key` refers to, along its `extends`
    /// chain, in the class tables (upstream's
    /// `record_runtime_class_fields`): the instance's type arguments for
    /// each generic class of the chain, each guarded field with the type
    /// its reads have, and the object type of every field that is no
    /// accessor, a subclass's declaration before its parent's.
    ///
    /// A chain that does not end (a parent no supplied package declares,
    /// I-048) is the internal failure upstream gives it.
    fn record_class_fields(
        &mut self,
        key: &Type,
        active: &mut Vec<MangledName>,
        depth: u32,
    ) -> Step<()> {
        let Type::ClassRef { mangled, args, .. } = key else {
            return Ok(());
        };
        // A class being recorded around this reference (at other type
        // arguments) is not followed again, as an interface is not: a
        // class that holds itself at growing type arguments has no end.
        if active.contains(mangled) {
            self.typed_ast
                .runtime_class_fields
                .insert(key.clone(), Type::Never);
            self.unfollowed_tests.insert(key.clone());
            return Ok(());
        }
        let mut fields: BTreeMap<String, ObjectField> = BTreeMap::new();
        let mut guards = Vec::new();
        let mut contexts = Vec::new();
        let mut class = self.class_by_mangled(mangled)?;
        let mut arguments = self.limited(|lowerer| lowerer.tested_arguments(key, args))?;
        // (Those the reference writes otherwise are types of their own.)
        for (tested, written) in arguments.iter().zip(args) {
            if tested != written {
                self.record_test(tested, Mode::Held, active, depth)?;
            }
        }
        // The checker's type of this instance, where the reference was
        // lowered from one: a field's type is read there, so that what it
        // names has its own instance (`interfaces`).
        let instance = self.instance_of(key);
        // A chain is as long as the classes of the scope are many: a class
        // met again is a cycle, which no declaration the checker accepted
        // has.
        let mut seen: rustc_hash::FxHashSet<TypeEntry<'l>> = rustc_hash::FxHashSet::default();
        // The names the classes below this one declare (fields, accessors
        // among them): the instance's member of such a name is the lowest
        // declaration's, so this class's field of the name has its own
        // declared type, as upstream reads it (`record_runtime_class_fields`:
        // the field's declaration with the chain's bindings), never the
        // narrower one a subclass redeclares it at (INT-009).
        let mut redeclared_below: rustc_hash::FxHashSet<String> = rustc_hash::FxHashSet::default();
        loop {
            if !seen.insert(TypeEntry(class)) {
                return Err(internal("incomplete runtime class metadata").into());
            }
            let TypeKind::Class {
                generics,
                fields: declared,
                narrowing_checks,
                accessors,
                extends,
                ..
            } = &class.kind
            else {
                return Err(internal("runtime class metadata is not a class").into());
            };
            if generics.len() != arguments.len() {
                return Err(internal("missing runtime class generic binding").into());
            }
            let accessors: rustc_hash::FxHashSet<&str> =
                accessors.iter().map(|accessor| accessor.name()).collect();
            let bindings: BTreeMap<&str, &Type> = generics
                .iter()
                .map(String::as_str)
                .zip(arguments.iter())
                .collect();
            if !generics.is_empty() {
                contexts.push(InstanceTypeContext {
                    declaration: class.mangled_name.clone(),
                    args: arguments.clone(),
                });
            }
            for (name, check) in narrowing_checks {
                let Some(field) = declared.get(name) else {
                    return Err(internal("missing guarded-field signature").into());
                };
                let at = if redeclared_below.contains(name.as_str()) {
                    None
                } else {
                    instance
                };
                let ty = self.class_field_type(at, &class.mangled_name, name, field, &bindings)?;
                let target = ObjectField::widen_optional(field.optional, ty);
                guards.push(InstantiatedFieldGuard {
                    field: name.clone(),
                    target,
                    check: check.clone(),
                });
            }
            for (name, field) in declared {
                // An accessor reads no stored field, and neither a private
                // name nor an internal slot is readable by name (upstream's
                // `record_runtime_class_fields`, SUB-2503, SUB-2592).
                if accessors.contains(name.as_str())
                    || fields.contains_key(name)
                    || field.private_name
                    || is_internal_slot(class.mangled_name.as_str(), name, field)
                {
                    continue;
                }
                let ty =
                    self.class_field_type(instance, &class.mangled_name, name, field, &bindings)?;
                fields.insert(
                    name.clone(),
                    ObjectField {
                        ty,
                        optional: field.optional,
                        readonly: field.readonly,
                        method: false,
                    },
                );
            }
            // An accessor is a field key too (its getter's or setter's
            // type), in this lowering's classes and in upstream's
            // declarations alike.
            redeclared_below.extend(declared.keys().cloned());
            let Some(extends) = extends else {
                break;
            };
            let mut parent_arguments = Vec::with_capacity(extends.args.len());
            let known = self.known_members_of(&class.mangled_name);
            for argument in known.base_arguments.as_ref().unwrap_or(&extends.args) {
                parent_arguments
                    .push(self.limited(|lowerer| lowerer.substituted(argument, &bindings))?);
            }
            class = self.class_by_mangled(&extends.parent)?;
            arguments = parent_arguments;
        }
        self.typed_ast
            .runtime_class_contexts
            .insert(key.clone(), contexts);
        active.push(mangled.clone());
        let recorded = self.record_class_tests(key, guards, fields, active, depth);
        active.pop();
        recorded
    }

    /// The type of the field `name` of a class, declared as `field`: the
    /// checker's type of it in `instance`, lowered, or, where there is
    /// none (no instance is known, or the type has no lowering), the
    /// declaration's with `bindings` for the class's type parameters.
    fn class_field_type(
        &mut self,
        instance: Option<TypeId>,
        class: &MangledName,
        name: &str,
        field: &FieldSig,
        bindings: &BTreeMap<&str, &Type>,
    ) -> Step<Type> {
        if let Some(instance) = instance {
            let property = self
                .checker
                .get_property_of_type_exported(instance, &crate::sources::port_text(name));
            if !property.is_nil() {
                let declared = self.checker.get_type_of_symbol(property);
                if let Some(lowered) = self.limited(|lowerer| lowerer.lower_tested(declared))? {
                    return Ok(if field.optional {
                        without_undefined(lowered)
                    } else {
                        lowered
                    });
                }
            }
        }
        let known = self.known_members_of(class);
        let declared = known.properties.get(name).unwrap_or(&field.ty);
        self.limited(|lowerer| lowerer.substituted(declared, bindings))
    }

    fn record_class_tests(
        &mut self,
        key: &Type,
        guards: Vec<InstantiatedFieldGuard>,
        fields: BTreeMap<String, ObjectField>,
        active: &mut Vec<MangledName>,
        depth: u32,
    ) -> Step<()> {
        for guard in &guards {
            self.record_test(&guard.target, Mode::Held, active, depth)?;
        }
        self.typed_ast
            .runtime_field_guards
            .insert(key.clone(), guards);
        let shape = Type::Object {
            fields,
            index: None,
            more_indexes: Vec::new(),
        };
        // The object type of the fields is a type of the tree, a level
        // above its deepest field's and of all their nodes: within the
        // type limits, as every type is.
        self.limited(|_| Ok(submilli_front_end::type_size::check(&shape)?))?;
        self.record_test(&shape, Mode::Held, active, depth)?;
        self.typed_ast
            .runtime_class_fields
            .insert(key.clone(), shape);
        Ok(())
    }

    /// The class of the global scope whose mangled name is `mangled`.
    fn class_by_mangled(&mut self, mangled: &MangledName) -> Step<&'l TypeSymbol> {
        match self.library.type_by_mangled(mangled) {
            Some((entry, _)) if matches!(entry.kind, TypeKind::Class { .. }) => Ok(entry),
            Some(_) | None => Err(internal("incomplete runtime class metadata").into()),
        }
    }

    /// `limited`, or the failure of the limit it met.
    pub(super) fn limited<T>(
        &mut self,
        limited: impl FnOnce(&mut Self) -> Result<T, TypeLimit>,
    ) -> Step<T> {
        limited(self).map_err(|exceeded| Stop::Failed(exceeded.into_failure(None)))
    }
}

/// Whether the back end tests every value of `ty` structurally where a
/// type holds it (upstream's `field_runtime_type_is_testable`), as a
/// field's narrowing check asks (`field_checks`): with it the parts that
/// upstream's allowlist leaves out and its structural test
/// (`emit_structural_test`) still tells apart, a template-literal type by
/// its pattern, `object` by a value being no primitive, and an
/// intersection by each of its parts (I-574, I-578; INT-131). A type
/// whose test would reject a value of it is left out, as before: an
/// intersection of an array or a function with an object type (SUB-2816),
/// and, among the types upstream's allowlist leaves out, one that names a
/// `Map` or a `Set` of a `null` key (SUB-2598). The check carries its
/// test, so the tables, which hold what upstream's front end records, do
/// not.
pub(super) fn is_field_testable(ty: &Type) -> bool {
    is_testable(ty, Mode::Held) || (is_testable(ty, Mode::Field) && !names_null_key(ty))
}

/// Whether `ty` names the prelude's `Map` or `Set` of a key that may be
/// `null`, whose entry the back end's test reads as an object.
fn names_null_key(ty: &Type) -> bool {
    let mut pending = vec![ty];
    while let Some(ty) = pending.pop() {
        if let Type::ClassRef { mangled, args, .. } = ty
            && super::casts::is_prelude_collection(mangled)
            && args.first().is_some_and(|key| holds_null(key))
        {
            return true;
        }
        submilli_front_end::type_size::for_each_child(ty, |child| pending.push(child));
    }
    false
}

/// Whether `null` is a value of `ty`, or a member of the union it is.
fn holds_null(ty: &Type) -> bool {
    match ty.peel() {
        Type::Null => true,
        Type::Union(members) => members
            .iter()
            .any(|member| matches!(member.peel(), Type::Null)),
        _ => false,
    }
}

/// Whether the values of `ty` are arrays, byte arrays or functions, which
/// the back end's test of an object type rejects (SUB-2816).
fn is_no_shape(ty: &Type) -> bool {
    matches!(
        ty.peel(),
        Type::Array(_) | Type::Tuple(_) | Type::Uint8Array | Type::Function { .. }
    )
}

/// Whether the back end can test every value of `ty` structurally
/// (upstream's `runtime_type_is_testable`, and, for a type another holds,
/// `field_runtime_type_is_testable`, where a reference to an interface or
/// to an alias is testable). A function is tested as a function whatever
/// its signature. Iterative: a type is as deep as the type limits allow.
fn is_testable(ty: &Type, mode: Mode) -> bool {
    let mut pending = vec![ty];
    while let Some(ty) = pending.pop() {
        match ty.peel() {
            Type::Null
            | Type::Undefined
            | Type::Void
            | Type::Number
            | Type::NumberLiteral(_)
            | Type::Boolean
            | Type::BooleanLiteral(_)
            | Type::String
            | Type::StringLiteral(_)
            | Type::BigInt
            | Type::BigIntLiteral(_)
            | Type::Uint8Array
            | Type::Unknown
            | Type::Function { .. }
            | Type::NumberEnum { .. }
            | Type::StringEnum { .. }
            | Type::ClassRef { .. } => {}
            Type::AliasRef { .. } | Type::InterfaceRef { .. } => {
                if mode == Mode::General {
                    return false;
                }
            }
            Type::Array(element) => pending.push(element),
            Type::Tuple(elements) => pending.extend(elements.iter()),
            Type::Union(members) => pending.extend(members.iter()),
            Type::Object {
                fields,
                index,
                more_indexes,
            } => {
                pending.extend(
                    submilli_front_end::stored_index_signatures(index, more_indexes)
                        .map(|index| index.value.as_ref()),
                );
                pending.extend(fields.values().map(|field| &field.ty));
            }
            Type::TemplateLiteral { .. } | Type::NonPrimitive if mode == Mode::Field => {}
            Type::Intersection(parts) if mode == Mode::Field => {
                if parts.iter().any(is_no_shape)
                    && !parts
                        .iter()
                        .all(|part| is_no_shape(part) || matches!(part.peel(), Type::NonPrimitive))
                {
                    return false;
                }
                pending.extend(parts.iter());
            }
            // What the back end has no structural test of (upstream's
            // `_ => false`). `peel` leaves no alias, refinement or
            // read-only view here.
            Type::TemplateLiteral { .. }
            | Type::Error
            | Type::Never
            | Type::TypeVar(_)
            | Type::GenericParam { .. }
            | Type::Refined { .. }
            | Type::Alias { .. }
            | Type::Readonly(_)
            | Type::NonPrimitive
            | Type::KeyOf(_)
            | Type::IndexedAccess { .. }
            | Type::Mapped { .. }
            | Type::Conditional { .. }
            | Type::Intersection(_) => return false,
        }
    }
    true
}

fn internal(message: &str) -> CompilerFailure {
    CompilerFailure::Internal {
        stage: CompilerStage::Infer,
        span: None,
        message: format!("lowering: {message}"),
    }
}

/// The interface or the class that the reference `key` names, or that a
/// member of the union `key` does: what a test of the reference is
/// recorded inside of.
fn identity_of(key: &Type) -> Option<&MangledName> {
    match key {
        Type::InterfaceRef { mangled, .. } | Type::ClassRef { mangled, .. } => Some(mangled),
        Type::Union(members) => members.iter().find_map(|member| match member.peel() {
            Type::InterfaceRef { mangled, .. } => Some(mangled),
            _ => None,
        }),
        _ => None,
    }
}
