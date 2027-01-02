//! The run-time check of a field a subclass redeclares at a narrower type
//! (INT-121, D-450: the operator's O-163, row
//! `field-redeclaration-narrowing`).
//!
//! The two declarations are one property of the instance, so code that
//! sees only the inherited declaration (a base's method, a reference of
//! the base's type, the base's constructor) may write a value the
//! subclass's type excludes, which TypeScript types the subclass's read
//! at. The operator's decision keeps the program and checks the read:
//! the field carries upstream's `FieldNarrowingCheck`, whose test the back
//! end runs at every read through the class or a subclass of it, throwing
//! a catchable `TypeError` that names the field where the value is not
//! one of the field's type. The check is chosen as upstream's front end
//! chooses it (`record_narrowing_check`, `narrowing_test`,
//! `infer/classes.rs` at the contract pin), with TypeScript's relation
//! where upstream asks its own:
//!
//! - a field is checked where it redeclares a data field (a property, a
//!   parameter property or a bodyless optional method) a class above it
//!   declares, or implements an abstract accessor of one (which defines
//!   nothing, CD-030: the field is the property's storage, and code that
//!   sees the abstract declaration writes what its setter takes; INT-071,
//!   D-736), the topmost of the chain (the widest: the slot is shared
//!   with every declaration above), whose type, as the class sees it
//!   (instantiated through each `extends`), TypeScript does not assign
//!   to the field's;
//! - the test is `NonNull` where the field's type rejects `null` and
//!   every other value of the inherited type is one of it; else the
//!   field's own `Shape` where the back end tests it structurally where
//!   a type holds it (a reference to an interface or an alias too, and
//!   what upstream's allowlist leaves out though its test tells it apart:
//!   `runtime_tests::is_field_testable`), a class within an intersection
//!   by its `instanceof`, as a cast tests it (`casts::with_class_tests`);
//!   else
//!   `Substituted` where it names a type parameter; else `NonNull` where
//!   the inherited type admits `null` and the field's does not; else no
//!   check (upstream's last step);
//! - its `minimal_test_target` is the field's type where only presence
//!   (`NonNull` of a type that names no type parameter) or the
//!   representation of an array tells the values apart;
//! - its message is upstream's, the types written as TypeScript writes
//!   them (D-681).
//!
//! Upstream's step between `Shape` and `Substituted`, an interface's test
//! (`InterfaceNarrowingTest`), is reached by a reference to an interface
//! or an object type the back end has no structural test of. A held
//! type's test covers the first (`Shape` first), and an object type's
//! members of an intersection, a template-literal type or `object` the
//! second (I-574): the lowering writes no `Interface` test.
//!
//! What a value's run-time test cannot tell stays unread by it: of a
//! brand (`string & { readonly brand: true }`) the test is its
//! primitive's, since no value holds the rest.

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

use std::collections::{BTreeMap, BTreeSet};

use submilli_front_end::compiler_error::{CompilerFailure, CompilerStage};
use submilli_front_end::typed_ast::{FieldNarrowingCheck, FieldNarrowingTest};
use submilli_front_end::{AccessorSig, FieldSig, ObjectField, Type};

use super::declarations::ScriptType;
use super::script::{Lowerer, Step, Stop};
use crate::prelude::{ModifierFlags, Node, SymbolId, SyntaxKind, TypeFlags, TypeId};

/// The inherited declaration a field narrows: its type as the class sees
/// it, and the name of the class that declares it.
struct Inherited {
    ty: TypeId,
    owner: String,
}

