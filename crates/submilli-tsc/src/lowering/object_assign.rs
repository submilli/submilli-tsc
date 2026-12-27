//! The value of a call of the prelude's `Object.assign` (INT-160, D-1020
//! (7)): the target object itself, with the own properties of the sources
//! written onto it, which TypeScript types `T & U`. Where a part of that
//! type is none the target is, a read, a test or a cast of the value by it
//! would not mean what JavaScript does, so the call is a planned refusal
//! (PRF-061) wherever its value goes somewhere:
//!
//! - **a primitive's** (row `object-assign-primitive-source`): `T & U` of
//!   `Object.assign({ a: 1 }, flag && { b: 2 })` holds a `{ a: number } &
//!   false`, and of `Object.assign(text, { a: 1 })` a `string`, whose value
//!   is an object that wraps it;
//! - **an instance's, an array's or a function's** (row
//!   `object-assign-instance-source`): `Object.assign({}, new P())` is no
//!   `P` but a plain object, which has none of its methods and which the
//!   back end holds as no `P`. The call lowers where the value is used at a
//!   type that reads nothing the copy lacks
//!   ([`Lowerer::is_used_by_shape`]): `JSON.stringify(Object.assign({},
//!   p))`, a `const` only passed so, a variable of an object type of `P`'s
//!   fields.
//!
//! What it does not own: the lowering of the call (`calls`), a source that
//! may be `undefined` (row `object-assign-nullish-source`) or whose property
//! is of another type than the target's (row `object-assign-member-type`),
//! which keep TypeScript's type.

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

use std::rc::Rc;

use rustc_hash::FxHashMap;
use submilli_front_end::mangle::is_builtin_name;
use submilli_front_end::{MemberKey, Type};

use super::calls::Method;
use super::script::{Lowerer, Step};
use crate::ast::{
    get_combined_modifier_flags, get_source_file_of_node, is_expression_node, is_var_const,
};
use crate::prelude::{
    ContextFlags, ModifierFlags, Node, SignatureId, SymbolFlags, SymbolId, SyntaxKind, TypeData,
    TypeFlags, TypeId,
};

