//! Reads and writes of fields and elements (INT-019, D-242).
//!
//! - A property of a value of an object type (the script's object types,
//!   written in place or named by an alias, and an index signature's key
//!   read as a name, `r.k`) is a `FieldAccess`, written by an
//!   `AssignField`. (A member of an interface is `members`'.)
//! - An element (`xs[i]`) is an `IndexAccess` of an array, a tuple, a
//!   string, a regex match array or a value of an object type (by its
//!   key's property name: an index signature's key, or a property a key
//!   that is no literal names), written by an
//!   `AssignIndex` whose element type is the checker's type of the target
//!   (TypeScript's write type of the element). An element whose key is a
//!   literal that names a property of an object type (`o["k"]`) is that
//!   property's `FieldAccess` or `AssignField`.
//!
//! A read has the type the checker recorded; a read the flow walk
//! narrowed (its record's type is not the member's or element's it asked
//! the walk with, D-243) is the `Narrowed` around the plain read
//! (`narrowing`, INT-030). A field of a type a primitive is a value of,
//! and a member of a union or of an intersection, is decided by the value
//! (`dispatch`). A compound assignment, an update or an assignment used
//! as a value of a field or an element is INT-034's (D-273); an element
//! read in an optional chain is a step of the chain (`chains`, INT-062).

use submilli_front_end::typed_ast::{Intrinsic, TypedExprKind, TypedStmtKind};
use submilli_front_end::{ExprId, Ident, MangledName, MemberKey, Type, ValueKind, mangle};

use super::declared::{InterfaceMember, MemberKind};
use super::dispatch::FieldRead;
use super::keyed::{is_number_key, is_string_key};
use super::members::{NotOneInterface, PropertyRead, holds_methods_by_name};
use super::script::{Lowerer, Step};
use crate::element_keys::{array_index, is_literal_key};
use crate::prelude::{Node, SymbolId, SyntaxKind, is_entity_name_expression};

/// The lowered receiver of an element access
/// ([`Lowerer::lower_element_receiver`]).
struct ElementReceiver {
    id: ExprId,
    ty: Type,
    /// How many levels below the current one its lowering entered.
    reached: u32,
    /// Whether it is held with its key already.
    held: bool,
}

/// What an element access reads or writes ([`Lowerer::element_target`]).
enum Target {
    /// A property of the receiver's own type, by a literal key.
    Field(Ident),
    /// An element, at this index or key.
    Element(ExprId),
}