impl Lowerer<'_, '_> {
    /// The checks of the fields of the class `script_type`, of a base or
    /// none (`has_base`), by name: of each field that narrows the widest
    /// declaration above it (see the module documentation). `fields` are
    /// the entry's, which hold the properties of the class's `accessors`
    /// too: an accessor's property is no storage a check guards (a write
    /// through the inherited declaration calls its setter, and the back
    /// end has no slot to guard).
    pub(super) fn field_narrowing_checks(
        &mut self,
        script_type: &ScriptType,
        fields: &BTreeMap<String, FieldSig>,
        accessors: &[AccessorSig],
        has_base: bool,
    ) -> Step<BTreeMap<String, FieldNarrowingCheck>> {
        let mut checks = BTreeMap::new();
        if !has_base || fields.is_empty() {
            return Ok(checks);
        }
        let accessors: BTreeSet<&str> = accessors.iter().map(AccessorSig::name).collect();
        let declared = self.checker.get_declared_type_of_symbol(script_type.symbol);
        // The instances of the classes above, each as the class sees it,
        // walked once for all its fields (a chain of n classes costs n
        // walks of at most n bases, as `this_construct`'s instances do).
        let ancestors: Vec<TypeId> = crate::this_construct::instances_above(self.checker, declared);
        if ancestors.is_empty() {
            return Ok(checks);
        }
        for (name, sig) in fields {
            if accessors.contains(name.as_str()) {
                continue;
            }
            let Some(inherited) = self.widest_inherited_field(&ancestors, name)? else {
                continue;
            };
            let own = self
                .checker
                .get_property_of_type_exported(declared, &crate::sources::port_text(name));
            if own.is_nil() {
                continue;
            }
            let field = self.checker.get_type_of_symbol(own);
            if self.checker.is_type_assignable_to(inherited.ty, field) {
                continue;
            }
            let read = ObjectField::widen_optional(sig.optional, sig.ty.clone());
            let Some(test) = self.narrowing_test(inherited.ty, field, &read)? else {
                continue;
            };
            let names_parameter = names_type_parameter(&read);
            let minimal = (self.array_representation_distinguishes(inherited.ty, field)
                || (matches!(test, FieldNarrowingTest::NonNull) && !names_parameter))
                .then(|| read.clone());
            let field_text = self.type_text(field);
            let inherited_text = self.type_text(inherited.ty);
            let class = script_type.name();
            let owner = &inherited.owner;
            let message = format!(
                "field `{name}` holds a value its declaration does not admit: \
                 `{class}.{name}: {field_text}` narrows the inherited \
                 `{owner}.{name}: {inherited_text}` and the two share one storage slot, \
                 so code that only sees the inherited declaration can write it"
            );
            checks.insert(
                name.clone(),
                FieldNarrowingCheck {
                    declaration: Some(script_type.entry().mangled_name.clone()),
                    test,
                    minimal_test_target: minimal,
                    message,
                },
            );
        }
        Ok(checks)
    }

    /// The topmost data field `name` of the classes above (`ancestors`,
    /// each an instance as the class below sees it, nearest first): its
    /// type in that instance and its class's name. `None` where no class
    /// above declares a data field of the name.
    fn widest_inherited_field(
        &mut self,
        ancestors: &[TypeId],
        name: &str,
    ) -> Step<Option<Inherited>> {
        // The nearest declaration first: the instance's property is the
        // nearest at or above it, so a class above that declares none is
        // known by that lookup, which the topmost one ends.
        let mut widest = None;
        let mut last: Option<SymbolId> = None;
        for &instance in ancestors {
            let property = self
                .checker
                .get_property_of_type_exported(instance, &crate::sources::port_text(name));
            if property.is_nil() {
                break;
            }
            let declaration = self.checker.sym(property).value_declaration;
            if last.is_some_and(|last| self.same_declaration(last, property)) {
                continue;
            }
            last = Some(property);
            if !declaration.is_some()
                || !(self.is_data_field(declaration)
                    || self.checker.is_class_interface_field(property)
                    || self.is_abstract_accessor(property))
            {
                continue;
            }
            // What code that sees the declaration may write: a field's
            // type, an abstract accessor's setter's (TypeScript's write
            // type of the property, its type where it has no setter).
            let ty = self.checker.get_write_type_of_symbol(property);
            let owner = self.field_owner_name(declaration)?;
            widest = Some(Inherited { ty, owner });
        }
        Ok(widest)
    }

