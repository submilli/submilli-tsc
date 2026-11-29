//! Generic classes (INT-064, D-437): what the lowering of a class adds
//! where a class or its base has type parameters.
//!
//! A class's type parameters and a method's own are the declaration's
//! `generics` (`classes`), written by their names (`TypeVar`) in every type
//! of the members and of the bodies, as upstream's front end writes the
//! finished tree; `new` of a generic class is the `GenericCall` of its
//! constructor (`calls`), a member read or call at an instantiation the
//! member's route with the checker's type of the access, and a generic
//! base the `ClassExtends` of its type arguments (`inheritance`). This
//! module holds the readings those routes share:
//!
//! - the instance of a generic class that a value of it or of a class
//!   extending it is ([`Lowerer::instance_of_class`]), as the checker
//!   instantiates a base for the members of a reference
//!   (`resolveObjectTypeMembers`): a receiver of a union of instances is
//!   viewed as that instance of the class that declares the member;
//! - an element of a class's instance by a key of a type parameter
//!   (`c[k]`, `k: K`, `K extends keyof C`: row `class-generic-key`):
//!   TypeScript's indexed access `C[K]`, read and written by the key's
//!   name on the instance as it is (`IndexAccess`, `AssignIndex`),
//!   upstream's form for a class's instance (`indexes_by_name`), of the
//!   checker's type of the access; where the key may name a class's
//!   method (of an instance, or of an intersection with one), its read
//!   as a value and its write are refused as the method's by name (an
//!   unbound method, D-433; an own property over it, CD-022), but a call
//!   at once and a test (`refuse_generic_key_method`, on every route of
//!   an element).

use submilli_front_end::Type;
use submilli_front_end::typed_ast::TypedExprKind;

use super::elements::Written;
use super::script::{Lowerer, Step};
use crate::prelude::{
    ModifierFlags, Node, ObjectFlags, SymbolFlags, SymbolId, TypeData, TypeFlags, TypeId,
};

/// The most classes a chain of bases is followed through: the bound of
/// the walk (a cycle, the pin's TS2506, is cut by the checker's
/// resolution of bases, which gives a class of one no base). A longer
/// chain finds no instance, and the view's read is refused, never wrong.
const MAX_CHAIN: usize = 4096;

impl Lowerer<'_, '_> {
    /// The instance of the class whose declared type is `declared` that a
    /// value of the type `instance` is, where `instance` is an instance of
    /// that class or of a class that extends it: `instance` itself, or the
    /// base of it that names the class, each base instantiated by the type
    /// arguments of the class below it (and its `this` argument), as the
    /// checker instantiates a reference's bases for its members
    /// (`resolveObjectTypeMembers`). `None` where no base on the chain
    /// names the class.
    pub(super) fn instance_of_class(
        &mut self,
        instance: TypeId,
        declared: TypeId,
    ) -> Option<TypeId> {
        let mut current = instance;
        for _ in 0..MAX_CHAIN {
            let target = self.checker.get_target_type(current);
            if target == declared {
                return Some(current);
            }
            // A defence: the callers give instances of classes that extend
            // the class, each a class's reference or its declared type.
            if !self
                .checker
                .ty(target)
                .object_flags
                .intersects(ObjectFlags::CLASS_OR_INTERFACE)
            {
                return None;
            }
            // A class has one base (more is the pin's TS1174); none ends
            // the chain below the class: no instance of it.
            let base = *self.checker.get_base_types(target).first()?;
            // (A defence: a class's or an interface's type is an
            // interface type, which the flag above tests.)
            let parameters = self
                .checker
                .ty(target)
                .data
                .as_interface_type()?
                .all_type_parameters
                .to_vec();
            if parameters.is_empty() || target == current {
                current = base;
                continue;
            }
            // The arguments, then `current` as the `this` argument where
            // only that one is missing (`resolveTypeReferenceMembers`).
            let mut arguments = self.checker.type_arguments_of(current).to_vec();
            if arguments.len().saturating_add(1) == parameters.len() {
                arguments.push(current);
            }
            // (A defence: `parameters` is not empty, nor are the arguments
            // padded to it.)
            let this_argument = arguments.last().copied()?;
            let mapper = self.checker.new_type_mapper(&parameters, &arguments);
            let instantiated = self.checker.instantiate_type(base, mapper);
            current = self
                .checker
                .get_type_with_this_argument(instantiated, this_argument, false);
        }
        // A chain past the bound: no instance (above).
        None
    }

