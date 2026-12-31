//! A base's field read by a key through `super` (`super["x"]`, INT-158,
//! D-1933). TypeScript rejects `super.x` of a field (TS2855) and accepts
//! the element form at the field's type. JavaScript reads the base's
//! prototype, which has no field: the value is `undefined`.
//!
//! The read is one that finds no value (row `missing-value`): the key read
//! of an object that has none, at an index signature of the field's type.
//! So a check takes its `undefined` (`super["x"] ?? 1`, `typeof
//! super["x"]`), a place whose type names `undefined` holds it, and any
//! other use throws `MissingValueError`, which names the key
//! (`missing_reads`). PRF-358 builds the rule that rejects the form (row
//! `super-field-element`, O-995, D-1943).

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

use std::collections::BTreeMap;

use submilli_front_end::typed_ast::TypedExprKind;
use submilli_front_end::{IndexSignature, Type, TypeKind, mangle};

use super::inheritance::SlotKind;
use super::script::{Lowerer, Step};
use crate::absent_member_rules::OBJECT_PROTOTYPE_NAMES;
use crate::ast::Ast;
use crate::prelude::{ModifierFlags, Node, SymbolId, SyntaxKind};

impl Lowerer<'_, '_> {
    /// The name of the base's field that the access `access` through
    /// `super` reads by a key (`super["x"]`) in an instance's member of a
    /// class, where no prototype of the base's chain has the name: the
    /// value is `undefined`. `None` for any other access: a write; a name
    /// that a class of the chain declares as a method or an accessor behind
    /// the field, that `Object.prototype` has, or that a class of the
    /// global scope declares, whose prototype may hold it
    /// (`Error.prototype.message` is `""`).
    ///
    /// It asks the checker alone, as row `missing-read-storage` does before
    /// any class is lowered.
    pub(super) fn absent_super_field(&mut self, access: Node) -> Option<String> {
        let ast = self.ast;
        if access.kind(ast) != SyntaxKind::ElementAccessExpression
            || !crate::class_rules::is_super_access(ast, access)
            || !is_in_instance_member(ast, access)
            || crate::ast::is_assignment_target(ast, access)
        {
            return None;
        }
        let symbol = self.expression_facts(access)?.symbol?;
        let (declaration, _) = self.class_member_declaration(symbol)?;
        if !is_field(ast, declaration) || self.prototype_may_have(symbol) {
            return None;
        }
        let name = crate::sources::literal_text(ast.names.text(&self.checker.sym(symbol).name));
        (!OBJECT_PROTOTYPE_NAMES.contains(&name.as_str())).then_some(name)
    }

    /// Whether a prototype has the member `symbol` of a class, or may: its
    /// class or one it extends declares the name as a method or an accessor
    /// with a body, or is of the runtime's own scope (`Error`) and declares it
    /// as anything.
    /// Each member's answer is kept, so a chain of classes is walked once.
    fn prototype_may_have(&mut self, symbol: SymbolId) -> bool {
        let mut walked: Vec<SymbolId> = Vec::new();
        let mut next = Some(symbol);
        let mut has = false;
        while let Some(member) = next.take() {
            if let Some(known) = self.on_prototypes.get(&member) {
                has = *known;
                break;
            }
            // (Each member once: a defence, as the checker gives a class of a
            // cycle of bases no base.)
            self.on_prototypes.insert(member, false);
            walked.push(member);
            // (A class the script does not declare: the rest of the chain is
            // its entries', which hold the classes its package does not
            // export.)
            if let Some(has_above) = self.is_on_rendered_prototype(member) {
                has = has_above;
                break;
            }
            has = self.is_declared_on_prototype(member);
            if !has {
                next = self.inherited_member(member);
            }
        }
        for member in walked {
            self.on_prototypes.insert(member, has);
        }
        has
    }

    /// Of the member `symbol` of a class that the global scope or a package
    /// declares, whether a prototype of that class's chain has it, or may;
    /// `None` of a member of a class of the program's own.
    fn is_on_rendered_prototype(&mut self, symbol: SymbolId) -> Option<bool> {
        let (declaration, holder) = self.class_member_declaration(symbol)?;
        if !crate::getter_reads::is_of_global_scope(self.ast, self.files, declaration) {
            return None;
        }
        let name =
            crate::sources::literal_text(self.ast.names.text(&self.checker.sym(symbol).name));
        let mut next = self.declared_type(holder);
        let mut seen = rustc_hash::FxHashSet::default();
        while let Some((class, package)) = next.take() {
            let has = match SlotKind::of(class, &name) {
                None => false,
                Some(SlotKind::Field) => package == mangle::PRELUDE_PACKAGE,
                Some(slot) => {
                    package == mangle::PRELUDE_PACKAGE
                        || !self.is_abstract_member(class, &name, slot == SlotKind::Method)
                }
            };
            if has || !seen.insert(&class.mangled_name) {
                return Some(has);
            }
            let TypeKind::Class { extends, .. } = &class.kind else {
                return Some(true);
            };
            let Some(extends) = extends else {
                return Some(false);
            };
            next = self.library.type_by_mangled(&extends.parent);
        }
        // (A class of no entry: what it declares is not known.)
        Some(true)
    }