    /// Whether the properties `a` and `b` are of one declaration (an
    /// instance's property is the declaration's symbol, or its
    /// instantiation's).
    fn same_declaration(&self, a: SymbolId, b: SymbolId) -> bool {
        a == b || self.checker.sym(a).value_declaration == self.checker.sym(b).value_declaration
    }

    /// Whether the member `declaration` declares an instance's data field
    /// of a class (upstream's `data_field`): a property (abstract or
    /// optional too), a parameter property, or a bodyless optional method.
    fn is_data_field(&self, declaration: Node) -> bool {
        let ast = self.ast;
        let in_class = matches!(
            declaration.parent(ast).kind(ast),
            SyntaxKind::ClassDeclaration | SyntaxKind::ClassExpression
        );
        match declaration.kind(ast) {
            // (An auto-accessor, `accessor x`, is an accessor.)
            SyntaxKind::PropertyDeclaration => {
                in_class
                    && !declaration
                        .modifier_flags(ast)
                        .intersects(ModifierFlags::STATIC)
                    && !super::auto_accessors::is_auto_accessor(ast, declaration)
            }
            SyntaxKind::Parameter => declaration
                .modifier_flags(ast)
                .intersects(ModifierFlags::PARAMETER_PROPERTY_MODIFIER),
            SyntaxKind::MethodDeclaration => {
                in_class && super::classes::is_method_signature(ast, declaration)
            }
            _ => false,
        }
    }

    /// Whether the property `property` of a class's instance is an
    /// abstract accessor: every declaration of it a getter or a setter
    /// that is the contract's abstract member (CD-030: `abstract` and of
    /// no body, `classes::is_abstract_member_declaration`), which defines
    /// nothing, so that a field below is the property's storage
    /// (`inheritance`'s `refuse_redeclared_kind` takes the field over it,
    /// and refuses one over an accessor the prototype has). An abstract
    /// auto-accessor (`abstract accessor x`) is one: its halves have no
    /// body and it has no storage (`auto_accessors`).
    fn is_abstract_accessor(&self, property: SymbolId) -> bool {
        let ast = self.ast;
        let declarations = &self.checker.sym(property).declarations;
        !declarations.is_empty()
            && declarations.iter().all(|&declaration| {
                let accessor = matches!(
                    declaration.kind(ast),
                    SyntaxKind::GetAccessor | SyntaxKind::SetAccessor
                ) || super::auto_accessors::is_auto_accessor(ast, declaration);
                accessor && super::classes::is_abstract_member_declaration(ast, declaration)
            })
    }

    /// The name of the class that declares the member `declaration` (a
    /// parameter property's, its constructor's class), as the checker
    /// writes its symbol. (A class always has its symbol: none is an
    /// internal failure.)
    fn field_owner_name(&mut self, declaration: Node) -> Step<String> {
        let ast = self.ast;
        let mut class = declaration.parent(ast);
        if declaration.kind(ast) == SyntaxKind::Parameter {
            class = class.parent(ast);
        }
        let symbol = self.checker.get_symbol_of_declaration(class);
        if symbol.is_nil() {
            return Err(Stop::Failed(CompilerFailure::Internal {
                stage: CompilerStage::Infer,
                span: None,
                message: "lowering: a field's class has no symbol".to_string(),
            }));
        }
        Ok(self.checker.symbol_to_string(symbol))
    }