/// How an assignment to a field or an element writes
/// ([`Lowerer::lower_written_member`]).
pub(super) enum WriteRoute<'l> {
    /// One store, of any value.
    Store(Written),
    /// The store a key whose values may name a member as well as an
    /// element chooses by its name (`x[k] = v`, `k: "length" | 0`, I-181):
    /// `keyed`'s, of a value held (`member_writes`).
    ByKeyName(super::keyed::KeyNames),
    /// The store a key of several names of a class's element chooses by
    /// its name (`c[k] = v`, `k: "x" | "y"`): `class_keys`', of a value
    /// held (`member_writes`).
    ByClassKey(super::class_keys::ClassKeyNames<'l>),
    /// The store the class of the receiver's value chooses (`u.x = v` of
    /// an `A | B` that declare `x` apart): `class_writes`', of a value
    /// held (`member_writes`).
    ByClass(super::class_writes::ClassWrite<'l>),
    /// The store the kind of the receiver's value chooses (`x[0] = 1` of a
    /// `number[] | Uint8Array`, which `typeof` does not tell apart, I-168):
    /// `keyed`'s groups, each written by index on the receiver viewed as
    /// its values, of a value held (`member_writes`).
    ByElement(Vec<super::dispatch::Group<'l>>),
}

/// What an assignment to a field or an element writes.
pub(super) enum Written {
    Field {
        receiver: ExprId,
        name: Ident,
        /// The class that declares the private name `name` (`o.#x`,
        /// `private_names`); `None` for a member named by a string.
        private_name: Option<MangledName>,
    },
    Index {
        receiver: ExprId,
        index: ExprId,
        elem_ty: Type,
    },
    /// A static of a class that is no global named by its name (`classes`'
    /// `static_written`, written by `member_writes` alone, which holds the
    /// key and the value): a static field by a key that is no literal
    /// (`C[k]`), its global; a static accessor's property, its setter's
    /// call (at the access, `classes`' `write_static`).
    Static(super::classes::StaticWritten),
    /// A base's accessor's property written through `super`: its owner's
    /// setter called with the instance (`inheritance`'s `super_accessor`,
    /// CD-021's `SuperSet`).
    SuperSetter { owner: MangledName, name: Ident },
}

impl Written {
    /// The statement that writes `value` there, where it is one store
    /// (`None` for a static, which `member_writes` writes).
    pub(super) fn statement(self, value: ExprId) -> Option<TypedStmtKind> {
        Some(match self {
            Written::Field {
                receiver,
                name,
                private_name,
            } => TypedStmtKind::AssignField {
                private_name,
                receiver,
                name,
                value,
            },
            Written::Index {
                receiver,
                index,
                elem_ty,
            } => TypedStmtKind::AssignIndex {
                receiver,
                index,
                value,
                elem_ty,
            },
            Written::SuperSetter { owner, name } => TypedStmtKind::SuperSet { owner, name, value },
            Written::Static(_) => return None,
        })
    }
}

impl<'l> Lowerer<'l, '_> {
    /// The read `node` (`a.b`) of a property of a value of an object type,
    /// one the receiver declares or one its index signature reads by name,
    /// or of a key that an interface's index signature reads by name; where
    /// the flow walk narrowed it, the `Narrowed` around it (`narrowing`).
    pub(super) fn lower_field_read(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        self.lower_narrowable_access(node, |lowerer, ty| lowerer.field_read(node, ty))
    }

    /// The plain read `node` of a field, of the type `ty` (`None`: the
    /// checker's type of the read).
    fn field_read(&mut self, node: Node, ty: Option<Type>) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        // A field of a type that a primitive is a value of is decided by
        // the value (`dispatch`, D-234).
        let name = self.ident(node.name(ast))?;
        match self.field_read_groups(node.expression(ast), &name.name) {
            FieldRead::ByValue(groups) => {
                return self.read_by_groups(node, node.expression(ast), name, groups, ty);
            }
            FieldRead::Unread => return Err(self.refuse_unread_field(node)),
            FieldRead::Plain => {}
        }
        let (receiver, receiver_ty) = self.lower_receiver(node.expression(ast))?;
        // (A receiver whose place holds its error's placeholder.)
        if receiver_ty == Type::Error {
            return Err(super::script::Stop::Covered);
        }
        if !self.reads_by_name(&receiver_ty) {
            return Err(self.refuse_unnamed_field(node, &receiver_ty));
        }
        self.note_interface_field(&receiver_ty, &name);
        // An intersection's field that its script interface part declares
        // is the validator's by name (`fields`), as the interface's own.
        if matches!(unlabeled(&receiver_ty), Type::Intersection(_)) {
            self.externals.fields.insert(name.name.clone());
        }
        let ty = self.access_type(node, ty)?;
        Ok((
            TypedExprKind::FieldAccess {
                private_name: None,
                receiver,
                name,
            },
            ty,
        ))
    }

    /// The type of the read `node`: `ty`, or the checker's.
    pub(super) fn access_type(&mut self, node: Node, ty: Option<Type>) -> Step<Type> {
        match ty {
            Some(ty) => Ok(ty),
            None => self.recorded_type(node),
        }
    }

    /// The type of the element the target `node` of an assignment writes:
    /// the checker's type of the target, which for the target of `=` is
    /// TypeScript's write type of the element; for a compound
    /// assignment's or an update's, which the write reads first and the
    /// flow walk narrows, the type before the walk, which the record keeps
    /// (D-277).
    ///
    /// Where the walk narrowed the property a key names inside the indexed
    /// access (`narrowed_inside`), whose `declared` is then narrowed already
    /// (TypeScript's `getPropertyTypeForIndexType` of a target that is no
    /// `=`'s), the type before the walk is the property's write type, or,
    /// for a key of a union of literals, the receiver's indexed access by
    /// the key for writing (`AccessFlags.WRITING`), as `access_narrowing`
    /// takes the read's.
    pub(super) fn written_type(&mut self, node: Node) -> Step<Type> {
        let Some(facts) = self.expression_facts(node) else {
            return Err(self.refuse_kind(node));
        };
        if !facts.narrowed_inside {
            return self.lower_type_at(facts.declared.unwrap_or(facts.ty), node);
        }
        if let Some(member) = facts.symbol {
            let written = self.checker.get_write_type_of_symbol(member);
            return self.lower_type_at(written, node);
        }
        let ast = self.ast;
        let recorded = |lowerer: &Self, of: Node| {
            lowerer
                .expression_facts(super::expressions::skip_parentheses(ast, of))
                .map(|facts| facts.ty)
        };
        let (Some(object), Some(key)) = (
            recorded(self, node.expression(ast)),
            recorded(self, node.argument_expression(ast)),
        ) else {
            return Err(self.refuse_kind(node));
        };
        self.indexed_type_by(node, object, key, crate::prelude::AccessFlags::WRITING)
    }

    /// Whether a member that no interface declares, read from `receiver`,
    /// is the `length` a tuple type declares (TypeScript's tuple declares it with the
    /// literal type of its arity, over its base `Array`'s): the one member
    /// of a tuple no interface declares that a property access names (its
    /// elements' are numeric names, which only an element access writes).
    pub(super) fn is_tuple_length(&mut self, receiver: Node) -> bool {
        let Some(receiver_ty) = self.expression_facts(receiver).map(|facts| facts.ty) else {
            return false;
        };
        self.checker.is_tuple_type_exported(receiver_ty)
    }

    /// The read `node` (`t.length`) of a tuple's `length`: `Array`'s
    /// property of the value (a tuple is an array at run time), of the
    /// checker's type of the read (the tuple's arity, a literal).
    pub(super) fn lower_tuple_length(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        let array = self.checker.global_array_type;
        let length = self.checker.get_property_of_type_exported(array, "length");
        // A defence: the global scope's `Array` has its `length`.
        if length.is_nil() {
            return Err(self.refuse_kind(node));
        }
        let Some(InterfaceMember {
            owner,
            kind: MemberKind::Property(_),
        }) = self.interface_member(length)
        else {
            return Err(self.refuse_kind(node));
        };
        self.lower_narrowable_access(node, |lowerer, ty| {
            let ty = lowerer.access_type(node, ty)?;
            lowerer.interface_property_read(node, owner, ty)
        })
    }

    /// The element access `node` (`a[i]`); where the flow walk narrowed
    /// it, the `Narrowed` around it (`narrowing`).
    pub(super) fn lower_element_access(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        // An element of `import.meta` (CD-019): `import.meta` itself.
        if let Some(meta) = self.import_meta_receiver(node.expression(self.ast)) {
            return Err(self.refuse_import_meta(meta));
        }
        self.refuse_circular_receiver(node.expression(self.ast))?;
        // An element of a utility type over a type parameter no view
        // reaches (I-497, I-498, I-500), named before the element's routes ask of it.
        if let Some(stop) = self.refuse_unviewed_utility(node, node.expression(self.ast)) {
            return Err(stop);
        }
        // An element of a value TypeScript has none of (`xs ?? xs[0]` of an
        // array, I-920), which it types `never`: the receiver and the key run,
        // and a value found there after all has no element to read.
        let receiver = node.expression(self.ast);
        if self.is_never(receiver) {
            let key = node.argument_expression(self.ast);
            return self.after_receiver_effects(node, &[receiver, key], |lowerer| {
                lowerer.unreached_read(node)
            });
        }
        // A member of a `this` narrowed to no subclass that its class does
        // not declare, by a literal key (`this["z"]`, `this[0]`), as by name
        // (`narrowed_this`, INT-065), before the routes of a type
        // parameter's elements take `this` (INT-075's review, round 1); by
        // a key of one literal type that is no literal too (`this[K]`,
        // `this[key("z")]`, I-434), run after `this` is held.
        if super::narrowed_this::is_this_through_commas(self.ast, node.expression(self.ast))
            && let Some((name, key)) = self.member_key(node)?
        {
            let left = node.expression(self.ast);
            if let Some(groups) = self.narrowed_this_groups(
                node,
                left,
                &name.name,
                super::narrowed_this::ThisUse::Read,
            )? {
                return self.holding_key(left, key, |lowerer| {
                    lowerer.read_narrowed_this(node, left, name, groups)
                });
            }
        }
        // An element of a class or of its instance by a key of several
        // names is a held form (`class_keys`), whose read the flow walk
        // narrowed is held and narrowed in turn (`narrow_held`).
        let property = self.expression_facts(node).and_then(|facts| facts.symbol);
        // A nested namespace read by a key (`Temporal["Now"]`): its object
        // read as a value (CD-018, rejected for now, D-411), refused where
        // its member is written at that member (`members`).
        if let Some(symbol) = property
            && self.is_namespace_object(symbol)
        {
            return Err(self.refuse_namespace_object(node));
        }
        if property.is_none()
            && let Some(names) = self.class_key_names(node)?
        {
            return match self.access_narrowing(node)? {
                Some((declared, narrowed)) => {
                    let path = self.held_reference_path(node);
                    self.narrow_held(node, declared, narrowed, path, |lowerer, ty| {
                        lowerer.lower_class_key_read(node, &names, ty)
                    })
                }
                None => self.lower_class_key_read(node, &names, None),
            };
        }
        // A member of a name of the global scope by a key of several names
        // (`Number[k]` of a `k: "isInteger" | "isFinite"`, I-270) is a held
        // form too (`key_names`).
        // (The checker may resolve a symbol of such a key through its error
        // recovery: the key's names decide.)
        if let Some(read) = self.lower_named_key_access(node)? {
            return Ok(read);
        }
        // So is an element by a key whose names may name members of a value
        // read by index or through its interfaces (`keyed`), whose chain no
        // `Narrowed` holds as its source (INT-080's review, round 1).
        let left = node.expression(self.ast);
        if property.is_none()
            && (!self.is_generic_element_receiver(left) || self.is_union_with_type_parameter(left))
            && let Some(names) = self.member_key_names(node)?
        {
            return match self.access_narrowing(node)? {
                Some((declared, narrowed)) => {
                    let path = self.held_reference_path(node);
                    self.narrow_held(node, declared, narrowed, path, |lowerer, ty| {
                        lowerer.lower_member_or_element(node, names, ty)
                    })
                }
                None => self.lower_member_or_element(node, names, None),
            };
        }
        self.lower_narrowable_access(node, |lowerer, ty| lowerer.element_read(node, ty))
    }

    /// The plain read `node` of an element, of the type `ty` (`None`: the
    /// checker's type of the read).
    fn element_read(&mut self, node: Node, ty: Option<Type>) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        // A class's method by a key of a type parameter (`generic_classes`).
        self.refuse_generic_key_method(node, false)?;
        // A member of an enum named by a literal key (`E["a-b"]`), which
        // has no effect.
        let member = self
            .expression_facts(node)
            .and_then(|facts| facts.symbol)
            .filter(|member| {
                self.names_property(node.argument_expression(ast))
                    && self
                        .checker
                        .sym(*member)
                        .flags
                        .intersects(crate::prelude::SymbolFlags::ENUM_MEMBER)
            });
        if let Some(member) = member {
            let key = node.argument_expression(ast);
            let name =
                crate::sources::literal_text(self.ast.names.text(&self.checker.sym(member).name));
            let variant = Ident {
                name,
                span: self.span(key)?,
            };
            return self.lower_enum_member(node, member, variant);
        }
        let property = self.expression_facts(node).and_then(|facts| facts.symbol);
        // An element of a class's instance or of a class by a key of no
        // one literal: of several names, the member the key's name names
        // (`class_keys`); of any other key (a `string`'s, the pin's TS7053,
        // which covers the refusal since PRF-002, row
        // `suppression-directives`, O-10, D-427), refused.
        if property.is_none() || self.member_key(node)?.is_none() {
            if let Some(names) = self.class_key_names(node)? {
                return self.lower_class_key_read(node, &names, ty);
            }
            if self.is_generic_class_key(node) {
                return self.lower_generic_class_element(node, ty);
            }
            self.refuse_class_element(node)?;
        }
        // An element at an array index of a generic intersection's value
        // whose bound reads no element by index (`x[0]` of a `T & { f?:
        // number }`, `T extends [number, string]`: its tuple part is no
        // part of the value's own type), by the key's name, as any element
        // of a type parameter's value (`keyed`; INT-033's review, round 1).
        if self.is_generic_intersection_receiver(node.expression(ast))
            && self.names_no_member(node, property)?
            && self.is_generic_element_receiver(node.expression(ast))
        {
            return self.lower_generic_element(node, ty);
        }
        // A property named by a literal key that is not the receiver's own
        // for every value (`s["length"]`, a member of a union, a field of
        // a type a primitive is a value of) is read as its property access
        // is (`dispatch`); the key has no effect.
        if let Some(property) = property
            && let Some((name, key)) = self.member_key(node)?
        {
            let left = node.expression(ast);
            // (A member of a narrowed `this` by a literal key is read before,
            // `lower_element_access`.)
            // A member of a class named by a key of one literal (`c["x"]`),
            // read as its property access is (`classes`); the key runs
            // after the receiver where it is no literal.
            if let Some(member) = self.class_member_at(node, left, property)? {
                // A static by a key that is no literal (`C[k]` of a `k:
                // "s"`): its class is named, with no value, so the key
                // runs, then the static is read.
                if let Some(key) = key
                    && member.is_static()
                {
                    return self.after_receiver_effects(node, &[key], |lowerer| {
                        lowerer.lower_class_member_read_named(node, left, name, member, ty)
                    });
                }
                return self.holding_key(left, key, |lowerer| {
                    lowerer.lower_class_member_read_named(node, left, name, member, ty)
                });
            }
            // A static that a class inherits from a built-in's constructor
            // (`Day["from"]`, `host_statics`).
            if let Some(InterfaceMember {
                owner,
                kind: MemberKind::Method(MemberKey::Named(_), _),
            }) = self.inherited_host_static(left, property)
            {
                return self.lower_method_read(node, left, owner, name, key);
            }
            // A namespace's member or an intrinsic named by a literal key
            // (`Math["abs"]`, `Math["PI"]`, `JSON["parse"]`), read as its
            // property access is: a function or an intrinsic as a value
            // (`function_values`, INT-052), a value as itself.
            // (Named inside parentheses or after commas too, after the
            // commas' operands: `(g(), Math)["abs"]`, INT-054.)
            // A key of one literal type that is no literal (`Math[k]` of a
            // `const k = "abs"`, I-270) runs after the receiver's effects,
            // as JavaScript evaluates it before it reads the member.
            if let Some(named) = self.named_receiver(left) {
                let names_built_in = named.name.is_some();
                let mut effects = named.effects;
                effects.extend(key);
                // (Of the type `ty` where the access is narrowed: the
                // read is held and narrowed around this one, I-269.)
                if let Some(value) = self.declared_value(property) {
                    return self.after_receiver_effects(node, &effects, |lowerer| {
                        match &value.kind {
                            ValueKind::Function { .. } => {
                                lowerer.lower_function_value_at(node, name, value, ty)
                            }
                            ValueKind::Let { ty: declared, .. }
                            | ValueKind::Const { ty: declared, .. } => {
                                lowerer.lower_value_read(node, name, property, value, declared)
                            }
                        }
                    });
                }
                if let Some(intrinsic) = self.intrinsic(property) {
                    return self.after_receiver_effects(node, &effects, |lowerer| {
                        lowerer.intrinsic_value_at(node, name, intrinsic, ty)
                    });
                }
                // A constant of an interface of static dispatch
                // (`Number["EPSILON"]`, `(g(), Number)[k]` of a `const k =
                // "EPSILON"`, I-407), off the built-in's name, as its
                // property access reads it (`members`).
                if names_built_in
                    && let Ok(Some(InterfaceMember {
                        owner,
                        kind: MemberKind::Property(_),
                    })) = self.member_of_one_interface(left, property)
                    && PropertyRead::of(owner) == Some(PropertyRead::Constant)
                {
                    return self.after_receiver_effects(node, &effects, |lowerer| {
                        let ty = lowerer.access_type(node, ty)?;
                        lowerer.named_constant_read(node, owner, name, ty)
                    });
                }
            }
            match self.field_read_groups(left, &name.name) {
                FieldRead::ByValue(groups) => {
                    return self.holding_key(left, key, |lowerer| {
                        lowerer.read_by_groups(node, left, name, groups, ty)
                    });
                }
                // An element of a union's values by its index (`w[0]` of a
                // `string | { 0: string }`), decided by the value.
                FieldRead::Unread if array_index(&name.name).is_some() => {
                    return self.lower_element_by_value(node, ty);
                }
                FieldRead::Unread => return Err(self.refuse_unread_field(node)),
                FieldRead::Plain => {}
            }
            // A member that is not one interface's own for every value of
            // a union is decided by the value, as its property access is
            // (`lower_read_by_value`), or refused by the same name; an
            // element (`t[0]` of a union of tuples) as an element.
            if let Some(why) = self.member_not_of_one_interface(left, property) {
                let Some(groups) = self.member_groups_read(left, &name.name) else {
                    // An element (`t[0]` of a union of tuples).
                    if array_index(&name.name).is_some() {
                        return self.lower_element_by_value(node, ty);
                    }
                    return Err(self.refuse_member_not_of_one_interface(node, why));
                };
                return self.holding_key(left, key, |lowerer| {
                    lowerer.read_by_groups(node, left, name, groups, ty)
                });
            }
            // A method named by a literal key (`console["log"]`,
            // `s["charAt"]`), read as a value as its property access is
            // (`function_values`, INT-052); by a key of one literal type
            // that is no literal (`console[l]`, `Number[n]`, I-270), the
            // key run after the receiver.
            if let Ok(Some(InterfaceMember {
                owner,
                kind: MemberKind::Method(MemberKey::Named(_), _),
            })) = self.member_of_one_interface(left, property)
            {
                // Of the script's interface, a caller's or `Console`: the
                // function its object holds, by name (no primitive is a
                // value of the receiver: its read is plain, above).
                if holds_methods_by_name(owner) {
                    return self.holding_key(left, key, |lowerer| {
                        let ty = lowerer.access_type(node, ty)?;
                        let (receiver, _) = lowerer.lower_receiver(left)?;
                        lowerer.externals.fields.insert(name.name.clone());
                        Ok((
                            TypedExprKind::FieldAccess {
                                private_name: None,
                                receiver,
                                name,
                            },
                            ty,
                        ))
                    });
                }
                return self.lower_method_read(node, left, owner, name, key);
            }
        }
        // A literal key a union's values read through an index signature
        // (no property declares it: `x["v"]` of a `Record<string, number>
        // | { [k: string]: string }`) is read as its property access is.
        if property.is_none()
            && let Some(name) = self.literal_key_text(node)?
            && let FieldRead::ByValue(groups) =
                self.field_read_groups(node.expression(ast), &name.name)
        {
            return self.read_by_groups(node, node.expression(ast), name, groups, ty);
        }
        // An element of a type parameter's value that no property names
        // (`o[k]`, `K extends keyof O`), by the key's name (`keyed`).
        if property.is_none() && self.is_generic_element_receiver(node.expression(ast)) {
            return self.lower_generic_element(node, ty);
        }
        // An element by a key whose values may name a member as well as an
        // element of a value read by index (`xs[k]`, `k: "length" | 0`), or
        // name members alone of a built-in's value (`m[k]` of a `Map`, `k:
        // "get" | "has"`, I-270): the key's name tested (`keyed`, I-167).
        if let Some(names) = self.member_key_names(node)? {
            return self.lower_member_or_element(node, names, ty);
        }
        // Any other element of a union's values, by the way each reads it
        // (`keyed`); an element of an intersection that no property
        // names, its indexed part's.
        if self.reads_viewed_union_elements(node) {
            return self.lower_element_by_value(node, ty);
        }
        if self.names_no_member(node, property)?
            && let Some(part) = self.indexed_part(node.expression(ast))
        {
            return self.lower_part_element(node, part, ty);
        }
        let left = node.expression(ast);
        let ElementReceiver {
            id: receiver,
            ty: receiver_ty,
            reached,
            held,
        } = self.lower_element_receiver(node, left)?;
        let ty = self.access_type(node, ty)?;
        let target = self.element_target(node, &receiver_ty)?;
        self.refuse_held_twice(node, held, target.is_some())?;
        match target {
            Some(Target::Field(name)) => Ok((
                TypedExprKind::FieldAccess {
                    private_name: None,
                    receiver,
                    name,
                },
                ty,
            )),
            Some(Target::Element(index)) => {
                Ok((TypedExprKind::IndexAccess { receiver, index }, ty))
            }
            // A property a key names of a value that holds it by name (an
            // intersection's object part, `x["extra"]` of a `string[] & {
            // extra: number }`), as its property access; a key that is a
            // name runs after the receiver, held while it does.
            None if self.reads_by_name(&receiver_ty) => {
                let members = self.known_members(left, &receiver_ty);
                let Some((name, key)) = self
                    .member_key(node)?
                    .filter(|(name, _)| self.holds_field(&members, &name.name))
                else {
                    return Err(self.refuse_element_of(node, &receiver_ty));
                };
                let receiver = match key {
                    Some(key) if !held => {
                        self.hold_for_key(left, receiver, receiver_ty, reached, key)?
                    }
                    _ => receiver,
                };
                self.externals.fields.insert(name.name.clone());
                Ok((
                    TypedExprKind::FieldAccess {
                        private_name: None,
                        receiver,
                        name,
                    },
                    ty,
                ))
            }
            None => Err(self.refuse_element_of(node, &receiver_ty)),
        }
    }

    /// The type that declares the properties of the value `left`, of the
    /// lowered type `ty`: of an intersection with a generic mapped type, the
    /// object type of the members TypeScript knows
    /// ([`Self::lower_type_of_members`]).
    fn known_members(&mut self, left: Node, ty: &Type) -> Type {
        let left = super::expressions::skip_parentheses(self.ast, left);
        self.expression_facts(left)
            .map(|facts| facts.ty)
            .filter(|_| is_mapped_intersection(ty))
            .and_then(|recorded| self.lower_type_of_members(recorded).ok().flatten())
            .unwrap_or_else(|| ty.clone())
    }

    /// `read`, with the key `key` (where it is a name) run after the
    /// receiver `left` that the read lowers ([`Self::held_key`]). A read
    /// that lowers no receiver would skip the key: a defence refuses it.
    fn holding_key(
        &mut self,
        left: Node,
        key: Option<Node>,
        read: impl FnOnce(&mut Self) -> Step<(TypedExprKind, Type)>,
    ) -> Step<(TypedExprKind, Type)> {
        let Some(key) = key else {
            return read(self);
        };
        self.held_key(left, key);
        let read = read(self);
        // A read that failed before it took the key gives its own error;
        // one that succeeded without it is a defence's refusal.
        let left_behind = self.drop_held_key();
        match read {
            Ok(_) if left_behind => Err(self.refuse_kind(key)),
            read => read,
        }
    }

    /// The property that the key of the element access `node` names, as
    /// the checker resolved it, at the key's span, with the key where it
    /// must run ([`Self::names_property`]): `None` for a literal, which has
    /// no effect, and the key for any other key of one literal type (`m[K]`,
    /// `m[E.S]`, `s[key()]`), whose evaluation is one.
    pub(super) fn member_key(&mut self, node: Node) -> Step<Option<(Ident, Option<Node>)>> {
        if let Some(name) = self.literal_key_property(node)? {
            return Ok(Some((name, None)));
        }
        let ast = self.ast;
        let key = super::expressions::skip_parentheses(ast, node.argument_expression(ast));
        if !self.is_key_of_one_literal(key) {
            return Ok(None);
        }
        let property = self.expression_facts(node).and_then(|facts| facts.symbol);
        let Some(property) = property else {
            return Ok(None);
        };
        Ok(Some((
            Ident {
                name: crate::sources::literal_text(
                    self.ast.names.text(&self.checker.sym(property).name),
                ),
                span: self.span(key)?,
            },
            Some(node.argument_expression(ast)),
        )))
    }

    /// Whether the key `key` (out of its parentheses) is of one string or
    /// number literal type (`member_key` takes a literal before: what is
    /// left is a key whose evaluation is an effect, a constant, an enum's
    /// member, a call).
    pub(super) fn is_key_of_one_literal(&self, key: Node) -> bool {
        self.expression_facts(key).is_some_and(|facts| {
            self.checker.ty(facts.ty).flags.intersects(
                crate::prelude::TypeFlags::STRING_LITERAL
                    | crate::prelude::TypeFlags::NUMBER_LITERAL,
            )
        })
    }

    /// The refusal of the read `node` of a field that a primitive the
    /// receiver may hold reads in no way the lowering knows
    /// (`FieldRead::Unread`): a branded primitive's brand (`b.__brand`,
    /// which no value has at run time; row `intersections`), or, as the
    /// union form, the member of an object type.
    pub(super) fn refuse_unread_field(&mut self, node: Node) -> super::script::Stop {
        let receiver = super::expressions::skip_parentheses(self.ast, node.expression(self.ast));
        let branded = self.expression_facts(receiver).is_some_and(|facts| {
            match &self.checker.ty(facts.ty).data {
                crate::prelude::TypeData::Intersection(intersection) => intersection
                    .union_or_intersection
                    .types
                    .iter()
                    .any(|member| {
                        self.checker
                            .ty(*member)
                            .flags
                            .intersects(crate::prelude::TypeFlags::PRIMITIVE)
                    }),
                _ => false,
            }
        });
        // A type parameter or a generic intersection whose values are a
        // branded primitive's (`T extends string & { __brand: "id" }`).
        let branded = branded
            || self
                .expression_facts(receiver)
                .map(|facts| facts.ty)
                .is_some_and(|ty| {
                    !self
                        .checker
                        .ty(ty)
                        .flags
                        .intersects(crate::prelude::TypeFlags::PRIMITIVE)
                        && self.tag_of(ty) != super::dispatch::Tag::Object
                });
        if branded {
            let construct = format!(
                "the member `{}` of a branded primitive's brand",
                self.source_text(node)
            );
            return self.refuse(node, &construct);
        }
        let intersection = self.expression_facts(receiver).is_some_and(|facts| {
            matches!(
                self.checker.ty(facts.ty).data,
                crate::prelude::TypeData::Intersection(_)
            )
        });
        let why = if intersection {
            NotOneInterface::Intersection
        } else {
            NotOneInterface::ObjectType
        };
        self.refuse_member_not_of_one_interface(node, why)
    }

    /// The refusal of the element access `node` of a value of
    /// `receiver_ty` that `element_target` reads no element of: of a union
    /// or an intersection whose parts read no element the lowering knows
    /// (a union's other elements are `keyed`'s, an intersection's indexed
    /// part's too), named so.
    fn refuse_element_of(&mut self, node: Node, receiver_ty: &Type) -> super::script::Stop {
        let of = match unlabeled(receiver_ty) {
            // (A receiver whose place holds its error's placeholder.)
            Type::Error => return super::script::Stop::Covered,
            Type::Union(_) => "a union of types",
            Type::Intersection(_) => "an intersection of types",
            _ => return self.refuse_kind(node),
        };
        let construct = format!("the element `{}` of {of}", self.source_text(node));
        self.refuse(node, &construct)
    }

    /// The property name a string literal key of the element access
    /// `node` is, at the key's span (a number's is an element's, read as
    /// one).
    fn literal_key_text(&mut self, node: Node) -> Step<Option<Ident>> {
        let key =
            super::expressions::skip_parentheses(self.ast, node.argument_expression(self.ast));
        if !matches!(
            key.kind(self.ast),
            SyntaxKind::StringLiteral | SyntaxKind::NoSubstitutionTemplateLiteral
        ) {
            return Ok(None);
        }
        let name = crate::sources::literal_text(key.text(self.ast));
        if crate::prelude::is_numeric_literal_name(&name) {
            return Ok(None);
        }
        Ok(Some(Ident {
            name,
            span: self.span(key)?,
        }))
    }

    /// Whether the key `key` names one property and its read has no
    /// effect: a literal, through parentheses. An entity name of one
    /// literal type (a constant, an enum's member: `m[K]`, `m[E.S]`) names
    /// one property too, but its read is an effect (a `const` read before
    /// its initialization throws `ReferenceError`), run after the receiver
    /// and before the member: it is read where the key is evaluated (an
    /// element by name, an element at an index), and elsewhere run after
    /// the receiver while the receiver is held ([`Self::member_key`]).
    fn names_property(&self, key: Node) -> bool {
        is_literal_key(self.ast, key)
    }

    /// The property that the literal key of the element access `node`
    /// names, as the checker resolved it, at the key's span.
    fn literal_key_property(&mut self, node: Node) -> Step<Option<Ident>> {
        let ast = self.ast;
        let key = node.argument_expression(ast);
        let property = self
            .expression_facts(node)
            .and_then(|facts| facts.symbol)
            .filter(|_| self.names_property(key));
        let Some(property) = property else {
            return Ok(None);
        };
        Ok(Some(Ident {
            name: crate::sources::literal_text(
                self.ast.names.text(&self.checker.sym(property).name),
            ),
            span: self.span(key)?,
        }))
    }

    /// What the element access `node` of a value of `receiver_ty` reads or
    /// writes, decided by what the checker resolved its key to:
    ///
    /// - a property the receiver's own type declares (of an object type,
    ///   or of an interface the script declares), by a literal key: that
    ///   property's field (the key has no effect);
    /// - such a property by a key that is no literal (`o[k]`, `k` of a
    ///   literal type), or a key the checker read
    ///   through an index signature (it resolved no property) of an object
    ///   type or the script's interface: the element by the key's property
    ///   name ([`Self::lower_property_key`]), the key evaluated;
    /// - of an array, a tuple, a string or a regex match array, the element
    ///   at an index: a number, a tuple's element at a literal index, or a
    ///   string that is a number's canonical name (`xs["1"]`), which names
    ///   the same element and is its number;
    ///
    /// and `None` for anything else: a member that is no property of the
    /// receiver's own type (`s["length"]`, `t["length"]`, `o["toString"]`,
    /// an interface of the global scope, whose values may be the host's),
    /// which a literal key reads as its property access (`element_read`)
    /// and writes by name (`lower_written_member`).
    fn element_target(&mut self, node: Node, receiver_ty: &Type) -> Step<Option<Target>> {
        if self.names_member_by_name(node, receiver_ty)? {
            return Ok(None);
        }
        let ast = self.ast;
        let key = node.argument_expression(ast);
        let member = self.expression_facts(node).and_then(|facts| facts.symbol);
        let literal = self.names_property(key);
        // A defence: `names_member_by_name` takes a receiver of no
        // indexing.
        let Some(indexing) = indexing(receiver_ty) else {
            return Ok(None);
        };
        match (indexing, member) {
            (Indexing::ByName, Some(member)) => {
                let name = crate::sources::literal_text(
                    self.ast.names.text(&self.checker.sym(member).name),
                );
                if literal {
                    let name = Ident {
                        name,
                        span: self.span(key)?,
                    };
                    self.note_interface_field(receiver_ty, &name);
                    return Ok(Some(Target::Field(name)));
                }
                // By a key that is no literal, the element by name, the key
                // evaluated: of an object type, or of the script's
                // interface, whose values are its objects (INT-030).
                Ok(Some(Target::Element(self.lower_property_key(key)?)))
            }
            (Indexing::ByName, None) => Ok(Some(Target::Element(self.lower_property_key(key)?))),
            // An element at its index: a tuple's is a property of the tuple
            // type of a numeric name, any other member (`length`) is named
            // by a string that names no number, and is refused there.
            (Indexing::ByElement, _) => self.lower_element_index(key),
        }
    }

    /// Whether the element access `node` of a value of `receiver_ty` reads
    /// or writes a member by name rather than an element ([`Self::element_target`]'s
    /// `None`), decided before anything is lowered: a value of no
    /// indexing, an interface of the global scope (but a match array's),
    /// a property that is not the receiver's own field, or, of a value
    /// read by index, a key that is a string literal, or of one string
    /// literal type, naming no number (`"length"`).
    fn names_member_by_name(&mut self, node: Node, receiver_ty: &Type) -> Step<bool> {
        let ast = self.ast;
        let Some(indexing) = indexing(receiver_ty) else {
            return Ok(true);
        };
        if matches!(receiver_ty.peel(), Type::InterfaceRef { .. })
            && !receiver_ty.is_regexp_match_array()
            && !self.is_object_interface(receiver_ty)
        {
            return Ok(true);
        }
        let member = self.expression_facts(node).and_then(|facts| facts.symbol);
        match (indexing, member) {
            (Indexing::ByName, Some(member)) => {
                let name = crate::sources::literal_text(
                    self.ast.names.text(&self.checker.sym(member).name),
                );
                Ok(!self.is_own_field(receiver_ty, member, &name))
            }
            (Indexing::ByName, None) => Ok(false),
            (Indexing::ByElement, _) => {
                let written =
                    super::expressions::skip_parentheses(ast, node.argument_expression(ast));
                if matches!(
                    written.kind(ast),
                    SyntaxKind::StringLiteral | SyntaxKind::NoSubstitutionTemplateLiteral
                ) {
                    let text = crate::sources::literal_text(written.text(ast));
                    return Ok(!crate::prelude::is_numeric_literal_name(&text));
                }
                let key_ty = self.recorded_type(written)?;
                Ok(matches!(key_ty.peel(), Type::StringLiteral(text)
                    if !crate::prelude::is_numeric_literal_name(text)))
            }
        }
    }

    /// The receiver `left` of an element read or write by `key`, which runs
    /// inside the receiver's lowering, held with it (`held_key`), as a
    /// level of a view of it does. (A defence: the receiver's lowering
    /// takes a key held for its own node on entry, `lower_receiver`, so
    /// none is left behind.)
    fn lower_held_element_receiver(&mut self, left: Node, key: Node) -> Step<ElementReceiver> {
        self.held_key(left, key);
        let lowered = self.lower_receiver(left);
        let left_behind = self.drop_held_key();
        let (id, ty) = lowered?;
        if left_behind {
            return Err(self.refuse_kind(key));
        }
        Ok(ElementReceiver {
            id,
            ty,
            reached: 0,
            held: true,
        })
    }

    /// The receiver `left` of the element access `node`, lowered. Where it
    /// is a type parameter's value, which is read through its bound's view
    /// (`lower_receiver`), and its key, of one literal type but no literal,
    /// names a member read or written by name, the key runs after the raw
    /// value held inside the view (`held_key`), as a member read's does
    /// (`held`), and so where it is a utility type over a type parameter
    /// viewed as a union whose member the key names by name (I-507); any
    /// other receiver is held after it is built, where its
    /// route needs it (`hold_for_key`, which `reached` measures for).
    fn lower_element_receiver(&mut self, node: Node, left: Node) -> Step<ElementReceiver> {
        let written = super::expressions::skip_parentheses(self.ast, left);
        let parameter = self
            .expression_facts(written)
            .map(|facts| facts.ty)
            .filter(|ty| {
                self.checker
                    .ty(*ty)
                    .flags
                    .intersects(crate::prelude::TypeFlags::TYPE_PARAMETER)
            });
        let key = self.member_key(node)?.and_then(|(_, key)| key);
        // A utility type over a type parameter viewed as a union whose
        // member the key names by name (I-507): the key runs inside the
        // receiver's lowering, held with it, as a bounded type parameter's
        // below; the view is the receiver's. (Its field or a tuple's index
        // is the route's below, unheld.)
        if let Some(key) = key
            && let Some(view) = self.union_view_type(node)
            && self.names_member_by_name(node, &view)?
        {
            return self.lower_held_element_receiver(left, key);
        }
        if let (Some(parameter), Some(key)) = (parameter, key) {
            let bound = self.checker.get_base_constraint_of_type(parameter);
            let bounded = !bound.is_nil()
                && !self
                    .checker
                    .ty(bound)
                    .flags
                    .intersects(crate::prelude::TypeFlags::TYPE_PARAMETER);
            if bounded {
                let value_ty = self.recorded_type(written)?;
                let viewed = self.refined_by_bound(written, parameter, value_ty)?;
                if self.names_member_by_name(node, &viewed)? {
                    return self.lower_held_element_receiver(left, key);
                }
            }
        }
        let ((id, ty), reached) = self.reach(|lowerer| lowerer.lower_receiver(left))?;
        Ok(ElementReceiver {
            id,
            ty,
            reached,
            held: false,
        })
    }

    /// A defence: a key held with its receiver (`lower_element_receiver`)
    /// that the route then reads as an element's index would run twice.
    fn refuse_held_twice(&mut self, node: Node, held: bool, indexed: bool) -> Step<()> {
        if held && indexed {
            return Err(self.refuse_kind(node));
        }
        Ok(())
    }

    /// The index `key` of an element of an array, a tuple, a string or a
    /// match array: a number as it is, a string literal that is a number's
    /// canonical name (TypeScript's `isNumericLiteralName`) as that number,
    /// which is the element it names, and a key of such a literal type
    /// evaluated, then that number; `None` for another string literal (a
    /// member, `"length"`), and a refusal of any other key.
    fn lower_element_index(&mut self, key: Node) -> Step<Option<Target>> {
        let ast = self.ast;
        let written = super::expressions::skip_parentheses(ast, key);
        if matches!(
            written.kind(ast),
            SyntaxKind::StringLiteral | SyntaxKind::NoSubstitutionTemplateLiteral
        ) {
            let text = crate::sources::literal_text(written.text(ast));
            // A defence: `names_member_by_name` takes a literal that names
            // no number.
            if !crate::prelude::is_numeric_literal_name(&text) {
                return Ok(None);
            }
            let value = submilli_tsc_core::jsnum::from_string(&text).0;
            let span = self.span(written)?;
            let index = self.push_expr(
                TypedExprKind::Number(value),
                span,
                Type::NumberLiteral(submilli_front_end::types::LiteralF64(value)),
            )?;
            return Ok(Some(Target::Element(index)));
        }
        let key_ty = self.recorded_type(written)?;
        // A defence: `names_member_by_name` takes a key of one string
        // literal type that names no number (`xs[K]`, `K = "length"`,
        // `s[key()]`), which names a member, as a literal does: read and
        // written by name, the key run after the receiver (`member_key`).
        if let Type::StringLiteral(text) = key_ty.peel()
            && !crate::prelude::is_numeric_literal_name(text)
        {
            return Ok(None);
        }
        // A key of one string literal type that names a number (`const k =
        // "1"`) reads that element: the key evaluated, then the number
        // (`EffectThen`, a level of the tree above the key).
        if let Type::StringLiteral(text) = key_ty.peel()
            && crate::prelude::is_numeric_literal_name(text)
        {
            let value = submilli_tsc_core::jsnum::from_string(text).0;
            let span = self.span(key)?;
            let ty = Type::NumberLiteral(submilli_front_end::types::LiteralF64(value));
            self.enter(key)?;
            let index = self.lower_expression(key).and_then(|(effect, _)| {
                let result = self.push_expr(TypedExprKind::Number(value), span, ty.clone())?;
                self.push_expr(TypedExprKind::EffectThen { effect, result }, span, ty)
            });
            self.leave();
            return Ok(Some(Target::Element(index?)));
        }
        // Any other key that is no number (a union of numbers' names, a
        // template `${number}`) is read by its name in JavaScript: the
        // element its number names. A read by a key whose values may name a
        // member (`"length" | 0`) of literals is `lower_member_or_element`'s,
        // taken before (I-167); a write by one is refused (I-181), as is a
        // key of no literals (I-185).
        if !is_number_key(&key_ty) {
            self.refuse_member_key(key)?;
            return Ok(Some(Target::Element(self.lower_key_index(key, &key_ty)?)));
        }
        Ok(Some(Target::Element(self.lower_expression(key)?.0)))
    }

    /// Whether the property `member`, named `name`, that the checker
    /// resolved an access of a value of `ty` to is one the receiver's own
    /// type declares: a field of its object type, or a property of an
    /// interface the script or a package declares (or a base of one it
    /// declares; not of the global scope's, I-618). A member every value
    /// has (`Object`'s `toString`) is none.
    fn is_own_field(&mut self, ty: &Type, member: SymbolId, name: &str) -> bool {
        match ty.peel() {
            Type::Object { fields, .. } => fields.contains_key(name),
            Type::InterfaceRef { .. } => match self.interface_member(member) {
                Some(InterfaceMember {
                    owner,
                    kind: MemberKind::Property(_),
                }) => !submilli_front_end::mangle::is_builtin(&owner.mangled_name),
                Some(_) => false,
                // A class's field or accessor that the script's interface
                // inherits (`interface I extends C`, `interface M extends
                // Map<…>`): its objects hold it by name, as its property
                // access reads it (`lower_field_read`, INT-123); a method
                // it inherits is the member a call of it names.
                // (And an element of a tuple the script's interface extends,
                // `t[0]` of a `T extends [number, string]`, which no
                // interface declares: by its name, as `t[i]` reads it
                // through the interface's index signature, I-207.)
                None => {
                    self.is_object_interface(ty)
                        && (array_index(name).is_some()
                            || matches!(
                                self.class_member(member),
                                Some(super::classes::ClassMember {
                                    kind: super::classes::ClassMemberKind::Field(..),
                                    ..
                                })
                            ))
                }
            },
            _ => false,
        }
    }

    /// The key `key` as the name of the property it reads or writes: a
    /// string as it is, a number (or an enum's) by JavaScript's ToString,
    /// which is its ToPropertyKey (`IntrinsicCall(ToString)`, a level of
    /// the tree above the key).
    pub(super) fn lower_property_key(&mut self, key: Node) -> Step<ExprId> {
        let written = super::expressions::skip_parentheses(self.ast, key);
        if is_string_key(&self.recorded_type(written)?) && !self.may_hold_no_string(written) {
            return Ok(self.lower_expression(key)?.0);
        }
        let span = self.span(key)?;
        self.enter(key)?;
        let converted = self.lower_expression(key).and_then(|(id, _)| {
            self.push_expr(
                TypedExprKind::IntrinsicCall {
                    kind: Intrinsic::ToString,
                    args: vec![id],
                },
                span,
                Type::String,
            )
        });
        self.leave();
        converted
    }

    /// The target `node` of an assignment that is a property or an
    /// element: how the assignment writes it. A key whose values may name a
    /// member as well as an element of a value read by index (I-181) is
    /// the read's (`element_read`, `member_key_names`; a type parameter's
    /// value whose bound reads no element by index, which `element_read`
    /// takes before, has no such key: its values read elements by name).
    pub(super) fn lower_written_member(&mut self, node: Node) -> Step<WriteRoute<'l>> {
        self.stop_at_written_prototype(node)?;
        // A private name (`o.#x`), its declaring class's member
        // (`private_names`).
        if super::private_names::is_private_access(self.ast, node) {
            return self.lower_private_written(node);
        }
        // A base's accessor's property through `super` (`inheritance`).
        if let Some(accessor) = self.super_accessor(node) {
            return self.super_written(node, accessor).map(WriteRoute::Store);
        }
        // (So is a type parameter's key of one name on values read through
        // their interfaces, which the read reads at the access's
        // constraint, I-442, where it writes a member the store writes:
        // `xs[k] = 0` of a `K extends "length"`, I-470; any other, the
        // store's route, as before.)
        if node.kind(self.ast) == SyntaxKind::ElementAccessExpression
            && let Some(names) = self.member_key_names(node)?
            && (!self.is_read_at_constraint(node.expression(self.ast), &names)
                || self.writes_at_constraint(node, &names)?)
        {
            return Ok(WriteRoute::ByKeyName(names));
        }
        if node.kind(self.ast) == SyntaxKind::ElementAccessExpression
            && let Some(names) = self.class_key_names(node)?
        {
            return Ok(WriteRoute::ByClassKey(names));
        }
        if let Some(write) = self.class_write(node)? {
            return Ok(WriteRoute::ByClass(write));
        }
        self.lower_written_store(node)
    }

    /// The store of [`Self::lower_written_member`] of a target that needs
    /// one, or the stores the kind of its receiver's value chooses
    /// (`keyed`'s `lower_written_element_by_value`).
    pub(super) fn lower_written_store(&mut self, node: Node) -> Step<WriteRoute<'l>> {
        let ast = self.ast;
        // A static named through its class that is no global named by its
        // name (`classes`).
        if let Some(written) = self.static_written(node)? {
            return Ok(WriteRoute::Store(Written::Static(written)));
        }
        let member = self.expression_facts(node).and_then(|facts| facts.symbol);
        // A class's field written through a union of its subclasses'
        // instances or an intersection with one: the receiver viewed as
        // the class's (`classes`).
        if let Some(symbol) = member
            && !self.writes_narrowed_arrays(node, symbol)?
        {
            self.view_member_receiver(node, symbol)?;
        }
        // A class's static method written (`classes`: one a write names
        // is held in a static field, `static_shadows`; an instance's is
        // its own property, CD-022 (2), written by name below).
        if let Some(symbol) = member {
            self.refuse_class_method_write(node, symbol)?;
        }
        // A static the class does not declare, written through it (`C.nope
        // = 1`, the pin's TS2339, which covers the access, as no
        // suppression directive hides it since PRF-002, D-427): no receiver
        // to lower, the class named (a
        // package's class by its import too).
        if member.is_none() && self.names_class_searched(node.expression(ast)) {
            return Err(self.refuse_undeclared_static_write(node));
        }
        let written = match node.kind(ast) {
            SyntaxKind::PropertyAccessExpression => {
                let (receiver, receiver_ty) = self.lower_receiver(node.expression(ast))?;
                let name = self.ident(node.name(ast))?;
                // A property the checker resolved (and lets the program
                // write), or a key an index signature reads by name; any
                // other is the pin's error (TS2339 at the name), which
                // covers it.
                let written = member.is_some() || self.has_index_signature(node.expression(ast));
                if !written {
                    return Err(self.refuse_written(node));
                }
                self.refuse_undeclared_class_write(node, &receiver_ty, &name.name)?;
                self.note_class_field(&receiver_ty, &name.name);
                // A property the receiver's type does not hold by name (a
                // writable property of an interface of the global scope,
                // a member every value has) is the validator's to admit
                // by name; an own field is checked as a field, and so is
                // a property of a class of the script (`classes`).
                if !self.declares_field(&receiver_ty, &name.name)
                    && !self.is_script_class(&receiver_ty)
                {
                    self.externals
                        .written
                        .insert((receiver_ty.clone(), name.name.clone()));
                }
                self.note_interface_field(&receiver_ty, &name);
                Ok(Written::Field {
                    receiver,
                    name,
                    private_name: None,
                })
            }
            SyntaxKind::ElementAccessExpression => {
                let left = node.expression(ast);
                // A class's method by a key of a type parameter
                // (`generic_classes`).
                self.refuse_generic_key_method(node, true)?;
                // An element of a class's instance by a key that names no
                // member of the class or several (`class_keys` writes those
                // of several names: `lower_written_member`; any other key is
                // the pin's TS7053, which covers the refusal, PRF-002).
                if member.is_none() || self.member_key(node)?.is_none() {
                    if self.is_generic_class_key(node) {
                        return self
                            .lower_written_generic_class_element(node)
                            .map(WriteRoute::Store);
                    }
                    self.refuse_class_element(node)?;
                }
                // An element of a union's values that no member names
                // (`x[0] = 1` of a `number[] | number[][]`), by the way
                // they write it (`keyed`); a member a key names is written
                // by name below.
                if member.is_none() && self.is_generic_element_receiver(left) {
                    return self
                        .lower_written_generic_element(node)
                        .map(WriteRoute::Store);
                }
                if self.writes_union_elements(node) && !self.writes_member_by_name(node, member)? {
                    return self.lower_written_element_by_value(node);
                }
                if self.names_no_member(node, member)?
                    && let Some(part) = self.indexed_part(left)
                {
                    return self
                        .lower_written_part_element(node, part)
                        .map(WriteRoute::Store);
                }
                let ElementReceiver {
                    id: receiver,
                    ty: receiver_ty,
                    reached,
                    held,
                } = self.lower_element_receiver(node, left)?;
                let target = self.element_target(node, &receiver_ty)?;
                self.refuse_held_twice(node, held, target.is_some())?;
                match target {
                    Some(Target::Field(name)) => Ok(Written::Field {
                        receiver,
                        name,
                        private_name: None,
                    }),
                    Some(Target::Element(index)) => {
                        let elem_ty = self.written_type(node)?;
                        Ok(Written::Index {
                            receiver,
                            index,
                            elem_ty,
                        })
                    }
                    // A property named by a literal key that is not the
                    // receiver's own (`xs["length"]`, `o["toString"]`) is
                    // written as its property access is.
                    None => match member {
                        Some(_) => {
                            // A key that is a name runs after the receiver,
                            // held while it does.
                            let Some((name, key)) = self.member_key(node)? else {
                                return Err(self.refuse_written(node));
                            };
                            self.refuse_undeclared_class_write(node, &receiver_ty, &name.name)?;
                            self.note_class_field(&receiver_ty, &name.name);
                            let receiver = match key {
                                Some(key) if !held => self.hold_for_key(
                                    left,
                                    receiver,
                                    receiver_ty.clone(),
                                    reached,
                                    key,
                                )?,
                                _ => receiver,
                            };
                            if !self.declares_field(&receiver_ty, &name.name)
                                && !self.is_script_class(&receiver_ty)
                            {
                                self.externals
                                    .written
                                    .insert((receiver_ty.clone(), name.name.clone()));
                            }
                            // (As a property access's write, the script's
                            // interface's property, a method too, is its
                            // field: INT-039.)
                            self.note_interface_field(&receiver_ty, &name);
                            Ok(Written::Field {
                                receiver,
                                name,
                                private_name: None,
                            })
                        }
                        // A key an index signature reads by name (no
                        // property declares it: `x["v"] = 1` of a
                        // `Record<string, number> | { [k: string]: number
                        // }`), written as its property access is.
                        None if self.has_index_signature(node.expression(ast)) => {
                            let Some(name) = self.literal_key_text(node)? else {
                                return Err(self.refuse_written(node));
                            };
                            if !self.declares_field(&receiver_ty, &name.name) {
                                self.externals
                                    .written
                                    .insert((receiver_ty.clone(), name.name.clone()));
                            }
                            Ok(Written::Field {
                                receiver,
                                name,
                                private_name: None,
                            })
                        }
                        _ => Err(self.refuse_written(node)),
                    },
                }
            }
            _ => Err(self.refuse_syntax_kind(node)),
        };
        written.map(WriteRoute::Store)
    }

    /// Whether the checker's type of the receiver `left` is a generic
    /// intersection (`dispatch::generic_constraint`).
    fn is_generic_intersection_receiver(&mut self, left: Node) -> bool {
        let left = super::expressions::skip_parentheses(self.ast, left);
        self.expression_facts(left)
            .map(|facts| facts.ty)
            .is_some_and(|ty| self.is_generic_intersection(ty))
    }

    /// Whether the element access `node`, which resolved to `property`,
    /// names no member but an element: the checker resolved no property
    /// (an index signature reads it), or one at an array index (a tuple's
    /// element, `t[0]`).
    fn names_no_member(&mut self, node: Node, property: Option<SymbolId>) -> Step<bool> {
        if property.is_none() {
            return Ok(true);
        }
        Ok(self
            .member_key(node)?
            .is_some_and(|(name, _)| array_index(&name.name).is_some()))
    }

    /// Whether the element access `node`, which resolved to `member`,
    /// writes a member by name: one that a literal key or a name of one
    /// literal type names, and that is no element at an array index. A
    /// property the write resolved to is written by name (`AssignField`),
    /// as JavaScript writes any value's property: on an object, an
    /// interface's value (whose writable property the back end writes
    /// through its setter, `xs.length`; a method of the script's
    /// interface, which its objects hold as a field, INT-039), an array, a
    /// tuple, and on a primitive too (which throws a `TypeError` in strict
    /// mode, as JavaScript's). The checker has decided that the property is
    /// the receiver's and writable.
    fn writes_member_by_name(&mut self, node: Node, member: Option<SymbolId>) -> Step<bool> {
        if member.is_none() {
            return Ok(false);
        }
        Ok(self
            .member_key(node)?
            .is_some_and(|(name, _)| array_index(&name.name).is_none()))
    }

    /// Whether `ty` is a string's, or an intersection's with one.
    fn holds_string(&self, ty: crate::prelude::TypeId) -> bool {
        use crate::prelude::TypeFlags;
        let data = self.checker.ty(ty);
        data.flags.intersects(TypeFlags::STRING_LIKE)
            || data.flags.intersects(TypeFlags::INTERSECTION)
                && data.types().iter().any(|part| {
                    self.checker
                        .ty(*part)
                        .flags
                        .intersects(TypeFlags::STRING_LIKE)
                })
    }

    /// Whether the write `node` of the class's `member` is one of an array's
    /// element ([`Self::lower_written_element_by_value`]), on no view of the
    /// array as the class's instance: `u[0]` of a `number[] | []` narrowed by
    /// `instanceof M`, `(number[] & M) | ([] & M)`, where `M` declares a `0`.
    pub(super) fn writes_narrowed_arrays(&mut self, node: Node, member: SymbolId) -> Step<bool> {
        if node.kind(self.ast) != SyntaxKind::ElementAccessExpression
            || !self.writes_union_elements(node)
            || self.writes_member_by_name(node, Some(member))?
        {
            return Ok(false);
        }
        let left = super::expressions::skip_parentheses(self.ast, node.expression(self.ast));
        let Some(ty) = self.expression_facts(left).map(|facts| facts.ty) else {
            return Ok(false);
        };
        // (Beside an array, a string, whose write throws: `string & M`.)
        let (arrays, others): (Vec<_>, Vec<_>) = self
            .union_members(ty)
            .into_iter()
            .partition(|member| self.indexed_part_of(*member).is_some());
        Ok(!arrays.is_empty() && others.into_iter().all(|member| self.holds_string(member)))
    }

    /// Whether a value of `ty` holds its properties by name, each read as
    /// a field (`FieldAccess`): a value of an object type or of the
    /// script's interface, or of an intersection of no primitive with such
    /// a part (`string[] & { extra: number }`, whose `extra` is the
    /// object's). The one test of the plain read and of a dispatch's group
    /// (`dispatch`).
    pub(super) fn reads_by_name(&self, ty: &Type) -> bool {
        let own = |part: &Type| match part.peel() {
            Type::Object { .. } => true,
            Type::InterfaceRef { .. } => self.is_object_interface(part),
            _ => false,
        };
        // A type parameter's value viewed through its bound is its bound's
        // (`x.e` of a `T extends number[] & { e?: number }`; INT-033's
        // review, round 4).
        let mut viewed = unlabeled(ty);
        while let Type::Refined { ty: inner, .. } = viewed {
            viewed = unlabeled(inner);
        }
        match viewed {
            // `peel` reads an intersection that holds a primitive as the
            // primitive (a branded primitive).
            // (One of generic mapped types alone too, `Readonly<T> &
            // Partial<T>`, I-613.)
            Type::Intersection(parts) => {
                matches!(ty.peel(), Type::Intersection(_)) && parts.iter().any(own)
                    || is_mapped_intersection(viewed)
            }
            _ => own(ty),
        }
    }

    /// Whether a value of `ty`, whose property `name` no interface
    /// declares, holds it as its own field: an object type that declares
    /// it or reads it through an index signature, or an intersection of no
    /// primitive with such a part (`extra` of `string[] & { extra: number
    /// }`). A member every value has (`toString`) is no field of the
    /// script's interface's value or of an object type that does not
    /// declare it.
    pub(super) fn holds_field(&self, ty: &Type, name: &str) -> bool {
        let declares = |part: &Type| object_declares(part, name);
        match unlabeled(ty) {
            Type::Intersection(parts) => {
                matches!(ty.peel(), Type::Intersection(_)) && parts.iter().any(declares)
            }
            _ => declares(ty),
        }
    }

    /// Whether a value of `ty` holds the property `name` as its own field:
    /// an object type that declares it or reads it through an index
    /// signature, or the script's interface.
    pub(super) fn declares_field(&self, ty: &Type, name: &str) -> bool {
        match ty.peel() {
            Type::InterfaceRef { .. } => self.is_object_interface(ty),
            _ => object_declares(ty, name),
        }
    }

    /// The refusal of the read `node` of a property of a value of
    /// `receiver_ty` that holds no properties by name: named for its
    /// owner where one has it.
    fn refuse_unnamed_field(&mut self, node: Node, receiver_ty: &Type) -> super::script::Stop {
        let of = match (unlabeled(receiver_ty), receiver_ty.peel()) {
            // No value has the brand at run time (row `intersections`,
            // O-50).
            (Type::Intersection(_), peeled) if !matches!(peeled, Type::Intersection(_)) => {
                "a branded primitive's brand"
            }
            // A member no type declares (`f.size`, the pin's TS2339, which
            // covers it): a function's member is `Function`'s `length`,
            // read by its getter (INT-053, D-355), and the prelude
            // declares no other (O-112).
            (_, Type::Function { .. }) => "a function",
            // A member no class declares (the pin's TS2339, which covers
            // it): a class's are read by name
            // (`classes`).
            (_, Type::ClassRef { .. }) => "an instance of a class",
            _ => {
                if let Some(stop) = self.refuse_unviewed_utility(node, node.expression(self.ast)) {
                    return stop;
                }
                return self.refuse_kind(node);
            }
        };
        let construct = format!("the member `{}` of {of}", self.source_text(node));
        self.refuse(node, &construct)
    }

    /// Whether `ty` is an instance of a class the script declares, whose
    /// properties the tree's class declares.
    pub(super) fn is_script_class(&self, ty: &Type) -> bool {
        matches!(ty.peel(), Type::ClassRef { package, .. } if package.0 == self.package_name())
    }

    /// Whether `ty` is an interface the script or a package declares,
    /// whose values are a program's objects: not one of the global scope
    /// (the prelude's, a `submilli:` module's), whose values the host
    /// makes and reads by their members. A dependency's interface's
    /// values are objects as the script's are, read by name (I-618).
    pub(super) fn is_object_interface(&self, ty: &Type) -> bool {
        matches!(ty.peel(), Type::InterfaceRef { package, .. }
            if !submilli_front_end::mangle::is_builtin_name(package.0.as_str()))
    }

    /// The STC0025 error of the write of `node`, a member or an element
    /// the lowering writes no value of.
    fn refuse_written(&mut self, node: Node) -> super::script::Stop {
        let text = self.source_text(node);
        self.refuse(node, &format!("the write of `{text}`"))
    }

    /// Whether the checker's type of the value `receiver` has an index
    /// signature (its apparent type's, as TypeScript reads a key through
    /// it).
    fn has_index_signature(&mut self, receiver: Node) -> bool {
        let receiver = super::expressions::skip_parentheses(self.ast, receiver);
        let Some(ty) = self.expression_facts(receiver).map(|facts| facts.ty) else {
            return false;
        };
        let apparent = self.checker.get_apparent_type_exported(ty);
        !self.checker.get_index_infos_of_type(apparent).is_empty()
    }

    /// Notes, for the validator, the field `name` of a receiver of `ty`
    /// that is an interface of the script: read and written as a field of
    /// its objects, as a read of its property is (`members`).
    pub(super) fn note_interface_field(&mut self, ty: &Type, name: &Ident) {
        if matches!(ty.peel(), Type::InterfaceRef { .. }) {
            self.externals.fields.insert(name.name.clone());
        }
    }
}

