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
//!   elements are its own, by their index.
//!
//! Where a source has an index signature (an array has one of numbers), a
//! read of the value by a key gives the types too of the members of the
//! other arguments that the key may name, which the value keeps where the
//! source has no such key (rows `object-assign-instance-source`, O-217,
//! I-1736, and `object-assign-record-source`, O-596):
//! `Object.assign({ z: "a" }, m)[k]` of a `m: Record<string, "b" | "c">` is a
//! `string`, and `Object.assign({ 0: true }, xs)[i]` of numbers a `number |
//! boolean`. The call's type keeps TypeScript's signature and says it by a
//! part of its own, an object type of no member (`mark_of_keys`), which
//! `hook_read_by_key` asks for where TypeScript reads an index signature.
//! So what is written by a key and what the value is assigned to stay
//! TypeScript's, a repeated `Object.assign` adds nothing, and a generic
//! function's call has it by its instantiation. (Of an array the signature
//! itself is wider, of the members that are known: `index_beside`, D-1411.)
//!
//! What stays TypeScript's: a source of any other object type or an interface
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

/// The members of the type `of` that a copy of its value has.
struct Members {
    of: TypeId,
    properties: Vec<SymbolId>,
    infos: Vec<IndexInfoId>,
}

impl Checker<'_> {
    /// Rows `object-assign-primitive-source`, `object-assign-nullish-source`
    /// and `object-assign-instance-source` (O-215 to O-217): the type of a
    /// call resolved to `signature`, whose return type is `pin`.
    pub(crate) fn hook_object_assign(&mut self, signature: SignatureId, pin: TypeId) -> TypeId {
        if !self.is_object_assign(signature) || self.signature_has_rest_parameter(signature) {
            return pin;
        }
        let mut parts = self.assigned_parts(signature);
        let is_pins = (0..)
            .zip(&parts)
            .all(|(position, &part)| part == self.get_type_at_position(signature, position));
        let mut is_marked = false;
        for position in self.sources_read_by_keys(signature) {
            if let Some(part) = parts.get_mut(position) {
                let marked = self.read_by_keys(*part);
                is_marked |= marked != *part;
                *part = marked;
            }
        }
        if is_pins && !is_marked {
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

    /// [`Self::type_in_context`] with the type arguments of `calls`, parts of
    /// `value`, inferred again too, as if none had been resolved: a call that
    /// is checked again keeps those it resolved first. Each has its own back
    /// after it (as `runWithoutResolvedSignatureCaching` does).
    pub fn type_inferred_again(&mut self, value: Node, calls: &[Node], context: TypeId) -> TypeId {
        let mut resolved = Vec::with_capacity(calls.len());
        for &call in calls {
            let links = self.signature_links.get(call);
            resolved.push(links.resolved_signature);
            links.resolved_signature = SignatureId::NIL;
        }
        let ty = self.type_in_context(value, context);
        for (&call, signature) in calls.iter().zip(resolved) {
            self.signature_links.get(call).resolved_signature = signature;
        }
        ty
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
    /// types of the call's other arguments. Of one that may add nothing (`Opts | undefined`), the members are optional where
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
                        let mut own = self.own_members(part);
                        self.index_beside(&mut own, beside);
                        kept.push(self.type_of_members(&own));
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

    /// Makes the index signatures of `own`, the own properties of a source (an
    /// array), of the types too of the members they name that an argument of a
    /// type of `beside` has: the value keeps those where the source has no
    /// element, or they are written over the source's (I-1736). Nothing where
    /// a member's type may not be asked for ([`Self::is_told`],
    /// [`Self::type_stated_is_told`]), as it may be one that is being inferred
    /// from the call, or is a type parameter's: a read alone is wider then
    /// ([`Self::hook_read_by_key`]).
    fn index_beside(&mut self, own: &mut Members, beside: &[TypeId]) {
        if own.infos.is_empty() {
            return;
        }
        let mut members = Vec::new();
        for &part in beside {
            let bound = self.get_base_constraint_or_type(part);
            if !self.members_are_told(bound) && !self.properties_are_told(bound) {
                return;
            }
            for member in self.members_of(bound) {
                if !self.adds_nothing(member) {
                    members.extend(self.get_properties_of_type(member).iter().copied());
                }
            }
        }
        let mut wider = Vec::with_capacity(own.infos.len());
        for &info in &own.infos {
            let (key, value, is_readonly) = {
                let info = self.index_info(info);
                (info.key_type, info.value_type, info.is_readonly)
            };
            let mut values = vec![value];
            for &member in &members {
                if !self.is_named_by_keys_of_type(member)
                    || !self.is_spreadable_property(member)
                    || !self.is_named_by(member, key)
                {
                    continue;
                }
                if !self.is_told(member) && !self.type_stated_is_told(member) {
                    return;
                }
                let held = self.get_type_of_symbol(member);
                values.push(self.get_type_with_facts(held, TypeFacts::NE_UNDEFINED));
            }
            let held = self.get_union_type(&values);
            wider.push(if held == value {
                info
            } else {
                self.new_index_info(key, held, is_readonly, Node::NIL, &[])
            });
        }
        own.infos = wider;
    }

    /// The positions of the sources of the call of `Object.assign` resolved to
    /// `signature` that have an index signature whose key may name a member of
    /// another argument (rows `object-assign-instance-source`, O-217, I-1736,
    /// and `object-assign-record-source`, O-596). No member's type is asked
    /// for: it may be one that is being inferred from the call.
    fn sources_read_by_keys(&mut self, signature: SignatureId) -> Vec<usize> {
        let arguments: Vec<TypeId> = (0..self.get_parameter_count(signature))
            .map(|position| self.get_type_at_position(signature, position))
            .collect();
        let mut found = Vec::new();
        for (at, &source) in arguments.iter().enumerate().skip(1) {
            if self.has_index(source) {
                found.push(at);
            }
        }
        if !found.is_empty() {
            let mut named = Vec::with_capacity(arguments.len());
            for &argument in &arguments {
                named.push(self.may_have_named(argument));
            }
            found.retain(|&source| {
                named
                    .iter()
                    .enumerate()
                    .any(|(at, &is_named)| is_named && at != source)
            });
        }
        found
    }

    /// Whether a value of the type `t` has an index signature, by a type that
    /// may be asked for it ([`Self::members_are_told`]).
    fn has_index(&mut self, t: TypeId) -> bool {
        let bound = self.get_base_constraint_or_type(t);
        self.members_of(bound).into_iter().any(|member| {
            !self.adds_nothing(member)
                && self.members_are_told(member)
                && !self.get_index_infos_of_type(member).is_empty()
        })
    }

    /// Whether a value of the type `t` may have a member of its own type
    /// that a key names: of a type parameter's value, at some type argument.
    fn may_have_named(&mut self, t: TypeId) -> bool {
        if self.is_generic_object_type(t) {
            return true;
        }
        self.members_of(t).into_iter().any(|member| {
            !self.adds_nothing(member)
                && (!self.members_are_told(member)
                    || self
                        .get_properties_of_type(member)
                        .into_iter()
                        .any(|property| self.is_named_by_keys_of_type(property)))
        })
    }

    /// Whether a key may name `property`: no symbol's, no `#name`, and none
    /// that the prelude declares, as an array's `length`.
    fn is_named_by_keys_of_type(&mut self, property: SymbolId) -> bool {
        !self.is_known_symbol(property)
            && !self.is_private_identifier_symbol(property)
            && !self.is_declared_by_prelude(property)
    }

    /// The type `added` of what a source adds to an `Object.assign`'s value,
    /// each member of it that has an index signature with the part that says
    /// that a read of the value by a key gives a member that the key may name
    /// too ([`Self::hook_read_by_key`]).
    fn read_by_keys(&mut self, added: TypeId) -> TypeId {
        let mark = self.mark_of_keys();
        self.map_type(added, &mut |c: &mut Checker, member: TypeId| {
            if c.has_index(member) {
                c.get_intersection_type(&[member, mark])
            } else {
                member
            }
        })
    }

    /// That part: an interface of no member and no declaration, of which every
    /// object is and which each instantiation of a type keeps. No program can
    /// name it, and an interface's value may have more members than it tells,
    /// so TypeScript finds no index signature in it. Type texts, the typed
    /// facts and the lowering leave it out ([`Self::type_without_mark`]), as
    /// does what is inferred of a value beside another type.
    fn mark_of_keys(&mut self) -> TypeId {
        if let Some(mark) = self.typed_facts.read_by_keys {
            return mark;
        }
        let symbol = self.new_symbol(SymbolFlags::INTERFACE, Name::INTERNAL_TYPE);
        let mark = self.new_object_type(ObjectFlags::INTERFACE, symbol);
        let members = self.symbols.new_table();
        self.set_structured_type_members(mark, members, &[], &[], &[]);
        self.typed_facts.read_by_keys = Some(mark);
        mark
    }

    /// `parts`, those of an intersection, without that of
    /// [`Self::mark_of_keys`].
    pub fn hook_parts_shown(&mut self, mut parts: Vec<TypeId>) -> Vec<TypeId> {
        if let Some(mark) = self.typed_facts.read_by_keys {
            parts.retain(|&part| part != mark);
        }
        parts
    }

    /// The type `t` without the part of [`Self::mark_of_keys`], of each member
    /// of a union: as the typed facts record it and the lowering writes it.
    /// (That part alone is `{}`.)
    pub fn type_without_mark(&mut self, t: TypeId) -> TypeId {
        // (No type is read for it before a call has made one: each read of a
        // loop's analysis has its price, O-130.)
        let Some(mark) = self.typed_facts.read_by_keys else {
            return t;
        };
        if t == mark {
            return self.empty_type_literal_type;
        }
        let flags = self.ty(t).flags;
        let may_be_marked = flags.intersects(TypeFlags::INTERSECTION)
            || flags.intersects(TypeFlags::UNION)
                && self
                    .ty(t)
                    .types()
                    .iter()
                    .any(|&member| self.ty(member).flags.intersects(TypeFlags::INTERSECTION));
        if !may_be_marked || self.values_of_assign(t).is_empty() {
            return t;
        }
        let mut types = self.members_of(t);
        for ty in &mut types {
            if self.ty(*ty).flags.intersects(TypeFlags::INTERSECTION) {
                let parts = self.parts_of(*ty);
                let parts = self.hook_parts_shown(parts);
                *ty = self.get_intersection_type(&parts);
            }
        }
        self.get_union_type(&types)
    }

    /// Row `object-assign-record-source` (O-596), and an array's elements
    /// (O-217, I-1736): the type of a read by a key of the type `key`, no
    /// property's name, of a value of the type `object` (`whole`: before its
    /// type parameters are read by their bounds), whose index signature gives
    /// `value`. Of the value of an `Object.assign`, it is of the types too of
    /// the members that the key may name: the value keeps those where the
    /// source has no such key, or they are written over the source's.
    ///
    /// Only of a read that the source writes, at `access_node`: what is
    /// written by a key stays TypeScript's, as every member that it may name
    /// is not of the wider type, and so does a type `T[K]`, which a call of a
    /// setter instantiates.
    pub(crate) fn hook_read_by_key(
        &mut self,
        (whole, object): (TypeId, TypeId),
        key: TypeId,
        value: TypeId,
        (access, access_node): (AccessFlags, Node),
    ) -> TypeId {
        if self.typed_facts.read_by_keys.is_none()
            || access.intersects(AccessFlags::WRITING)
            || access_node.is_nil()
            || access_node.kind(self.ast) == SyntaxKind::IndexedAccessType
        {
            return value;
        }
        let mut values = vec![value];
        for held in self.values_of_assign(object) {
            values.extend(self.members_a_key_names(held, key));
            let flags = self.ty(key).flags;
            for info in self.get_index_infos_of_type(held) {
                let (named, member) = {
                    let info = self.index_info(info);
                    (info.key_type, info.value_type)
                };
                if flags.intersects(TypeFlags::STRING)
                    || flags.intersects(TypeFlags::NUMBER) && named == self.string_type
                {
                    values.push(member);
                }
            }
        }
        for held in self.values_of_assign(whole) {
            for part in self.parts_of(held) {
                // (`this` is read by its class's members, above: what a class
                // below declares more is not told.)
                if self.is_generic_object_type(part) && !self.is_this_type_parameter(part) {
                    values.push(self.values_named_by(part, key));
                }
            }
        }
        if values.len() == 1 {
            return value;
        }
        self.get_union_type(&values)
    }

    /// The type of each member of the intersection `held` that a key of the
    /// type `key` may name, as TypeScript has it of the parts that declare it.
    /// (Not of one whose type may not be asked for here, as the read may be
    /// what it is inferred from ([`Self::is_told`]): TypeScript, which does
    /// not ask, finds no cycle. Nor of a function with no return type written:
    /// it may return what is read here, whose type would then name itself.)
    fn members_a_key_names(&mut self, held: TypeId, key: TypeId) -> Vec<TypeId> {
        let mut found: FxIndexMap<Name, Vec<TypeId>> = FxIndexMap::default();
        for part in self.parts_of(held) {
            if !self.members_are_told(part) && !self.properties_are_told(part) {
                continue;
            }
            for property in self.get_properties_of_type(part) {
                if self.is_named_by_keys_of_type(property)
                    && self.is_named_by(property, key)
                    && (self.is_told(property) || self.type_stated_is_told(property))
                {
                    let member = self.get_type_of_symbol(property);
                    if !self.returns_what_is_inferred(member) {
                        let name = self.sym(property).name;
                        found.entry(name).or_default().push(member);
                    }
                }
            }
        }
        let mut values = Vec::with_capacity(found.len());
        for (_, types) in found {
            let member = self.get_intersection_type(&types);
            values.push(self.get_type_with_facts(member, TypeFacts::NE_UNDEFINED));
        }
        values
    }

    /// Whether a value of the type `t` may be a function whose declaration
    /// writes no return type.
    fn returns_what_is_inferred(&mut self, t: TypeId) -> bool {
        self.members_of(t).into_iter().any(|member| {
            let signatures = self.get_signatures_of_type(member, SignatureKind::CALL);
            signatures.iter().any(|&signature| {
                let declaration = self.sig(signature).declaration;
                declaration.is_some() && declaration.type_(self.ast).is_nil()
            })
        })
    }

    /// The members of the type `t` that are values of an `Object.assign`,
    /// read by keys ([`Self::mark_of_keys`]).
    fn values_of_assign(&mut self, t: TypeId) -> Vec<TypeId> {
        let mut found = self.members_of(t);
        found.retain(|&member| self.ty(member).flags.intersects(TypeFlags::INTERSECTION));
        if !found.is_empty() {
            let mark = self.typed_facts.read_by_keys;
            found
                .retain(|&member| mark.is_some_and(|mark| self.ty(member).types().contains(&mark)));
        }
        found
    }

    /// Whether a key of the type `key`, a `string`, a `number` or a template's,
    /// may be the name of `property`.
    fn is_named_by(&mut self, property: SymbolId, key: TypeId) -> bool {
        let flags = self.ty(key).flags;
        if flags.intersects(TypeFlags::STRING) {
            return true;
        }
        if flags.intersects(TypeFlags::NUMBER) {
            return is_numeric_literal_name(self.ast.names.text(&self.sym(property).name));
        }
        let name = self.get_string_literal_type(&self.ast.names.text(&self.sym(property).name));
        self.is_type_assignable_to(name, key)
    }

    /// The object type of `members`. One in which a type parameter may stand
    /// is written with the prelude's `Pick` and `Record`, which an
    /// instantiation goes into: it leaves an object type that no declaration
    /// makes as it is.
    fn type_of_members(&mut self, members: &Members) -> TypeId {
        let values: Vec<TypeId> = members
            .infos
            .iter()
            .map(|&info| self.index_info(info).value_type)
            .collect();
        let is_generic = self.could_contain_type_variables(members.of)
            || values
                .into_iter()
                .any(|value| self.could_contain_type_variables(value));
        if is_generic && let Some(written) = self.members_by_aliases(members) {
            return written;
        }
        let table = self.symbols.new_table();
        for &property in &members.properties {
            // (The property itself, whose type is asked for where it is read:
            // it may be one that is being inferred from the call.)
            let name = self.sym(property).name;
            self.symbols.set(table, &name, property);
        }
        self.new_anonymous_type(SymbolId::NIL, table, &[], &[], &members.infos)
    }

    /// `members` as `Pick<S, "a" | "b"> & Record<string, V>`.
    fn members_by_aliases(&mut self, members: &Members) -> Option<TypeId> {
        let mut parts = Vec::with_capacity(members.infos.len().saturating_add(1));
        if !members.properties.is_empty() || members.infos.is_empty() {
            let mut names = Vec::with_capacity(members.properties.len());
            for &property in &members.properties {
                names.push(self.get_literal_type_from_property(
                    property,
                    TypeFlags::STRING_OR_NUMBER_LITERAL_OR_UNIQUE,
                    false,
                ));
            }
            let names = self.get_union_type(&names);
            let pick = self.prelude_alias("Pick", 2)?;
            parts.push(self.get_type_alias_instantiation(pick, &[members.of, names], None));
        }
        for &info in &members.infos {
            let (key, value, is_readonly) = {
                let info = self.index_info(info);
                (info.key_type, info.value_type, info.is_readonly)
            };
            let record = self.prelude_alias("Record", 2)?;
            let mut signature = self.get_type_alias_instantiation(record, &[key, value], None);
            if is_readonly {
                let readonly = self.prelude_alias("Readonly", 1)?;
                signature = self.get_type_alias_instantiation(readonly, &[signature], None);
            }
            parts.push(signature);
        }
        Some(self.get_intersection_type(&parts))
    }

    /// The type alias `name` of `arity` type parameters, where it is the
    /// prelude's.
    fn prelude_alias(&mut self, name: &str, arity: i32) -> Option<SymbolId> {
        let alias = self.get_global_type_alias_symbol(name, arity, false);
        (alias.is_some() && self.is_declared_by_prelude(alias)).then_some(alias)
    }

    /// The type of the members of the generic type `part` that an index
    /// signature of keys of the type `key` names: `T[keyof T & string]`.
    fn values_named_by(&mut self, part: TypeId, key: TypeId) -> TypeId {
        let names = if key == self.number_type {
            let numeric = [self.number_type, self.numeric_string_type];
            self.get_union_type(&numeric)
        } else {
            key
        };
        let keys = self.get_index_type(part);
        let named = self.get_intersection_type(&[keys, names]);
        self.get_indexed_access_type(part, named)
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
        let partial = self.prelude_alias("Partial", 1)?;
        Some(self.get_type_alias_instantiation(partial, &[added], None))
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
        if !are_elements {
            return None;
        }
        let partial = self.prelude_alias("Partial", 1)?;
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

    /// The type that TypeScript made the object type `t` from, where it
    /// inferred it for the `T` of a mapped type (`P` for `Readonly<T>`).
    pub fn reverse_mapped_source(&self, t: TypeId) -> Option<TypeId> {
        match &self.ty(t).data {
            TypeData::ReverseMapped(made) => Some(made.source),
            _ => None,
        }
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
        let own = self.own_members(t);
        self.type_of_members(&own)
    }

    /// The members of [`Self::own_properties`].
    fn own_members(&mut self, t: TypeId) -> Members {
        let is_tuple = self.is_tuple_type(t);
        let mut properties = Vec::new();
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
            properties.push(property);
        }
        let mut infos = Vec::new();
        for info in self.get_index_infos_of_type(t) {
            infos.push(self.get_index_info_with_readonly(info, false));
        }
        Members {
            of: t,
            properties,
            infos,
        }
    }

    /// Whether the symbol `property` is declared, and by the prelude alone.
    pub fn is_declared_by_prelude(&mut self, property: SymbolId) -> bool {
        let declarations = self.sym(property).declarations.to_vec();
        !declarations.is_empty()
            && declarations
                .into_iter()
                .all(|declaration| self.is_prelude_declaration(declaration))
    }
}