    /// The type a receiver whose values are the instances `parts` is
    /// viewed as, to reach a member the class `class` (a symbol) declares:
    /// the class's declared type, for a class of no type parameters; for a
    /// generic one, its instance that every part is
    /// ([`Self::instance_of_class`]), or where the parts are different
    /// instances of it, the instance of the union of their type arguments
    /// at each position, where the checker proves every part assignable
    /// to it (the view is an upcast). `None` where there is none.
    pub(super) fn class_view_of_parts(
        &mut self,
        parts: &[TypeId],
        class: SymbolId,
    ) -> Option<TypeId> {
        let declared = self.checker.get_declared_type_of_symbol(class);
        let generic = self
            .checker
            .ty(declared)
            .data
            .as_interface_type()
            .is_some_and(|interface| !interface.type_parameters().is_empty());
        if !generic {
            return Some(declared);
        }
        let mut instances = Vec::with_capacity(parts.len());
        for part in parts {
            // A class's `this` (`B<T> | this`) is an instance of its class
            // at the class's own parameters: its constraint.
            let part = match &self.checker.ty(*part).data {
                TypeData::TypeParameter(parameter) if parameter.is_this_type => {
                    self.checker.get_base_constraint_of_type(*part)
                }
                _ => *part,
            };
            // (A defence: a class's `this` is bounded by its class.)
            if part.is_nil() {
                return None;
            }
            // (`None` where no base names the class: a defence, as the
            // callers give the parts of a union whose every part
            // `is_instance_extending` the class.)
            let instance = self.instance_of_class(part, declared)?;
            if !instances.contains(&instance) {
                instances.push(instance);
            }
        }
        if let [one] = instances.as_slice() {
            return Some(*one);
        }
        // (A defence: the declared type of a generic class is an interface
        // type, as `generic` read above.)
        let count = self
            .checker
            .ty(declared)
            .data
            .as_interface_type()?
            .type_parameters()
            .len();
        let mut arguments = Vec::with_capacity(count);
        for position in 0..count {
            let mut at = Vec::with_capacity(instances.len());
            for instance in &instances {
                // (A defence: an instance of the class has its arguments.)
                at.push(*self.checker.type_arguments_of(*instance).get(position)?);
            }
            arguments.push(self.checker.get_union_type_exported(&at));
        }
        let view = self.checker.create_type_reference(declared, &arguments);
        let assignable = parts
            .iter()
            .all(|part| self.checker.is_type_assignable_to_exported(*part, view));
        assignable.then_some(view)
    }