/// How an element of a value is read and written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Indexing {
    /// By its index: an array, a tuple, a string, a regex match array.
    ByElement,
    /// By the name its key converts to: a value of an object type (read by
    /// name at run time, an index signature's key or a property a key that
    /// is no literal names), or of the script's interface whose index
    /// signature the checker read the element through.
    ByName,
}

/// How a value of `ty` is read and written by an element, if it is.
pub(super) fn indexing(ty: &Type) -> Option<Indexing> {
    if ty.is_regexp_match_array() {
        return Some(Indexing::ByElement);
    }
    match ty.peel() {
        Type::Array(_) | Type::Tuple(_) | Type::Uint8Array => Some(Indexing::ByElement),
        Type::Object { .. } => Some(Indexing::ByName),
        Type::InterfaceRef { .. } => Some(Indexing::ByName),
        _ if ty.is_string_shaped() => Some(Indexing::ByElement),
        // A value of a type parameter, or of a form over one (an indexed
        // access, a conditional or mapped type, an intersection with one),
        // read by name (tsc's `T[K]`, upstream's erased slot; `keyed`).
        Type::TypeVar(_)
        | Type::GenericParam { .. }
        | Type::IndexedAccess { .. }
        | Type::Conditional { .. }
        | Type::Mapped { .. } => Some(Indexing::ByName),
        Type::Intersection(parts) if parts.iter().any(is_generic_part) => Some(Indexing::ByName),
        // A utility applied to a type parameter (`NonNullable<T>`, a
        // narrowed value of `T`).
        Type::AliasRef { .. } if ty.lowers_to_erased_slot() => Some(Indexing::ByName),
        // A union of objects that all read their elements one way:
        // arrays and tuples by index, objects by name (upstream's forms,
        // `is_array_like_union` and `is_structural_object`). Any other
        // union is `keyed`'s dispatch.
        Type::Union(members)
            if members
                .iter()
                .all(|member| matches!(member.peel(), Type::Array(_) | Type::Tuple(_))) =>
        {
            Some(Indexing::ByElement)
        }
        Type::Union(members)
            if members.iter().all(|member| {
                is_object_or_generic_part(member) || is_mapped_intersection(member)
            }) =>
        {
            Some(Indexing::ByName)
        }
        _ => None,
    }
}