    /// Whether the class of the program that declares the member `symbol` has
    /// it on its prototype.
    fn is_declared_on_prototype(&self, symbol: SymbolId) -> bool {
        let ast = self.ast;
        let Some((declaration, _)) = self.class_member_declaration(symbol) else {
            return true;
        };
        !(is_field(ast, declaration)
            || super::classes::is_method_signature(ast, declaration)
            || declaration
                .modifier_flags(ast)
                .intersects(ModifierFlags::ABSTRACT))
    }

    /// The member of the name of the class member `symbol` that its class
    /// inherits.
    fn inherited_member(&mut self, symbol: SymbolId) -> Option<SymbolId> {
        let (_, class) = self.class_member_declaration(symbol)?;
        let name = self.checker.sym(symbol).name.clone();
        let class = self.checker.get_symbol_of_declaration(class);
        if class.is_nil() {
            return None;
        }
        let declared = self.checker.get_declared_type_of_symbol(class);
        let base = self.checker.get_base_types(declared).first().copied()?;
        let inherited = self.checker.get_property_of_type(base, &name);
        (!inherited.is_nil()).then_some(inherited)
    }

    /// The read `node` of the base's field `name` that no prototype has
    /// ([`Self::absent_super_field`]): the key read of an object of no
    /// members, after the key's own evaluation where it is no literal.
    pub(super) fn lower_absent_super_field(
        &mut self,
        node: Node,
        name: String,
    ) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        let key = node.argument_expression(ast);
        if crate::element_keys::is_literal_key(ast, key) {
            return self.lower_narrowable_access(node, |lowerer, ty| {
                lowerer.absent_super_field_read(node, name, ty)
            });
        }
        let span = self.span(node)?;
        let (effect, _) = self.lower_expression(key)?;
        let (result, ty) = self.below(node, 1, |lowerer| {
            let (kind, ty) = lowerer.lower_narrowable_access(node, |lowerer, ty| {
                lowerer.absent_super_field_read(node, name, ty)
            })?;
            Ok((lowerer.push_expr(kind, span, ty.clone())?, ty))
        })?;
        Ok((TypedExprKind::EffectThen { effect, result }, ty))
    }

    fn absent_super_field_read(
        &mut self,
        node: Node,
        name: String,
        ty: Option<Type>,
    ) -> Step<(TypedExprKind, Type)> {
        let ty = self.access_type(node, ty)?;
        // (A field that is always `undefined` misses nothing.)
        if ty == Type::Undefined {
            return Ok((TypedExprKind::Undefined, ty));
        }
        let span = self.span(node)?;
        let values = Type::Object {
            fields: BTreeMap::new(),
            index: Some(IndexSignature {
                string_keyof_includes_number: false,
                key: Box::new(Type::String),
                value: Box::new(ty.clone()),
                readonly: false,
            }),
            more_indexes: Vec::new(),
        };
        let (receiver, index) = self.below(node, 1, |lowerer| {
            let empty = TypedExprKind::ObjectLiteral {
                members: Vec::new(),
                fields: Vec::new(),
            };
            let receiver = lowerer.push_expr(empty, span, values)?;
            let key = Type::StringLiteral(name.clone());
            let index = lowerer.push_expr(TypedExprKind::String(name), span, key)?;
            Ok((receiver, index))
        })?;
        Ok((TypedExprKind::IndexAccess { receiver, index }, ty))
    }
}

/// Whether the class member `declaration` is a field: a property or a
/// constructor's parameter, no `accessor`, which is on the prototype.
fn is_field(ast: &Ast, declaration: Node) -> bool {
    match declaration.kind(ast) {
        SyntaxKind::Parameter => true,
        SyntaxKind::PropertyDeclaration => {
            !super::auto_accessors::is_auto_accessor(ast, declaration)
        }
        _ => false,
    }
}

/// Whether the `super` of `access` is an instance's: of a class's member
/// that is not static, no object literal's method.
fn is_in_instance_member(ast: &Ast, access: Node) -> bool {
    let container = crate::ast::get_super_container(ast, access, false);
    container.is_some()
        && crate::ast::is_class_like(ast, container.parent(ast))
        && container.kind(ast) != SyntaxKind::ClassStaticBlockDeclaration
        && !container
            .modifier_flags(ast)
            .intersects(ModifierFlags::STATIC)
}
