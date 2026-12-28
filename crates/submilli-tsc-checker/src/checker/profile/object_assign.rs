//! The type of a call of the prelude's `Object.assign` in `submilli` mode
//! (PRF-061, D-1168). The call's value is its target, with the own
//! enumerable properties of each source written onto it. TypeScript types it
//! `T & U`, the target's type and each source's whole, which the value is
//! not where a source is more than its own properties. `hook_object_assign`
//! gives the call the intersection of the target's type and of what each
//! source adds:
//!
//! - of a primitive, nothing (row `object-assign-primitive-source`, O-215):
//!   `Object.assign({ a: 1 }, flag && { b: 2 })` is a `{ a: number } | ({ a:
//!   number } & { b: number })`. A target that may be a primitive is an
//!   object that wraps it, of no property TypeScript types;
//! - of `undefined` and `null`, nothing (row `object-assign-nullish-source`,
//!   O-216). What may add nothing is, of one object type, the members that
//!   no argument before it has, each optional (`Partial<S>`), and else its
//!   type beside `{}`. What a tuple of elements that may be missing adds is
//!   an object type of its elements, each optional, beside its index
//!   signature (I-1359);
//! - of a class's instance, a built-in's value, an array, a tuple and a
//!   function, its own properties (row `object-assign-instance-source`,
//!   O-217), as a spread's type has them (`isSpreadableProperty`): no
//!   method or accessor, no private or protected member, and nothing the
//!   prelude declares, which JavaScript has on a prototype or not
//!   enumerable (an error's `message`, an array's `length`). An array's
//!   elements are, by their index, beside the members so named of the other
//!   arguments, which the value keeps where the array has no element:
//!   `Object.assign({ 0: true }, xs)[i]` is a `number | boolean` (I-1736).
//!
//! What stays TypeScript's: a source of an object type or an interface
//! (one that declares a method is the layer's error, row
//! `interface-instance-spread`, O-169), of `unknown`, and of a type
//! parameter whose bound is none of the above; one whose bound is, is read
//! by its bound. A source every value of the target's type is of adds
//! nothing the target has not (`Object.assign(new P(), p)`, an array onto an
//! array), so its type stays too.
//!
//! SUBMILLI INTERVENTION (D-231): this module is Submilli's, a part of the
//! profile hooks' module, with no counterpart in the pin; Go: none.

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

use crate::prelude::*;

/// What a source of one type (no union) adds to the target.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Added {
    /// Nothing: a primitive, `undefined` or `null`.
    Nothing,
    /// What its type says.
    Whole,
    /// Its own properties alone.
    Own,
}

/// Whether the arguments before a source have a member of one of its names.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Held {
    /// None has it.
    No,
    /// A member of a union has it, and another has not; or it is not told.
    Sometimes,
    /// Each value of one of them has it, or may by its optional property.
    Always,
}