impl<'l> Lowerer<'l, '_> {
    /// Refuses the call `node` of `method`, resolved to `signature`, where it
    /// is one of the prelude's `Object.assign` whose value is used at a type
    /// that value is not of.
    pub(super) fn refuse_assigned_value(
        &mut self,
        node: Node,
        method: &Method<'l>,
        signature: Option<SignatureId>,
    ) -> Step<()> {
        let is_assign = matches!(method.key, MemberKey::Named(name) if name == "assign")
            && self
                .library
                .prelude_type("ObjectConstructor")
                .is_some_and(|owner| owner.mangled_name == method.owner.mangled_name);
        if !is_assign || super::stored_reads::is_dropped(self.ast, node) {
            return Ok(());
        }
        let (Some(signature), Some(ty)) =
            (signature, self.expression_facts(node).map(|facts| facts.ty))
        else {
            return Ok(());
        };
        let target = self.checker.get_type_at_position(signature, 0);
        if self.may_be_primitive(target) {
            return Err(self.refuse_with_note(
                node,
                "the value of an `Object.assign` onto a value that may be a primitive",
                "the value is an object that wraps the primitive, but TypeScript types it as the primitive (owner PRF-061): assign onto an object (`Object.assign({}, source)`), or use the primitive itself".to_string(),
            ));
        }
        if self.may_be_primitive(ty) {
            return Err(self.refuse_with_note(
                node,
                "the value of an `Object.assign` of a source that may be a primitive",
                "the value is always the target object, but TypeScript types it as the primitive that a source may be (`false` of `flag && { b: 2 }`) too (owner PRF-061): spread the source (`{ ...target, ...(flag && { b: 2 }) }`), or pass an object in each case (`flag ? { b: 2 } : {}`)".to_string(),
            ));
        }
        let sources = self.checker.get_parameter_count(signature);
        for position in 1..sources {
            let source = self.checker.get_type_at_position(signature, position);
            for part in self.parts_of_value(source) {
                if let Some(repair) = self.instance_repair(part)
                    && !self.is_held_by(target, part)
                    && !self.is_used_by_shape(node, target, part)
                {
                    let part = self.checker.type_to_string(part);
                    return Err(self.refuse_with_note(
                        node,
                        "the value of an `Object.assign` of a source that is an instance, an array or a function",
                        format!("the value is always the target object, which is no `{part}`, but TypeScript types it as the source's `{part}` too (owner PRF-061): {repair}, or assign onto a `{part}`"),
                    ));
                }
            }
        }
        Ok(())
    }

    /// Whether a value of the type `ty` may be a primitive, a branded one
    /// among them.
    fn may_be_primitive(&mut self, ty: TypeId) -> bool {
        self.union_members(ty).into_iter().any(|member| {
            let bound = self.checker.get_base_constraint_or_type(member);
            self.union_members(bound).into_iter().any(|member| {
                self.checker
                    .ty(member)
                    .flags
                    .intersects(TypeFlags::PRIMITIVE)
                    || self.checker.is_brand(member)
            })
        })
    }

    /// The types a value of the type `ty` may be of: the parts of each
    /// member of its union, a type parameter's by its bound.
    fn parts_of_value(&mut self, ty: TypeId) -> Vec<TypeId> {
        let mut parts = Vec::new();
        for member in self.union_members(ty) {
            let bound = self.checker.get_base_constraint_or_type(member);
            for member in self.union_members(bound) {
                match &self.checker.ty(member).data {
                    TypeData::Intersection(intersection) => {
                        parts.extend(&intersection.union_or_intersection.types);
                    }
                    _ => parts.push(member),
                }
            }
        }
        parts
    }

    /// How to copy a value of the type `part`, where a value is of it by what
    /// made it and not by its fields: an instance of a class, a value of the
    /// prelude's or a host module's interface of methods, an array, a tuple
    /// or a function. `None` of an object type or an interface of a program,
    /// whose values are any objects of its fields.
    fn instance_repair(&mut self, part: TypeId) -> Option<&'static str> {
        let Ok(Some(lowered)) = self.lower_type(part) else {
            return None;
        };
        let spread = "spread the source into an object (`{ ...target, ...source }`), which TypeScript types by its own properties";
        match lowered.peel() {
            Type::Array(_) | Type::Tuple(_) => Some("copy the array (`[...source]`)"),
            Type::ClassRef { .. } | Type::Error | Type::Uint8Array | Type::Function { .. } => {
                Some(spread)
            }
            Type::InterfaceRef { .. } if !self.is_object_interface(&lowered) => {
                let members = self.checker.get_properties_of_type(part);
                members
                    .iter()
                    .any(|&member| {
                        self.checker
                            .sym(member)
                            .flags
                            .intersects(SymbolFlags::METHOD)
                    })
                    .then_some(spread)
            }
            _ => None,
        }
    }

    /// Whether every value of the type `target` is of the type `part`: an
    /// array of any elements at an array's, as an empty one takes the
    /// source's (`Object.assign([], xs)`).
    fn is_held_by(&mut self, target: TypeId, part: TypeId) -> bool {
        self.checker.is_type_assignable_in_profile(target, part)
            || self.checker.is_array_or_tuple_type(part)
                && self.checker.is_type_assignable_to(target, part)
    }

    /// Whether the value of the call `node`, of the type `part` by a source
    /// alone, is used only at types that read nothing it lacks: directly, or
    /// as the `const` it is held by.
    fn is_used_by_shape(&mut self, node: Node, target: TypeId, part: TypeId) -> bool {
        let ast = self.ast;
        let (value, holder) = super::stored_reads::outside_parentheses(ast, node);
        let is_unwritten = holder.kind(ast) == SyntaxKind::VariableDeclaration
            && holder.type_(ast).is_nil()
            && holder.initializer(ast) == value;
        if !is_unwritten {
            return self.is_read_by_shape(node, target, part);
        }
        let Some(places) = self.places_of_const(holder) else {
            return false;
        };
        places.iter().all(|&place| {
            super::stored_reads::is_dropped(ast, place)
                || self.is_read_by_shape(place, target, part)
        })
    }

    /// The names that read the `const` that `declaration` declares and its
    /// module alone sees, or hand it on (`{ c }`, `export { c }`); `None` for
    /// any other variable.
    fn places_of_const(&mut self, declaration: Node) -> Option<Rc<[Node]>> {
        let ast = self.ast;
        let is_followed = declaration.name(ast).kind(ast) == SyntaxKind::Identifier
            && is_var_const(ast, declaration)
            && !get_combined_modifier_flags(ast, declaration).intersects(ModifierFlags::EXPORT);
        if !is_followed {
            return None;
        }
        let symbol = self.checker.get_symbol_of_declaration(declaration);
        let file = get_source_file_of_node(ast, declaration);
        if !self.names_of_files.contains_key(&file) {
            let names = self.names_in(file);
            self.names_of_files.insert(file, names);
        }
        let named = self.names_of_files.get(&file)?.get(&symbol);
        Some(named.cloned().unwrap_or_default())
    }

    /// The names of the source file `file` that stand for a value, by its
    /// symbol.
    fn names_in(&mut self, file: Node) -> FxHashMap<SymbolId, Rc<[Node]>> {
        let ast = self.ast;
        let mut names: FxHashMap<SymbolId, Vec<Node>> = FxHashMap::default();
        let mut stack = vec![file];
        while let Some(node) = stack.pop() {
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
            let parent = node.parent(ast);
            let symbol = match node.kind(ast) {
                SyntaxKind::ShorthandPropertyAssignment => {
                    self.checker.get_shorthand_assignment_value_symbol(node)
                }
                SyntaxKind::ExportSpecifier => {
                    self.checker.get_export_specifier_local_target_symbol(node)
                }
                // (A member's name is no name of a value.)
                SyntaxKind::Identifier
                    if is_expression_node(ast, node)
                        && !(parent.kind(ast) == SyntaxKind::PropertyAccessExpression
                            && parent.name(ast) == node) =>
                {
                    self.checker.get_resolved_symbol(node)
                }
                _ => continue,
            };
            if symbol.is_some() {
                names.entry(symbol).or_default().push(node);
            }
        }
        names
            .into_iter()
            .map(|(symbol, places)| (symbol, places.into()))
            .collect()
    }

    /// Whether the value at `place` is used at a type that something other
    /// than the value gives (a parameter's, an annotation's, a cast's), by
    /// which nothing is read of it that a source's instance has by its class
    /// or built-in type `part`, and `target` has not.
    fn is_read_by_shape(&mut self, place: Node, target: TypeId, part: TypeId) -> bool {
        let ast = self.ast;
        let (value, holder) = super::stored_reads::outside_parentheses(ast, place);
        let is_typed = match holder.kind(ast) {
            SyntaxKind::CallExpression | SyntaxKind::NewExpression => {
                holder.expression(ast) != value
            }
            SyntaxKind::VariableDeclaration => holder.type_(ast).is_some(),
            SyntaxKind::ReturnStatement | SyntaxKind::ArrowFunction | SyntaxKind::AsExpression => {
                true
            }
            _ => false,
        };
        if !is_typed {
            return false;
        }
        let context = self
            .checker
            .get_contextual_type_exported(value, ContextFlags::NONE);
        context.is_some()
            && self
                .union_members(context)
                .into_iter()
                .all(|used| self.reads_own_alone(used, target, part))
    }

    /// Whether a value read at the type `used` is read for nothing but the
    /// own properties of an instance of `part`, or what `target` has: at
    /// `unknown` or `object`, or at an object type each of whose properties
    /// is a field the program's class declares.
    fn reads_own_alone(&mut self, used: TypeId, target: TypeId, part: TypeId) -> bool {
        let flags = self.checker.ty(used).flags;
        if flags.intersects(TypeFlags::UNKNOWN | TypeFlags::NON_PRIMITIVE | TypeFlags::PRIMITIVE) {
            return true;
        }
        if !flags.intersects(TypeFlags::OBJECT) || self.instance_repair(used).is_some() {
            return false;
        }
        // (A value the runtime makes holds what its type declares its own
        // way.)
        let is_native = !matches!(self.lower_type(part), Ok(Some(lowered))
            if matches!(lowered.peel(), Type::ClassRef { package, .. }
                if !is_builtin_name(package.0.as_str())));
        let members = self.checker.get_properties_of_type(used);
        members.iter().all(|&member| {
            let name = self.checker.sym(member).name;
            if self.checker.get_property_of_type(target, &name).is_some() {
                return true;
            }
            let copied = self.checker.get_property_of_type(part, &name);
            copied.is_nil() || !is_native && self.is_field_of_instance(copied)
        })
    }

    /// Whether the member `member` of a class or built-in type is an own
    /// field of each instance: no method or accessor, which the prototype
    /// has, and none that the runtime declares (`length`, `message`).
    fn is_field_of_instance(&mut self, member: SymbolId) -> bool {
        let symbol = self.checker.sym(member);
        let shared = SymbolFlags::METHOD | SymbolFlags::ACCESSOR;
        let declarations = symbol.declarations.clone();
        !symbol.flags.intersects(shared)
            && !declarations
                .iter()
                .any(|&declaration| self.checker.is_prelude_declaration(declaration))
    }
}