    /// The test of a field of the checker's type `field` (lowered as
    /// `read`) over an inherited declaration of the type `inherited` that
    /// TypeScript does not assign to it (upstream's `narrowing_test`), or
    /// `None` where there is none to run.
    fn narrowing_test(
        &mut self,
        inherited: TypeId,
        field: TypeId,
        read: &Type,
    ) -> Step<Option<FieldNarrowingTest>> {
        // A presence check rejects no value of the field's type where that
        // type rejects `null`: where every other inherited value is one of
        // it, presence is the whole check.
        let null = self.checker.get_null_type();
        let field_rejects_null = !self.checker.is_type_assignable_to(null, field);
        let inherited_non_null = self.checker.filter_type(inherited, &mut |checker, member| {
            !checker.ty(member).flags.intersects(TypeFlags::NULL)
        });
        if field_rejects_null
            && self
                .checker
                .is_type_assignable_to(inherited_non_null, field)
        {
            return Ok(Some(FieldNarrowingTest::NonNull));
        }
        if super::runtime_tests::is_field_testable(read) {
            // (A class within an intersection by its `instanceof`.)
            let tested = self.with_class_tests(field, read)?;
            return Ok(Some(FieldNarrowingTest::Shape(tested.peel().clone())));
        }
        // (Upstream's interface test comes here, of a reference to an
        // interface or an object type: `Shape` tests both.)
        if names_type_parameter(read) {
            return Ok(Some(FieldNarrowingTest::Substituted));
        }
        // Nothing the back end tests, and no type parameter to test at
        // the read: presence still catches the part of the narrowing that
        // removes `null`.
        let inherited_admits_null = self.checker.is_type_assignable_to(null, inherited);
        Ok((field_rejects_null && inherited_admits_null).then_some(FieldNarrowingTest::NonNull))
    }

    /// Whether every value of the inherited type `inherited` that is not
    /// one of the field's type `field`, an array's, is told apart by its
    /// representation (upstream's `array_representation_distinguishes`):
    /// the field's type is an array's (or `null` beside it), and each of
    /// the inherited type's members is an array or a tuple of the field's
    /// type, or a primitive.
    fn array_representation_distinguishes(&mut self, inherited: TypeId, field: TypeId) -> bool {
        let field_non_null = self.checker.filter_type(field, &mut |checker, member| {
            !checker.ty(member).flags.intersects(TypeFlags::NULL)
        });
        if !self.checker.is_array_type(field_non_null) {
            return false;
        }
        let members = if self
            .checker
            .ty(inherited)
            .flags
            .intersects(TypeFlags::UNION)
        {
            self.checker.ty(inherited).types().to_vec()
        } else {
            vec![inherited]
        };
        members.into_iter().all(|member| {
            if self.checker.is_array_or_tuple_type(member) {
                return self.checker.is_type_assignable_to(member, field);
            }
            let flags = self.checker.ty(member).flags;
            !flags.intersects(TypeFlags::ENUM_LITERAL)
                && flags.intersects(
                    TypeFlags::NULL
                        | TypeFlags::UNDEFINED
                        | TypeFlags::NUMBER
                        | TypeFlags::NUMBER_LITERAL
                        | TypeFlags::BOOLEAN
                        | TypeFlags::BOOLEAN_LITERAL
                        | TypeFlags::STRING
                        | TypeFlags::STRING_LITERAL
                        | TypeFlags::BIG_INT
                        | TypeFlags::BIG_INT_LITERAL,
                )
        })
    }
}

/// Whether the lowered type `ty` names a type parameter (upstream's
/// `type_mentions_erased_parameter`). Iterative: a type is as deep as
/// the type limits allow.
pub(super) fn names_type_parameter(ty: &Type) -> bool {
    let mut pending = vec![ty];
    while let Some(ty) = pending.pop() {
        match ty.peel() {
            Type::TypeVar(_) | Type::GenericParam { .. } => return true,
            Type::Array(element) => pending.push(element),
            Type::Tuple(elements) => pending.extend(elements.all_types()),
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
            Type::Function { params, ret, .. } => {
                pending.extend(params.iter());
                pending.push(ret);
            }
            Type::InterfaceRef { args, .. }
            | Type::ClassRef { args, .. }
            | Type::AliasRef { args, .. } => pending.extend(args.iter()),
            _ => {}
        }
    }
    false
}