    /// The instance of the class `class` (a symbol) that a group of values
    /// of its instances `parts`, which `instanceof` does not tell apart, is
    /// viewed as by a dispatch by class (`dispatch`'s `Reading::Class`,
    /// INT-065): [`Self::class_view_of_parts`], or where the checker proves
    /// no part assignable to the instance of the union of their type
    /// arguments (a parameter read in a contravariant place, I-362), that
    /// instance all the same. TypeScript checks a call of the union's
    /// member against every part (an argument against the intersection of
    /// the parts' parameters) and types a read as the union of the parts':
    /// the view reads the value each part holds. A write's value it checks
    /// against the union of the parts' properties, which row
    /// `union-member-write` (O-25) rejects; the view writes what JavaScript
    /// writes. `None` where the parts are no instances of it (a
    /// defence).
    pub(super) fn class_view_of_instances(
        &mut self,
        parts: &[TypeId],
        class: SymbolId,
    ) -> Option<TypeId> {
        if let Some(view) = self.class_view_of_parts(parts, class) {
            return Some(view);
        }
        let declared = self.checker.get_declared_type_of_symbol(class);
        let count = self
            .checker
            .ty(declared)
            .data
            .as_interface_type()?
            .type_parameters()
            .len();
        if count == 0 {
            return None;
        }
        let mut instances = Vec::with_capacity(parts.len());
        for part in parts {
            instances.push(self.instance_of_class(*part, declared)?);
        }
        let mut arguments = Vec::with_capacity(count);
        for position in 0..count {
            let mut at = Vec::with_capacity(instances.len());
            for instance in &instances {
                at.push(*self.checker.type_arguments_of(*instance).get(position)?);
            }
            arguments.push(self.checker.get_union_type_exported(&at));
        }
        Some(self.checker.create_type_reference(declared, &arguments))
    }

    /// Whether the element access `node` reads an instance of a class by
    /// a key of a type parameter (row `class-generic-key`): the checker's
    /// apparent type of the receiver is a class's instance (not the class
    /// itself, whose statics are no object's members) and the key's type
    /// is generic (TypeScript's `isGenericIndexType`, by which it defers
    /// the indexed access `C[K]`).
    pub(super) fn is_generic_class_key(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let left = node.expression(ast);
        let key = super::expressions::skip_parentheses(ast, node.argument_expression(ast));
        let Some(key_ty) = self.expression_facts(key).map(|facts| facts.ty) else {
            return false;
        };
        self.checker.is_generic_index_type(key_ty)
            && self.is_class_value(left)
            && !self.is_class_constructor(left)
    }