/// Whether a value of `part`, a member of a union, reads its elements by
/// name: an object's, or a generic one's ([`is_generic_part`]).
fn is_object_or_generic_part(part: &Type) -> bool {
    (matches!(part.peel(), Type::Object { .. } | Type::InterfaceRef { .. })
        && !part.is_regexp_match_array())
        || is_generic_part(part)
}

/// Whether `ty` is an intersection of object types and generic mapped ones
/// alone, one of these at least (`Partial<T> & { x: 1 }`, I-613).
pub(super) fn is_mapped_intersection(ty: &Type) -> bool {
    matches!(ty.peel(), Type::Intersection(parts)
        if parts.iter().any(is_mapped_part) && parts.iter().all(is_mapped_or_object))
}

/// Whether `ty` holds an intersection [`is_mapped_intersection`] takes.
pub(super) fn holds_mapped_intersection(ty: &Type) -> bool {
    submilli_front_end::type_size::any_node(ty, &is_mapped_intersection)
}

/// Whether `part` is a generic mapped type.
fn is_mapped_part(part: &Type) -> bool {
    match part.peel() {
        Type::Mapped { .. } => true,
        Type::AliasRef { mangled, .. } => super::validate::is_labelled_utility(mangled),
        _ => false,
    }
}

/// Whether `part` is one of an intersection's that
/// [`is_mapped_intersection`] takes: a generic mapped type, or an object
/// type read by name.
pub(super) fn is_mapped_or_object(part: &Type) -> bool {
    is_mapped_part(part) || part.is_structural_object()
}