impl Checker<'_> {
    /// Rows `object-assign-primitive-source`, `object-assign-nullish-source`
    /// and `object-assign-instance-source` (O-215 to O-217): the type of a
    /// call resolved to `signature`, whose return type is `pin`.
    pub(crate) fn hook_object_assign(&mut self, signature: SignatureId, pin: TypeId) -> TypeId {
        if !self.is_object_assign(signature) || self.signature_has_rest_parameter(signature) {
            return pin;
        }
        let parts = self.assigned_parts(signature);
        let is_pins = (0..)
            .zip(&parts)
            .all(|(position, &part)| part == self.get_type_at_position(signature, position));
        if is_pins {
            return pin;
        }
        let value = self.get_intersection_type(&parts);
        // A call in an optional chain, as `getReturnTypeOfSignature` types
        // it: the signature, or the one it instantiates, is the chain's.
        let chain = SignatureFlags::IS_INNER_CALL_CHAIN | SignatureFlags::IS_OUTER_CALL_CHAIN;
        let mut called = signature;
        while !self.sig(called).flags.intersects(chain) && self.sig(called).target.is_some() {
            called = self.sig(called).target;
        }
        let flags = self.sig(called).flags;
        if flags.intersects(SignatureFlags::IS_INNER_CALL_CHAIN) {
            self.add_optional_type_marker(value)
        } else if flags.intersects(SignatureFlags::IS_OUTER_CALL_CHAIN) {
            self.get_optional_type(value, false)
        } else {
            value
        }
    }

    /// Whether `signature` is one the prelude's `Object.assign` declares, in
    /// `submilli` mode.
    pub fn is_object_assign(&mut self, signature: SignatureId) -> bool {
        if self.compiler_options.submilli_scope().is_none() {
            return false;
        }
        let ast = self.ast;
        let declaration = self.sig(signature).declaration;
        if declaration.is_nil() || declaration.kind(ast) != SyntaxKind::MethodSignature {
            return false;
        }
        let (name, owner) = (declaration.name(ast), declaration.parent(ast));
        name.kind(ast) == SyntaxKind::Identifier
            && name.text(ast) == "assign"
            && owner.kind(ast) == SyntaxKind::InterfaceDeclaration
            && owner.name(ast).text(ast) == "ObjectConstructor"
            && self.is_prelude_declaration(declaration)
    }

    /// The parts of the value of a call of `Object.assign` resolved to
    /// `signature` (one of no rest parameter): the target's type, and what
    /// each source adds to it.
    pub fn assigned_parts(&mut self, signature: SignatureId) -> Vec<TypeId> {
        let target = self.get_type_at_position(signature, 0);
        let mut parts = vec![self.assigned_onto(target)];
        let sources: Vec<TypeId> = (1..self.get_parameter_count(signature))
            .map(|position| self.get_type_at_position(signature, position))
            .collect();
        for (at, &source) in sources.iter().enumerate() {
            let mut beside = vec![target];
            beside.extend(sources.iter().take(at));
            beside.extend(sources.iter().skip(at.saturating_add(1)));
            let added = self.added_by_source(target, (&parts, &beside), source);
            parts.push(added);
        }
        parts
    }

    /// The type of `value`, an argument of a call that is checked, checked
    /// again with the type `context` for its context, as TypeScript's
    /// elaboration of an error checks a value's parts: `{ role: "admin" }`
    /// at a `{ role: "admin" | "guest" }` is no `{ role: string }`. It
    /// replaces no record of the check.
    pub fn type_in_context(&mut self, value: Node, context: TypeId) -> TypeId {
        self.elaborating_quietly(|c| {
            c.check_expression_with_contextual_type(
                value,
                context,
                InferenceContextId::NIL,
                CheckMode::NORMAL,
            )
        })
    }

    /// The type of the value that the rest `rest` of a declaration's pattern
    /// copies, a part of that of `parent`, the declaration of the pattern: as
    /// the check types a rest's value where the rest is generic, whose
    /// `T extends object | undefined` is no `object | undefined`. It
    /// replaces no record of the check.
    pub fn type_of_rest_source(&mut self, rest: Node, parent: Node) -> TypeId {
        let symbol = self.get_symbol_of_declaration(rest);
        let is_generic = symbol.is_some() && {
            let copy = self.get_type_of_symbol(symbol);
            self.is_generic_object_type(copy)
        };
        if !is_generic {
            return self.get_type_for_binding_element_parent(parent, CheckMode::NORMAL);
        }
        self.elaborating_quietly(|c| {
            c.get_type_for_binding_element_parent(parent, CheckMode::REST_BINDING_ELEMENT)
        })
    }

    /// The type of the value an assign onto a `target` gives: `target`, but
    /// for the primitives it may be, each an object that wraps it.
    fn assigned_onto(&mut self, target: TypeId) -> TypeId {
        let wrapper = self.empty_type_literal_type;
        self.map_type(target, &mut |c: &mut Checker, member: TypeId| {
            let bound = c.get_base_constraint_or_type(member);
            let is_primitive = c
                .members_of(bound)
                .into_iter()
                .any(|part| c.ty(part).flags.intersects(TypeFlags::PRIMITIVE) || c.is_brand(part));
            if is_primitive { wrapper } else { member }
        })
    }

    /// The type of what a `source` adds to a value of the type `target`, onto
    /// which the sources before it made a value of each of `held`, `beside` the
    /// types of the call's other arguments. Of one that
    /// may add nothing (`Opts | undefined`), the members are optional where
    /// that one type says it ([`Self::if_added`]), and else `{}` stands beside
    /// the type, as a spread of a union has it.
    fn added_by_source(
        &mut self,
        target: TypeId,
        (held, beside): (&[TypeId], &[TypeId]),
        source: TypeId,
    ) -> TypeId {
        let mut kept = Vec::new();
        let mut may_add_nothing = false;
        let mut is_pins = true;
        for member in self.members_of(source) {
            let bound = self.get_base_constraint_or_type(member);
            let parts = self.members_of(bound);
            let mut added = Vec::with_capacity(parts.len());
            for &part in &parts {
                added.push(self.added(target, part));
            }
            if added.iter().all(|&added| added == Added::Whole) {
                kept.push(member);
                continue;
            }
            is_pins = false;
            for (part, added) in parts.into_iter().zip(added) {
                match added {
                    Added::Nothing => may_add_nothing = true,
                    Added::Whole => kept.push(part),
                    Added::Own => {
                        let own = self.own_properties(part);
                        kept.push(self.indexed_beside(own, beside));
                    }
                }
            }
        }
        if is_pins {
            return source;
        }
        if may_add_nothing {
            let optional = match kept.as_slice() {
                &[only] => self.if_added(target, held, only),
                _ => None,
            };
            match optional {
                Some(optional) => return optional,
                None => kept.push(self.empty_type_literal_type),
            }
        }
        self.get_union_type(&kept)
    }

    /// The type `own` of the own properties of a source, its index signatures
    /// of the types too of the members they name that an argument of a type of
    /// `beside` has: the value keeps those where the source has no element, or
    /// they are written over the source's (I-1736). `own` itself where a
    /// member's type may not be asked for ([`Self::is_told`],
    /// [`Self::type_stated_is_told`]), as it may be
    /// one that is being inferred from the call.
    fn indexed_beside(&mut self, own: TypeId, beside: &[TypeId]) -> TypeId {
        let infos = self.get_index_infos_of_type(own).to_vec();
        if infos.is_empty() {
            return own;
        }
        let mut members = Vec::new();
        for &part in beside {
            let bound = self.get_base_constraint_or_type(part);
            if !self.members_are_told(bound) && !self.properties_are_told(bound) {
                return own;
            }
            for member in self.members_of(bound) {
                if !self.adds_nothing(member) {
                    members.extend(self.get_properties_of_type(member).iter().copied());
                }
            }
        }
        let mut is_wider = false;
        let mut wider = Vec::with_capacity(infos.len());
        for &info in &infos {
            let (key, value, is_readonly) = {
                let info = self.index_info(info);
                (info.key_type, info.value_type, info.is_readonly)
            };
            let mut values = vec![value];
            for &member in &members {
                if !self.is_own_member_named_by(member, key) {
                    continue;
                }
                if !self.is_told(member) && !self.type_stated_is_told(member) {
                    return own;
                }
                let held = self.get_type_of_symbol(member);
                values.push(self.get_type_with_facts(held, TypeFacts::NE_UNDEFINED));
            }
            let held = self.get_union_type(&values);
            is_wider |= held != value;
            wider.push(self.new_index_info(key, held, is_readonly, Node::NIL, &[]));
        }
        if !is_wider {
            return own;
        }
        let members = self.symbols.new_table();
        for property in self.get_properties_of_type(own) {
            let name = self.sym(property).name;
            self.symbols.set(members, &name, property);
        }
        self.new_anonymous_type(SymbolId::NIL, members, &[], &[], &wider)
    }

    /// Whether `member`, a property of an argument, is one of the value's own
    /// that an index signature of keys of the type `key` names.
    fn is_own_member_named_by(&mut self, member: SymbolId, key: TypeId) -> bool {
        let is_named = key == self.string_type && !self.is_known_symbol(member)
            || key == self.number_type
                && is_numeric_literal_name(self.ast.names.text(&self.sym(member).name));
        is_named && self.is_spreadable_property(member) && !self.is_declared_by_prelude(member)
    }

    /// The type of what a source of the type `added`, which may add nothing,
    /// adds to a `target` that is a value of each of `held`: the members none
    /// of them has, each optional. One they have keeps its type, which what
    /// the source writes is of (row `object-assign-member-type`, O-174), and
    /// which stays where nothing is written (`Object.assign({ last: null as
    /// string | null }, o)` of an `o?: { last: string }`). `None` where no one
    /// type says so: of a type parameter, of an array, of a member that only
    /// some values of a union in `held` have, and where the members may not be
    /// asked for ([`Self::members_are_told`]).
    fn if_added(&mut self, target: TypeId, held: &[TypeId], added: TypeId) -> Option<TypeId> {
        if self.is_generic_object_type(added) || !self.members_are_told(added) {
            return None;
        }
        if self.is_more_than_its_properties(added) {
            // (Whole: the target is one already.)
            let is_array = self.is_array_or_tuple_type(added);
            return (!is_array && self.is_instance_of(target, added))
                .then_some(self.empty_type_literal_type);
        }
        let properties = self.get_properties_of_type(added).to_vec();
        let mut free = Vec::with_capacity(properties.len());
        for &property in &properties {
            match self.is_held(held, property) {
                Held::No => free.push(property),
                Held::Always => {}
                Held::Sometimes => return None,
            }
        }
        let is_optional = free
            .iter()
            .all(|&property| self.sym(property).flags.intersects(SymbolFlags::OPTIONAL));
        let infos = self.get_index_infos_of_type(added).to_vec();
        if !is_optional && !infos.is_empty() {
            return self.elements_if_added(free, &infos);
        }
        let added = if free.len() == properties.len() {
            added
        } else {
            // (The properties themselves, whose types are asked for where
            // they are read, as [`Self::own_properties`] has them.)
            let members = self.symbols.new_table();
            for property in free {
                let name = self.sym(property).name;
                self.symbols.set(members, &name, property);
            }
            self.new_anonymous_type(SymbolId::NIL, members, &[], &[], &infos)
        };
        if is_optional {
            return Some(added);
        }
        let partial = self.get_global_type_alias_symbol("Partial", 1, false);
        (partial.is_some() && self.is_declared_by_prelude(partial))
            .then(|| self.get_type_alias_instantiation(partial, &[added], None))
    }

    /// [`Self::if_added`] of a source of the properties `free` and the
    /// index signatures `infos`, where these are an element each and the
    /// elements' (a tuple's own, I-1359): each optional, beside the signatures,
    /// which type an element that may be absent as they are. `None` of any
    /// other, as `Partial` would type a signature's with `undefined`.
    fn elements_if_added(&mut self, free: Vec<SymbolId>, infos: &[IndexInfoId]) -> Option<TypeId> {
        let are_elements = free.iter().all(|&property| {
            is_numeric_literal_name(self.ast.names.text(&self.sym(property).name))
        }) && infos
            .iter()
            .all(|&info| self.index_info(info).key_type == self.number_type);
        let partial = self.get_global_type_alias_symbol("Partial", 1, false);
        if !are_elements || partial.is_nil() || !self.is_declared_by_prelude(partial) {
            return None;
        }
        let members = self.symbols.new_table();
        for property in free {
            let name = self.sym(property).name;
            self.symbols.set(members, &name, property);
        }
        let elements = self.new_anonymous_type(SymbolId::NIL, members, &[], &[], &[]);
        let optional = self.get_type_alias_instantiation(partial, &[elements], None);
        let signatures = self.symbols.new_table();
        let rest = self.new_anonymous_type(SymbolId::NIL, signatures, &[], &[], infos);
        Some(self.get_intersection_type(&[optional, rest]))
    }

    /// Whether a value that is of each type of `held` has a member of the
    /// name of `property`. It is told by the names alone: a type may be one
    /// that is being inferred from the call.
    fn is_held(&mut self, held: &[TypeId], property: SymbolId) -> Held {
        let name = self.sym(property).name;
        let is_optional = self.sym(property).flags.intersects(SymbolFlags::OPTIONAL);
        let mut is_held = Held::No;
        for &part in held {
            let bound = self.get_base_constraint_or_type(part);
            if !self.members_are_told(bound) {
                return Held::Sometimes;
            }
            let (mut some, mut all) = (false, true);
            for member in self.members_of(bound) {
                // (An index signature types a name that may be absent, which
                // an optional property says and it does not.)
                let has = self.has_member(member, &name);
                let has_index = !has && self.has_index_for(member, &name);
                some |= has || has_index;
                all &= has || has_index && !is_optional;
            }
            if some && all {
                return Held::Always;
            }
            if some {
                is_held = Held::Sometimes;
            }
        }
        is_held
    }

    /// Whether the type `held`, no union, has a property `name`. (Of an
    /// intersection, by a part of it: the property of the whole asks for the
    /// type of each.)
    fn has_member(&mut self, held: TypeId, name: &Name) -> bool {
        self.parts_of(held)
            .into_iter()
            .any(|part| self.get_property_of_type(part, name).is_some())
    }

    /// Whether an index signature of the type `held`, no union, takes `name`.
    fn has_index_for(&mut self, held: TypeId, name: &Name) -> bool {
        let text = self.ast.names.text(name);
        self.parts_of(held).into_iter().any(|part| {
            self.get_applicable_index_info_for_name(part, text)
                .is_some()
        })
    }

    /// What a value of the type `source`, no union and no type parameter,
    /// adds to a value of the type `target`. It asks for the type of no
    /// member, which may be one that is being inferred from the call.
    fn added(&mut self, target: TypeId, source: TypeId) -> Added {
        if self.adds_nothing(source) {
            return Added::Nothing;
        }
        if !self.is_more_than_its_properties(source) || self.is_instance_of(target, source) {
            Added::Whole
        } else {
            Added::Own
        }
    }

    /// Whether a source of the type `source`, no union, adds nothing: a
    /// primitive, `undefined` or `null`.
    pub fn adds_nothing(&self, source: TypeId) -> bool {
        self.ty(source)
            .flags
            .intersects(TypeFlags::PRIMITIVE | TypeFlags::NULLABLE | TypeFlags::VOID)
            || self.is_brand(source)
    }

    /// Whether each value of the type `target` is of `source`, a type of
    /// more than its properties, by what made it: the same type, or a class's
    /// or an interface's that extends it. An empty array's elements are the
    /// source's (`Object.assign([], xs)`).
    fn is_instance_of(&mut self, target: TypeId, source: TypeId) -> bool {
        let target = self.get_base_constraint_or_type(target);
        let parts = self.parts_of(target);
        let is_array = self.is_array_or_tuple_type(source);
        let base = self.get_target_type(source);
        parts.into_iter().any(|part| {
            part == source
                || is_array && self.is_empty_array_literal_type(part)
                || !is_array
                    && self.ty(source).flags.intersects(TypeFlags::OBJECT)
                    && self
                        .ty(source)
                        .object_flags
                        .intersects(ObjectFlags::CLASS_OR_INTERFACE | ObjectFlags::REFERENCE)
                    && self.has_base_type(part, base)
        })
    }

    /// Whether a value is of the type `t` by what made it, and not by its
    /// own properties: a class's instance, a value of the prelude's of
    /// methods, an array, a tuple or a function; of an intersection, by a
    /// part of it.
    pub fn is_more_than_its_properties(&mut self, t: TypeId) -> bool {
        if self.ty(t).flags.intersects(TypeFlags::INTERSECTION) {
            let parts = self.ty(t).types_list();
            return parts
                .iter()
                .any(|&part| self.is_more_than_its_properties_part(part));
        }
        self.is_more_than_its_properties_part(t)
    }

    /// [`Self::is_more_than_its_properties`] of a type that is no
    /// intersection.
    fn is_more_than_its_properties_part(&mut self, t: TypeId) -> bool {
        let bound = self.get_base_constraint_or_type(t);
        if !self.ty(bound).flags.intersects(TypeFlags::OBJECT) {
            return false;
        }
        if self.is_array_or_tuple_type(bound) || self.is_class_instance(bound) {
            return true;
        }
        // (Its members may ask for a type that is being inferred from the
        // call: a mapped type of a `typeof`. TypeScript asks for none here.)
        if !self.members_are_told(bound) {
            return false;
        }
        self.is_built_in_value(bound)
            || !self
                .get_signatures_of_type(bound, SignatureKind::CALL)
                .is_empty()
            || !self
                .get_signatures_of_type(bound, SignatureKind::CONSTRUCT)
                .is_empty()
    }

    /// Whether `t` is the type of a class's instances, the prelude's or the
    /// program's.
    pub fn is_class_instance(&self, t: TypeId) -> bool {
        let symbol = self.ty(t).symbol;
        self.ty(t)
            .object_flags
            .intersects(ObjectFlags::CLASS_OR_INTERFACE | ObjectFlags::REFERENCE)
            && symbol.is_some()
            && self.sym(symbol).flags.intersects(SymbolFlags::CLASS)
    }

    /// Whether `t` is a class or an interface of methods that the prelude
    /// declares, whose values the runtime makes (`Map`, `RegExp`, `Error`).
    /// (Not those of [`Self::is_plain_in_prelude`].)
    pub fn is_built_in_value(&mut self, t: TypeId) -> bool {
        let symbol = self.ty(t).symbol;
        if symbol.is_nil()
            || !self
                .ty(t)
                .object_flags
                .intersects(ObjectFlags::CLASS_OR_INTERFACE | ObjectFlags::REFERENCE)
        {
            return false;
        }
        let Some(declaration) = self.sym(symbol).declarations.first().copied() else {
            return false;
        };
        if !self.is_prelude_declaration(declaration) || self.is_plain_in_prelude(t) {
            return false;
        }
        self.is_class_instance(t)
            || self.get_properties_of_type(t).into_iter().any(|property| {
                self.sym(property)
                    .flags
                    .intersects(SymbolFlags::METHOD | SymbolFlags::ACCESSOR)
            })
    }

    /// Whether `t` is a type of the prelude whose methods a copy of its value
    /// has too: `console`, a plain object of its own methods, and `Object`,
    /// whose methods every object has.
    pub fn is_plain_in_prelude(&mut self, t: TypeId) -> bool {
        let symbol = self.ty(t).symbol;
        symbol.is_some()
            && matches!(
                self.ast.names.text(&self.sym(symbol).name),
                "Console" | "Object"
            )
            && self.is_declared_by_prelude(symbol)
    }

    /// The object type of the own enumerable properties of a value of the
    /// type `t` that TypeScript types: a spread's (`getSpreadType`) but for
    /// what the prelude declares, and a tuple's `length` and a class's
    /// `prototype`, which are not enumerable.
    pub fn own_properties(&mut self, t: TypeId) -> TypeId {
        let is_tuple = self.is_tuple_type(t);
        let members = self.symbols.new_table();
        for property in self.get_properties_of_type(t) {
            let modifiers = self.get_declaration_modifier_flags_from_symbol(property);
            let (name, flags) = (self.sym(property).name, self.sym(property).flags);
            let text = self.ast.names.text(&name);
            if modifiers.intersects(ModifierFlags::PRIVATE | ModifierFlags::PROTECTED)
                || !self.is_spreadable_property(property)
                || flags.intersects(SymbolFlags::PROTOTYPE)
                || is_tuple && text.as_bytes() == b"length"
                || self.is_declared_by_prelude(property)
            {
                continue;
            }
            // (The property itself, whose type is asked for where it is read:
            // it may be one that is being inferred from the call.)
            self.symbols.set(members, &name, property);
        }
        let mut infos = Vec::new();
        for info in self.get_index_infos_of_type(t) {
            infos.push(self.get_index_info_with_readonly(info, false));
        }
        self.new_anonymous_type(SymbolId::NIL, members, &[], &[], &infos)
    }

    /// Whether the symbol `property` is declared, and by the prelude alone.
    fn is_declared_by_prelude(&mut self, property: SymbolId) -> bool {
        let declarations = self.sym(property).declarations.to_vec();
        !declarations.is_empty()
            && declarations
                .into_iter()
                .all(|declaration| self.is_prelude_declaration(declaration))
    }
}