    /// The read `node` (`c[k]`) of a class's instance by a key of a type
    /// parameter ([`Self::is_generic_class_key`]): the instance as it is,
    /// by the key's name, of the type `ty` (`None`: the checker's, `C[K]`).
    pub(super) fn lower_generic_class_element(
        &mut self,
        node: Node,
        ty: Option<Type>,
    ) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        let receiver = self.generic_class_element_receiver(node)?;
        let index = self.lower_property_key(node.argument_expression(ast))?;
        let ty = self.access_type(node, ty)?;
        Ok((TypedExprKind::IndexAccess { receiver, index }, ty))
    }

    /// Refuses the element access `node` by a key of a type parameter
    /// where the key may name a method of a class (of an instance, or of
    /// an intersection or a value that holds one: the receiver's apparent
    /// type): read and kept as a value, JavaScript's unbound method, as
    /// the method's read by name is (D-433, as the operator's decision on
    /// CD-020, owner EXT-001), but where it is called at once (with its
    /// receiver, as JavaScript calls it) or only tested (D-353). Written
    /// (`written`), it is JavaScript's own property over the method, as
    /// the method's write by name (CD-022 (2)), not refused.
    pub(super) fn refuse_generic_key_method(&mut self, node: Node, written: bool) -> Step<()> {
        if written {
            return Ok(());
        }
        let ast = self.ast;
        let key = super::expressions::skip_parentheses(ast, node.argument_expression(ast));
        let Some(key_ty) = self.expression_facts(key).map(|facts| facts.ty) else {
            return Ok(());
        };
        if !self.checker.is_generic_index_type(key_ty) {
            return Ok(());
        }
        let Some((method, class)) = self.method_a_generic_key_names(node) else {
            return Ok(());
        };
        // (Called under `!` too, `p[k]!()`: the assertion keeps the call's
        // receiver; INT-080's review, round 2.)
        let mut called = node;
        while matches!(
            called.parent(ast).kind(ast),
            crate::prelude::SyntaxKind::NonNullExpression
                | crate::prelude::SyntaxKind::ParenthesizedExpression
        ) {
            called = called.parent(ast);
        }
        if self.is_callee(node) || self.is_callee(called) || self.is_only_tested(node) {
            return Ok(());
        }
        let construct = format!("the method `{method}` of the class `{class}` read as a value");
        Err(self.refuse_with_note(node, &construct, super::classes::unbound_method_note()))
    }

    /// The first method a class declares (by name, with the class's name)
    /// that the key of the element access `node` (by a key of a type
    /// parameter) may name: a literal of the key's bound that
    /// names a method of the receiver's apparent type, or, where a part of
    /// the bound is no literal, any method of it. `None` where it names
    /// fields and accessors alone.
    fn method_a_generic_key_names(&mut self, node: Node) -> Option<(String, String)> {
        let ast = self.ast;
        let left = super::expressions::skip_parentheses(ast, node.expression(ast));
        let key = super::expressions::skip_parentheses(ast, node.argument_expression(ast));
        let receiver_ty = self.expression_facts(left)?.ty;
        let key_ty = self.expression_facts(key)?.ty;
        // (Of an intersection with the instance, `C & { z?: number }`, the
        // apparent type is the intersection's: its properties are the
        // class's and the other parts'.)
        let apparent = self.checker.get_apparent_type_exported(receiver_ty);
        // (A circular bound, `K extends K` under a suppression directive,
        // has none: any method of the receiver.)
        let bound = self.checker.get_base_constraint_of_type(key_ty);
        let parts = if bound.is_nil() {
            Vec::new()
        } else {
            match &self.checker.ty(bound).data {
                TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
                _ => vec![bound],
            }
        };
        let literal = TypeFlags::STRING_LITERAL | TypeFlags::NUMBER_LITERAL;
        let mut names = Vec::with_capacity(parts.len());
        let mut every = parts.is_empty();
        for part in parts {
            if self.checker.ty(part).flags.intersects(literal) {
                names.push(self.checker.get_property_name_from_type_exported(part));
            } else {
                every = true;
            }
        }
        let properties = if every {
            self.checker.get_properties_of_type_exported(apparent)
        } else {
            names
                .iter()
                .map(|name| self.checker.get_property_of_type_exported(apparent, name))
                .filter(|property| property.is_some())
                .collect()
        };
        // A method a class declares (its parent, the class).
        let (method, class) = properties.into_iter().find_map(|property| {
            if !self
                .checker
                .sym(property)
                .flags
                .intersects(SymbolFlags::METHOD)
            {
                return None;
            }
            let class = self.checker.get_parent_of_symbol_exported(property);
            (class.is_some() && self.checker.sym(class).flags.intersects(SymbolFlags::CLASS))
                .then_some((property, class))
        })?;
        let text = |lowerer: &Self, symbol: SymbolId| {
            crate::sources::text_of(lowerer.ast.names.text(&lowerer.checker.sym(symbol).name))
        };
        Some((text(self, method), text(self, class)))
    }

    /// The write `node` (`c[k] = v`) of a class's instance by a key of a
    /// type parameter, by the key's name, of the checker's type of the
    /// target (TypeScript's write type, `C[K]`).
    pub(super) fn lower_written_generic_class_element(&mut self, node: Node) -> Step<Written> {
        let ast = self.ast;
        let receiver = self.generic_class_element_receiver(node)?;
        let index = self.lower_property_key(node.argument_expression(ast))?;
        let elem_ty = self.written_type(node)?;
        Ok(Written::Index {
            receiver,
            index,
            elem_ty,
        })
    }

    /// The receiver of the element access `node` of a class's instance by
    /// a key of a type parameter, lowered as it is: a class's instance
    /// (`ClassRef`), or a value read by name (a type parameter's whose
    /// bound is the class); any other is refused (the checker's apparent
    /// type is the class's, but the tree's type is not one read by name).
    fn generic_class_element_receiver(&mut self, node: Node) -> Step<submilli_front_end::ExprId> {
        let left = node.expression(self.ast);
        let (receiver, receiver_ty) = self.lower_expression(left)?;
        let by_name = matches!(receiver_ty.peel(), Type::ClassRef { .. })
            || super::elements::indexing(&receiver_ty) == Some(super::elements::Indexing::ByName);
        // A defence: a receiver whose apparent type the checker reads as a
        // class's instance lowers to the instance, a value of a type
        // parameter or a refinement of the instance, each read by name.
        if !by_name {
            let text = self.source_text(node);
            let construct = format!("the element `{text}` of a class's instance");
            return Err(self.refuse(node, &construct));
        }
        Ok(receiver)
    }

    /// The name the tree writes the type parameter `parameter` (its
    /// declaration) by: its own, or the one it is renamed to where it is
    /// lowered (`renamed_type_parameters`: a method's that shadows its
    /// class's, [`Self::with_method_type_parameters`]).
    pub(super) fn type_parameter_name(&mut self, parameter: Node) -> String {
        let symbol = self.checker.get_symbol_of_declaration(parameter);
        if symbol.is_some() {
            let t = self.checker.get_declared_type_of_symbol(symbol);
            if let Some(name) = self.renamed_type_parameters.get(&t) {
                return name.clone();
            }
        }
        crate::sources::text_of(parameter.name(self.ast).text(self.ast))
    }

    /// What `step` gives with each type parameter of the instance method
    /// `member` that has the name of one of its class's renamed apart
    /// (`<name>%<index>`, its place among the method's, as upstream names
    /// a type parameter renamed apart, `lower_local_types`): in the
    /// method's signature and body both are in scope, the class's in the
    /// type of `this` (`Box<T>`) and the method's in what it declares, and
    /// a type of the tree names one parameter by one name.
    pub(super) fn with_method_type_parameters<R>(
        &mut self,
        member: Node,
        step: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let ast = self.ast;
        let class = member.parent(ast);
        let is_static = member.modifier_flags(ast).intersects(ModifierFlags::STATIC);
        let class_names: Vec<String> = if is_static {
            Vec::new()
        } else {
            class
                .type_parameters(ast)
                .iter()
                .map(|parameter| crate::sources::text_of(parameter.name(ast).text(ast)))
                .collect()
        };
        let mut parameters = Vec::new();
        let mut names = Vec::new();
        for (index, parameter) in member.type_parameters(ast).iter().enumerate() {
            let name = crate::sources::text_of(parameter.name(ast).text(ast));
            if !class_names.contains(&name) {
                continue;
            }
            let symbol = self.checker.get_symbol_of_declaration(parameter);
            if symbol.is_nil() {
                continue;
            }
            parameters.push(self.checker.get_declared_type_of_symbol(symbol));
            names.push(format!("{name}%{index}"));
        }
        if parameters.is_empty() {
            return step(self);
        }
        self.with_named_type_parameters(&parameters, &names, step)
    }

    /// The view of the value `held` a pattern reads the field `name` of
    /// (at `at`), where the tree types it as a union of classes'
    /// instances: the read by name's (`classes`' `union_class_view`), the
    /// field noted of the view's class for the validator, as the read by
    /// name notes it. `None` for any other value. (A union of classes
    /// reaches the plain read only where they read the field from one
    /// declaration that one instance of its class holds, `dispatch`'s
    /// `one_declaring_class`; any other is decided by the value's class,
    /// INT-065. The rest is a defence.)
    pub(super) fn pattern_class_view(
        &mut self,
        at: Node,
        held: &super::patterns::Held,
        name: &str,
    ) -> Step<Option<Type>> {
        let Type::Union(members) = held.ty.peel() else {
            return Ok(None);
        };
        if !members
            .iter()
            .all(|member| matches!(member.peel(), Type::ClassRef { .. }))
        {
            return Ok(None);
        }
        let apparent = self.checker.get_apparent_type_exported(held.checked);
        let TypeData::Union(union) = &self.checker.ty(apparent).data else {
            return Ok(None);
        };
        let parts = union.union_or_intersection.types.to_vec();
        let property = self.checker.get_property_of_type_exported(apparent, name);
        if property.is_nil() {
            return Ok(None);
        }
        let Some(member) = self.class_member(property) else {
            return Ok(None);
        };
        let extending = parts
            .iter()
            .all(|part| self.is_instance_extending(*part, member.owner));
        let Some(view) = self.union_class_view(&parts, property, member.owner) else {
            // A defence: such a union is decided by the value's class
            // (`dispatch`'s `one_declaring_class`, I-362).
            if extending {
                let construct = format!(
                    "the member `{name}` of a value that may be an instance of one of several classes"
                );
                return Err(self.refuse(at, &construct));
            }
            return Ok(None);
        };
        let view = self.lower_type_at(view, at)?;
        if let Type::ClassRef { mangled, .. } = view.peel() {
            self.externals
                .class_fields
                .insert((mangled.clone(), name.to_string()));
        }
        Ok(Some(view))
    }

    /// The read by a pattern of the field `ident` of the value `held` (at
    /// `at`), where the tree types it as a class's instance refined by an
    /// object type (a value of `this & { extra?: number }`, I-341), or by
    /// several parts of no class (`this & Record<"y", unknown> &
    /// Record<"q", unknown>` of two `in` guards, I-450; [`refined_class`]),
    /// and the class declares the field or inherits it: the field by name
    /// of the value as it is (`FieldAccess`, the receiver two levels below the
    /// current one), at the checker's type of the property, as its read
    /// by name (`classes`' `view_class_receiver` reads the refined
    /// instance as it is). `None` for any other value or field (the
    /// refinement's own, read as an object's).
    pub(super) fn refined_class_pattern_read(
        &mut self,
        at: Node,
        held: &super::patterns::Held,
        ident: &submilli_front_end::Ident,
    ) -> Step<Option<super::patterns::Read>> {
        let Some(mangled) = refined_class(&held.ty) else {
            return Ok(None);
        };
        let mangled = mangled.clone();
        if self
            .class_declaring_property(&mangled, &ident.name)
            .is_none()
        {
            return Ok(None);
        }
        let apparent = self.checker.get_apparent_type_exported(held.checked);
        let property = self
            .checker
            .get_property_of_type_exported(apparent, &ident.name);
        // A defence: the checker's type of a value of the class holds the
        // class's property.
        if property.is_nil() {
            return Ok(None);
        }
        let checked = self.checker.get_type_of_symbol(property);
        let ty = self.lower_type_at(checked, at)?;
        let receiver = self.below(at, 2, |lowerer| lowerer.read_pattern_value(at, held))?;
        self.externals
            .class_fields
            .insert((mangled, ident.name.clone()));
        Ok(Some(super::patterns::Read {
            kind: TypedExprKind::FieldAccess {
                receiver,
                name: ident.clone(),
            },
            ty,
            checked,
        }))
    }
}

/// The class whose instance the tree's type `ty` refines by parts of no
/// class: the original of a class's instance refined by an object type
/// (`this & { extra?: number }`, I-341), or the one class part of an
/// intersection whose other parts are no class's instance (`this &
/// Record<"y", unknown> & Record<"q", unknown>` of two `in` guards, or `&
/// I` of a guard of an interface, I-450). Its field is read by name off
/// the value as it is, the lowering's (`refined_class_pattern_read`) and
/// the validator's (`field_of`) criterion. `None` for any other type.
pub(super) fn refined_class(ty: &Type) -> Option<&submilli_front_end::MangledName> {
    match super::elements::unlabeled(ty) {
        Type::Refined { original, .. } => match original.peel() {
            Type::ClassRef { mangled, .. } => Some(mangled),
            _ => None,
        },
        Type::Intersection(parts) => {
            let mut classes = parts.iter().filter_map(|part| match part.peel() {
                Type::ClassRef { mangled, .. } => Some(mangled),
                _ => None,
            });
            let class = classes.next()?;
            classes.next().is_none().then_some(class)
        }
        _ => None,
    }
}