/// Whether `part`, of an intersection, is a type parameter or a form over
/// one (a utility applied to one too, `Partial<U>`, I-393), which makes the
/// intersection the tree's erased slot.
fn is_generic_part(part: &Type) -> bool {
    matches!(
        part.peel(),
        Type::TypeVar(_)
            | Type::GenericParam { .. }
            | Type::IndexedAccess { .. }
            | Type::Conditional { .. }
            | Type::Mapped { .. }
    ) || (matches!(part.peel(), Type::AliasRef { .. }) && part.lowers_to_erased_slot())
}

/// Whether `ty` is an object type that declares the property `name` or
/// reads it through an index signature.
fn object_declares(ty: &Type, name: &str) -> bool {
    match ty.peel() {
        Type::Object {
            fields,
            index,
            more_indexes,
        } => fields.contains_key(name) || index.is_some() || !more_indexes.is_empty(),
        _ => false,
    }
}

/// `ty` without the labels of its aliases and its read-only view: an
/// intersection as it is (`Type::peel` reads a branded primitive as its
/// primitive).
pub(super) fn unlabeled(ty: &Type) -> &Type {
    let mut ty = ty;
    while let Type::Alias { ty: inner, .. } | Type::Readonly(inner) = ty {
        ty = inner;
    }
    ty
}

/// The number the numeric name `name` is the canonical text of
/// (TypeScript's `isNumericLiteralName`: `"0"`, `"1.5"`, `"-1"`, `"1e+21"`,
/// `"NaN"`, `"Infinity"`; not `"01"` or `"-0"`), at which a number index
/// signature reads the property `name` (`getApplicableIndexInfoForName`).
pub(super) fn numeric_name_value(name: &str) -> Option<f64> {
    // (`isNumericLiteralName`'s test, `ToString(ToNumber(name)) === name`,
    // with the number kept.)
    let number = submilli_tsc_core::jsnum::from_string(name);
    (number.to_string() == name).then_some(number.0)
}
