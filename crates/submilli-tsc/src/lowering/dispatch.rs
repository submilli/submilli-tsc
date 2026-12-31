//! Members decided by the value (INT-030, D-248): a member read or called
//! on a receiver whose values do not all have it from one interface of
//! the global scope, as JavaScript reads it from whatever value the
//! receiver holds.
//!
//! The values TypeScript lets the receiver hold are the members of a
//! union of its apparent type (or the type itself: an object type over an
//! interface's members, `Pick<String, "length">`, an intersection). Each
//! reads the member as the back end does for a value of its type
//! ([`Reading`]): through the getter or the method of the interface of the
//! global scope it is an instance of (`String#length`), or by name, as a
//! field of its object (an object type, an interface the script
//! declares). The values are told apart at run time by `typeof` ([`Tag`]):
//! a primitive's tag names one interface, and the values of objects are one
//! group, which a field read by name serves whatever object it is
//! (upstream's own form for a union of field-bearing types). An object
//! literal's value of no such property, which TypeScript normalizes
//! against the union's other members, reads `undefined` (D-665). Where every
//! value reads the member one way, that read is the lowering; otherwise
//! the receiver (and a call's arguments, in order) are held in
//! temporaries and a `Ternary` on each tag but the last picks the read of
//! its values, each of the temporary viewed as its group's type (a `Cast`
//! with no check: the test proved it), upstream's own form for `length`
//! and the methods of a `string | string[]`. A value of a type parameter
//! is held as it is, and its objects viewed through the bound in their
//! branch: the bound's view does not hold a primitive.
//!
//! A dispatched call's groups share the call's span, which keys its
//! `authored_arguments`: the list one group keeps holds reads of the held
//! arguments, which every group reads alike and which have no effect (the
//! validator checks it).
//!
//! A call of a property that holds a function is a `CallClosure` of the
//! field's read (JavaScript passes the receiver as `this`, which no
//! function the lowering builds reads). Objects of two readings are read
//! by name: the back end finds a field, an interface's own member or a
//! built-in's method on whatever object the value is (row
//! `union-built-in-field`), as JavaScript does. A call that some of them
//! take as an interface's method is made by kind (INT-131): the byte
//! arrays and the arrays, which a run-time test tells apart ([`Test`]),
//! by their method, whose parameters' defaults a call by name would not
//! have, and the others by name. A member no value reads in a way the
//! lowering knows is refused as "the member … of a union of types".

use submilli_front_end::typed_ast::{
    TypedArrayElement, TypedExprKind, TypedStmtKind, TypeofTagKind,
};
use submilli_front_end::{ExprId, Ident, MangledName, Span, StmtId, Type, TypeSymbol, mangle};

use super::callees::ObjectSignature;
use super::calls::{HeldArguments, Method};
use super::classes::{ClassMember, ClassMemberKind};
use super::declared::{InterfaceMember, MemberKind};
use super::members::{NotOneInterface, PropertyRead};
use super::patterns::Held;
use super::receivers::ClassThisPart;
use super::script::{Lowerer, Step};
use super::spreads::GenericDefaults;
use super::templates::Argument;
use crate::prelude::{
    Node, ObjectFlags, SignatureId, SignatureKind, SyntaxKind, TypeData, TypeFacts, TypeFlags,
    TypeId,
};

/// The levels the view of a held receiver takes in the tree (`view`): the
/// `Cast` and the read under it.
const VIEW_LEVELS: u32 = 2;

/// The prelude's `ArrayConstructor#isArray`, the test of an array.
pub(super) const IS_ARRAY: &str = "isArray";

/// What a member is used for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Use {
    Read,
    Call,
    /// The read of a call's field function before its arguments
    /// (`hold_callee`): only the objects' group reads, by its view.
    Callee,
}

/// The run-time tag of a value (`typeof`), which tells the groups apart.
/// The order is the groups' order in a dispatch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Tag {
    String,
    Number,
    Boolean,
    BigInt,
    /// Any value that is no primitive: an object, an array, a function.
    Object,
}

impl Tag {
    /// The name of the tag's type (`typeof`'s), as a message names it.
    pub(super) fn type_name(self) -> &'static str {
        match self {
            Tag::String => "string",
            Tag::Number => "number",
            Tag::Boolean => "boolean",
            Tag::BigInt => "bigint",
            Tag::Object => "object",
        }
    }

    fn typeof_kind(self) -> TypeofTagKind {
        match self {
            Tag::String => TypeofTagKind::String,
            Tag::Number => TypeofTagKind::Number,
            Tag::Boolean => TypeofTagKind::Boolean,
            Tag::BigInt => TypeofTagKind::BigInt,
            Tag::Object => TypeofTagKind::Object,
        }
    }
}

/// How the values of a group read the member.
#[derive(Clone, Copy)]
pub(super) enum Reading<'l> {
    /// Through the interface of the global scope that declares it: its
    /// getter (or, for a vtable interface's property, its field), or its
    /// method.
    Interface(InterfaceMember<'l>),
    /// By name, as a field of the value's object.
    Field,
    /// None: a primitive whose apparent type has no such property (`foo`
    /// of a string held at `{ foo?: number; length: number }`, D-234),
    /// or an object literal's that TypeScript normalizes against a
    /// union's other members (`(options || {}).a`, D-665), which
    /// JavaScript reads as `undefined`.
    Absent,
    /// None: the group holds no value, an array that is a primitive's too
    /// ([`Lowerer::array_of_no_primitive`]). Its branch, of a type with no
    /// `undefined`, throws as `undefined!` does (I-848).
    Unreached,
    /// A string's element at an array index (`w[0]` of a string held at
    /// `{ 0?: string; length: number }`): its index signature's; an
    /// array's, a tuple's or a typed array's at a numeric name (I-467,
    /// I-479), whose index signature reads it. A typed array's (`bytes`)
    /// is read on its own view, never in one group with an array's: their
    /// union is no value the tree reads elements of.
    Element { index: f64, bytes: bool },
    /// An element by the key, held (`keyed`): by its index or by its
    /// name, as a value of the group's type reads one.
    Indexed(super::elements::Indexing),
    /// Through the interface of the global scope (or of the script) that
    /// a part of the value's intersection is an instance of
    /// (`x.length` of a `string[] & { extra: number }`, `x.m()` of a
    /// `string[] & I`): its getter or its method, on the value viewed as
    /// that part (D-262).
    Part {
        member: InterfaceMember<'l>,
        part: TypeId,
    },
    /// A method the value reads off its prototype, read as a value
    /// (`function_values`, INT-052): where the read is only tested, the
    /// function of its type that throws if called.
    Method(InterfaceMember<'l>),
    /// By name, as a field of the value viewed as `part`, the base
    /// constraint of its generic intersection, which declares it where
    /// the intersection itself does not (`a` of a `T & { extra?: number }`,
    /// `T extends { a: number }`, I-174); of a value of TypeScript's `this
    /// & Other & …` (a narrowed `this` held), the part of the intersection
    /// that declares it (I-476).
    ConstraintField { part: TypeId },
    /// A member of the class whose instance the value is (`u.m()` of an
    /// `A | B`, INT-065, D-443): of its group of that class's instances,
    /// told apart from the others by `instanceof` of the class, on the
    /// value viewed as the class's instance (its field or accessor's
    /// property by `FieldAccess`, its method by its `MethodCall`), as the
    /// class's route reads a member of one instance (`classes`).
    Class(ClassMember<'l>),
    /// An own property no class of the value declares, of an instance of
    /// a class (the rest of a narrowed `this`'s values, `narrowed_this`,
    /// I-377): by name, on the value held at an object type of the member
    /// alone (`{ z?: T }`, `T` the checker's type `ty` of the access
    /// without its `undefined`), which the back end converts it to
    /// keeping the object, as JavaScript reads the property a write gave
    /// it, or `undefined`.
    Own { ty: TypeId },
}

impl Reading<'_> {
    /// Whether the group's values hold the member as a field (a
    /// property): by name, through a constraint's view, or a class's
    /// property on its instance's view. A call of it calls the function
    /// the field holds.
    pub(super) fn reads_field(&self) -> bool {
        matches!(
            self,
            Reading::Field
                | Reading::ConstraintField { .. }
                | Reading::Own { .. }
                | Reading::Class(ClassMember {
                    kind: ClassMemberKind::Field(..),
                    ..
                })
        )
    }

    /// Whether a call of the member calls the function the group's values
    /// hold there, in a field or in an element (`u[0]()` of an `A | (() =>
    /// number)[]`, I-515), which is read before the arguments run.
    fn holds_callee(&self) -> bool {
        self.reads_field() || matches!(self, Reading::Element { .. })
    }

    fn same(&self, other: &Self) -> bool {
        match (self, other) {
            (Reading::Field, Reading::Field)
            | (Reading::Absent, Reading::Absent)
            | (Reading::Unreached, Reading::Unreached) => true,
            (Reading::Own { ty: this }, Reading::Own { ty: that }) => this == that,
            (Reading::ConstraintField { part: this }, Reading::ConstraintField { part: that }) => {
                this == that
            }
            (
                Reading::Element {
                    index: this,
                    bytes: these,
                },
                Reading::Element {
                    index: that,
                    bytes: those,
                },
            ) => this.to_bits() == that.to_bits() && these == those,
            (Reading::Indexed(this), Reading::Indexed(that)) => this == that,
            (
                Reading::Part {
                    member: this,
                    part: this_part,
                },
                Reading::Part {
                    member: that,
                    part: that_part,
                },
            ) => {
                this_part == that_part && Reading::Interface(*this).same(&Reading::Interface(*that))
            }
            (Reading::Method(this), Reading::Method(that)) => {
                Reading::Interface(*this).same(&Reading::Interface(*that))
            }
            (Reading::Class(this), Reading::Class(that)) => {
                this.owner.mangled_name == that.owner.mangled_name && this.name() == that.name()
            }
            (Reading::Interface(this), Reading::Interface(that)) => {
                this.owner.mangled_name == that.owner.mangled_name
                    && match (this.kind, that.kind) {
                        (MemberKind::Property(_), MemberKind::Property(_)) => true,
                        (MemberKind::Method(this, _), MemberKind::Method(that, _)) => this == that,
                        _ => false,
                    }
            }
            _ => false,
        }
    }
}

/// How the values of a receiver read one of its fields
/// (`field_read_groups`).
pub(super) enum FieldRead<'l> {
    /// The plain read: the one group of objects, by name.
    Plain,
    /// Decided by the value.
    ByValue(Groups<'l>),
    /// A primitive the receiver may hold reads it in no way the lowering
    /// knows.
    Unread,
}

/// The values of a receiver that one tag holds, and how they read the
/// member.
pub(super) struct Group<'l> {
    pub(super) tag: Tag,
    /// How the group's values are told apart from the values of the
    /// groups after it of the same tag.
    pub(super) test: Test<'l>,
    /// The checker's types of the values, in the union's order.
    pub(super) types: Vec<TypeId>,
    pub(super) reading: Reading<'l>,
    /// Whether the group's test admits values of the receiver of no type of
    /// `types`: an array held at the object type of a group after it, which
    /// `Array.isArray` puts among the arrays (INT-131).
    pub(super) admits: bool,
}

impl<'l> Group<'l> {
    /// The class whose instances the group holds ([`Test::Class`]).
    pub(super) fn class(&self) -> Option<&'l TypeSymbol> {
        match self.test {
            Test::Class(class) => Some(class),
            Test::Tag | Test::Array | Test::Bytes => None,
        }
    }
}

/// What proves that a held receiver viewed as a group's values is one of
/// them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Proof {
    /// The group's test, which the chain runs.
    Test,
    /// The receiver's type, where every other group's test failed.
    Types,
}

/// The run-time test of a group's values beside the values of the groups
/// after it of the same tag.
#[derive(Clone, Copy)]
pub(super) enum Test<'l> {
    /// `typeof` of the group's tag alone: no group after it holds values
    /// of its tag.
    Tag,
    /// `instanceof` of the class whose instances the group holds (and its
    /// subclasses' that no group before it holds, INT-065): a group of
    /// [`Reading::Class`].
    Class(&'l TypeSymbol),
    /// `Array.isArray`, the host's test of an array (INT-120): the arrays
    /// (a regex match array too) of a value whose other objects read their
    /// elements another way.
    Array,
    /// `instanceof Uint8Array`, the contract's `InstanceOf` of the
    /// prelude's byte array (INT-120).
    Bytes,
}

impl Test<'_> {
    /// Whether the two tell the same values apart.
    fn same(self, other: Self) -> bool {
        match (self, other) {
            (Test::Tag, Test::Tag) | (Test::Array, Test::Array) | (Test::Bytes, Test::Bytes) => {
                true
            }
            (Test::Class(this), Test::Class(that)) => this.mangled_name == that.mangled_name,
            _ => false,
        }
    }

    /// The place of the test among those of one tag: the tag's own, which
    /// every value passes, last.
    fn rank(self) -> u8 {
        match self {
            Test::Class(_) => 0,
            Test::Bytes => 1,
            Test::Array => 2,
            Test::Tag => 3,
        }
    }
}

/// The read of the field `name` of `receiver`.
fn field_access(receiver: ExprId, name: &Ident) -> TypedExprKind {
    TypedExprKind::FieldAccess {
        private_name: None,
        receiver,
        name: name.clone(),
    }
}

/// How the values of one group read a member that two of them read as
/// `one` and as `next`: that way where it is the same; of arrays (or byte
/// arrays, `test`) that name one method, through a part of an
/// intersection or not, the method of the interface; of two methods read
/// as values, only tested, either's; by name otherwise, as JavaScript
/// reads the property off whatever object the value is.
fn joined_reading<'l>(one: Reading<'l>, next: Reading<'l>, test: Test<'l>) -> Reading<'l> {
    if one.same(&next) {
        return one;
    }
    let member = |reading: Reading<'l>| match reading {
        Reading::Interface(member) | Reading::Part { member, .. } => Some(member),
        _ => None,
    };
    if let (Test::Array | Test::Bytes, Some(this), Some(that)) = (test, member(one), member(next))
        && Reading::Interface(this).same(&Reading::Interface(that))
    {
        return Reading::Interface(this);
    }
    if matches!((one, next), (Reading::Method(_), Reading::Method(_))) {
        return one;
    }
    Reading::Field
}

impl<'l> Lowerer<'l, '_> {
    /// The values the receiver `receiver` may hold, each with its tag:
    /// its apparent union's members, and each primitive that TypeScript
    /// assigns to an object member (`"abc"` at `{ length: number }`,
    /// D-234), which reads its members through its own interface; a type
    /// parameter's values are its bound's. `None` where the check recorded
    /// no type of the receiver. The receiver's union has as many members as
    /// the checker made, each looked at once.
    pub(super) fn receiver_values(&mut self, receiver: Node) -> Option<Vec<(TypeId, Tag)>> {
        let receiver_ty = self
            .expression_facts(super::expressions::skip_parentheses(self.ast, receiver))
            .map(|facts| facts.ty)?;
        let viewed = self.receiver_view_of(receiver).unwrap_or(receiver_ty);
        Some(self.values_of(viewed))
    }

    /// [`Self::receiver_values`] of a receiver of the checker's type
    /// `receiver_ty`, which no node of the source reads (a value a
    /// pattern takes apart, `patterns`).
    pub(super) fn values_of(&mut self, receiver_ty: TypeId) -> Vec<(TypeId, Tag)> {
        // A utility type over a type parameter holds the values of the
        // utility at the parameter's base constraint (`utility_view`,
        // I-429), which the receiver is viewed as.
        let receiver_ty = self.utility_view(receiver_ty).unwrap_or(receiver_ty);
        // (Less the members no value is of, as TypeScript reads a member
        // off the type, `getReducedApparentType`: `Options & { kind: "a" }`
        // of a discriminated union is its one member of the kind.)
        let receiver_ty = self.checker.get_reduced_type(receiver_ty);
        let apparent = self.checker.get_apparent_type_exported(receiver_ty);
        let apparent = self.checker.get_reduced_type(apparent);
        let constituents: Vec<TypeId> = match &self.checker.ty(apparent).data {
            // (The `symbol` of `keyof T`'s constraint is no value of a
            // program, `narrowing`'s `without_key_symbol`; a declared one
            // is refused where it is written.)
            TypeData::Union(union) => union
                .union_or_intersection
                .types
                .iter()
                .copied()
                .filter(|member| *member != self.checker.es_symbol_type)
                .collect(),
            _ => vec![receiver_ty],
        };
        let primitives = self.primitive_tags();
        let mut values = Vec::with_capacity(constituents.len());
        for constituent in constituents {
            let tag = self.tag_of(constituent);
            values.push((constituent, tag));
            if tag == Tag::Object {
                let holder = self.checker.get_apparent_type_exported(constituent);
                for (primitive, primitive_tag) in primitives {
                    if self.is_related(primitive, holder) {
                        values.push((primitive, primitive_tag));
                    }
                }
            }
        }
        values
    }

    /// The part of `ty` that is an array or a byte array, of an intersection
    /// of it with a primitive (the `string & any[]` that `Array.isArray`
    /// narrows a string to, I-848): no primitive value is one, so every
    /// value that is reads its members as the array.
    pub(super) fn array_of_no_primitive(&mut self, ty: TypeId) -> Option<TypeId> {
        let TypeData::Intersection(intersection) = &self.checker.ty(ty).data else {
            return None;
        };
        let parts = intersection.union_or_intersection.types.to_vec();
        if !parts
            .iter()
            .any(|part| self.checker.ty(*part).flags.intersects(PRIMITIVE_FLAGS))
        {
            return None;
        }
        parts
            .into_iter()
            .find(|part| !matches!(self.kind_test(*part), Test::Tag | Test::Class(_)))
    }

    /// How a value of the intersection `ty` that `Array.isArray` narrows a
    /// value of a utility over a primitive's bound to (`Readonly<T> &
    /// unknown[]` of a `T extends string[] | string`) reads a member the
    /// string and the array both have (`o.length`), which TypeScript types
    /// by both: the value is an array, and reads it through that part's
    /// view. `None` for any other type and member.
    fn narrowed_array_reading(&mut self, ty: TypeId, name: &str, used: Use) -> Option<Reading<'l>> {
        let part = self.array_part(ty)?;
        let view = self.utility_parts_view(ty)?;
        let of_no_primitive = self
            .union_members(view)
            .into_iter()
            .any(|member| self.array_of_no_primitive(member).is_some());
        if !of_no_primitive {
            return None;
        }
        let property = self
            .checker
            .get_property_of_type_exported(part, &crate::sources::port_text(name));
        if property.is_nil() {
            return None;
        }
        let member = self.interface_member(property)?;
        // (A member TypeScript types as no array's is, `o.length` of a `{ [K
        // in keyof T]: () => string } & unknown[]`, is none it reads.)
        let own = self.member_type_of(part, name);
        let read = self.member_type_of(ty, name);
        if own.is_nil() || read.is_nil() {
            return None;
        }
        self.checker.begin_query();
        if !self.checker.is_type_assignable_to(own, read) {
            return None;
        }
        match (member.kind, used) {
            (MemberKind::Property(_), Use::Read) | (MemberKind::Method(..), Use::Call) => {
                Some(Reading::Part { member, part })
            }
            (MemberKind::Method(..), Use::Read) => Some(Reading::Method(member)),
            _ => None,
        }
    }

    /// The primitive that the values of the intersection `ty` are, as `ty`
    /// writes it (`"at"` of an `"at" & unknown[]`), which is what the tree
    /// holds of it.
    pub(super) fn primitive_part(&self, ty: TypeId) -> Option<TypeId> {
        let TypeData::Intersection(intersection) = &self.checker.ty(ty).data else {
            return None;
        };
        let parts = &intersection.union_or_intersection.types;
        parts
            .iter()
            .copied()
            .find(|part| self.checker.ty(*part).flags.intersects(PRIMITIVE_FLAGS))
    }

    /// The checker's primitive types with their tags.
    fn primitive_tags(&self) -> [(TypeId, Tag); 4] {
        [
            (self.checker.string_type, Tag::String),
            (self.checker.number_type, Tag::Number),
            (self.checker.boolean_type, Tag::Boolean),
            (self.checker.bigint_type, Tag::BigInt),
        ]
    }

    /// The groups of the values the receiver `receiver` holds for the
    /// member `name` (see the module documentation), in tag order; `None`
    /// where a value has no way to read it that the lowering knows.
    pub(super) fn member_groups(
        &mut self,
        receiver: Node,
        name: &str,
        used: Use,
    ) -> Option<Vec<Group<'l>>> {
        let values = self.receiver_values(receiver)?;
        let groups = self.groups_of_values(values, name, used)?;
        // (A built-in's method off its own name is its function,
        // `function_values`.)
        if matches!(
            groups.as_slice(),
            [Group {
                reading: Reading::Own { .. },
                ..
            }]
        ) && self.named_receiver(receiver).is_some()
        {
            return None;
        }
        Some(groups)
    }

    /// [`Self::member_groups`] of the values of a receiver of the
    /// checker's type `receiver_ty` (a value a pattern takes apart).
    pub(super) fn member_groups_of(
        &mut self,
        receiver_ty: TypeId,
        name: &str,
        used: Use,
    ) -> Option<Vec<Group<'l>>> {
        let viewed = self
            .utility_view_for(receiver_ty, Some(name))
            .unwrap_or(receiver_ty);
        let values = self.values_of(viewed);
        self.groups_of_values(values, name, used)
    }

    pub(super) fn groups_of_values(
        &mut self,
        values: Vec<(TypeId, Tag)>,
        name: &str,
        used: Use,
    ) -> Option<Vec<Group<'l>>> {
        let primitives = self.primitive_tags();
        // A receiver of several values reads a class's member of each
        // class's instances through that class (`Reading::Class`), told
        // apart by `instanceof`; one value is one class's route's
        // (`classes`), and so are instances of classes that all read the
        // member from one declaration, viewed as its class's instance
        // (`classes`' `union_class_view`, `patterns`' `pattern_class_view`).
        let several = values.len() > 1;
        let by_class = several && !self.one_declaring_class(&values, name);
        let mut groups: Vec<Group<'l>> = Vec::new();
        let mut objects: Vec<(TypeId, Reading<'l>)> = Vec::new();
        let mut mapped_instances: Vec<TypeId> = Vec::new();
        // An element that its own numeric property names, a tuple's or a
        // match array's, beside a class's instance (I-512).
        let declared_element = super::elements::numeric_name_value(name)
            .filter(|_| by_class && self.any_class_reads(&values, name));
        for (value, tag) in values {
            // (A type parameter's value whose bound is one class's instance,
            // `T extends Set<number>` beside a `Set<string>`: that class's
            // instance, its member read through the class, `bound_instance`.)
            let classed = self.bound_instance(value).unwrap_or(value);
            if by_class
                && tag == Tag::Object
                && let Some((class, member)) = self.class_reading(classed, name)
            {
                let reading = Reading::Class(member);
                match groups.iter_mut().find(|group| {
                    group
                        .class()
                        .is_some_and(|held| held.mangled_name == class.mangled_name)
                }) {
                    None => groups.push(Group {
                        tag,
                        test: Test::Class(class),
                        types: vec![value],
                        reading,
                        admits: false,
                    }),
                    // Instances of one class at several instantiations (a
                    // generic class's), which `instanceof` does not tell
                    // apart: one group, its member read through the
                    // class's one view of them (`group_view`).
                    Some(group) => {
                        if !group.reading.same(&reading) {
                            return None;
                        }
                        group.types.push(value);
                    }
                }
                continue;
            }
            // A value of a primitive's tag that is no primitive type (a
            // type parameter whose bound is one, a branded primitive
            // `string & { brand: "id" }`) is that primitive at run time,
            // and reads the member through its interface; a branded
            // primitive is viewed as the primitive, a type parameter
            // through its bound (`viewed_type`).
            let primitive = primitive_of(&primitives, tag)
                .filter(|_| !self.checker.ty(value).flags.intersects(PRIMITIVE_FLAGS));
            // (No value is a primitive and an array: a member of the
            // array's alone, `x.map` of a `string & any[]`, reads none. The
            // primitive's own is a brand's too, `string & ["Id"]`, and is
            // read off the primitive the value is.)
            let mut found = self.reading_of(primitive.unwrap_or(value), name, tag, used);
            if found.is_none_or(|found| matches!(found, Reading::Absent))
                && primitive.is_some()
                && self.array_of_no_primitive(value).is_some()
            {
                // (An optional member of a brand beside the array, `x.b` of a
                // `string & ["Id"] & { b?: 1 }`, is absent of the primitive.)
                let member = self.member_type_of(value, name);
                if found.is_none() || !self.admits_undefined(member) {
                    found = Some(Reading::Unreached);
                }
            }
            // (A method read as a value of an intersection of a utility whose
            // view a name alone reads through, `const { charAt } = o` of an
            // `A<T> & { z?: number }`, `T extends string`, is read by name of
            // the value as it is.)
            if matches!(found, Some(Reading::Method(_)))
                && primitive.is_some()
                && used == Use::Read
                && matches!(self.checker.ty(value).data, TypeData::Intersection(_))
                && self.is_viewed_by_name_only(value)
            {
                objects.push((value, Reading::Field));
                continue;
            }
            let reading = match found {
                Some(reading) => reading,
                None if tag == Tag::Object
                    && let Some(index) = declared_element
                    && self.declares_elements(value) =>
                {
                    Reading::Element {
                        index,
                        bytes: false,
                    }
                }
                // A union's object literal of no such property, which
                // TypeScript normalizes (`(options || {}).a`, D-665).
                None if several && tag == Tag::Object => {
                    self.literal_member_reading(value, name)?
                }
                None => self.narrowed_array_reading(value, name, used)?,
            };
            // A branded primitive's brand (`x.a` of a `string & I`,
            // `b.__brand`, and of a type parameter or a generic
            // intersection whose values are such a primitive: the pin finds
            // no other member a primitive lacks, TS2339) is read as
            // JavaScript reads it on the primitive, `undefined` (I-170),
            // the checker's type of the read too (row `brand-member`,
            // O-135).
            // A member of an array's part (`x.map` of the `string & any[]`
            // that `Array.isArray` narrows a string to) keeps TypeScript's
            // type, which no tree gives with the value `undefined`: refused
            // where the type holds no `undefined`.
            // A member named by an array index (`x[1]` of a `(string & { 1?:
            // string }) | string[]`) is an element, which the union's element
            // route reads (`keyed`, as the base read it): no brand's reading.
            if primitive.is_some()
                && (matches!(reading, Reading::Element { .. })
                    || (several
                        && matches!(reading, Reading::Absent)
                        && crate::element_keys::array_index(name).is_some()))
            {
                return None;
            }
            // (A call of an absent member gives no value: it throws.)
            if matches!(reading, Reading::Absent) && primitive.is_some() && used == Use::Read {
                let member = self.member_type_of(value, name);
                if !self.admits_undefined(member) {
                    return None;
                }
            }
            let value = match primitive {
                Some(primitive)
                    if !self
                        .checker
                        .ty(value)
                        .flags
                        .intersects(TypeFlags::TYPE_PARAMETER) =>
                {
                    self.primitive_part(value).unwrap_or(primitive)
                }
                _ => value,
            };
            // The objects of no class, in the union's order: how one group or
            // several read them is asked of them all (`object_groups`).
            if tag == Tag::Object {
                if by_class {
                    mapped_instances.extend(self.mapped_instance(value));
                }
                objects.push((value, reading));
                continue;
            }
            match groups.iter_mut().find(|group| group.tag == tag) {
                None => groups.push(Group {
                    tag,
                    test: Test::Tag,
                    types: vec![value],
                    reading,
                    admits: false,
                }),
                Some(group) if group.reading.same(&reading) => group.types.push(value),
                // (Two methods of one name read as values, only tested.)
                Some(group)
                    if matches!(
                        (&group.reading, &reading),
                        (Reading::Method(_), Reading::Method(_))
                    ) =>
                {
                    group.types.push(value);
                }
                Some(_) => return None,
            }
        }
        // A read-only view of a class's instance (`Readonly<Set<number>>`)
        // may be the instance, which `instanceof` does not tell from one at
        // other type arguments beside it (`Set<string>`): the class's group
        // is viewed as holding both. (A value that is no instance is its
        // object's.)
        for instance in mapped_instances {
            let Some((class, member)) = self.class_reading(instance, name) else {
                continue;
            };
            let reading = Reading::Class(member);
            let own = groups.iter_mut().find(|group| {
                group
                    .class()
                    .is_some_and(|held| held.mangled_name == class.mangled_name)
            });
            if let Some(group) = own {
                if group.reading.same(&reading) && !group.types.contains(&instance) {
                    group.types.push(instance);
                }
                continue;
            }
            // (One of a class that extends another group's, whose `instanceof`
            // it passes too: tested before it, `in_test_order`.)
            let passes_another = groups.iter().any(|group| {
                group
                    .class()
                    .is_some_and(|held| self.is_instance_extending(instance, held))
            });
            if passes_another {
                groups.push(Group {
                    tag: Tag::Object,
                    test: Test::Class(class),
                    types: vec![instance],
                    reading,
                    admits: false,
                });
            }
        }
        let objects = self.object_groups(objects, used)?;
        // (An array that is an instance of a class too, which `instanceof`
        // narrowed one to beside another value it did: the class's test
        // comes first and leaves no such array, INT-230, I-1437.)
        if groups.iter().any(|group| group.class().is_some())
            && objects.iter().flat_map(|group| &group.types).any(|ty| {
                matches!(self.kind_test(*ty), Test::Array | Test::Bytes)
                    && self.lowers_to_class_instance(*ty)
            })
        {
            return None;
        }
        groups.extend(objects);
        Some(self.in_test_order(groups))
    }

    /// Whether a value of `values` reads its member `name` through its
    /// class ([`Self::class_reading`]): one look a value.
    fn any_class_reads(&mut self, values: &[(TypeId, Tag)], name: &str) -> bool {
        values.iter().any(|(value, tag)| {
            let classed = self.bound_instance(*value).unwrap_or(*value);
            *tag == Tag::Object && self.class_reading(classed, name).is_some()
        })
    }

    /// Whether a value of `ty` (of a type variable, its bound's) is an array
    /// whose type declares elements as properties: a tuple, or a regex match
    /// array (its `0`).
    fn declares_elements(&mut self, ty: TypeId) -> bool {
        let apparent = self.checker.get_apparent_type_exported(ty);
        self.checker.is_tuple_type_exported(apparent)
            || matches!(self.lower_type_of_members(apparent),
                Ok(Some(lowered)) if lowered.is_regexp_match_array())
    }

    /// The groups of the values `objects` of no class that a union's
    /// objects hold, each with its reading: one group where every value
    /// reads the member one way. Otherwise a read is one group's, by its
    /// name, which the back end finds on whatever object the value is (an
    /// object's field, an interface's own, a built-in's method: the
    /// function JavaScript reads off the prototype); so is a call of the
    /// functions fields hold. A call that some value takes as an
    /// interface's method is made by kind (INT-131): the byte arrays' and
    /// the arrays' by their run-time tests ([`Test::Bytes`],
    /// [`Test::Array`]), whose method the call names with its parameters'
    /// defaults, and the other objects', which no test tells apart, by
    /// name. `None` where none is an array or a byte array, nor a
    /// namespace-like built-in (`NumberConstructor`, whose methods read no
    /// `this`): `own_calls`' plain rule reads the member off the objects and
    /// passes the receiver (I-441).
    fn object_groups(
        &mut self,
        objects: Vec<(TypeId, Reading<'l>)>,
        used: Use,
    ) -> Option<Vec<Group<'l>>> {
        let method =
            |reading: &Reading<'l>| matches!(reading, Reading::Interface(_) | Reading::Part { .. });
        let one_way = objects
            .iter()
            .zip(objects.iter().skip(1))
            .all(|((_, one), (_, next))| one.same(next));
        let by_kind =
            used == Use::Call && !one_way && objects.iter().any(|(_, reading)| method(reading));
        let mut families: Vec<(Test<'l>, Vec<(TypeId, Reading<'l>)>)> = Vec::new();
        for (value, reading) in objects {
            // (An array whose intersection's other part declares the member
            // over the array's own calls it by name: no method.)
            let test = if by_kind && method(&reading) {
                self.kind_test(value)
            } else {
                Test::Tag
            };
            match families.iter_mut().find(|(held, _)| held.same(test)) {
                Some((_, values)) => values.push((value, reading)),
                None => families.push((test, vec![(value, reading)])),
            }
        }
        let named = |reading: &Reading<'l>| {
            matches!(reading, Reading::Interface(member) | Reading::Part { member, .. }
                if PropertyRead::of(member.owner) == Some(PropertyRead::Constant))
        };
        if by_kind
            && families.iter().all(|(test, values)| {
                matches!(test, Test::Tag) && !values.iter().any(|(_, reading)| named(reading))
            })
        {
            return None;
        }
        // (An interface over an array that is a byte array too, which no
        // value is: its view as the interface is no kind's, INT-230, I-1440.)
        if families
            .iter()
            .filter(|(test, _)| !matches!(test, Test::Tag))
            .flat_map(|(_, values)| values)
            .any(|(value, _)| self.is_byte_array_and_interface(*value))
        {
            return None;
        }
        let others: Vec<TypeId> = families
            .iter()
            .filter(|(test, _)| matches!(test, Test::Tag))
            .flat_map(|(_, values)| values.iter().map(|(value, _)| *value))
            .collect();
        let mut groups = Vec::with_capacity(families.len());
        for (test, values) in families {
            let admits = self.admits_others(test, &others);
            let mut values = values.into_iter();
            let Some((first, mut reading)) = values.next() else {
                continue;
            };
            let mut types = vec![first];
            for (value, next) in values {
                types.push(value);
                reading = joined_reading(reading, next, test);
            }
            groups.push(Group {
                tag: Tag::Object,
                test,
                types,
                reading,
                admits,
            });
        }
        Some(groups)
    }

    /// The run-time test that tells the values of the object type `value`
    /// (of a type parameter, its bound's) apart from other objects by their
    /// kind: a byte array's, an array's (a tuple's, a regex match array's),
    /// of an intersection its part's; [`Test::Tag`], none, for any other.
    pub(super) fn kind_test(&mut self, value: TypeId) -> Test<'l> {
        let apparent = self.checker.get_apparent_type_exported(value);
        let parts = match &self.checker.ty(apparent).data {
            TypeData::Intersection(intersection) => {
                intersection.union_or_intersection.types.to_vec()
            }
            _ => vec![apparent],
        };
        for part in parts {
            if self.is_byte_array_type(part) {
                return Test::Bytes;
            }
            if self.is_array_kind(part) {
                return Test::Array;
            }
        }
        Test::Tag
    }

    /// Whether `ty` is an intersection of a byte array and an interface that
    /// extends an array (`interface I extends Array<string> { … }`).
    fn is_byte_array_and_interface(&mut self, ty: TypeId) -> bool {
        let TypeData::Intersection(intersection) = &self.checker.ty(ty).data else {
            return false;
        };
        let parts = intersection.union_or_intersection.types.to_vec();
        parts.iter().any(|part| self.is_byte_array_type(*part))
            && parts.iter().any(|part| {
                self.is_array_kind(*part) && !self.checker.is_array_or_tuple_type(*part)
            })
    }

    /// Whether a value of `ty` is an array: an array's or a tuple's type, or
    /// an interface that extends one (a regex match array).
    fn is_array_kind(&mut self, ty: TypeId) -> bool {
        self.checker.is_array_or_tuple_type(ty)
            || self
                .library
                .prelude_type("Array")
                .is_some_and(|array| self.is_instance_of(ty, array))
    }

    /// The groups of the calls of the method `name` of the arrays and byte
    /// arrays `kinds` of a receiver whose other objects are `others`, each
    /// told apart by its run-time test.
    pub(super) fn kind_groups(
        &mut self,
        kinds: &[TypeId],
        name: &str,
        others: &[TypeId],
    ) -> Option<Vec<Group<'l>>> {
        let values = kinds.iter().map(|value| (*value, Tag::Object)).collect();
        let mut groups = self.groups_of_values(values, name, Use::Call)?;
        for group in &mut groups {
            if matches!(group.test, Test::Tag)
                && let Some(value) = group.types.first()
            {
                group.test = self.kind_test(*value);
            }
            group.admits = self.admits_others(group.test, others);
        }
        Some(groups)
    }

    /// Whether the test `test` of a group of arrays or byte arrays may pass
    /// for a value of one of the object types `others`: TypeScript assigns
    /// an array (`any[]`), or a byte array, to it.
    fn admits_others(&mut self, test: Test<'l>, others: &[TypeId]) -> bool {
        let source = match test {
            Test::Array => Some(self.checker.any_array_type),
            Test::Bytes => self.byte_array_type(),
            Test::Tag | Test::Class(_) => None,
        };
        let Some(source) = source.filter(|source| !source.is_nil()) else {
            return false;
        };
        others.iter().any(|other| {
            self.checker.begin_query();
            self.checker.is_type_assignable_to(source, *other)
        })
    }

    /// `groups` in the order of their tests: by tag; within the objects',
    /// each class's before the objects of no class, a subclass's before
    /// its bases' (whose `instanceof` its instances pass too), the byte
    /// arrays' and the arrays' before the others', and the union's order
    /// among the rest.
    pub(super) fn in_test_order(&mut self, groups: Vec<Group<'l>>) -> Vec<Group<'l>> {
        let mut keyed: Vec<((Tag, u8, std::cmp::Reverse<usize>), Group<'l>)> = groups
            .into_iter()
            .map(|group| {
                let depth = group.class().map_or(0, |class| self.class_depth(class));
                (
                    (group.tag, group.test.rank(), std::cmp::Reverse(depth)),
                    group,
                )
            })
            .collect();
        keyed.sort_by_key(|(key, _)| *key);
        keyed.into_iter().map(|(_, group)| group).collect()
    }

    /// Whether `values` are instances of several classes that each read
    /// their member `name` from one declaration (each extends the class
    /// that declares it, none redeclares it): the one class's member, read
    /// through its view. (Instances of one class at several instantiations
    /// are its group's, `class_group_view`.)
    fn one_declaring_class(&mut self, values: &[(TypeId, Tag)], name: &str) -> bool {
        let mut owner: Option<&'l TypeSymbol> = None;
        let mut first: Option<&'l TypeSymbol> = None;
        let mut several = false;
        for (value, tag) in values {
            if *tag != Tag::Object {
                return false;
            }
            let Some((class, member)) = self.class_reading(*value, name) else {
                return false;
            };
            match first {
                None => first = Some(class),
                Some(held) => several |= held.mangled_name != class.mangled_name,
            }
            match owner {
                None => owner = Some(member.owner),
                Some(held) if held.mangled_name == member.owner.mangled_name => {}
                Some(_) => return false,
            }
        }
        // Where one instance of the declaring class holds them all (a
        // generic class's at the instances' type arguments; I-362's
        // subclasses of different instances have none: each its class's).
        let parts: Vec<TypeId> = values.iter().map(|(value, _)| *value).collect();
        let symbol = owner
            .and_then(|owner| self.library.script()?.of_entry(owner))
            .map(|script_type| script_type.symbol);
        several && symbol.is_none_or(|symbol| self.class_view_of_parts(&parts, symbol).is_some())
    }

    /// The class whose instance the value of the checker's type `ty` is,
    /// and its member `name` that the instance reads: a property (a
    /// field, a parameter property, an accessor's) or a method of the
    /// class or of a class it extends. `None` where `ty` is no class's
    /// instance, or the member is none of the class's (a method of
    /// `Object`: the value's interface's).
    pub(super) fn class_reading(
        &mut self,
        ty: TypeId,
        name: &str,
    ) -> Option<(&'l TypeSymbol, ClassMember<'l>)> {
        // (A value the contract writes as no class's instance, an
        // intersection with one written as one object type, `A & { y:
        // number }`, whose member is its own field, is read by name with the
        // objects of no class: `instance_class_entries`.)
        self.instance_class_entry(ty)?;
        let property = self
            .checker
            .get_property_of_type_exported(ty, &crate::sources::port_text(name));
        if property.is_nil() {
            return None;
        }
        let member = self.class_member(property)?;
        if member.is_static() {
            return None;
        }
        // The class of the part that has the member (of an intersection,
        // `this & { … }`, `A & B`, the part whose class declares or
        // inherits it).
        let part = self.class_part(ty, member.owner)?;
        let class = self.instance_class_entry(part)?;
        // A class of the global scope's chain, for the validator.
        self.note_global_class_of(part);
        Some((class, member))
    }

    /// Whether the contract writes a value of the checker's type `ty` as a
    /// class's instance: a class's (`ClassRef`), one refined (`this & { …
    /// }`), or an intersection with such a part; not an object type that
    /// holds the class's members as its own fields.
    pub(super) fn lowers_to_class_instance(&mut self, ty: TypeId) -> bool {
        let Ok(Some(lowered)) = self.lower_type(ty) else {
            return false;
        };
        let mut pending = vec![&lowered];
        // Down the type's labels, refinements and parts: bounded by its size.
        while let Some(next) = pending.pop() {
            match next {
                Type::Alias { ty: inner, .. } | Type::Readonly(inner) => pending.push(inner),
                // (A refined value is a value of both: `this & { … }`, the
                // original's; `A & T`, `T` refined by `A`.)
                Type::Refined { original, ty } => pending.extend([&**original, &**ty]),
                Type::Intersection(parts) => pending.extend(parts.iter()),
                Type::ClassRef { .. } => return true,
                _ => {}
            }
        }
        false
    }

    /// The part of `ty` that is the instance of a class that is `owner` or
    /// extends it: `ty` itself, or a part of its intersection (`this` of
    /// `this & { … }`); `None` where none is.
    pub(super) fn class_part(&mut self, ty: TypeId, owner: &TypeSymbol) -> Option<TypeId> {
        let parts = match &self.checker.ty(ty).data {
            TypeData::Intersection(intersection) => {
                intersection.union_or_intersection.types.to_vec()
            }
            _ => vec![ty],
        };
        parts
            .into_iter()
            .find(|part| self.is_instance_extending(*part, owner))
    }

    /// The groups of the values of `left` that read the property `name`.
    pub(super) fn member_groups_read(&mut self, left: Node, name: &str) -> Option<Groups<'l>> {
        self.member_groups(left, name, Use::Read).map(Groups)
    }

    /// How the values of the receiver `left` read its property `name`:
    /// the one group of objects that read it by name (a field of an
    /// object type or of the script's interface, which no primitive is a
    /// value of) is the plain read's; other groups decide it by the value
    /// (D-234); and where a primitive the receiver may hold reads it in no
    /// way the lowering knows (`toFixed` of a `{ toFixed: … }` holding a
    /// number, read as a value), it is unread, refused as its union form is.
    pub(super) fn field_read_groups(&mut self, left: Node, name: &str) -> FieldRead<'l> {
        match self.member_groups(left, name, Use::Read) {
            // The objects of a union read it by name on the union (a
            // `Record`'s by its index signature beside an object type's
            // field); one object's, as the plain read does.
            Some(groups) => match groups.as_slice() {
                [
                    Group {
                        tag: Tag::Object,
                        reading: Reading::Field,
                        ..
                    },
                ] if !self.is_union_receiver(left) => FieldRead::Plain,
                _ => FieldRead::ByValue(Groups(groups)),
            },
            None if self
                .receiver_values(left)
                .is_some_and(|values| values.iter().any(|(_, tag)| *tag != Tag::Object)) =>
            {
                FieldRead::Unread
            }
            None => FieldRead::Plain,
        }
    }

    /// Whether the checker's apparent type of the receiver `left` is a
    /// union.
    fn is_union_receiver(&mut self, left: Node) -> bool {
        let Some(ty) = self
            .expression_facts(super::expressions::skip_parentheses(self.ast, left))
            .map(|facts| facts.ty)
        else {
            return false;
        };
        // (A utility type over a type parameter holds its view's values,
        // `utility_view`.)
        let ty = self.receiver_view_of(left).unwrap_or(ty);
        let apparent = self.checker.get_apparent_type_exported(ty);
        matches!(self.checker.ty(apparent).data, TypeData::Union(_))
    }

    /// Whether the receiver `left` of the call of the member `callee` may
    /// hold a primitive that calls it through its own interface (D-234):
    /// its values' groups are not the one group of objects.
    pub(super) fn holds_primitive_values(&mut self, left: Node, callee: Node) -> bool {
        let name = self.callee_member_text(callee);
        self.member_groups(left, &name, Use::Call)
            .is_some_and(|groups| groups.iter().any(|group| group.tag != Tag::Object))
    }

    /// The tag of the values of `ty`, a member of a receiver's union: a
    /// primitive's, of an intersection that holds one (a branded string,
    /// `string & { brand: "id" }`) or of a type parameter whose bound is
    /// one, or an object's.
    pub(super) fn tag_of(&mut self, ty: TypeId) -> Tag {
        let of_flags = |flags: TypeFlags| {
            if flags.intersects(TypeFlags::STRING_LIKE) {
                Some(Tag::String)
            } else if flags.intersects(TypeFlags::NUMBER_LIKE) {
                Some(Tag::Number)
            } else if flags.intersects(TypeFlags::BOOLEAN_LIKE) {
                Some(Tag::Boolean)
            } else if flags.intersects(TypeFlags::BIG_INT_LIKE) {
                Some(Tag::BigInt)
            } else {
                None
            }
        };
        if let Some(tag) = of_flags(self.checker.ty(ty).flags) {
            return tag;
        }
        if let TypeData::Intersection(intersection) = &self.checker.ty(ty).data {
            for member in intersection.union_or_intersection.types.iter() {
                if let Some(tag) = of_flags(self.checker.ty(*member).flags) {
                    return tag;
                }
            }
        }
        // A type parameter's values are its bound's (`T extends string`).
        if self
            .checker
            .ty(ty)
            .flags
            .intersects(TypeFlags::TYPE_PARAMETER)
        {
            let bound = self.checker.get_base_constraint_of_type(ty);
            if bound.is_some()
                && let Some(tag) = of_flags(self.checker.ty(bound).flags)
            {
                return tag;
            }
            // A bound that is a branded primitive (`T extends string & {
            // __brand?: "id" }`) is its primitive's (I-170). The bound is no
            // type parameter: one step.
            if bound.is_some()
                && let TypeData::Intersection(intersection) = &self.checker.ty(bound).data
            {
                for member in intersection.union_or_intersection.types.iter() {
                    if let Some(tag) = of_flags(self.checker.ty(*member).flags) {
                        return tag;
                    }
                }
            }
        }
        // A generic intersection's values are its constraint's (`T & { e?:
        // number }`, `T extends string`: a branded string's, I-173). The
        // constraint is no generic type: one step.
        if matches!(self.checker.ty(ty).data, TypeData::Intersection(_))
            && let Some(constraint) = self.generic_constraint(ty)
        {
            return self.tag_of(constraint);
        }
        Tag::Object
    }

    /// Whether the value `receiver` is of a generic intersection whose
    /// values are a primitive's (`T & { e?: number }`, `T extends
    /// string`): its members are read through its view as its
    /// constraint, as a type parameter's value's through its bound's.
    pub(super) fn is_primitive_generic_intersection(&mut self, receiver: Node) -> bool {
        let receiver = super::expressions::skip_parentheses(self.ast, receiver);
        let Some(ty) = self.expression_facts(receiver).map(|facts| facts.ty) else {
            return false;
        };
        self.is_primitive_generic_intersection_type(ty)
    }

    /// [`Self::is_primitive_generic_intersection`] of a value of the
    /// checker's type `ty`.
    pub(super) fn is_primitive_generic_intersection_type(&mut self, ty: TypeId) -> bool {
        // (Its view refines the value's lowered type, a generic value's,
        // as the validator says, `is_generic_value`: a type parameter's
        // refinement, an intersection with one, or the prelude's
        // `NonNullable<T>` of one, INT-050.)
        self.is_generic_intersection(ty)
            && self.tag_of(ty) != Tag::Object
            && matches!(self.lower_type(ty), Ok(Some(lowered)) if super::validate::is_generic_value(&lowered))
    }

    /// Whether a value of the checker's type `ty` is a type parameter's
    /// value made non-nullable (`T & {}`: the type of `t!` of a `t: T`,
    /// which lowers to the prelude's `NonNullable<T>` of a generic value, or
    /// a written `T & {}`, the refinement of `T` by the empty object type)
    /// whose base constraint has members (not the empty object type of a
    /// `T` of no bound): its own lowering holds none of them, so a receiver
    /// of it is viewed through that constraint (`lower_receiver`, I-258).
    pub(super) fn is_non_nullable_generic(&mut self, ty: TypeId) -> bool {
        let Some(constraint) = self.non_nullable_generic_constraint(ty) else {
            return false;
        };
        // A constraint a primitive is a value of (`number[] | string`): its
        // values are told apart by the value (`dispatch`, whose held
        // receiver is viewed through the bound in each branch).
        let members = match &self.checker.ty(constraint).data {
            TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
            _ => vec![constraint],
        };
        members
            .iter()
            .all(|member| self.tag_of(*member) == Tag::Object)
    }

    /// The base constraint of `ty` where a value of it is a type parameter's
    /// value made non-nullable ([`Self::is_non_nullable_generic`], of any
    /// tags): the bound a receiver of it is viewed through, as a held one
    /// is in a dispatch's branches (`hold_receiver`).
    pub(super) fn non_nullable_generic_constraint(&mut self, ty: TypeId) -> Option<TypeId> {
        // (A type parameter's own value is viewed through its bound before
        // this: `generic_constraint` is of a generic intersection here.)
        let constraint = self.generic_constraint(ty)?;
        if self.checker.is_empty_object_type(constraint) {
            return None;
        }
        let non_nullable = match self.lower_type(ty) {
            Ok(Some(Type::AliasRef { mangled, args, .. })) => {
                mangled == mangle::prelude("NonNullable")
                    && matches!(args.as_slice(), [arg] if super::validate::is_generic_value(arg))
            }
            Ok(Some(Type::Refined { original, ty })) => {
                matches!(*original, Type::TypeVar(_))
                    && matches!(*ty, Type::Object { fields, index: None, more_indexes } if fields.is_empty() && more_indexes.is_empty())
            }
            _ => false,
        };
        non_nullable.then_some(constraint)
    }

    /// How a value of `ty`, of the tag `tag`, reads the member `name` for
    /// `used`: through the interface of the global scope it is an
    /// instance of that declares it, or, for an object, by name (a field,
    /// or the function a field holds).
    pub(super) fn reading_of(
        &mut self,
        ty: TypeId,
        name: &str,
        tag: Tag,
        used: Use,
    ) -> Option<Reading<'l>> {
        let apparent = self.checker.get_apparent_type_exported(ty);
        let property = self
            .checker
            .get_property_of_type_exported(apparent, &crate::sources::port_text(name));
        if property.is_nil() {
            let reading = self.reading_without_property(apparent, name, tag, used);
            // Of a generic intersection whose lowering holds no index
            // signature, through its view as its constraint, which does
            // (`x.k` of a `T & { e?: number }`, `T extends Record<string,
            // number>`, I-174).
            if matches!(reading, Some(Reading::Field))
                && used == Use::Read
                && !matches!(self.lower_type_of_members(ty), Ok(Some(lowered)) if self.holds_field(&lowered, name))
                && let Some(through) = self.constraint_field(ty, name)
            {
                return Some(through);
            }
            return reading;
        }
        // A tuple's `length`, which the tuple type declares, is `Array`'s
        // property of the value (D-243, as `lower_tuple_length` reads it);
        // of a type variable's value, its bound's (`i[k].length` of an `I[K]`
        // whose base constraint is a tuple, I-405).
        let tuple = if self
            .checker
            .ty(ty)
            .flags
            .intersects(TypeFlags::TYPE_VARIABLE)
        {
            self.checker.get_base_constraint_of_type(ty)
        } else {
            ty
        };
        if used == Use::Read
            && name == "length"
            && !tuple.is_nil()
            && self.checker.is_tuple_type_exported(tuple)
        {
            let array = self.checker.global_array_type;
            let length = self.checker.get_property_of_type_exported(array, "length");
            return match self.interface_member(length) {
                Some(
                    found @ InterfaceMember {
                        kind: MemberKind::Property(_),
                        ..
                    },
                ) => Some(Reading::Interface(found)),
                _ => None,
            };
        }
        // The apparent type, whose parts a value's members are read
        // through: of a value of a type parameter or of a generic
        // intersection, TypeScript's apparent type of its base constraint
        // (`number[] & { extra?: number }` of a `T & { extra?: number }`,
        // `T extends number[]`, I-173), whose part a view refines the
        // value's own type by (`part_view_type`).
        // A tuple part's own `length` (`t.length` of a `[number, string] & {
        // extra?: number }`), which the tuple type declares: `Array`'s
        // property through the part's view, as a tuple's own is read
        // (I-172, D-264). (A call of it is TypeScript's error: a defence.)
        if used == Use::Read
            && name == "length"
            && let Some(part) = self.tuple_part(apparent)
        {
            let array = self.checker.global_array_type;
            let length = self.checker.get_property_of_type_exported(array, "length");
            return match self.interface_member(length) {
                Some(
                    found @ InterfaceMember {
                        kind: MemberKind::Property(_),
                        ..
                    },
                ) => Some(Reading::Part {
                    member: found,
                    part,
                }),
                _ => None,
            };
        }
        let member = self.interface_member(property);
        let declared = member.filter(|found| self.is_instance_of(apparent, found.owner));
        // A script interface's field that an intersection's part declares
        // (`a` of a `string[] & I`): by name, as the plain read does, and
        // a call of it as the function the field holds (`x.g()`).
        if declared.is_none()
            && used != Use::Callee
            && tag == Tag::Object
            && matches!(self.checker.ty(apparent).data, TypeData::Intersection(_))
            && member.is_some_and(|found| {
                matches!(found.kind, MemberKind::Property(_))
                    && PropertyRead::of(found.owner) == Some(PropertyRead::Field)
            })
        {
            // Of a generic intersection that holds its object part as the
            // type parameter's refinement (`T & { extra?: number }`, `T
            // extends I`), through its view as its base constraint, which
            // holds the field (I-174), for a read and for a call of the
            // function it holds (I-186; review round 3).
            // Of a narrowed `this` held (TypeScript's `this & Other & I`),
            // through the part that declares it (I-476).
            if let Some(ClassThisPart::Property(part)) = self.class_this_part(ty, name, false) {
                return Some(Reading::ConstraintField { part });
            }
            if used != Use::Callee
                && let Some(constraint) = self.generic_constraint(ty)
                && matches!(self.checker.ty(ty).data, TypeData::Intersection(_))
                && matches!(self.lower_type_of_members(ty), Ok(Some(lowered))
                    if matches!(lowered.peel(), Type::Object { fields, index: None, more_indexes }
                        if !fields.contains_key(name) && more_indexes.is_empty()))
            {
                return Some(Reading::ConstraintField { part: constraint });
            }
            return Some(Reading::Field);
        }
        // Any other member of an intersection's part, through the part's
        // view (D-262); of a value of a type parameter or of a generic
        // intersection, a part of its base constraint, through the view
        // of the value as that part (`x.length` of a `T & { extra?: number
        // }`, `T extends number[]`: the bound's view and the part's, I-173).
        if declared.is_none()
            && tag == Tag::Object
            && let Some(found) = member
            && let Some(part) = self.part_of(apparent, found.owner)
        {
            return match (found.kind, used) {
                // A getter (a vtable interface's field is read by name
                // above). A defence: no part of an intersection the tree
                // holds declares a constant or a getter at an array index
                // (a match array's, whose intersections have no lowering).
                (MemberKind::Property(_), Use::Read)
                    if PropertyRead::of(found.owner) == Some(PropertyRead::Getter)
                        && crate::element_keys::array_index(name).is_none() =>
                {
                    Some(Reading::Part {
                        member: found,
                        part,
                    })
                }
                (MemberKind::Method(..), Use::Call) => Some(Reading::Part {
                    member: found,
                    part,
                }),
                // Read as a value, off the prototype as the part's own value
                // reads it (INT-131).
                (MemberKind::Method(submilli_front_end::MemberKey::Named(_), _), Use::Read) => {
                    Some(Reading::Method(found))
                }
                _ => None,
            };
        }
        match (declared, used) {
            (
                Some(
                    found @ InterfaceMember {
                        kind: MemberKind::Property(_),
                        owner,
                    },
                ),
                Use::Read,
            ) => match PropertyRead::of(owner)? {
                // An interface's element at an array index (`m[0]` of a
                // `RegExpMatchArray`, which declares `0`) is read as the
                // element, as the plain element read reads it.
                PropertyRead::Getter if crate::element_keys::array_index(name).is_some() => None,
                PropertyRead::Getter => Some(Reading::Interface(found)),
                PropertyRead::Field => Some(Reading::Field),
                // A constant is a namespace's, which no union holds.
                PropertyRead::Constant => None,
            },
            (
                Some(
                    found @ InterfaceMember {
                        kind: MemberKind::Method(..),
                        ..
                    },
                ),
                Use::Call,
            ) => Some(Reading::Interface(found)),
            // A method read as a value (INT-052): of an interface whose
            // objects hold it (the script's, a caller's, `Console`), the
            // function its object holds, by name, as a property of one is
            // read; of any other, off the value's prototype, where the read
            // is only tested (`read_by_groups`, `keyed`).
            (
                Some(
                    found @ InterfaceMember {
                        kind: MemberKind::Method(submilli_front_end::MemberKey::Named(_), _),
                        owner,
                    },
                ),
                Use::Read,
            ) => match PropertyRead::of(owner)? {
                PropertyRead::Field if super::members::holds_methods_by_name(owner) => {
                    Some(Reading::Field)
                }
                // Of Submilli's own (`Object#toString`, a host object's):
                // off the prototype, as a getter's interface's.
                PropertyRead::Field | PropertyRead::Getter => Some(Reading::Method(found)),
                // A method of an interface of static dispatch, of a value
                // that may be the built-in or another object of the
                // interface (`x.isInteger` of an `x: NumberConstructor`,
                // INT-131): the method the object holds, by name, on its
                // view as an object of the member alone. (Read off the
                // built-in's own name it is `function_values`'.)
                PropertyRead::Constant if super::function_values::is_static_method(owner, name) => {
                    let member = self.member_type_of(ty, name);
                    Some(Reading::Own { ty: member })
                }
                PropertyRead::Constant => None,
            },
            // A property of the script's interface that holds a function
            // is called as the field's value.
            (
                Some(InterfaceMember {
                    kind: MemberKind::Property(_),
                    owner,
                }),
                Use::Call,
            ) if PropertyRead::of(owner) == Some(PropertyRead::Field) => Some(Reading::Field),
            (Some(_), _) => None,
            // A property of a value that holds its properties by name (an
            // object type's, the script's interface's), read as the plain
            // read reads it (`reads_by_name`); a type parameter's values
            // are its bound's. A function's member is no field: a
            // function's `length` is `Function`'s getter (INT-053, D-355),
            // its other members the pin's TS2339; a class instance's
            // property is (`classes`). A type variable's value (a type
            // parameter's, an indexed access's, `i[k]` of an `I[K]`, I-405)
            // holds its base constraint's, as TypeScript's apparent type of
            // it is its base constraint's.
            (None, _) if tag == Tag::Object => {
                let holder = if self
                    .checker
                    .ty(ty)
                    .flags
                    .intersects(TypeFlags::TYPE_VARIABLE)
                    || self.is_bounded_conditional(ty)
                {
                    self.viewed_bound(ty)
                } else {
                    self.interface_bound(ty).unwrap_or(ty)
                };
                if holder.is_nil() {
                    return None;
                }
                match self.lower_type_of_members(holder) {
                    Ok(Some(lowered)) if self.holds_field(&lowered, name) => Some(Reading::Field),
                    // An element or the `length` of a tuple the script's
                    // interface extends, which no interface declares: by
                    // name, as its property access reads it (I-207).
                    Ok(Some(lowered))
                        if self.is_object_interface(&lowered)
                            && matches!(lowered.peel(), Type::InterfaceRef { .. })
                            && self.extends_tuple(holder) =>
                    {
                        Some(Reading::Field)
                    }
                    // A class's instance holds its properties by name, an
                    // accessor's too, which the back end reads through its
                    // getter (`classes`); a method is no field.
                    Ok(Some(lowered))
                        if used != Use::Call && self.class_declares_property(&lowered, name) =>
                    {
                        // Of the value's class, which the validator reads.
                        if let Type::ClassRef { mangled, .. } = lowered.peel() {
                            self.externals
                                .class_fields
                                .insert((mangled.clone(), name.to_string()));
                        }
                        Some(Reading::Field)
                    }
                    // A member an interface of the script inherits from a
                    // class (`size` of an `interface M extends Map<K, V>`),
                    // whose value is any object of its members: by name, a
                    // method the function it finds, as the interface's own
                    // (I-598).
                    Ok(Some(lowered))
                        if self.is_object_interface(&lowered)
                            && matches!(lowered.peel(), Type::InterfaceRef { .. })
                            && self
                                .class_member(property)
                                .is_some_and(|member| !member.is_static()) =>
                    {
                        Some(Reading::Field)
                    }
                    // A field of a generic intersection that its base
                    // constraint declares and the intersection does not
                    // (`a` of a `T & { extra?: number }`, `T extends { a:
                    // number }`): through the value's view as the
                    // constraint (I-174).
                    // So is a call of the function such a field holds (a
                    // method of the constraint's interface, a field of its
                    // object type: `x.m()` of a `T & { e?: number }`, `T
                    // extends M`, I-186, INT-042).
                    // Of a narrowed `this` held (TypeScript's `this & Other
                    // & Third`), whose lowering is the intersection of the
                    // class's instance and the parts: through the part that
                    // declares it, the class's own `this` its instance
                    // (I-476).
                    Ok(Some(_))
                        if used != Use::Callee
                            && let Some(part) = self.class_this_part(ty, name, false) =>
                    {
                        match part {
                            ClassThisPart::Property(part) => {
                                Some(Reading::ConstraintField { part })
                            }
                            // (A method, read as the part's value reads it:
                            // a part is no such intersection, one level.)
                            ClassThisPart::Method(part) => self.reading_of(part, name, tag, used),
                        }
                    }
                    Ok(Some(_)) if used != Use::Callee => self.constraint_field(ty, name),
                    Ok(Some(_)) => None,
                    // A type with no lowering is the read's to refuse,
                    // where it lowers its receiver (a refused
                    // declaration's error is the root).
                    _ => Some(Reading::Field),
                }
            }
            (None, _) => None,
        }
    }

    /// Whether the interface `ty` extends a tuple, itself or by a base.
    fn extends_tuple(&mut self, ty: TypeId) -> bool {
        self.any_base(ty, |lowerer, base| lowerer.checker.is_tuple_type(base))
    }

    /// Whether the interface `ty` extends a class, itself or by a base.
    fn extends_class(&mut self, ty: TypeId) -> bool {
        self.any_base(ty, |lowerer, base| {
            lowerer.instance_class_entry(base).is_some()
        })
    }

    /// Whether `is` holds of the interface `ty` or of a type it extends, by
    /// any number of bases: its base types are finite, and each is looked at
    /// once.
    fn any_base(&mut self, ty: TypeId, is: impl Fn(&mut Self, TypeId) -> bool) -> bool {
        let mut pending = vec![ty];
        let mut seen: rustc_hash::FxHashSet<TypeId> = rustc_hash::FxHashSet::default();
        while let Some(t) = pending.pop() {
            if is(self, t) {
                return true;
            }
            let t = match &self.checker.ty(t).data {
                TypeData::TypeReference(reference) => reference.object.target,
                _ => t,
            };
            if seen.insert(t) {
                pending.extend(self.checker.get_base_types(t));
            }
        }
        false
    }

    /// The first part of the intersection `apparent` that is an instance
    /// of the interface `owner`, whose member a value
    /// of the intersection reads through that part's view. An
    /// intersection of object types is one object type in the tree (O-50,
    /// CD-004), whose members are its own: it has no parts to view.
    pub(super) fn part_of(&mut self, apparent: TypeId, owner: &TypeSymbol) -> Option<TypeId> {
        let TypeData::Intersection(intersection) = &self.checker.ty(apparent).data else {
            return None;
        };
        // (A branded primitive's parts are read by its tag's group, which is
        // a primitive's: this is the objects'.)
        let parts = intersection.union_or_intersection.types.to_vec();
        let lowered = self.lower_type_of_members(apparent).ok()??;
        let mut unlabeled = &lowered;
        while let Type::Alias { ty: inner, .. } | Type::Readonly(inner) = unlabeled {
            unlabeled = inner;
        }
        if !matches!(unlabeled, Type::Intersection(_)) {
            return None;
        }
        parts.into_iter().find(|part| {
            let part_apparent = self.checker.get_apparent_type_exported(*part);
            self.is_instance_of(part_apparent, owner)
        })
    }

    /// The base constraint of `ty` where `ty` is a type parameter or a
    /// generic intersection (an intersection with one, `T & { extra?:
    /// number }`, TypeScript's `isGenericObjectType`): the type whose
    /// members a value of it reads (`number[] & { extra?: number }` for
    /// `T extends number[]`), TypeScript's `getBaseConstraintOfType`;
    /// `None` for any other type, and where the constraint is none, or (a
    /// defence: the checker resolves a base constraint past them) a type
    /// parameter or still generic.
    pub(super) fn generic_constraint(&mut self, ty: TypeId) -> Option<TypeId> {
        let data = self.checker.ty(ty);
        let generic = data.flags.intersects(TypeFlags::TYPE_PARAMETER)
            || (matches!(data.data, TypeData::Intersection(_))
                && self.checker.is_generic_object_type(ty));
        if !generic {
            return None;
        }
        // An intersection with a part of a utility type over a type
        // parameter (`Partial<U> & { t?: 1 }`, I-393) is constrained by the
        // intersection of each such part's view (`utility_view`) and the
        // other parts, as `U & { t?: 1 }` by its bound's.
        let constraint = match self.utility_parts_constraint(ty) {
            Some(constraint) => constraint,
            None => self.checker.get_base_constraint_of_type(ty),
        };
        if constraint.is_nil()
            || self
                .checker
                .ty(constraint)
                .flags
                .intersects(TypeFlags::TYPE_PARAMETER)
            || self.checker.is_generic_object_type(constraint)
        {
            return None;
        }
        Some(constraint)
    }

    /// The type a value of `ty` is read through where `ty` is a utility type
    /// over a type parameter (its `utility_view`) or an intersection with
    /// such a part ([`Self::utility_parts_constraint`]); `None` otherwise.
    pub(super) fn utility_bound(&mut self, ty: TypeId) -> Option<TypeId> {
        self.utility_view(ty)
            .or_else(|| self.utility_parts_constraint(ty))
    }

    /// The intersection of the parts of the intersection `ty`, each part of
    /// a utility type over a type parameter replaced by its view
    /// (`utility_view`); `None` where `ty` is no intersection or no part
    /// is such a utility. `None` too for what `Array.isArray` narrows a
    /// value of a utility to whose view a name alone reads through
    /// (`A<T> & unknown[]`): it is an array, which reads each member of its
    /// own as such ([`Self::narrowed_array_reading`]).
    fn utility_parts_constraint(&mut self, ty: TypeId) -> Option<TypeId> {
        if self.is_viewed_by_name_only(ty) && self.array_part(ty).is_some() {
            return None;
        }
        self.utility_parts_view(ty)
    }

    /// The part of the intersection `ty` that is an array.
    fn array_part(&self, ty: TypeId) -> Option<TypeId> {
        let TypeData::Intersection(intersection) = &self.checker.ty(ty).data else {
            return None;
        };
        let parts = &intersection.union_or_intersection.types;
        parts
            .iter()
            .copied()
            .find(|part| self.checker.is_array_type_exported(*part))
    }

    /// [`Self::utility_parts_constraint`], of any such intersection.
    fn utility_parts_view(&mut self, ty: TypeId) -> Option<TypeId> {
        let TypeData::Intersection(intersection) = &self.checker.ty(ty).data else {
            return None;
        };
        let parts = intersection.union_or_intersection.types.to_vec();
        let mut viewed = Vec::with_capacity(parts.len());
        let mut any = false;
        for part in parts {
            match self.utility_view(part) {
                Some(view) => {
                    any = true;
                    viewed.push(view);
                }
                None => viewed.push(part),
            }
        }
        any.then(|| self.checker.get_intersection_type(&viewed))
    }

    /// Whether `ty` is a generic intersection ([`Self::generic_constraint`])
    /// whose base constraint is known.
    pub(super) fn is_generic_intersection(&mut self, ty: TypeId) -> bool {
        matches!(self.checker.ty(ty).data, TypeData::Intersection(_))
            && self.generic_constraint(ty).is_some()
    }

    /// The tuple part of the intersection `parts` (`[number, string]` of a
    /// `[number, string] & { extra?: number }`), whose `length` JavaScript
    /// reads, the array's, whatever another part declares; `None` where
    /// `parts` is no intersection or has none.
    fn tuple_part(&self, parts: TypeId) -> Option<TypeId> {
        let TypeData::Intersection(intersection) = &self.checker.ty(parts).data else {
            return None;
        };
        intersection
            .union_or_intersection
            .types
            .iter()
            .copied()
            .find(|part| self.checker.is_tuple_type_exported(*part))
    }

    /// How a value of the generic intersection `ty` reads its field
    /// `name` that the intersection's lowering does not hold: through the
    /// value's view as its base constraint, where the constraint's
    /// lowering holds it (I-174); `None` otherwise (a defence: the checker
    /// found the property on the constraint). A type parameter's value
    /// reads its bound's field without it (`reading_of`'s holder).
    fn constraint_field(&mut self, ty: TypeId, name: &str) -> Option<Reading<'l>> {
        let constraint = self.generic_constraint(ty)?;
        match self.lower_type(constraint) {
            Ok(Some(lowered)) if self.holds_field(&lowered, name) => {
                Some(Reading::ConstraintField { part: constraint })
            }
            _ => None,
        }
    }

    /// How a value of the apparent type `apparent` and the tag `tag`
    /// reads `name`, which no property of the type declares: as the
    /// checker reads it then, through the type's applicable index
    /// signature (`getApplicableIndexInfoForName`): an object's by name, a
    /// string's at an array index as its element; and a primitive that has
    /// neither reads `undefined` (JavaScript reads `"abc".foo`, and
    /// `"abc"["1.5"]`, as `undefined`). An object's is read, or called as
    /// the function its field holds, by name; a primitive's call of what it
    /// does not have is a call of `undefined` (a branded primitive's
    /// brand's method, I-184): `Reading::Absent` too.
    fn reading_without_property(
        &mut self,
        apparent: TypeId,
        name: &str,
        tag: Tag,
        used: Use,
    ) -> Option<Reading<'l>> {
        if tag == Tag::Object {
            let index = self
                .checker
                .get_applicable_index_info_for_name(apparent, &crate::sources::port_text(name));
            if index.is_nil() {
                return None;
            }
            // An element of a value read by index (an array's, a tuple's
            // rest's, the prelude's `Uint8Array`'s) at a numeric name,
            // which its number index signature reads (`u[0]` of an `A |
            // number[]`, I-467, or of an `A | Uint8Array`; `u[1.5]` of a
            // `B | number[]`, I-479): the element at the name's number, as
            // the plain read of such a value by that key reads it (no
            // element at a number that is no array index, row
            // `missing-value`); by name no element of one is found.
            if let Some(index) = super::elements::numeric_name_value(name) {
                let bytes = self.is_byte_array_type(apparent);
                if bytes || self.checker.is_array_or_tuple_type(apparent) {
                    return Some(Reading::Element { index, bytes });
                }
            }
            return Some(Reading::Field);
        }
        match used {
            Use::Read => Some(match (tag, crate::element_keys::array_index(name)) {
                (Tag::String, Some(index)) => Reading::Element {
                    index,
                    bytes: false,
                },
                _ => Reading::Absent,
            }),
            // A call of a member a primitive has not (a branded primitive's
            // brand's method, `x.m()` of a `string & I`): JavaScript reads
            // `undefined` and its call throws `TypeError` (INT-042, I-184).
            Use::Call => Some(Reading::Absent),
            Use::Callee => None,
        }
    }

    /// How a value of a union's member `value`, of an object literal's
    /// type (the literal as written: its widened type is none) of no
    /// property `name` and no index signature for it, reads the member:
    /// as `undefined`, which JavaScript finds there, as TypeScript
    /// normalizes the literal against the union's other members
    /// (`createUnionOrIntersectionProperty`: the property's type holds
    /// `undefined` for such a member, `(options || {}).a`, D-665). Beside
    /// objects that read it by name, in one group, the group reads it by
    /// name, which finds no field of such an object (`groups_of_values`).
    /// None for a literal with a spread (TypeScript's `ReadPartial`: the
    /// property is no union's) or a name every object inherits from
    /// `Object.prototype`, which JavaScript reads there (row
    /// `optional-inherited-member-type`, O-176, PRF-007). Asked where
    /// `reading_of` found no reading: an index signature for `name` it
    /// reads by name; a property it found and could not read (a defence:
    /// a literal's own property is a field) stays refused.
    fn literal_member_reading(&mut self, value: TypeId, name: &str) -> Option<Reading<'l>> {
        let apparent = self.checker.get_apparent_type_exported(value);
        let absent = self
            .checker
            .get_property_of_type_exported(apparent, &crate::sources::port_text(name))
            .is_nil();
        (absent && self.is_normalized_literal(apparent, name)).then_some(Reading::Absent)
    }

    /// Whether `value`, a union's member, is an object literal's type of no
    /// property `name` that TypeScript normalizes against the union's other
    /// members ([`Self::literal_member_reading`]'s criterion, of an element
    /// by a literal key, `keyed`'s `read_absent_elements`, I-557).
    pub(super) fn is_literal_absent_member(&mut self, value: TypeId, name: &str) -> bool {
        self.literal_member_reading(value, name).is_some()
    }

    /// Whether `apparent`, a union's member of no property `name` and no
    /// index signature for it (the caller asked), is an object literal's
    /// type that TypeScript normalizes against the union's other members,
    /// reading `name` as `undefined` there ([`Self::literal_member_reading`]).
    fn is_normalized_literal(&self, apparent: TypeId, name: &str) -> bool {
        let flags = self.checker.ty(apparent).object_flags;
        flags.intersects(ObjectFlags::OBJECT_LITERAL)
            && !flags.intersects(ObjectFlags::CONTAINS_SPREAD)
            && !crate::absent_member_rules::OBJECT_PROTOTYPE_NAMES.contains(&name)
    }

    /// The read `node` (`x.m`) of a member that is not one interface's
    /// own for every value of the receiver, of the type `ty` (`None`: the
    /// checker's), or its refusal for `why`.
    pub(super) fn lower_read_by_value(
        &mut self,
        node: Node,
        why: NotOneInterface,
        ty: Option<Type>,
    ) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        let left = node.expression(ast);
        let name = self.ident(node.name(ast))?;
        let Some(groups) = self.member_groups(left, &name.name, Use::Read) else {
            return Err(self.refuse_member_not_of_one_interface(node, why));
        };
        self.read_by_groups(node, left, name, Groups(groups), ty)
    }

    /// `groups`, the groups of a read of the member `name` whose value is
    /// kept, with each primitive's method off its prototype (`x.charAt` of a
    /// `string | HasCharAt`) read by name, on the view of the primitive as
    /// an object of the member alone (`Reading::Own`), where an object of
    /// the receiver holds the member in a field: the back end finds the
    /// built-in's function there, as JavaScript does, and binds the
    /// receiver its call gives. Where every value is a built-in's the read
    /// is CD-020 (a)'s, as the read off a plain one.
    pub(super) fn methods_by_name(
        &mut self,
        mut groups: Vec<Group<'l>>,
        name: &str,
    ) -> Vec<Group<'l>> {
        if !groups.iter().any(|group| group.reading.reads_field()) {
            return groups;
        }
        for group in &mut groups {
            if !matches!(group.reading, Reading::Method(_)) || group.tag == Tag::Object {
                continue;
            }
            let mut members = Vec::with_capacity(group.types.len());
            for ty in &group.types {
                members.push(self.member_type_of(*ty, name));
            }
            if members.iter().any(|member| member.is_nil()) {
                continue;
            }
            group.reading = Reading::Own {
                ty: self.checker.get_union_type(&members),
            };
        }
        groups
    }

    /// The read `node` of the property `name` of the value `left`, whose
    /// values read it as `groups` say, of the type `ty` (`None`: the
    /// checker's): one group's read, or the dispatch over them.
    pub(super) fn read_by_groups(
        &mut self,
        node: Node,
        left: Node,
        name: Ident,
        groups: Groups<'l>,
        ty: Option<Type>,
    ) -> Step<(TypedExprKind, Type)> {
        let mut groups = groups.0;
        // A method read as a value off a value's prototype is lowered where
        // the read is only tested (`function_values`, INT-052).
        if groups
            .iter()
            .any(|group| matches!(group.reading, Reading::Method(_)))
            && !self.is_only_tested(node)
        {
            // The callee of a call that is not dispatched as one (`x.m!(…)`
            // whose values call no one way, a group with no such member
            // among them): the member, as its call is refused. (A `?.` call
            // its dispatch tests is the chain's, which leaves the call to the
            // dispatch wherever it is in the chain, I-394: no such callee is
            // read as a value.)
            if self.is_called(node) {
                let why = if self.is_union_receiver(left) {
                    NotOneInterface::Union
                } else {
                    NotOneInterface::ObjectType
                };
                return Err(self.refuse_member_not_of_one_interface(node, why));
            }
            groups = self.methods_by_name(groups, &name.name);
        }
        if groups
            .iter()
            .any(|group| matches!(group.reading, Reading::Method(_)))
            && !self.is_only_tested(node)
        {
            return Err(self.refuse_method_value(node));
        }
        // A class's method read as a value: JavaScript's unbound method,
        // refused as the class's route refuses it (`classes`), whichever
        // group has it.
        // (A built-in's method only tested is its function that throws:
        // `is_tested_builtin_method`.)
        if let Some((owner, method)) = groups.iter().find_map(|group| match &group.reading {
            Reading::Class(
                member @ ClassMember {
                    owner,
                    kind: ClassMemberKind::Method(method, _),
                    ..
                },
            ) if !self.is_tested_builtin_method(node, member) => Some((*owner, *method)),
            _ => None,
        }) {
            return Err(self.refuse_class_method_value(node, &owner.name, method));
        }
        let ty = self.access_type(node, ty)?;
        if let [group] = groups.as_slice() {
            return match group.reading {
                Reading::Field => {
                    let (receiver, _) = self.lower_receiver(left)?;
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
                Reading::Interface(found) => {
                    let (receiver, _) = self.lower_receiver(left)?;
                    let ty = super::members::declared_where_generic(found.owner, &name.name, ty);
                    let kind = self.interface_read(receiver, found.owner, name);
                    Ok((kind, ty))
                }
                Reading::Part { member, part } => {
                    self.view_as_part(left, part);
                    let (receiver, _) = self.lower_receiver(left)?;
                    let ty = super::members::declared_where_generic(member.owner, &name.name, ty);
                    let kind = self.interface_read(receiver, member.owner, name);
                    Ok((kind, ty))
                }
                Reading::ConstraintField { part } => {
                    self.view_as_part(left, part);
                    let (receiver, _) = self.lower_receiver(left)?;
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
                // A branded primitive's brand, which its primitive has not
                // (`undefined`) or holds as an element (I-170): the receiver
                // held for its effect, and the one group's branch.
                // A method read as a value too: the receiver held for its
                // effect.
                // Instances of one class at several instantiations (a
                // generic class's): the receiver held, and viewed as the
                // class's one view of them.
                // A narrowed `this` of no subclass declaring the member: its
                // own property, held (`narrowed_this`).
                Reading::Absent
                | Reading::Unreached
                | Reading::Own { .. }
                | Reading::Element { .. }
                | Reading::Method(_)
                | Reading::Class(_) => self.read_dispatched(node, left, &name, &groups, ty),
                // A defence: an element's groups are `keyed`'s.
                Reading::Indexed(_) => Err(self.refuse_kind(node)),
            };
        }
        self.read_dispatched(node, left, &name, &groups, ty)
    }

    /// The dispatch of the read `node` of the property `name` of the value
    /// `left` over `groups`, of the type `ty` (a chain of one group's
    /// branch where one group reads it so).
    fn read_dispatched(
        &mut self,
        node: Node,
        left: Node,
        name: &Ident,
        groups: &[Group<'l>],
        ty: Type,
    ) -> Step<(TypedExprKind, Type)> {
        let site = Site {
            node,
            left,
            arguments: Vec::new(),
            used: Use::Read,
            ty,
            callee: None,
            held: None,
            optional: false,
        };
        self.dispatch(&site, groups, &mut |lowerer, group, receiver| {
            lowerer.member_branch(node, name, group, receiver)
        })
    }

    /// The branch of `group` of the read `node` of the property `name`, on
    /// the held receiver viewed as the group's values (`receiver`): as the
    /// group's values read it.
    pub(super) fn member_branch(
        &mut self,
        node: Node,
        name: &Ident,
        group: &Group<'l>,
        receiver: Option<ExprId>,
    ) -> Step<(TypedExprKind, Type)> {
        match group.reading {
            Reading::Absent => return Ok((TypedExprKind::Undefined, Type::Undefined)),
            Reading::Unreached => return self.unreached_read(node),
            // A string's element at an index, a string (row
            // `missing-value` where there is none, INT-010); an array's,
            // of its element type (I-467), with `undefined` where
            // TypeScript's type of the read holds it (`u?.[0]`, the chain's
            // own), at which a missing element is `undefined` (row
            // `missing-value`), as JavaScript reads it.
            Reading::Element { index, .. } => {
                // A defence: a read's branch has its view.
                let Some(receiver) = receiver else {
                    return Err(self.refuse_kind(node));
                };
                let element_ty = match group.tag {
                    Tag::String => Type::String,
                    _ => {
                        let mut member =
                            self.group_member_checker_type(node, &group.types, &name.name)?;
                        if self.expression_facts(node).is_some_and(|facts| {
                            self.checker
                                .maybe_type_of_kind(facts.ty, TypeFlags::UNDEFINED)
                        }) {
                            let undefined = self.checker.undefined_type;
                            member = self.checker.get_union_type(&[member, undefined]);
                        }
                        self.lower_type_at(member, node)?
                    }
                };
                let span = self.span(node)?;
                self.enter(node)?;
                let index = self.push_expr(TypedExprKind::Number(index), span, Type::Number);
                self.leave();
                return Ok((
                    TypedExprKind::IndexAccess {
                        receiver,
                        index: index?,
                    },
                    element_ty,
                ));
            }
            // A method read off the value's prototype, only tested
            // (`read_by_groups`, `keyed`): the function of its type that
            // throws if called; the held receiver has no effect.
            Reading::Method(found) => {
                let read_ty = self.group_member_type(node, &group.types, &name.name)?;
                let kind =
                    self.unbound_method_of_read(node, &read_ty, &found.owner.name, &name.name)?;
                return Ok((kind, read_ty));
            }
            // A built-in class's method only tested, as an interface's
            // (`is_tested_builtin_method`); any other class's method read
            // as a value is refused before the dispatch (`read_by_groups`):
            // a defence.
            Reading::Class(
                member @ ClassMember {
                    kind: ClassMemberKind::Method(..),
                    ..
                },
            ) => {
                if !self.is_tested_builtin_method(node, &member) {
                    return Err(self.refuse_kind(node));
                }
                let read_ty = self.group_member_type(node, &group.types, &name.name)?;
                let kind =
                    self.unbound_method_of_read(node, &read_ty, &member.owner.name, &name.name)?;
                return Ok((kind, read_ty));
            }
            // An own property by name on its view (`own_view`): the
            // view's field, of the access's type.
            Reading::Own { ty } => {
                // A defence: a read's branch has its view.
                let Some(receiver) = receiver else {
                    return Err(self.refuse_kind(node));
                };
                self.externals.fields.insert(name.name.clone());
                let read_ty = self.own_property_type(node, ty)?.read();
                let read = TypedExprKind::FieldAccess {
                    private_name: None,
                    receiver,
                    name: name.clone(),
                };
                if self.admits_undefined(ty) {
                    return Ok((read, read_ty));
                }
                // Of a type that holds no `undefined` (a guard's member,
                // I-373), asserted present, a level below: a guard is held
                // to its body (`predicate_rules`) or is a declaration's,
                // trusted, so only a value it lied of has none. (The view is
                // `own_view`'s, a level deeper under the assertion.)
                self.sink(node, super::narrowed_this::OWN_VIEW_LEVELS, 1)?;
                let span = self.span(node)?;
                self.enter(node)?;
                let read = self.push_expr(read, span, read_ty.clone());
                self.leave();
                return Ok((
                    TypedExprKind::NonNullAssert { value: read? },
                    super::structures::without_undefined(read_ty),
                ));
            }
            Reading::Field
            | Reading::ConstraintField { .. }
            | Reading::Interface(_)
            | Reading::Part { .. }
            | Reading::Class(_) => {}
            // A defence: an element's groups are `keyed`'s.
            Reading::Indexed(_) => return Err(self.refuse_kind(node)),
        }
        let mut read_ty = self.group_member_type(node, &group.types, &name.name)?;
        // A defence: a read's branch has its view.
        let Some(receiver) = receiver else {
            return Err(self.refuse_kind(node));
        };
        if let Reading::Interface(found) | Reading::Part { member: found, .. } = group.reading {
            read_ty = super::members::declared_where_generic(found.owner, &name.name, read_ty);
        }
        let kind = match group.reading {
            Reading::Field | Reading::ConstraintField { .. } => {
                self.externals.fields.insert(name.name.clone());
                TypedExprKind::FieldAccess {
                    private_name: None,
                    receiver,
                    name: name.clone(),
                }
            }
            Reading::Interface(found) | Reading::Part { member: found, .. } => {
                self.interface_read(receiver, found.owner, name.clone())
            }
            // A property of the group's class (an accessor's too, which the
            // back end reads through its getter), on the value viewed as
            // its instance, as the class's route reads it.
            Reading::Class(_) => {
                if let Some(class) = group.class() {
                    self.externals
                        .class_fields
                        .insert((class.mangled_name.clone(), name.name.clone()));
                }
                TypedExprKind::FieldAccess {
                    private_name: None,
                    receiver,
                    name: name.clone(),
                }
            }
            Reading::Absent => TypedExprKind::Undefined,
            Reading::Own { .. }
            | Reading::Unreached
            | Reading::Element { .. }
            | Reading::Indexed(_)
            | Reading::Method(_) => {
                return Err(self.refuse_kind(node));
            }
        };
        Ok((kind, read_ty))
    }

    /// The branch of a read or a call at `node` of a group that holds no value
    /// ([`Reading::Unreached`]): `undefined!`, its operand a level below.
    pub(super) fn unreached_read(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        let span = self.span(node)?;
        self.enter(node)?;
        let value = self.push_expr(TypedExprKind::Undefined, span, Type::Undefined);
        self.leave();
        Ok((TypedExprKind::NonNullAssert { value: value? }, Type::Never))
    }

    /// The read of the property `name` of `receiver` through the getter
    /// of the interface `owner` of the global scope (a group's reading is
    /// a getter's: a vtable interface's property is a field).
    pub(super) fn interface_read(
        &mut self,
        receiver: ExprId,
        owner: &TypeSymbol,
        name: Ident,
    ) -> TypedExprKind {
        self.externals
            .properties
            .insert((owner.mangled_name.clone(), name.name.clone()));
        TypedExprKind::InterfacePropertyAccess {
            receiver,
            iface: owner.mangled_name.clone(),
            name,
        }
    }

    /// The call `node` of the member `callee` (`x.m(…)`) that is not one
    /// interface's own method for every value of the receiver: one
    /// group's call, or the dispatch over them; where the values have no
    /// call the lowering knows, the refusal for `why` (`None`: of a callee
    /// that is no name).
    pub(super) fn lower_call_by_value(
        &mut self,
        node: Node,
        callee: Node,
        why: Option<NotOneInterface>,
    ) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        let left = callee.expression(ast);
        let name = self.callee_member_ident(callee)?;
        let groups = match self.member_groups(left, &name.name, Use::Call) {
            // `Object`'s member of arrays beside other objects, some of which
            // may only inherit it: `Object`'s method on every one, where each
            // has it of `Object`'s type (`own_calls`, I-470); by kind
            // otherwise.
            Some(groups)
                if self.is_object_member(&name.name)
                    && groups
                        .iter()
                        .any(|group| matches!(group.test, Test::Array | Test::Bytes)) =>
            {
                let on_object = self.own_plain_call_groups(callee)?.filter(|own| {
                    own.iter().any(|group| {
                        group.tag == Tag::Object && matches!(group.reading, Reading::Interface(_))
                    })
                });
                Some(on_object.unwrap_or(groups))
            }
            Some(groups) => Some(groups),
            // Objects that hold it by name in ways no one call names, one
            // an interface's method (`own_calls`, I-441).
            None => self.own_plain_call_groups(callee)?,
        };
        let Some(groups) = groups else {
            return Err(match why {
                Some(why) => self.refuse_member_not_of_one_interface(callee, why),
                None => self.refuse(node, "a call of a callee that is not a name"),
            });
        };
        self.call_by_groups(node, callee, groups)
    }

    /// The name of the member the callee `callee` reads, at the node that
    /// names it ([`Self::member_name`]): a property access's name, or of an
    /// element access the property its key names (`elements`'
    /// `member_key`: a literal's, or one of one literal type that is no
    /// literal, `o[k]` of a `const k = "m"`, I-270), where it names one.
    pub(super) fn callee_member_ident(&mut self, callee: Node) -> Step<Ident> {
        if callee.kind(self.ast) == SyntaxKind::ElementAccessExpression
            && let Some((name, _)) = self.member_key(callee)?
        {
            return Ok(name);
        }
        self.ident(self.member_name(callee))
    }

    /// The text of [`Self::callee_member_ident`], the one criterion of the
    /// member a callee names; the node's own text where its span is past
    /// the source's (a defence: a callee's node is the source's).
    pub(super) fn callee_member_text(&mut self, callee: Node) -> String {
        match self.callee_member_ident(callee) {
            Ok(name) => name.name,
            Err(_) => crate::sources::literal_text(self.member_name(callee).text(self.ast)),
        }
    }

    /// The call `node` of the member `callee` of a value whose values call
    /// it as `groups` say: one group's call, or the dispatch over them.
    pub(super) fn call_by_groups(
        &mut self,
        node: Node,
        callee: Node,
        groups: Vec<Group<'l>>,
    ) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        let left = callee.expression(ast);
        let name_node = self.member_name(callee);
        let name = self.callee_member_ident(callee)?;
        let mut calls = Vec::with_capacity(groups.len());
        for group in &groups {
            if let Some(method) = group_method(group.reading, name_node) {
                let signature = self.resolved_signature(node);
                calls.push(GroupCall::Method(
                    self.called_method(node, &method, signature)?,
                ));
                continue;
            }
            calls.push(match group.reading {
                // A field's function, read by name or through the value's
                // view as its constraint (I-186), as the read reads it.
                Reading::Field | Reading::ConstraintField { .. } => GroupCall::Field,
                // A class's property that holds a function, read on the
                // value viewed as the class's instance, then called; so is
                // a narrowed `this`'s own property, on its view.
                // (So is the function an element holds, by its index.)
                Reading::Class(_) | Reading::Own { .. } | Reading::Element { .. } => {
                    GroupCall::Field
                }
                Reading::Absent => GroupCall::Absent,
                Reading::Unreached => GroupCall::Unreached,
                // A defence: a call's groups read methods or fields, or
                // none (`reading_of`).
                Reading::Interface(_)
                | Reading::Part { .. }
                | Reading::Indexed(_)
                | Reading::Method(_) => {
                    return Err(self.refuse_kind(node));
                }
            });
        }
        // A defence: the pin rejects type arguments to a callee of no type
        // parameter (TS2558); a field's function type decides it at its
        // call (`closure_call`).
        let generic = calls.iter().find_map(|call| match call {
            GroupCall::Method(method) if !method.generics().is_empty() => Some(method),
            GroupCall::Method(_) | GroupCall::Field | GroupCall::Absent | GroupCall::Unreached => {
                None
            }
        });
        let field = calls.iter().any(|call| matches!(call, GroupCall::Field));
        if generic.is_none() && !field && !node.type_arguments(ast).is_empty() {
            return Err(self.refuse_kind(node));
        }
        // One group: its call, the receiver first (a value whose type is
        // a declaration refused elsewhere is that error's). A group that
        // has no such member is dispatched, as its read is: the receiver
        // and the arguments held, then its branch; so is a narrowed
        // `this`'s own property alone (`narrowed_this`), read on its view;
        // and arrays that call one method, some through a part of their
        // intersection (`(number[] & { e?: number }) | string[]`), on the
        // view that holds them all (`built_in_view`).
        if let ([group], [call]) = (groups.as_slice(), calls.as_slice())
            && !matches!(call, GroupCall::Absent | GroupCall::Unreached)
            && !matches!(group.test, Test::Array | Test::Bytes)
            && !matches!(group.reading, Reading::Own { .. })
        {
            return match call {
                GroupCall::Method(method) => {
                    if let Reading::Part { part, .. } = group.reading {
                        self.view_as_part(left, part);
                    }
                    let (receiver, _) = self.lower_receiver(left)?;
                    let facts = self.parameter_facts(method.params());
                    let args = self.bind_arguments(
                        node,
                        method.params(),
                        &facts,
                        None,
                        GenericDefaults::Refused,
                    )?;
                    let signature = self.resolved_signature(node);
                    // (Before the call's type, as `lower_method_call`
                    // has them. No program tells the order here: the one
                    // method of such a receiver that passes a type
                    // argument, `Response#json<T>`, has it as its result.)
                    let type_args = self.method_type_arguments(node, method, signature)?;
                    let ty = self.recorded_type(node)?;
                    let call = self.method_call(
                        node,
                        method,
                        signature,
                        receiver,
                        args,
                        &facts,
                        (type_args, ty.clone()),
                    )?;
                    Ok((call, ty))
                }
                // A defence: dispatched below.
                GroupCall::Absent | GroupCall::Unreached => Err(self.refuse_kind(node)),
                // The field's read, as a property read is lowered (where
                // the checker narrowed it, at the narrowed function type),
                // then its call.
                GroupCall::Field => {
                    // (A field of a type parameter's type, viewed through its
                    // bound, as `lower_receiver` views such a value; of a
                    // generic intersection's, through its constraint, as a
                    // callee of one is, `callees`.)
                    let ((callee_read, callee_ty), reached) =
                        match self.generic_intersection_callee(callee) {
                            Some(ty) => {
                                self.reach(|lowerer| lowerer.lower_intersection_callee(callee, ty))?
                            }
                            None => self.reach(|lowerer| lowerer.lower_receiver(callee))?,
                        };
                    if let Some(call) =
                        self.overloaded_field_call(node, callee, (callee_read, &callee_ty))?
                    {
                        return Ok(call);
                    }
                    // A union of function types is called through the
                    // call's signature (`callees`, INT-042).
                    let signature = self.resolved_signature(node);
                    let ((callee_read, callee_ty), reached) =
                        self.reach_view(reached, |lowerer| {
                            let read = (callee_read, callee_ty, reached);
                            lowerer.view_as_signature(node, callee, read, signature)
                        })?;
                    // A value of an interface with a call signature (a
                    // function held at it, INT-053): through that.
                    if let Some(call) =
                        self.interface_signature_call(node, callee_read, &callee_ty, signature)?
                    {
                        return Ok(call);
                    }
                    let (callee_read, callee_ty) =
                        self.at_passed_arguments(node, (callee_read, callee_ty), reached)?;
                    let kind =
                        self.closure_call(node, callee_read, &callee_ty, &name.name, None, None)?;
                    let ty = self.recorded_type(node)?;
                    Ok((kind, ty))
                }
            };
        }
        // A generic method among the groups of a dispatch: each group's
        // call has the type arguments of the call, and the result of the
        // method of its own values at them (`group_signature`, INT-042).
        let type_arguments = match generic {
            Some(_) => Some(self.union_call_type_arguments(node)?),
            None => None,
        };
        let ty = self.recorded_type(node)?;
        // A field's function is read before the arguments are evaluated,
        // as JavaScript reads a callee (`EvaluateCall`): held first.
        let callee_field = groups
            .iter()
            .any(|group| group.reading.holds_callee())
            .then(|| name.clone());
        let site = Site {
            node,
            left,
            arguments: self.call_arguments(node),
            used: Use::Call,
            ty,
            callee: callee_field,
            held: None,
            optional: self.chains.is_dispatched(node),
        };
        let callee_node = callee;
        let site_ty = site.ty.clone();
        self.dispatch(&site, &groups, &mut |lowerer, group, receiver| {
            let found = groups.iter().zip(&calls).find(|(candidate, _)| {
                candidate.tag == group.tag && candidate.test.same(group.test)
            });
            // A defence: each group has its call.
            let Some((_, call)) = found else {
                return Err(lowerer.refuse_kind(node));
            };
            let held = lowerer.dispatch_state.held.clone();
            match (call, receiver) {
                (GroupCall::Method(method), Some(receiver)) => {
                    let call_ty = group.admits.then_some(&site_ty);
                    lowerer.held_method_call(
                        node,
                        (method, group, &name.name),
                        (type_arguments.as_deref(), call_ty),
                        receiver,
                        &held,
                    )
                }
                (GroupCall::Field, None) => {
                    lowerer.held_field_call(node, callee_node, group, &name, &held)
                }
                (GroupCall::Unreached, None) => lowerer.unreached_read(node),
                (GroupCall::Absent, None) => {
                    lowerer.absent_call(node, left, group.tag, &name, &held)
                }
                // A defence: a method's branch has its view, a field's call
                // its held callee.
                _ => Err(lowerer.refuse_kind(node)),
            }
        })
    }

    /// Runs `f` with `callee` as the held field function of the call
    /// being built and `receiver` as its held receiver, which
    /// [`Self::held_field_call`] reads (a call by a key of several names,
    /// `keyed_calls`, holds them itself), each restored after.
    pub(super) fn with_held_callee<T>(
        &mut self,
        receiver: &HeldReceiver,
        callee: Option<Temporary>,
        f: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let saved_callee = std::mem::replace(&mut self.dispatch_state.callee, callee);
        let saved_receiver = std::mem::replace(
            &mut self.dispatch_state.receiver,
            Some(receiver.temporary.clone()),
        );
        let result = f(self);
        self.dispatch_state.callee = saved_callee;
        self.dispatch_state.receiver = saved_receiver;
        result
    }

    /// Runs `f` with `name` as the name an own property's view reads
    /// (`DispatchState::own_name`), restored after.
    pub(super) fn with_own_name<T>(&mut self, name: &str, f: impl FnOnce(&mut Self) -> T) -> T {
        let saved = self.dispatch_state.own_name.replace(name.to_string());
        let result = f(self);
        self.dispatch_state.own_name = saved;
        result
    }

    /// The call `node` (of the callee `callee_node`) of the function the
    /// field `name` of the values of `group` holds, held before the
    /// arguments (`dispatch_state.callee`, asserted present: TypeScript is
    /// told it is, or the branch is the key's that names it), with the
    /// held receiver as `this` and the held arguments `held`, at the
    /// current level.
    pub(super) fn held_field_call(
        &mut self,
        node: Node,
        callee_node: Node,
        group: &Group<'l>,
        name: &Ident,
        held: &[Temporary],
    ) -> Step<(TypedExprKind, Type)> {
        // An optional field's function, which TypeScript is
        // told is present (`x.m!(…)`, a narrowed `x.m(…)`;
        // TS2722 otherwise), is of the type it holds: the held
        // callee is asserted present (I-211, INT-052).
        let member = self.group_member_checker_type(node, &group.types, &name.name)?;
        let member = self.checker.get_non_nullable_type(member);
        let field_ty = self.lower_type_at(member, node)?;
        let (callee, reached) = self.reach(|lowerer| lowerer.held_callee(node, &field_ty))?;
        // A field of a type parameter's type (or a generic
        // intersection's) is called through its bound, as
        // `lower_receiver` views such a value (I-215).
        let (callee, field_ty, reached) =
            self.held_callee_through_bound(node, (callee, field_ty, reached), member)?;
        // A field that holds an overloaded function a package declares, or
        // a value of several function types the program writes, where no one
        // of them has the call (`overload_sets`): the first by `Object`'s
        // call signature, which has no `this` to pass and it reads none; the
        // second viewed as the call's signature, by which the receiver is
        // passed, as below.
        let by_object = self.overload_by_object(node, callee_node, &field_ty)?;
        let (callee, field_ty, reached) = match (by_object, self.resolved_signature(node)) {
            (Some(call), _) if self.is_of_package_functions(member) => {
                let object = (&call.signature, &call.generics);
                return self.object_call(
                    node,
                    (callee_node, callee),
                    object,
                    ObjectSignature::Call,
                    Some(held),
                );
            }
            // (The view would pass no type arguments.)
            (Some(call), _) if !call.generics.is_empty() => {
                return Err(self.refuse_property_call(node, &name.name, &field_ty));
            }
            (Some(_), Some(signature)) => {
                let span = self.span(node)?;
                let ((view, viewed), reached) = self.reach_view(reached, |lowerer| {
                    lowerer.signature_view(node, span, (callee, reached), signature)
                })?;
                (view, viewed, reached)
            }
            (_, _) => (callee, field_ty, reached),
        };
        // A union of function types is called through the
        // signature of the group's member (`callees`, INT-042).
        // (A union of function types TypeScript makes no one signature of,
        // `((x: 1) => number) | ((x: 1, y?: string) => number)`, through the
        // call's own, which each takes, I-446.)
        let signature = match self.only_call_signature(member) {
            Some(signature) => Some(signature),
            None => self.union_member_call_signature(node, member),
        };
        let ((callee, callee_ty), reached) = self.reach_view(reached, |lowerer| {
            let read = (callee, field_ty, reached);
            lowerer.view_as_signature(node, callee_node, read, signature)
        })?;
        // A value of an interface with a call signature (a
        // function held at it, INT-053): viewed as the group's
        // signature's function type, so that its call passes
        // the receiver (below; the interface's `MethodCall`
        // has no `this` to pass, I-271).
        let ((callee, callee_ty), reached) = self.reach_view(reached, |lowerer| {
            lowerer.interface_signature_view(node, (callee, callee_ty, reached), signature)
        })?;
        // Through a cast that passes arguments past the member's
        // parameters (I-416): viewed as the cast's signature's function
        // type, which the member's is assignable to (the cast's view,
        // `casts`), so that its call passes every argument.
        let ((callee, callee_ty), reached) = self.reach_view(reached, |lowerer| {
            lowerer.cast_field_view(node, (callee, callee_ty, reached))
        })?;
        let Type::Function { generics, ret, .. } = callee_ty.peel() else {
            return Err(self.refuse_property_call(node, &name.name, &callee_ty));
        };
        let call_ty = self.field_call_result(node, member, generics, ret)?;
        // JavaScript calls the function with the receiver it
        // was read off as `this` (a built-in method an array
        // holds at an object type, a class's method: I-271),
        // which the dispatch holds: passed after the callee,
        // before the arguments (CD-020 (b)).
        // A defence: a dispatch holds its receiver.
        let Some(held_receiver) = self.dispatch_state.receiver.clone() else {
            return Err(self.refuse_kind(node));
        };
        let this = self.receiver_read(node, Some(&held_receiver))?;
        let (callee, callee_ty) = self.at_passed_arguments(node, (callee, callee_ty), reached)?;
        let kind = self.closure_call(node, callee, &callee_ty, &name.name, Some(held), this)?;
        Ok((kind, call_ty))
    }

    /// The call `node` of `callee`, the value of a field that holds an
    /// overloaded function, of the lowered type `callee_ty`, where that is
    /// one of `Object`'s call signature (`overload_sets`); `None` for any
    /// other. (A dispatch's is [`Self::held_field_call`]'s.)
    fn overloaded_field_call(
        &mut self,
        node: Node,
        callee_node: Node,
        (callee, callee_ty): (ExprId, &Type),
    ) -> Step<Option<(TypedExprKind, Type)>> {
        let Some(call) = self.overload_by_object(node, callee_node, callee_ty)? else {
            return Ok(None);
        };
        self.object_call(
            node,
            (callee_node, callee),
            (&call.signature, &call.generics),
            ObjectSignature::Call,
            None,
        )
        .map(Some)
    }

    /// The signature the call `node` calls the group's member of the
    /// checker's type `member` by, where `member` is a union of function
    /// types TypeScript makes no one signature of (its members' signatures
    /// differ, `((x: 1) => number) | ((x: 1, y?: string) => number)`): the
    /// cast's, of a call through a cast that passes arguments past the
    /// member's parameters (`CastCallView::fields_at`), else the checker's
    /// signature of the call; where each member is of one call signature,
    /// of no type parameters, assignable to it and taking each of its
    /// parameters (contravariance, `casts`' `takes_parameters_of`), so the
    /// view of the value as its function type needs no test (I-446). `None`
    /// otherwise. (The clauses are a defence: a cast's signature is one the
    /// whole member is assignable to, `casts`' `cast_call`, and TypeScript's
    /// union signature intersects its members' parameters; a part of
    /// overloads or type parameters is refused before, STC0036's rule or
    /// the union call's.) As many relations as the union's members.
    fn union_member_call_signature(&mut self, node: Node, member: TypeId) -> Option<SignatureId> {
        let target = self
            .cast_calls
            .get(&node)
            .and_then(|view| view.fields_at)
            .or_else(|| self.resolved_signature(node))?;
        if !self.checker.sig(target).type_parameters.is_empty() {
            return None;
        }
        let TypeData::Union(union) = &self.checker.ty(member).data else {
            return None;
        };
        let parts = union.union_or_intersection.types.to_vec();
        let target_ty = self.checker.get_or_create_type_from_signature(target);
        let takes = parts.into_iter().all(|part| {
            let signatures = self
                .checker
                .get_signatures_of_type_exported(part, SignatureKind::CALL);
            let [signature] = signatures.as_slice() else {
                return false;
            };
            let signature = *signature;
            self.checker.sig(signature).type_parameters.is_empty()
                && self.checker.is_type_assignable_to(part, target_ty)
                && self.takes_parameters_of(signature, target)
        });
        takes.then_some(target)
    }

    /// The held field function `callee` of the call `node`, of the lowered
    /// type `callee_ty`, built at the current level and entered `reached`
    /// levels below it: where the call is through a cast that passes
    /// arguments past the member's parameters (`CastCallView::fields_at`,
    /// I-416), a `Cast` with no check to the cast's signature's function
    /// type, a level above it (TypeScript's assignability of the member's
    /// type to the cast's proves it); as it is otherwise.
    fn cast_field_view(
        &mut self,
        node: Node,
        (callee, callee_ty, reached): (ExprId, Type, u32),
    ) -> Step<(ExprId, Type)> {
        let Some(cast) = self.cast_calls.get(&node).and_then(|view| view.fields_at) else {
            return Ok((callee, callee_ty));
        };
        let Some(viewed) = self.lower_signature_type(cast, node)? else {
            // A defence: the cast's signature is of no type parameters
            // (`cast_call_signature`).
            return Err(self.refuse_kind(node));
        };
        if viewed == callee_ty {
            return Ok((callee, callee_ty));
        }
        let span = self.span(node)?;
        // The value sinks a level below the cast.
        self.sink(node, reached, 1)?;
        self.externals.cast_field_views.insert(callee);
        let cast = self.push_expr(
            TypedExprKind::Cast {
                value: callee,
                target_ty: viewed.clone(),
                check: None,
            },
            span,
            viewed.clone(),
        )?;
        Ok((cast, viewed))
    }

    /// The call `node` of the method `method`, the member `name` of the
    /// values of `group`, on the held receiver's view
    /// `receiver`, with the held arguments `held`, bound by the group's
    /// signature of the method (a generic one's at `type_arguments`, the
    /// call's), of that signature's result, or of `call_ty` where the group
    /// admits an array of another type ([`Group::admits`]), which gives what
    /// its own elements are.
    pub(super) fn held_method_call(
        &mut self,
        node: Node,
        (method, group, name): (&Method<'l>, &Group<'l>, &str),
        (type_arguments, call_ty): (Option<&[TypeId]>, Option<&Type>),
        receiver: ExprId,
        held: &[Temporary],
    ) -> Step<(TypedExprKind, Type)> {
        let resolved = self.resolved_signature(node);
        let method = &self.called_method(node, method, resolved)?;
        let signature = self.group_signature(node, method, (group, name), type_arguments)?;
        let held = HeldArguments {
            temps: held,
            signature,
        };
        let facts = self.parameter_facts(method.params());
        let args = self.bind_arguments(
            node,
            method.params(),
            &facts,
            Some(&held),
            GenericDefaults::Refused,
        )?;
        let type_args = self.method_type_arguments(node, method, Some(signature))?;
        let call_ty = match call_ty {
            Some(call_ty) => call_ty.clone(),
            None => {
                let result = self.checker.get_return_type_of_signature(signature);
                self.lower_type_at(result, node)?
            }
        };
        let call = self.method_call(
            node,
            method,
            Some(signature),
            receiver,
            args,
            &facts,
            (type_args, call_ty.clone()),
        )?;
        Ok((call, call_ty))
    }

    /// Whether every value of the receiver of the member `callee` (`x.m`)
    /// calls it as a method of an interface (or of a part of its
    /// intersection), by the groups a call of it is dispatched over: a
    /// method its values all have, which a non-null assertion around it
    /// does not change (`v.toString!()` of a `string | number`, INT-042).
    pub(super) fn groups_call_methods(&mut self, callee: Node) -> bool {
        let ast = self.ast;
        // (A private name is a class's, refused at its declaration, INT-130:
        // no group reads one.)
        let name = self.callee_member_text(callee);
        let Some(groups) = self.member_groups(callee.expression(ast), &name, Use::Call) else {
            return false;
        };
        groups.iter().all(|group| {
            matches!(
                group.reading,
                Reading::Interface(InterfaceMember {
                    kind: MemberKind::Method(..),
                    ..
                }) | Reading::Part {
                    member: InterfaceMember {
                        kind: MemberKind::Method(..),
                        ..
                    },
                    ..
                }
            )
        })
    }

    /// Whether the values of the receiver of the member `callee` are
    /// instances of classes that each have it as a method (`c.m()` of an
    /// `A | B`, INT-065): the dispatch calls each class's method on the
    /// held receiver, by its name.
    pub(super) fn groups_call_class_methods(&mut self, callee: Node) -> bool {
        let ast = self.ast;
        let name = self.callee_member_text(callee);
        let Some(groups) = self.member_groups(callee.expression(ast), &name, Use::Call) else {
            return false;
        };
        !groups.is_empty()
            && groups.iter().all(|group| {
                matches!(
                    group.reading,
                    Reading::Class(ClassMember {
                        kind: ClassMemberKind::Method(..),
                        ..
                    })
                )
            })
    }

    /// Whether the values of the receiver of the member `callee` (`x.m`)
    /// call it as a method of an interface (one group at least) or as the
    /// function a field holds (one group at least), by the groups a call of
    /// it is dispatched over: under a non-null assertion, a method some
    /// values have and others hold in an optional field (`x.toFixed!(1)`
    /// of a `number | { toFixed?: … }`, I-211), whose field the call
    /// asserts present where it reads it (`hold_callee`).
    pub(super) fn groups_call_methods_and_fields(&mut self, callee: Node) -> bool {
        let ast = self.ast;
        let name = self.callee_member_text(callee);
        let Some(groups) = self.member_groups(callee.expression(ast), &name, Use::Call) else {
            return false;
        };
        let method = |reading: &Reading<'l>| {
            matches!(
                reading,
                Reading::Interface(InterfaceMember {
                    kind: MemberKind::Method(..),
                    ..
                }) | Reading::Part {
                    member: InterfaceMember {
                        kind: MemberKind::Method(..),
                        ..
                    },
                    ..
                }
            )
        };
        let field = |reading: &Reading<'l>| {
            matches!(reading, Reading::Field | Reading::ConstraintField { .. })
        };
        groups
            .iter()
            .all(|group| method(&group.reading) || field(&group.reading))
            && groups.iter().any(|group| method(&group.reading))
            && groups.iter().any(|group| field(&group.reading))
    }

    /// Whether the values of the receiver of the member `callee` are
    /// objects that call it as a class's method (one group at least) or as
    /// the function a field holds (one group at least: an object type's
    /// method or property, a class's field), by the groups a call of it is
    /// dispatched over (`o.m()` of an `{ m(): number } | A`): the dispatch
    /// holds the member by its name, so a key of one literal type that is
    /// no literal (`o[k]()`, I-375) is run after the receiver, as `o.m()`'s
    /// route takes it.
    pub(super) fn groups_call_class_methods_and_fields(&mut self, callee: Node) -> bool {
        let ast = self.ast;
        let name = self.callee_member_text(callee);
        let Some(groups) = self.member_groups(callee.expression(ast), &name, Use::Call) else {
            return false;
        };
        let class_method = |reading: &Reading<'l>| {
            matches!(
                reading,
                Reading::Class(ClassMember {
                    kind: ClassMemberKind::Method(..),
                    ..
                })
            )
        };
        groups
            .iter()
            .all(|group| class_method(&group.reading) || group.reading.reads_field())
            && groups.iter().any(|group| class_method(&group.reading))
            && groups.iter().any(|group| group.reading.reads_field())
    }

    /// Whether the callee `callee` is an element access by a key that names
    /// an element (`u[0]()`), some values of whose receiver call it as a
    /// class's method and any other as the function a field or an element
    /// holds, by the groups a call of it is dispatched over (I-515): the
    /// dispatch calls it, as it does a member of any other name.
    pub(super) fn calls_class_method_by_index(&mut self, callee: Node) -> bool {
        // (The callee of a `?.()` that tests a missing read may be the local
        // that holds it, I-3566: no element access.)
        if callee.kind(self.ast) != SyntaxKind::ElementAccessExpression
            || !matches!(self.member_key(callee), Ok(Some(_)))
        {
            return false;
        }
        let name = self.callee_member_text(callee);
        if super::elements::numeric_name_value(&name).is_none() {
            return false;
        }
        let left = callee.expression(self.ast);
        let Some(groups) = self.member_groups(left, &name, Use::Call) else {
            return false;
        };
        let class_method = |group: &Group<'l>| {
            matches!(
                group.reading,
                Reading::Class(ClassMember {
                    kind: ClassMemberKind::Method(..),
                    ..
                })
            )
        };
        groups
            .iter()
            .all(|group| class_method(group) || group.reading.holds_callee())
            && groups.iter().any(class_method)
    }

    /// Whether some values of the receiver of the member `callee` call it
    /// as a method of an interface and others as a class's, and any other
    /// as the function a field holds (`o.at(0)` of a `number[] | A`,
    /// INT-131), by the groups a call of it is dispatched over.
    pub(super) fn groups_call_methods_of_kinds(&mut self, callee: Node) -> bool {
        let ast = self.ast;
        let name = self.callee_member_text(callee);
        let Some(groups) = self.member_groups(callee.expression(ast), &name, Use::Call) else {
            return false;
        };
        let (mut of_interface, mut of_class) = (false, false);
        for group in &groups {
            match &group.reading {
                Reading::Interface(InterfaceMember {
                    kind: MemberKind::Method(..),
                    ..
                })
                | Reading::Part {
                    member:
                        InterfaceMember {
                            kind: MemberKind::Method(..),
                            ..
                        },
                    ..
                } => of_interface = true,
                Reading::Class(ClassMember {
                    kind: ClassMemberKind::Method(..),
                    ..
                }) => of_class = true,
                reading if reading.reads_field() => {}
                _ => return false,
            }
        }
        of_interface && of_class
    }

    /// Whether the call `call` of a `?.` (`h.at?.(1)`) calls a member that
    /// some values of its receiver have as a method of an interface and
    /// others hold in a field ([`Self::groups_call_methods_and_fields`]), or as
    /// a class's method and others in an element (`u[0]?.()`, I-515):
    /// a method is no function a value holds that the `?.` could test, so
    /// the call's dispatch tests the field where its group reads it
    /// (`chains`, I-349).
    pub(super) fn is_optional_dispatched_call(&mut self, call: Node) -> bool {
        let ast = self.ast;
        if call.kind(ast) != crate::prelude::SyntaxKind::CallExpression
            || call.question_dot_token(ast).is_nil()
        {
            return false;
        }
        let mut callee = super::expressions::skip_parentheses(ast, call.expression(ast));
        // (Under a `satisfies` or a cast to its own type, or a cast to
        // another whose call is the member's (I-395), which the call's
        // route steps through. Down the source: bounded by its size.)
        while let Some(operand) = self
            .transparent_operand(callee)
            .or_else(|| self.viewed_cast_member(callee))
        {
            callee = super::expressions::skip_parentheses(ast, operand);
        }
        let named = match callee.kind(ast) {
            crate::prelude::SyntaxKind::PropertyAccessExpression => true,
            crate::prelude::SyntaxKind::ElementAccessExpression => {
                self.names_member_by_key(callee) || self.names_member_by_key_name(callee)
            }
            _ => false,
        };
        // (A call by a key of several names one of which a field holds,
        // `keyed_calls`.)
        (named && self.groups_call_methods_and_fields(callee))
            || (callee.kind(ast) == crate::prelude::SyntaxKind::ElementAccessExpression
                && (self.calls_key_name_fields(call, callee)
                    || self.calls_class_method_by_index(callee)))
    }

    /// Whether the callee of the call `node` is under a non-null assertion
    /// (`x.m!(…)`, inside the wrappers its route steps through too), which
    /// asserts the field it reads present, where it reads it (O-42).
    fn asserts_callee(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let mut callee = super::expressions::skip_parentheses(ast, self.callee_of(node));
        // (Through a `satisfies`, a cast to its own type and a cast whose
        // call is the member's, which the call's route steps through, to a
        // `!` inside them: `(d.m! as F)?.()`. Down the source: bounded by
        // its size.)
        loop {
            if callee.kind(ast) == crate::prelude::SyntaxKind::NonNullExpression {
                return true;
            }
            match self
                .transparent_operand(callee)
                .or_else(|| self.viewed_cast_member(callee))
            {
                Some(operand) => callee = super::expressions::skip_parentheses(ast, operand),
                None => return false,
            }
        }
    }

    /// The branch of the call `node` of the member `name` for the values
    /// of `left` of the tag `tag`, which have no such member (a branded
    /// primitive's brand's method, I-184): JavaScript reads `undefined`
    /// and its call throws `TypeError`, after the receiver and the
    /// arguments (`held`), which the dispatch holds first. The tree says
    /// so: `undefined` held at the member's type or `undefined`, and the
    /// call of it asserted present, which throws JavaScript's `TypeError`
    /// (O-42), a level below the branch.
    fn absent_call(
        &mut self,
        node: Node,
        left: Node,
        tag: Tag,
        name: &Ident,
        held: &[Temporary],
    ) -> Step<(TypedExprKind, Type)> {
        let member = self.absent_member_type(node, left, tag, &name.name)?;
        let callee_ty = self.lower_type_at(member, node)?;
        let Type::Function { generics, ret, .. } = callee_ty.peel() else {
            return Err(self.refuse_property_call(node, &name.name, &callee_ty));
        };
        let call_ty = self.field_call_result(node, member, generics, ret)?;
        let span = self.span(node)?;
        let held_ty = Type::union(vec![callee_ty.clone(), Type::Undefined]);
        self.enter(node)?;
        let built = self.absent_call_in(node, span, name, held, (&callee_ty, held_ty));
        self.leave();
        let (stmt, call) = built?;
        let call = self.push_expr(call, span, call_ty.clone())?;
        Ok((
            TypedExprKind::Sequence {
                stmts: vec![stmt],
                result: call,
            },
            call_ty,
        ))
    }

    /// The held `undefined` and the call of it of [`Self::absent_call`], a
    /// level below its branch.
    fn absent_call_in(
        &mut self,
        node: Node,
        span: Span,
        name: &Ident,
        held: &[Temporary],
        (callee_ty, held_ty): (&Type, Type),
    ) -> Step<(StmtId, TypedExprKind)> {
        self.enter(node)?;
        let undefined = self.push_expr(TypedExprKind::Undefined, span, Type::Undefined);
        self.leave();
        let temp = self.temporary(CALLEE_TEMPORARY, span);
        let stmt = self.push_stmt(
            TypedStmtKind::Const {
                name: temp.clone(),
                ty: held_ty.clone(),
                value: undefined?,
                doc: None,
            },
            span,
        )?;
        let temporary = Temporary {
            name: temp,
            ty: held_ty,
        };
        self.enter(node)?;
        let asserted = self.enter(node).and_then(|()| {
            let read = self.read_temporary(span, &temporary);
            self.leave();
            read
        });
        let asserted = asserted.and_then(|value| {
            self.push_expr(
                TypedExprKind::NonNullAssert { value },
                span,
                callee_ty.clone(),
            )
        });
        self.leave();
        let call = self.closure_call(node, asserted?, callee_ty, &name.name, Some(held), None)?;
        Ok((stmt, call))
    }

    /// The checker's type of the member `name` of the values of `left`
    /// of the tag `tag` that have it by their type and not at run time
    /// (a branded primitive's brand: `m` of a `string & I`).
    fn absent_member_type(&mut self, node: Node, left: Node, tag: Tag, name: &str) -> Step<TypeId> {
        let values = self.receiver_values(left).unwrap_or_default();
        let mut members = Vec::new();
        for (value, value_tag) in values {
            if value_tag != tag {
                continue;
            }
            let member = self.member_type_of(value, name);
            if !member.is_nil() {
                members.push(member);
            }
        }
        // A defence: TypeScript lets a call name a member its values have
        // by their type.
        if members.is_empty() {
            return Err(self.refuse_kind(node));
        }
        Ok(self.checker.get_union_type(&members))
    }

    /// The held callee of a dispatched call (`#callee_n`, of the field's
    /// function type or `undefined`) in the branch of the objects that hold
    /// the function, asserted present (it is: their test chose the branch),
    /// a level below the call, its read one below the assertion.
    fn held_callee(&mut self, node: Node, field_ty: &Type) -> Step<ExprId> {
        let Some(temp) = self.dispatch_state.callee.clone() else {
            // A defence: a call with a field's group holds its callee.
            return Err(self.refuse_kind(node));
        };
        let span = self.span(node)?;
        self.enter(node)?;
        let asserted = self.enter(node).and_then(|()| {
            let read = self.read_temporary(span, &temp);
            self.leave();
            read
        });
        let asserted = asserted.and_then(|value| {
            self.push_expr(
                TypedExprKind::NonNullAssert { value },
                span,
                field_ty.clone(),
            )
        });
        self.leave();
        asserted
    }

    /// The held callee `callee` of a group's call `node` of a field of the
    /// checker's type `member`, of the lowered type `field_ty`, built at
    /// the current level and entered `reached` levels below it: where
    /// `member` is a type parameter's (or a generic intersection's), viewed
    /// through its bound, a `Cast` with no check a level above it, as
    /// `lower_receiver` views a type parameter's value (I-215); as it is
    /// otherwise. Gives the callee, its type and the levels it reaches.
    fn held_callee_through_bound(
        &mut self,
        node: Node,
        (callee, field_ty, reached): (ExprId, Type, u32),
        member: TypeId,
    ) -> Step<(ExprId, Type, u32)> {
        if !self.is_generic_callee_type(member) {
            return Ok((callee, field_ty, reached));
        }
        let refined = self.generic_callee_view(node, member, field_ty)?;
        let span = self.span(node)?;
        // The value sinks a level below the view.
        self.sink(node, reached, 1)?;
        let cast = self.push_expr(
            TypedExprKind::Cast {
                value: callee,
                target_ty: refined.clone(),
                check: None,
            },
            span,
            refined.clone(),
        )?;
        Ok((cast, refined, reached.saturating_add(1)))
    }

    /// The call `node` of `callee`, the read of the property `name`, which
    /// holds a function of the type `callee_ty`, with the written
    /// arguments (or their temporaries, `held`): `CallClosure`. JavaScript
    /// calls it with the receiver as `this`, which no function the
    /// lowering builds reads (`this` outside a class is O-60's refusal,
    /// `receivers`; the back end binds the receiver all the same). Its
    /// parameters bind the arguments (INT-037); a function of a generic
    /// function type is called at the call's type arguments, as a value of
    /// one is (`CallClosure.type_args`, INT-049).
    fn closure_call(
        &mut self,
        node: Node,
        callee: ExprId,
        callee_ty: &Type,
        name: &str,
        held: Option<&[Temporary]>,
        receiver: Option<ExprId>,
    ) -> Step<TypedExprKind> {
        let Type::Function {
            generics,
            params,
            optional,
            has_rest,
            ..
        } = callee_ty.peel()
        else {
            return Err(self.refuse_property_call(node, name, callee_ty));
        };
        // A dispatched call passes what the union's signature takes, which
        // may be more than a group's function does: the extra arguments
        // are evaluated (held) and, as JavaScript does, not passed
        // (`bind_arguments`).
        // A defence: the pin rejects type arguments to a function of none
        // (TS2558).
        if generics.is_empty() && !node.type_arguments(self.ast).is_empty() {
            return Err(self.refuse_kind(node));
        }
        let args =
            self.bind_by_function_type(node, params, *optional, *has_rest, &generics.names, held)?;
        let type_args = self.value_call_type_arguments(node, generics)?;
        Ok(TypedExprKind::CallClosure {
            callee,
            receiver,
            args,
            type_args,
        })
    }

    /// The type of a group's call `node` of a field's function of the
    /// checker's type `member`, lowered to a function type of the type
    /// parameters `generics` and the result `ret`: that result; for a
    /// generic one, its signature's at the call's type arguments, which
    /// the union's signature passes each group's function by position, as
    /// it passes a generic method's (`group_signature`; a branded string's
    /// generic field, `v.f(4)` of a `string & { f: G }`, INT-049's review,
    /// round 2).
    fn field_call_result(
        &mut self,
        node: Node,
        member: TypeId,
        generics: &submilli_front_end::GenericParameters,
        ret: &Type,
    ) -> Step<Type> {
        if generics.is_empty() {
            return Ok(ret.clone());
        }
        let type_arguments = self.union_call_type_arguments(node)?;
        let signatures = self
            .checker
            .get_signatures_of_type_exported(member, SignatureKind::CALL);
        // A defence: a generic function type has one call signature, of
        // as many type parameters as the call's signature.
        let [signature] = signatures.as_slice() else {
            return Err(self.refuse_kind(node));
        };
        if self.checker.sig(*signature).type_parameters.len() != type_arguments.len() {
            return Err(self.refuse_kind(node));
        }
        let instance =
            self.checker
                .get_signature_instantiation(*signature, &type_arguments, &[], 0);
        let result = self.checker.get_return_type_of_signature(instance);
        self.lower_type_at(result, node)
    }

    /// The call signature an interface declares that `signature` is, where
    /// a value of the lowered type `callee_ty` that is no function type is
    /// called through it (`h.f(2)` of an `f: NumFn`, INT-053): the member;
    /// `None` for any other.
    pub(super) fn interface_call_signature(
        &mut self,
        callee_ty: &Type,
        signature: Option<SignatureId>,
    ) -> Option<(InterfaceMember<'l>, SignatureId)> {
        let ast = self.ast;
        let signature = signature?;
        let declaration = self.checker.sig(signature).declaration;
        if matches!(callee_ty.peel(), Type::Function { .. })
            || declaration.is_nil()
            || declaration.kind(ast) != crate::prelude::SyntaxKind::CallSignature
        {
            return None;
        }
        let member = self.declared_member(declaration)?;
        matches!(
            member.kind,
            MemberKind::Method(submilli_front_end::MemberKey::Call, _)
        )
        .then_some((member, signature))
    }

    /// The held field function `callee` of a group's call `node`, of the
    /// lowered type `callee_ty`, built at the current level and entered
    /// `reached` levels below it: where it is a value of an interface with
    /// a call signature that the group's `signature` is, viewed as that
    /// signature's function type (a `Cast` with no check a level above it:
    /// the value is the function the interface describes, which JavaScript
    /// calls with the receiver it was read off, CD-020 (b), I-271); as it
    /// is otherwise.
    fn interface_signature_view(
        &mut self,
        node: Node,
        (callee, callee_ty, reached): (ExprId, Type, u32),
        signature: Option<SignatureId>,
    ) -> Step<(ExprId, Type)> {
        let Some((_, signature)) = self.interface_call_signature(&callee_ty, signature) else {
            return Ok((callee, callee_ty));
        };
        let span = self.span(node)?;
        self.signature_view(node, span, (callee, reached), signature)
    }

    /// The call `node` of `callee`, a property's value of the lowered type
    /// `callee_ty`, through `signature` where that is a call signature an
    /// interface declares and the value is no function type (`h.f(2)` of
    /// an `f: NumFn`, a function held at the interface, INT-053): the
    /// `MethodCall` of the interface's call signature on the value, as a
    /// value of the interface itself is called (`calls`); the arguments
    /// bound to its parameters, with the call's type. `None` for any other.
    /// (A dispatched group's call of such a value is its function's view,
    /// [`Self::interface_signature_view`], which passes the receiver.)
    fn interface_signature_call(
        &mut self,
        node: Node,
        callee: ExprId,
        callee_ty: &Type,
        signature: Option<SignatureId>,
    ) -> Step<Option<(TypedExprKind, Type)>> {
        let Some((
            InterfaceMember {
                owner,
                kind: MemberKind::Method(key, sig),
            },
            signature,
        )) = self.interface_call_signature(callee_ty, signature)
        else {
            return Ok(None);
        };
        let method = Method {
            owner,
            key,
            sig,
            overload: None,
            at: self.callee_of(node),
        };
        let method = self.called_method(node, &method, Some(signature))?;
        let facts = self.parameter_facts(method.params());
        let args = self.bind_arguments(
            node,
            method.params(),
            &facts,
            None,
            GenericDefaults::Refused,
        )?;
        let type_args = self.method_type_arguments(node, &method, Some(signature))?;
        let ty = self.recorded_type(node)?;
        let call = self.method_call(
            node,
            &method,
            Some(signature),
            callee,
            args,
            &facts,
            (type_args, ty.clone()),
        )?;
        Ok(Some((call, ty)))
    }

    /// The refusal of the call `node` of the property `name`, whose type
    /// is no function type and no interface's with a call signature (a
    /// union of function types is called through its signature,
    /// `callees`; an interface's through its call signature, INT-053).
    /// Covered where `callee_ty`, the type the value was lowered at, is the
    /// placeholder's of an error.
    fn refuse_property_call(
        &mut self,
        node: Node,
        name: &str,
        callee_ty: &Type,
    ) -> super::script::Stop {
        if *callee_ty == Type::Error {
            return super::script::Stop::Covered;
        }
        let construct = format!(
            "a call of the property `{name}` of type `{}`",
            self.recorded_text(self.callee_of(node))
        );
        self.refuse(node, &construct)
    }

    /// The checker's type of the member `name` of the values of `types`.
    pub(super) fn group_member_type(
        &mut self,
        node: Node,
        types: &[TypeId],
        name: &str,
    ) -> Step<Type> {
        let member = self.group_member_checker_type(node, types, name)?;
        self.lower_type_at(member, node)
    }

    /// The checker's type of the member `name` of the values of `types`,
    /// unlowered ([`Self::group_member_type`]).
    pub(super) fn group_member_checker_type(
        &mut self,
        node: Node,
        types: &[TypeId],
        name: &str,
    ) -> Step<TypeId> {
        let mut members = Vec::with_capacity(types.len());
        for ty in types {
            let member = self.member_type_of(*ty, name);
            // A defence: each value of a group reads the member
            // (`reading_of`), by a property or an index signature.
            if member.is_nil() {
                return Err(self.refuse_kind(node));
            }
            members.push(member);
        }
        Ok(self.checker.get_union_type(&members))
    }

    /// Whether a value of `ty` may be `undefined` by its type: `undefined`,
    /// `void`, `unknown`, `any`, or a union with one of them (nil: no type,
    /// none).
    pub(super) fn admits_undefined(&self, ty: TypeId) -> bool {
        if ty.is_nil() {
            return false;
        }
        let holds = |flags: TypeFlags| {
            flags.intersects(
                TypeFlags::UNDEFINED | TypeFlags::VOID | TypeFlags::UNKNOWN | TypeFlags::ANY,
            )
        };
        let data = self.checker.ty(ty);
        if holds(data.flags) {
            return true;
        }
        match &data.data {
            TypeData::Union(union) => union
                .union_or_intersection
                .types
                .iter()
                .any(|member| holds(self.checker.ty(*member).flags)),
            _ => false,
        }
    }

    /// The checker's type of the member `name` of a value of `ty`: its
    /// property's, or, where no property declares it, the type its
    /// applicable index signature reads (`getApplicableIndexInfoForName`,
    /// as `reading_without_property` reads it), or `undefined` of an
    /// object literal's that TypeScript normalizes; nil where it has none
    /// of them. A brand's phantom member is `undefined` (row `brand-member`).
    fn member_type_of(&mut self, ty: TypeId, name: &str) -> TypeId {
        let apparent = self.checker.get_apparent_type_exported(ty);
        let text = crate::sources::port_text(name);
        let property = self
            .checker
            .get_type_of_property_of_type_exported(apparent, &text);
        if !property.is_nil() {
            return self.checker.brand_member_read(ty, &text, property);
        }
        let index = self
            .checker
            .get_applicable_index_info_for_name(apparent, &text);
        if !index.is_nil() {
            let value = self.checker.index_info(index).value_type;
            return self.checker.brand_member_read(ty, &text, value);
        }
        // An object literal's member of the union, which TypeScript
        // normalizes: `undefined` (`createUnionOrIntersectionProperty`).
        if self.is_normalized_literal(apparent, name) {
            return self.checker.undefined_type;
        }
        TypeId::NIL
    }

    /// The signature of the method `method`, `name`, of the values of
    /// `types`: the one it has, or, of a method of several, the one the
    /// call names ([`Self::called_method`]); a generic one's at
    /// `type_arguments`, the call's (the checker's instantiation,
    /// `getSignatureInstantiation`).
    fn group_signature(
        &mut self,
        node: Node,
        method: &Method<'l>,
        (group, name): (&Group<'l>, &str),
        type_arguments: Option<&[TypeId]>,
    ) -> Step<SignatureId> {
        let values = self.checker.get_union_type(&group.types);
        let mut signatures = self.member_signatures(values, name);
        // Two parts of an intersection declare the method (`map` of a
        // `readonly string[] & unknown[]`): that of the part the value is
        // viewed as.
        if let Reading::Part { part, .. } = group.reading
            && method.sig.overloads.is_empty()
            && signatures.len() > 1
        {
            signatures = self.member_signatures(part, name);
        }
        let signature = if method.sig.overloads.is_empty() {
            match signatures.as_slice() {
                [signature] => Some(signature),
                _ => None,
            }
        } else {
            // (At the call's place among them first, where the property
            // keeps the order of its declarations.)
            let position = method.position();
            let mut is_called = |signature: &SignatureId| {
                self.method_at_signature(method, Some(*signature))
                    .is_some_and(|at| at.position() == position)
            };
            signatures
                .get(position)
                .filter(|signature| is_called(signature))
                .or_else(|| signatures.iter().find(|signature| is_called(signature)))
        };
        let Some(signature) = signature else {
            // A defence: one method of one interface has one signature, and
            // one of several the one its call names.
            return Err(self.refuse_kind(node));
        };
        let type_parameters = self.checker.sig(*signature).type_parameters.len();
        if type_parameters == 0 {
            return Ok(*signature);
        }
        // A defence: TypeScript calls a union's generic methods through one
        // signature only where their type parameter lists are identical
        // (`getUnionSignatures`: identical signatures, or, combined, the
        // other members' type parameters mapped to the first's by position,
        // `compareTypeParametersIdentical`,
        // `combineUnionOrIntersectionMemberSignatures`), so every group's
        // method takes the call's type arguments by position.
        match type_arguments {
            Some(type_arguments) if type_arguments.len() == type_parameters => Ok(self
                .checker
                .get_signature_instantiation(*signature, type_arguments, &[], 0)),
            _ => Err(self.refuse_kind(node)),
        }
    }

    /// The call signatures of the method `name` of a value of `ty`. An
    /// optional method, which TypeScript calls where it is told the method
    /// is present (`h.m!(…)`, a narrowed `h.m(…)`; TS2722 otherwise), has
    /// those of the method it holds (INT-052).
    fn member_signatures(&mut self, ty: TypeId, name: &str) -> Vec<SignatureId> {
        let member = self
            .checker
            .get_type_of_property_of_type_exported(ty, &crate::sources::port_text(name));
        let member = self.checker.get_non_nullable_type(member);
        self.checker
            .get_signatures_of_type_exported(member, SignatureKind::CALL)
            .to_vec()
    }

    /// The type arguments the checker resolved for the call `node` of a
    /// union's generic method, through the union's signature (TypeScript's
    /// signature of members of identical type parameter lists,
    /// `getUnionSignatures`), which each group's own method takes by
    /// position.
    fn union_call_type_arguments(&mut self, node: Node) -> Step<Vec<TypeId>> {
        let resolved = self
            .resolved_signature(node)
            .and_then(|signature| self.checker.resolved_type_arguments(signature));
        match resolved {
            Some(type_arguments) => Ok(type_arguments.iter().copied().collect()),
            // A defence: a call of a generic signature resolves to an
            // instantiation of it.
            None => Err(self.refuse_kind(node)),
        }
    }

    /// The dispatch of `site.node` by the run-time tag of the value
    /// `site.left` over `groups` (see the module documentation), of the
    /// type `site.ty`: a `Sequence` that holds the receiver, a call's
    /// field function where a group calls one (`site.callee`, read by
    /// the same chain of tests), then each of the call's arguments, in
    /// temporaries, and the chain of `Ternary`s whose branches are `branch`
    /// of their group on the temporary viewed as the group's type (`None`
    /// for a field's call, which calls the held function). The `Sequence`
    /// is at the node's level of the tree; its declarations and its chain
    /// one below it, the held values two.
    pub(super) fn dispatch(
        &mut self,
        site: &Site,
        groups: &[Group<'l>],
        branch: &mut dyn FnMut(
            &mut Self,
            &Group<'l>,
            Option<ExprId>,
        ) -> Step<(TypedExprKind, Type)>,
    ) -> Step<(TypedExprKind, Type)> {
        let node = site.node;
        // (Of the chain whose rest a dispatched call builds, I-394: the
        // chain's type.)
        let ty = self
            .chains
            .link_type(node)
            .unwrap_or_else(|| self.chains.with_absence(node, &site.ty));
        self.enter(node)?;
        let built = self.dispatch_in(site, groups, branch);
        self.leave();
        let (stmts, result) = built?;
        Ok((TypedExprKind::Sequence { stmts, result }, ty))
    }

    /// The held values and the chain of a dispatch, a level below it.
    fn dispatch_in(
        &mut self,
        site: &Site,
        groups: &[Group<'l>],
        branch: &mut dyn FnMut(
            &mut Self,
            &Group<'l>,
            Option<ExprId>,
        ) -> Step<(TypedExprKind, Type)>,
    ) -> Step<(Vec<StmtId>, ExprId)> {
        let span = self.span(site.node)?;
        let (mut stmts, receiver) = self.hold_receiver(site, span)?;
        let callee = match &site.callee {
            Some(name) => {
                let (stmt, temp) = self.hold_callee(site, span, &receiver, groups, name)?;
                stmts.push(stmt);
                Some(temp)
            }
            None => None,
        };
        if site.optional {
            // A call whose `?.` the dispatch tests (I-349): `undefined`
            // where the value's group holds no function, before the
            // arguments, which JavaScript then does not evaluate; the held
            // arguments and the chain of calls otherwise.
            let Some(held_callee) = callee.clone() else {
                // A defence: a call with a field's group holds its callee.
                return Err(self.refuse_kind(site.node));
            };
            // The rest of the chain the call's `?.` skips where no group
            // holds a function, built where one does (I-394): of the chain's
            // type.
            let ty = self
                .chains
                .link_type(site.node)
                .unwrap_or_else(|| self.chains.with_absence(site.node, &site.ty));
            let link = self.chains.take_link(site.node);
            let end = link
                .as_ref()
                .map_or(super::chains::ChainEnd::Value, super::chains::Link::absent);
            let result = self.optional_call(
                site,
                (&ty, end),
                &receiver,
                groups,
                &held_callee,
                |lowerer| {
                    let mut stmts = Vec::new();
                    // (Where the rest of a chain follows, the call's value is
                    // the value of its held declaration, `#called_n`, a level
                    // below where it would be the sequence's result.)
                    let below = u32::from(link.is_some());
                    let chain = lowerer.below(site.node, below, |lowerer| {
                        lowerer.held_call_chain(site, &receiver, groups, callee, &mut stmts, branch)
                    })?;
                    let span = lowerer.span(site.node)?;
                    let (result, ty) = match link {
                        Some(link) => lowerer.continue_after_call(
                            site.node,
                            (chain, &site.ty),
                            &mut stmts,
                            link,
                        )?,
                        None => (chain, site.ty.clone()),
                    };
                    lowerer.push_expr(TypedExprKind::Sequence { stmts, result }, span, ty)
                },
            )?;
            return Ok((stmts, result));
        }
        let chain = self.held_call_chain(site, &receiver, groups, callee, &mut stmts, branch)?;
        Ok((stmts, chain))
    }

    /// The held arguments of the dispatch `site` after `stmts`, then the
    /// chain of tests of its groups, at the current level, with `callee`,
    /// its held field function where it has one.
    fn held_call_chain(
        &mut self,
        site: &Site,
        receiver: &HeldReceiver,
        groups: &[Group<'l>],
        callee: Option<Temporary>,
        stmts: &mut Vec<StmtId>,
        branch: &mut dyn FnMut(
            &mut Self,
            &Group<'l>,
            Option<ExprId>,
        ) -> Step<(TypedExprKind, Type)>,
    ) -> Step<ExprId> {
        // (A generic function value at a rest parameter's union of tuples
        // is converted where it is held, at the element the call's
        // arguments' members have there, I-418.)
        self.note_held_packed_slots(site.node);
        let held = self.hold_arguments(&site.arguments, stmts)?;
        let saved_held = std::mem::replace(&mut self.dispatch_state.held, held);
        let saved_callee = std::mem::replace(&mut self.dispatch_state.callee, callee);
        let saved_receiver = std::mem::replace(
            &mut self.dispatch_state.receiver,
            Some(receiver.temporary.clone()),
        );
        let chain = self.chain(site, receiver, groups, branch);
        self.dispatch_state.held = saved_held;
        self.dispatch_state.callee = saved_callee;
        self.dispatch_state.receiver = saved_receiver;
        chain
    }

    /// The value of the call `site` whose `?.` the dispatch tests, at the
    /// current level: `<absent> ? undefined : <present>`, where `<absent>`
    /// is whether the value's group holds no function in the held field
    /// `callee` ([`Self::absence_test`]) and `present` builds the rest a
    /// level below the `Ternary`.
    fn optional_call(
        &mut self,
        site: &Site,
        (ty, end): (&Type, super::chains::ChainEnd),
        receiver: &HeldReceiver,
        groups: &[Group<'l>],
        callee: &Temporary,
        present: impl FnOnce(&mut Self) -> Step<ExprId>,
    ) -> Step<ExprId> {
        let node = site.node;
        let Some(name) = site.callee.as_ref().map(|name| name.name.clone()) else {
            // A defence: a call with a field's group names its field.
            return Err(self.refuse_kind(node));
        };
        let span = self.span(node)?;
        self.enter(node)?;
        let built = self
            .absence_test(node, receiver, groups, (callee, &name))
            .and_then(|test| {
                let absent = self.chain_absent(node, span, ty, end)?;
                self.enter(node)?;
                let present = present(self);
                self.leave();
                Ok((test, absent, present?))
            });
        self.leave();
        let (cond, then_, else_) = built?;
        self.push_expr(
            TypedExprKind::Ternary { cond, then_, else_ },
            span,
            ty.clone(),
        )
    }

    /// Whether the values of `receiver` hold no function to call at a call
    /// whose `?.` the dispatch tests, at the current level: of a group
    /// that holds the member in a field, whether the held `callee` is
    /// `null` or `undefined`; of one that has it as a method, `false`; the
    /// groups told apart as the call's chain tells them (`chain`), a
    /// `Ternary` per group but the last, as many as the groups. `callee`
    /// is the held function with the field's name.
    pub(super) fn absence_test(
        &mut self,
        node: Node,
        receiver: &HeldReceiver,
        groups: &[Group<'l>],
        callee: (&Temporary, &str),
    ) -> Step<ExprId> {
        let Some((first, rest)) = groups.split_first() else {
            // A defence: a dispatch has two groups at least.
            return Err(self.refuse_kind(node));
        };
        if rest.is_empty() {
            return self.group_absence(node, first, callee);
        }
        let span = self.span(node)?;
        self.enter(node)?;
        // (A class's instances by `instanceof`, as the call's chain tells
        // them: a call by a key of several names, `keyed_calls`.)
        let test = self.group_test(node, &receiver.temporary, first);
        let built = test.and_then(|test| {
            let then = self.group_absence(node, first, callee)?;
            let otherwise = self.absence_test(node, receiver, rest, callee)?;
            Ok((test, then, otherwise))
        });
        self.leave();
        let (cond, then_, else_) = built?;
        self.push_expr(
            TypedExprKind::Ternary { cond, then_, else_ },
            span,
            Type::Boolean,
        )
    }

    /// [`Self::absence_test`] of the values of `group`, at the current
    /// level: of a field's or an element's group, the held function tested for `null` too
    /// where the checker's type of the field may be `null` (a type
    /// parameter's value whose bound holds it, which the tree's type does
    /// not name), as a chain's `absent_kinds` asks.
    fn group_absence(
        &mut self,
        node: Node,
        group: &Group<'l>,
        (callee, name): (&Temporary, &str),
    ) -> Step<ExprId> {
        if group.reading.holds_callee() {
            let field = self.group_member_checker_type(node, &group.types, name)?;
            let null = self.checker.has_type_facts(field, TypeFacts::EQ_NULL);
            return self.held_nullish_test(node, callee, null);
        }
        // (A defence: no group of such a call lacks the member,
        // `groups_call_methods_and_fields`; one would give `undefined`.)
        let absent = matches!(group.reading, Reading::Absent);
        let span = self.span(node)?;
        self.push_expr(TypedExprKind::Boolean(absent), span, Type::Boolean)
    }

    /// Holds the receiver `site.left` in a temporary, its value a level
    /// below its declaration: the declaration, and the held receiver. A
    /// value of a type parameter is held as it is, and its values viewed
    /// in their branches: they may be primitives (D-234), which the bound's
    /// view does not hold.
    pub(super) fn hold_receiver(
        &mut self,
        site: &Site,
        span: Span,
    ) -> Step<(Vec<StmtId>, HeldReceiver)> {
        if let Some((held, name)) = &site.held {
            return self.hold_pattern_receiver(site.node, (held, name.as_deref()), span);
        }
        let left = site.left;
        // A key that is a name runs after the receiver (`held_key`).
        let key = self.take_held_key(left);
        let checker_ty = self
            .expression_facts(super::expressions::skip_parentheses(self.ast, left))
            .map(|facts| facts.ty);
        // A generic intersection whose values are a primitive's is held as
        // one, viewed through its constraint in its branches (`x.e` of a `T
        // & { e?: number }`, `T extends string`).
        let parameter = checker_ty.filter(|ty| {
            self.checker
                .ty(*ty)
                .flags
                .intersects(TypeFlags::TYPE_PARAMETER)
        });
        let parameter = parameter
            .or_else(|| checker_ty.filter(|_| self.is_primitive_generic_intersection(left)))
            // (So is a type parameter's value made non-nullable, `t!` of a
            // `T extends number[] | string | undefined`, I-258.)
            .or_else(|| {
                checker_ty.filter(|ty| self.non_nullable_generic_constraint(*ty).is_some())
            });
        // (So is a utility type over a type parameter, viewed as the
        // utility at the parameter's base constraint: `utility_view`.)
        let utility = match parameter {
            Some(_) => None,
            None => self.receiver_view_of(left),
        };
        let (receiver, receiver_ty, bound_view) = match (parameter, utility) {
            (Some(parameter), _) => {
                let written = super::expressions::skip_parentheses(self.ast, left);
                let (value, value_ty) = self.lower_expression(written)?;
                let refined = self.refined_by_bound(written, parameter, value_ty.clone())?;
                (value, value_ty, Some(refined))
            }
            (None, Some(view)) => {
                let written = super::expressions::skip_parentheses(self.ast, left);
                let (value, value_ty) = self.lower_expression(written)?;
                let refined = self.utility_refinement(written, value_ty.clone(), view)?;
                (value, value_ty, Some(refined))
            }
            // (Its groups' views name the bounds: held as it is.)
            (None, None) if checker_ty.is_some_and(|ty| self.is_generic_union_of_arrays(ty)) => {
                let written = super::expressions::skip_parentheses(self.ast, left);
                let (value, value_ty) = self.lower_expression(written)?;
                (value, value_ty, None)
            }
            (None, None) => {
                let (value, value_ty) = self.lower_receiver(left)?;
                (value, value_ty, None)
            }
        };
        // A receiver the checker typed through its error recovery (a call
        // that matched no signature: a placeholder, INT-026) has no value
        // to decide by: its error covers the dispatch.
        if receiver_ty == Type::Error {
            return Err(super::script::Stop::Covered);
        }
        let name = self.temporary(MEMBER_TEMPORARY, span);
        let stmt = self.push_stmt(
            TypedStmtKind::Const {
                name: name.clone(),
                ty: receiver_ty.clone(),
                value: receiver,
                doc: None,
            },
            span,
        )?;
        let mut stmts = vec![stmt];
        if let Some(key) = key {
            let (read, _) = self.lower_expression(key)?;
            let key_span = self.span(key)?;
            stmts.push(self.push_stmt(TypedStmtKind::Expr(read), key_span)?);
        }
        Ok((
            stmts,
            HeldReceiver {
                temporary: Temporary {
                    name,
                    ty: receiver_ty,
                },
                checker_ty,
                bound_view,
            },
        ))
    }

    /// [`Self::hold_receiver`] of the value a pattern takes apart, `held`,
    /// whose property `name` (`None`: an element) is read at `at`: its checker's type is the receiver's, and a value of a
    /// type parameter (or of a generic intersection whose values are a
    /// primitive's) is viewed through its bound in its branches, as a
    /// written receiver is.
    fn hold_pattern_receiver(
        &mut self,
        at: Node,
        (held, name): (&Held, Option<&str>),
        span: Span,
    ) -> Step<(Vec<StmtId>, HeldReceiver)> {
        let checker_ty = held.checked;
        // (So is an indexed access's, `const { m } = i[k]` of an `I[K]`,
        // whose members its base constraint holds, I-405: a written one is
        // viewed so by `lower_receiver`.)
        let parameter = self
            .checker
            .ty(checker_ty)
            .flags
            .intersects(TypeFlags::TYPE_VARIABLE)
            || self.is_primitive_generic_intersection_type(checker_ty)
            || self.non_nullable_generic_constraint(checker_ty).is_some()
            || self.is_bounded_conditional(checker_ty);
        // (A level below the declaration, as a written receiver's value.)
        let value = self.below(at, 1, |lowerer| lowerer.read_pattern_value(at, held))?;
        let receiver_ty = held.ty.clone();
        // A utility type over a type parameter is viewed as the utility at
        // the parameter's base constraint (`utility_view`, I-429).
        let bound_view = if parameter {
            Some(self.refined_by_bound(at, checker_ty, receiver_ty.clone())?)
        } else if let Some(view) = self.utility_view_for(checker_ty, name) {
            Some(self.utility_refinement(at, receiver_ty.clone(), view)?)
        } else {
            None
        };
        // (A value the checker typed by its error recovery is covered
        // before its pattern reads it: `patterns`' `is_error_value`.)
        let name = self.temporary(MEMBER_TEMPORARY, span);
        let stmt = self.push_stmt(
            TypedStmtKind::Const {
                name: name.clone(),
                ty: receiver_ty.clone(),
                value,
                doc: None,
            },
            span,
        )?;
        Ok((
            vec![stmt],
            HeldReceiver {
                temporary: Temporary {
                    name,
                    ty: receiver_ty,
                },
                checker_ty: Some(checker_ty),
                bound_view,
            },
        ))
    }

    /// Holds the function the field `name` of the objects holds
    /// (`#callee_n`, of its type or `undefined`): the same chain of tests
    /// as the call's, whose objects' branch reads the field and every
    /// other branch gives `undefined`, as the value of a declaration.
    fn hold_callee(
        &mut self,
        site: &Site,
        span: Span,
        receiver: &HeldReceiver,
        groups: &[Group<'l>],
        name: &Ident,
    ) -> Step<(StmtId, Temporary)> {
        // The chain is the declaration's value, two levels below the
        // dispatch.
        let (value, ty) = self.callee_chain(site, receiver, groups, name, 1)?;
        let temp = self.temporary(CALLEE_TEMPORARY, span);
        let stmt = self.push_stmt(
            TypedStmtKind::Const {
                name: temp.clone(),
                ty: ty.clone(),
                value,
                doc: None,
            },
            span,
        )?;
        Ok((stmt, Temporary { name: temp, ty }))
    }

    /// The value [`Self::hold_callee`] holds, `below` levels under the
    /// current one: the chain of tests of `groups` on the held receiver,
    /// whose branches of the objects that hold the field `name` read it
    /// (asserted present under `!`) and whose others give `undefined`;
    /// with its type, the field's or `undefined`.
    pub(super) fn callee_chain(
        &mut self,
        site: &Site,
        receiver: &HeldReceiver,
        groups: &[Group<'l>],
        name: &Ident,
        below: u32,
    ) -> Step<(ExprId, Type)> {
        let node = site.node;
        // The values that hold the field: the objects' group, and each
        // class's whose property it is (`Reading::Class`).
        let field_types: Vec<TypeId> = groups
            .iter()
            .filter(|group| group.reading.holds_callee())
            .flat_map(|group| group.types.iter().copied())
            .collect();
        if field_types.is_empty() {
            // A defence: a held callee is of a field some group reads.
            return Err(self.refuse_kind(node));
        }
        let field_ty = self.group_member_type(node, &field_types, &name.name)?;
        let asserted = self.asserts_callee(node);
        let field_ty = if asserted {
            super::structures::without_undefined(field_ty)
        } else {
            field_ty
        };
        let ty = Type::union(vec![field_ty, Type::Undefined]);
        let callee_site = Site {
            node,
            left: site.left,
            arguments: Vec::new(),
            used: Use::Callee,
            ty: ty.clone(),
            callee: None,
            held: None,
            optional: false,
        };
        let value = self.below(node, below, |outer| {
            outer.chain(
                &callee_site,
                receiver,
                groups,
                &mut |lowerer, group, viewed| {
                    match (group.reading, viewed) {
                        (reading, Some(viewed)) if reading.holds_callee() => {
                            // (An own property's, of its view, `own_view`.)
                            let read_ty = match reading {
                                Reading::Own { ty } => lowerer.own_property_type(node, ty)?.read(),
                                _ => lowerer.group_member_type(node, &group.types, &name.name)?,
                            };
                            let read = match (reading, group.class()) {
                                (Reading::Element { index, .. }, _) => {
                                    let span = lowerer.span(node)?;
                                    let index = lowerer.below(node, 1, |lowerer| {
                                        let index = TypedExprKind::Number(index);
                                        lowerer.push_expr(index, span, Type::Number)
                                    })?;
                                    TypedExprKind::IndexAccess {
                                        receiver: viewed,
                                        index,
                                    }
                                }
                                // A class's property, of the class whose instance
                                // the view is, as the read's (`member_branch`).
                                (_, Some(class)) => {
                                    lowerer
                                        .externals
                                        .class_fields
                                        .insert((class.mangled_name.clone(), name.name.clone()));
                                    field_access(viewed, name)
                                }
                                (_, None) => {
                                    lowerer.externals.fields.insert(name.name.clone());
                                    field_access(viewed, name)
                                }
                            };
                            if !asserted {
                                return Ok((read, read_ty));
                            }
                            // Under `x.m!(…)`, asserted present where it is
                            // read, before the arguments (O-42, I-211). The
                            // view `branch` built for a read at this level
                            // (`view`'s levels; an own property's view, its
                            // own, `own_view`) sits a level deeper, under the
                            // assertion.
                            let viewed = match reading {
                                Reading::Own { .. } => super::narrowed_this::OWN_VIEW_LEVELS,
                                _ => VIEW_LEVELS,
                            };
                            lowerer.sink(node, viewed, 1)?;
                            let span = lowerer.span(node)?;
                            lowerer.enter(node)?;
                            let read = lowerer.push_expr(read, span, read_ty.clone());
                            lowerer.leave();
                            let present = super::structures::without_undefined(read_ty);
                            Ok((TypedExprKind::NonNullAssert { value: read? }, present))
                        }
                        // A value that holds no field's function gives none.
                        _ => Ok((TypedExprKind::Undefined, Type::Undefined)),
                    }
                },
            )
        })?;
        Ok((value, ty))
    }

    /// Holds each of `arguments` in a temporary after `stmts`, each lowered
    /// a level below its declaration (a spread's source, INT-044): each
    /// argument's temporary and type.
    pub(super) fn hold_arguments(
        &mut self,
        arguments: &[Argument],
        stmts: &mut Vec<StmtId>,
    ) -> Step<Vec<Temporary>> {
        let mut held = Vec::with_capacity(arguments.len());
        for argument in arguments {
            // A spread's elements, iterated where JavaScript iterates them
            // (`spreads`): a copy of an array, so that an argument after it
            // that writes the array writes none of the elements spread. A
            // tagged template's template object is held as a written
            // argument is: each group reads the one object of the site.
            let spread = argument.written().filter(|written| {
                written.kind(self.ast) == crate::prelude::SyntaxKind::SpreadElement
            });
            let (value, value_ty) = match spread {
                Some(spread) => self.held_spread(spread)?,
                None => self.lower_argument(*argument)?,
            };
            let argument_span = self.span(argument.node())?;
            // In a static member's body, by the argument's place in the
            // source: its own function and each copy declare the names the
            // call's authored list (kept under the span they share) reads,
            // whatever each lowered before (I-424). The call holds its
            // arguments once in a function.
            let temp = if self.in_static_member {
                Ident {
                    name: format!(
                        "#{ARGUMENT_TEMPORARY}_at{}_{}",
                        argument_span.start, argument_span.end
                    ),
                    span: argument_span,
                }
            } else {
                self.temporary(ARGUMENT_TEMPORARY, argument_span)
            };
            stmts.push(self.push_stmt(
                TypedStmtKind::Const {
                    name: temp.clone(),
                    ty: value_ty.clone(),
                    value,
                    doc: None,
                },
                argument_span,
            )?);
            held.push(Temporary {
                name: temp,
                ty: value_ty,
            });
        }
        Ok(held)
    }

    /// The elements of the spread argument `argument` of a held call, at
    /// the current level: an iterable that is no array collected into one
    /// (`Array.from`, a fresh array), an array or a tuple copied into an
    /// array literal of its elements a level above it (of its element type,
    /// or of `unknown` elements at the tuple's type), as JavaScript iterates
    /// it at the spread.
    fn held_spread(&mut self, argument: Node) -> Step<(ExprId, Type)> {
        let written = super::expressions::skip_parentheses(self.ast, argument.expression(self.ast));
        let source_ty = self.recorded_type(written)?;
        let span = self.span(argument)?;
        let (element_ty, ty) = match source_ty.peel() {
            Type::Array(element) => ((**element).clone(), Type::Array(element.clone())),
            Type::Tuple(tuple) => (Type::Unknown, Type::Tuple(tuple.clone())),
            _ => {
                let collected = self.lower_array_spread(argument)?;
                return Ok((collected, self.expression_type(collected)?));
            }
        };
        self.enter(argument)?;
        let source = self.lower_array_spread(argument);
        self.leave();
        let copy = self.push_expr(
            TypedExprKind::ArrayLiteral {
                elements: vec![TypedArrayElement::Spread(source?)],
                element_ty,
            },
            span,
            ty.clone(),
        )?;
        Ok((copy, ty))
    }

    /// Has the key `key` of an element access run after its receiver
    /// `receiver` is held, where the member is read by name and the key's
    /// value names it (`m[K]` of a `Map`, `K = "size"`, D-260): the read
    /// of a name of one literal type is an effect (a `const` read before
    /// its initialization throws `ReferenceError`), which JavaScript runs
    /// after the receiver and before the member. The next lowering of the
    /// receiver holds it ([`Self::take_held_key`]).
    pub(super) fn held_key(&mut self, receiver: Node, key: Node) {
        let receiver = super::expressions::skip_parentheses(self.ast, receiver);
        self.dispatch_state.key = Some((receiver, key));
    }

    /// The key to run after the receiver `receiver` ([`Self::held_key`]),
    /// taken: the receiver's lowering holds it.
    pub(super) fn take_held_key(&mut self, receiver: Node) -> Option<Node> {
        let receiver = super::expressions::skip_parentheses(self.ast, receiver);
        match self.dispatch_state.key {
            Some((held, key)) if held == receiver => {
                self.dispatch_state.key = None;
                Some(key)
            }
            _ => None,
        }
    }

    /// Whether a key waits to run after its receiver
    /// ([`Self::held_key`]): a lowering that read no receiver leaves it,
    /// and drops it.
    pub(super) fn drop_held_key(&mut self) -> bool {
        self.dispatch_state.key.take().is_some()
    }

    /// The receiver `receiver` of the type `ty`, lowered at the current
    /// level (`reached` levels below it at most, [`Self::reach`]), held in
    /// a temporary while the key `key` runs, and then read:
    /// `Sequence { const #member_n = receiver; key; } #member_n`, at the
    /// receiver's level, its statements a level below it and the receiver
    /// and the key two (as a dispatch holds them).
    pub(super) fn hold_for_key(
        &mut self,
        node: Node,
        receiver: ExprId,
        ty: Type,
        reached: u32,
        key: Node,
    ) -> Step<ExprId> {
        self.sink(node, reached, 2)?;
        let span = self.span(node)?;
        self.enter(node)?;
        let built = self.enter(node).and_then(|()| {
            let built = self.held_for_key_in(span, receiver, &ty, key);
            self.leave();
            built
        });
        self.leave();
        let (stmts, result) = built?;
        self.push_expr(TypedExprKind::Sequence { stmts, result }, span, ty)
    }

    /// The statements and the read of [`Self::hold_for_key`], built at its
    /// statements' level.
    fn held_for_key_in(
        &mut self,
        span: Span,
        receiver: ExprId,
        ty: &Type,
        key: Node,
    ) -> Step<(Vec<StmtId>, ExprId)> {
        let name = self.temporary(MEMBER_TEMPORARY, span);
        let held = self.push_stmt(
            TypedStmtKind::Const {
                name: name.clone(),
                ty: ty.clone(),
                value: receiver,
                doc: None,
            },
            span,
        )?;
        let (read, _) = self.lower_expression(key)?;
        let key_span = self.span(key)?;
        let run = self.push_stmt(TypedStmtKind::Expr(read), key_span)?;
        let result = self.read_temporary(
            span,
            &Temporary {
                name,
                ty: ty.clone(),
            },
        )?;
        Ok((vec![held, run], result))
    }

    /// A temporary that holds an element's key by its name
    /// (`#key_<n>`, `elements`' `lower_key_index`), at `span`.
    pub(super) fn key_temporary(&mut self, span: Span) -> Ident {
        self.temporary(KEY_TEMPORARY, span)
    }

    /// A temporary of a dispatch, `#<role>_<n>`, at `span`: `#` begins no
    /// name of the source, and `n` counts the script's temporaries.
    pub(super) fn temporary(&mut self, role: &str, span: Span) -> Ident {
        let name = format!("#{role}_{}", self.dispatch_state.temporaries);
        self.dispatch_state.temporaries = self.dispatch_state.temporaries.saturating_add(1);
        Ident { name, span }
    }

    /// The node of the chain over `groups` at the current level: the last
    /// group's branch, or a `Ternary` on the first group's tag whose test
    /// and branches are a level below it. The recursion is one call a
    /// group, of which there are at most five (one a [`Tag`]).
    pub(super) fn chain(
        &mut self,
        site: &Site,
        receiver: &HeldReceiver,
        groups: &[Group<'l>],
        branch: &mut dyn FnMut(
            &mut Self,
            &Group<'l>,
            Option<ExprId>,
        ) -> Step<(TypedExprKind, Type)>,
    ) -> Step<ExprId> {
        let node = site.node;
        let Some((first, rest)) = groups.split_first() else {
            // A defence: a dispatch has two groups at least.
            return Err(self.refuse_kind(node));
        };
        if rest.is_empty() {
            return self.branch(site, receiver, first, branch);
        }
        self.enter(node)?;
        let test = self.group_test(node, &receiver.temporary, first);
        let built = test.and_then(|test| {
            let then = self.group_branch(site, receiver, (first, Proof::Test), branch)?;
            let otherwise = self.chain(site, receiver, rest, branch)?;
            Ok((test, then, otherwise))
        });
        self.leave();
        let (cond, then_, else_) = built?;
        let span = self.span(node)?;
        self.push_expr(
            TypedExprKind::Ternary { cond, then_, else_ },
            span,
            site.ty.clone(),
        )
    }

    /// The test of `group`'s values ([`Test`]) on the value held in
    /// `receiver`, at the current level, the read of the temporary one
    /// below it.
    pub(super) fn group_test(
        &mut self,
        node: Node,
        receiver: &Temporary,
        group: &Group<'l>,
    ) -> Step<ExprId> {
        match group.test {
            Test::Tag => self.typeof_test(node, receiver, group.tag),
            Test::Class(_) => self.instance_test(node, receiver, group),
            Test::Array => self.array_test(node, receiver),
            Test::Bytes => self.bytes_test(node, receiver),
        }
    }

    /// `<temporary> instanceof Uint8Array` at the current level, the read of
    /// the temporary one below it.
    pub(super) fn bytes_test(&mut self, node: Node, receiver: &Temporary) -> Step<ExprId> {
        let span = self.span(node)?;
        self.enter(node)?;
        let value = self.read_temporary(span, receiver);
        self.leave();
        self.push_expr(
            TypedExprKind::InstanceOf {
                value: value?,
                class: Type::Uint8Array,
            },
            span,
            Type::Boolean,
        )
    }

    /// `typeof <temporary> === "<tag>"` at the current level, the read of
    /// the temporary one below it.
    pub(super) fn typeof_test(
        &mut self,
        node: Node,
        receiver: &Temporary,
        tag: Tag,
    ) -> Step<ExprId> {
        self.typeof_kind_test(node, receiver, tag.typeof_kind())
    }

    /// `typeof <temporary> === "<tag>"` at the current level, the read of the
    /// temporary one below it.
    pub(super) fn typeof_kind_test(
        &mut self,
        node: Node,
        receiver: &Temporary,
        tag: TypeofTagKind,
    ) -> Step<ExprId> {
        let span = self.span(node)?;
        self.enter(node)?;
        let value = self.read_temporary(span, receiver);
        self.leave();
        self.push_expr(
            TypedExprKind::TypeofTag { value: value?, tag },
            span,
            Type::Boolean,
        )
    }

    /// `Array.isArray(<temporary>)` at the current level, its receiver and
    /// argument one below it ([`Self::is_array_call`]).
    ///
    /// The span of a call keys its written arguments
    /// (`authored_arguments`), so a dispatched call's test, a call too, has
    /// the span of the last byte of `node` (its `)`), no node's: the back
    /// end would read the call's held arguments at the test, before they
    /// are held.
    pub(super) fn array_test(&mut self, node: Node, receiver: &Temporary) -> Step<ExprId> {
        let mut span = self.span(node)?;
        if matches!(
            node.kind(self.ast),
            SyntaxKind::CallExpression | SyntaxKind::TaggedTemplateExpression
        ) {
            span.start = span.start.max(span.end.saturating_sub(1));
        }
        self.enter(node)?;
        let parts = self.is_array_call(node, span).and_then(|call| {
            let value = self.read_temporary(span, receiver)?;
            Ok((call, value))
        });
        self.leave();
        let (call, value) = parts?;
        self.push_expr(call.of(value, span), span, Type::Boolean)
    }

    /// The call `Array.isArray(<value>)`, its receiver pushed at the
    /// current level: the call of the prelude's `isArray(value: unknown):
    /// value is unknown[]` as a program's call of it lowers (`calls`'
    /// `method_call`: the argument boxed, the predicate kept), the global
    /// and the method noted as the script's. A prelude that declares no
    /// `Array` or no `isArray` (a defence: the runtime's does) has no such
    /// test.
    pub(super) fn is_array_call(&mut self, node: Node, span: Span) -> Step<IsArrayCall> {
        let (Some(constructor), Some(array)) = (
            self.library.prelude_type("ArrayConstructor"),
            self.library.prelude_value("Array"),
        ) else {
            return Err(self.refuse_kind(node));
        };
        let (
            submilli_front_end::ValueKind::Const { ty: array_ty, .. },
            submilli_front_end::TypeKind::Interface { methods, .. },
        ) = (&array.kind, &constructor.kind)
        else {
            return Err(self.refuse_kind(node));
        };
        let Some(asserted) = methods
            .get(IS_ARRAY)
            .and_then(|method| method.predicate.as_ref())
            .map(|predicate| predicate.asserted_type.clone())
        else {
            return Err(self.refuse_kind(node));
        };
        let iface = constructor.mangled_name.clone();
        self.externals.values.insert(array.mangled_name.clone());
        self.externals
            .methods
            .entry((
                iface.clone(),
                super::validate::MethodKey::Named(IS_ARRAY.into()),
            ))
            .or_default()
            .insert(super::validate::Arity {
                params: 1,
                packs_rest: false,
                type_arguments: 0,
                predicate: true,
                defaults_to_array: false,
            });
        let global = self.push_expr(
            TypedExprKind::GlobalRef {
                mangled: array.mangled_name.clone(),
                name: Ident {
                    name: "Array".into(),
                    span,
                },
            },
            span,
            array_ty.clone(),
        )?;
        Ok(IsArrayCall {
            global,
            iface,
            asserted,
        })
    }

    /// `<temporary> instanceof <class>` at the current level, the read of
    /// the temporary one below it: the test of `group`, of a class's
    /// instances (`Reading::Class`), the contract's `InstanceOf` of the
    /// class's instance type, whatever its type arguments, as `x
    /// instanceof C` is (`classes`' `lower_instance_of`).
    pub(super) fn instance_test(
        &mut self,
        node: Node,
        receiver: &Temporary,
        group: &Group<'l>,
    ) -> Step<ExprId> {
        let span = self.span(node)?;
        let class = self.tested_class(node, group)?;
        self.enter(node)?;
        let value = self.read_temporary(span, receiver);
        self.leave();
        self.push_expr(
            TypedExprKind::InstanceOf {
                value: value?,
                class,
            },
            span,
            Type::Boolean,
        )
    }

    /// The class the test of the class group `group` names: the instance
    /// type of the class of its values, whatever its type arguments (each
    /// `unknown`, which the run-time test does not read).
    pub(super) fn tested_class(&mut self, node: Node, group: &Group<'l>) -> Step<Type> {
        let (Some(instance), Some(entry)) = (group.types.first().copied(), group.class()) else {
            // A defence: a class's group holds its class's instances.
            return Err(self.refuse_kind(node));
        };
        // (Of an intersection, its class's part: `this` of `this & { … }`;
        // of a type parameter, its bound's.)
        let instance = self.bound_instance(instance).unwrap_or(instance);
        let Some(instance) = self.class_part(instance, entry) else {
            return Err(self.refuse_kind(node));
        };
        // (Under its labels: an alias of the instance, `type Q = Map<…>`, a
        // read-only view of it, `ReadonlySet<T>`.)
        let lowered = self.lower_type_at(instance, node)?;
        let Type::ClassRef {
            mangled,
            package,
            name,
            args,
        } = lowered.peel()
        else {
            // A defence: a class's group holds its instances.
            return Err(self.refuse_kind(node));
        };
        self.externals.classes.insert(mangled.clone());
        Ok(Type::ClassRef {
            mangled: mangled.clone(),
            package: package.clone(),
            name: name.clone(),
            args: vec![Type::Unknown; args.len()],
        })
    }

    /// The type the values of a group of a write's or a read's dispatch by
    /// class are viewed as (`class_writes`, `branch`): of a class's group,
    /// its instance; of the objects of no class, their union's type. `held`
    /// is the temporary that holds them.
    pub(super) fn class_group_view(
        &mut self,
        node: Node,
        held: &Temporary,
        group: &Group<'l>,
    ) -> Step<Type> {
        // Of a class's group of instances at several instantiations (a
        // generic class's, `C<number> | C<string>`, which `instanceof` does
        // not tell apart), the one instance of the class they are viewed
        // as (`generic_classes`' `class_view_of_instances`, I-362).
        // Each value viewed as its class's part (`this` of `this & { … }`,
        // I-371): the class's instance.
        if let Some(entry) = group.class() {
            let mut parts = Vec::with_capacity(group.types.len());
            for ty in &group.types {
                // (A type parameter's value: its bound's instance, which the
                // validator reads its values as.)
                let instance = self.bound_instance(*ty);
                let Some(part) = self.class_part(instance.unwrap_or(*ty), entry) else {
                    // A defence: a class's group holds its class's instances.
                    return Err(self.refuse_kind(node));
                };
                // (A read-only view of the class beside it, `ReadonlySet<T>
                // | Set<U>`: the class's instance the view's values are.)
                let part = self.instance_of_view(part, entry).unwrap_or(part);
                if instance.is_some() {
                    self.note_instance_bound(node, held, *ty, part)?;
                }
                if !parts.contains(&part) {
                    parts.push(part);
                }
            }
            let view = match parts.as_slice() {
                [one] => *one,
                [first, ..] => {
                    let symbol = self.checker.ty(*first).symbol;
                    match self.class_view_of_instances(&parts, symbol) {
                        Some(view) => view,
                        // A defence: a class's group holds its instances.
                        None => return Err(self.refuse_kind(node)),
                    }
                }
                [] => return Err(self.refuse_kind(node)),
            };
            let lowered = self.lower_type_at(view, node)?;
            // A defence: a class's instance lowers to its class.
            if !matches!(lowered.peel(), Type::ClassRef { .. }) {
                return Err(self.refuse_kind(node));
            }
            return Ok(lowered);
        }
        let union = self.checker.get_union_type(&group.types);
        self.lower_type_at(union, node)
    }

    /// The class's instance a value of `ty` is read as beside other values in
    /// a dispatch by class, where `ty` is no class's own: the bound of a type
    /// parameter (`T extends Set<number>`, `T extends D`) or of another
    /// generic form (`T & {}`, `O["s"]`, `NoInfer<T>`, a deferred conditional
    /// type, I-598). `None` for any other type (a bound that is a union, an
    /// object type, no bound; an interface that extends a class, whose values
    /// need not be its instances).
    pub(super) fn bound_instance(&mut self, ty: TypeId) -> Option<TypeId> {
        let bound = self.generic_form_bound(ty)?;
        self.instance_class_entry(bound).is_some().then_some(bound)
    }

    /// The class's instance that `ty` maps as it is (`Set<number>` of a
    /// `Readonly<Set<number>>`, and of a `Q<Set<number>>` of the script's
    /// `type Q<T> = { readonly [K in keyof T]: T[K] }`), or a generic form's
    /// bound ([`Self::bound_instance`]) that it maps so (`Readonly<T>`, `T
    /// extends Set<number>`); `None` for any other type.
    fn mapped_instance(&mut self, ty: TypeId) -> Option<TypeId> {
        let mut mapped = self.innermost_mapped_as_it_is(ty);
        if let Some(argument) = self.argument_mapped_as_it_is(mapped) {
            mapped = self.innermost_mapped_as_it_is(argument);
        }
        if mapped == ty {
            return None;
        }
        let instance = self.bound_instance(mapped).unwrap_or(mapped);
        self.instance_class_entry(instance)
            .is_some()
            .then_some(instance)
    }

    /// Whether `ty` is a generic form other than a type parameter, or a mapped
    /// type of one, whose values a read takes through its bound
    /// ([`Self::bound_instance`], [`Self::interface_bound`]).
    pub(super) fn is_read_through_bound(&mut self, ty: TypeId) -> bool {
        !self
            .checker
            .ty(ty)
            .flags
            .intersects(TypeFlags::TYPE_PARAMETER)
            && self.generic_form_bound(ty).is_some()
    }

    /// The interface of the script a value of `ty` is read as beside other
    /// values, where `ty` is a generic form that is no type parameter (`T &
    /// {}`, `O["s"]`, `NoInfer<T>`) and its bound is an interface that extends
    /// a class (`interface M extends Map<K, V>`, I-598), which declares no
    /// member it inherits: the form's own tree type names none of them.
    fn interface_bound(&mut self, ty: TypeId) -> Option<TypeId> {
        let data = self.checker.ty(ty);
        if data.flags.intersects(TypeFlags::TYPE_PARAMETER) {
            return None;
        }
        // (`O["s"]`, `NoInfer<T>` and a deferred conditional type are written as
        // no object type at all, `T & {}` as one of no member.)
        let is_erased = data.flags.intersects(
            TypeFlags::INDEXED_ACCESS | TypeFlags::SUBSTITUTION | TypeFlags::CONDITIONAL,
        ) || self.is_non_nullable_generic(ty);
        let bound = self.generic_form_bound(ty)?;
        let is_object = |lowerer: &mut Self| {
            let object = lowerer
                .checker
                .ty(bound)
                .flags
                .intersects(TypeFlags::OBJECT);
            object
                && lowerer.instance_class_entry(bound).is_none()
                && !lowerer.checker.is_array_or_tuple_type(bound)
        };
        (self.is_interface_of_class(bound) || is_erased && is_object(self)).then_some(bound)
    }

    /// Whether `ty` is an interface that extends a class, itself or by a base,
    /// and is no class's instance itself.
    pub(super) fn is_interface_of_class(&mut self, ty: TypeId) -> bool {
        let symbol = self.checker.ty(ty).symbol;
        !symbol.is_nil()
            && self
                .checker
                .sym(symbol)
                .flags
                .intersects(crate::prelude::SymbolFlags::INTERFACE)
            && self.instance_class_entry(ty).is_none()
            && self.extends_class(ty)
    }

    /// The base constraint of `ty`, a type parameter or another generic form
    /// of an object (`T & {}`, `O["s"]`, `NoInfer<T>`, a deferred conditional
    /// type), or of the one such a form is a mapped type of
    /// (`Readonly<T>`, whose values are `T`'s); `None`
    /// for any other type, or one of no bound.
    fn generic_form_bound(&mut self, ty: TypeId) -> Option<TypeId> {
        let ty = self.innermost_mapped_as_it_is(ty);
        let data = self.checker.ty(ty);
        let generic = data.flags.intersects(TypeFlags::INSTANTIABLE)
            || matches!(data.data, TypeData::Intersection(_))
                && self.checker.is_generic_object_type(ty);
        if !generic {
            return None;
        }
        let bound = self.checker.get_base_constraint_of_type(ty);
        bound.is_some().then_some(bound)
    }

    /// Notes for the validator that the values of `ty`, a generic form, that
    /// `held` holds are `instance`'s ([`Self::bound_instance`]). A type parameter's bound
    /// it reads itself.
    fn note_instance_bound(
        &mut self,
        node: Node,
        held: &Temporary,
        ty: TypeId,
        instance: TypeId,
    ) -> Step<()> {
        let lowered = self.lower_type_at(ty, node)?;
        if !matches!(lowered.peel(), Type::TypeVar(_)) {
            let instance = self.lower_type_at(instance, node)?;
            self.externals
                .instance_bounds
                .entry(held.name.name.clone())
                .or_default()
                .insert(super::elements::unlabeled(&lowered).clone(), instance);
        }
        Ok(())
    }

    /// The instance of the prelude's class `entry` that a value of `part`,
    /// a read-only view of the class, is (`ReadonlyMap<K, V>`, the
    /// prelude's alias `Readonly<Map<K, V>>` that the internal file declares
    /// as an interface of the same type parameters): the class at the
    /// view's type arguments. `None` where `part` is no view of `entry`.
    pub(super) fn instance_of_view(&mut self, part: TypeId, entry: &TypeSymbol) -> Option<TypeId> {
        let symbol = self.checker.ty(part).symbol;
        if symbol.is_nil() || !submilli_front_end::mangle::is_builtin(&entry.mangled_name) {
            return None;
        }
        let name =
            crate::sources::literal_text(self.ast.names.text(&self.checker.sym(symbol).name));
        if crate::global_scope::viewed_collection(&name) != Some(entry.name.as_str()) {
            return None;
        }
        let class =
            self.checker
                .get_global_symbol(&entry.name, crate::prelude::SymbolFlags::CLASS, None);
        if class.is_nil() {
            return None;
        }
        let declared = self.checker.get_declared_type_of_symbol(class);
        let count = self
            .checker
            .ty(declared)
            .data
            .as_interface_type()?
            .type_parameters()
            .len();
        let arguments = self.checker.type_arguments_of(part).to_vec();
        (arguments.len() == count).then(|| self.checker.create_type_reference(declared, &arguments))
    }

    /// The branch of `group`, the last of its chain or the only one, whose
    /// test no node runs ([`Self::group_branch`]).
    pub(super) fn branch(
        &mut self,
        site: &Site,
        receiver: &HeldReceiver,
        group: &Group<'l>,
        branch: &mut dyn FnMut(
            &mut Self,
            &Group<'l>,
            Option<ExprId>,
        ) -> Step<(TypedExprKind, Type)>,
    ) -> Step<ExprId> {
        self.group_branch(site, receiver, (group, Proof::Types), branch)
    }

    /// The branch of `group` at the current level: `branch` on the
    /// temporary viewed as the group's values (a `Cast` with no check, which
    /// `proof` proves; a level below the branch, the temporary's read one
    /// below the view); a field's call has no view, as it calls the held
    /// function.
    fn group_branch(
        &mut self,
        site: &Site,
        receiver: &HeldReceiver,
        (group, proof): (&Group<'l>, Proof),
        branch: &mut dyn FnMut(
            &mut Self,
            &Group<'l>,
            Option<ExprId>,
        ) -> Step<(TypedExprKind, Type)>,
    ) -> Step<ExprId> {
        let node = site.node;
        let span = self.span(node)?;
        // A read views every group; a call, all but the objects that call
        // a held field function (by name, or through their constraint's
        // view, I-186) and the primitives that have no such member (whose
        // call is of `undefined`, I-184); the callee's read, only those
        // objects.
        let field = group.reading.holds_callee();
        let absent = matches!(group.reading, Reading::Absent | Reading::Unreached);
        let needs_view = match site.used {
            // A primitive that has no such property gives `undefined` and
            // views nothing; nor does a method read off the prototype, whose
            // closure reads no receiver (`function_values`).
            Use::Read => !absent && !matches!(group.reading, Reading::Method(_)),
            Use::Call => !field && !absent,
            Use::Callee => field,
        };
        let viewed = if let (true, Reading::Own { ty }) = (needs_view, group.reading) {
            Some(self.own_view(node, span, &receiver.temporary, ty)?)
        } else if needs_view {
            let viewed_ty = self.viewed_type(node, receiver, group)?;
            Some(self.view(node, span, receiver, (group, proof), viewed_ty)?)
        } else {
            None
        };
        let (kind, branch_ty) = branch(self, group, viewed)?;
        self.push_expr(kind, span, branch_ty)
    }

    /// The type the values of `group` are viewed as: of a receiver whose
    /// type is no union, its objects are the held value itself (of a type
    /// parameter, its view through the bound); a group of a type
    /// parameter's value, its refinement to the group's types; a group
    /// that holds a type parameter, the refinement of the group's type
    /// with each type parameter as its bound, as a member is read through
    /// a bound (`lower_receiver`); any other, the group's type.
    fn viewed_type(
        &mut self,
        node: Node,
        receiver: &HeldReceiver,
        group: &Group<'l>,
    ) -> Step<Type> {
        let viewed = self.group_view(node, receiver, group)?;
        // A group that reads through a part of its intersection, that
        // part's view of the group's.
        match group.reading {
            // A member of a held `this` narrowed to one class it may be an
            // instance of, beside another part (`this & D & Record<"z",
            // unknown>`, `this & D & J`), read through the base constraint
            // of its `this`, which the tree holds no type parameter for:
            // refused with its owner, as at the base (I-523). (An unreached
            // `this`'s is read through its part, `class_this_part`.)
            Reading::ConstraintField { .. }
                if let Some(held) = group
                    .types
                    .iter()
                    .chain(receiver.checker_ty.iter())
                    .copied()
                    .find(|ty| self.holds_one_class_this(*ty)) =>
            {
                Err(self.refuse_held_class_this(node, held))
            }
            Reading::Part { part, .. } | Reading::ConstraintField { part } => {
                let around = match group.types.as_slice() {
                    [only] => Some(*only),
                    _ => receiver.checker_ty,
                };
                // A part of a type parameter's bound refines the value's
                // own type, not its view through the bound (I-173).
                let bound_view = receiver.bound_view.is_some()
                    || group.types.iter().any(|ty| {
                        self.checker
                            .ty(*ty)
                            .flags
                            .intersects(TypeFlags::TYPE_PARAMETER)
                    });
                let is_bounded = group
                    .types
                    .iter()
                    .any(|ty| self.interface_bound(*ty).is_some());
                let whole = match viewed {
                    Type::Refined { original, .. }
                        if is_bounded
                            || bound_view
                                && around.is_some_and(|around| {
                                    self.generic_constraint(around).is_some()
                                }) =>
                    {
                        *original
                    }
                    viewed => viewed,
                };
                self.part_view_type(node, whole, part, around)
            }
            // An element of a group that holds an intersection, through
            // its view as the part that reads elements (I-169); of a group
            // of a generic intersection (alone, `element_groups`), through
            // the view of the value as its constraint's indexed part, or as
            // its constraint (`T & { e?: number }`, `T extends string`): the
            // bound's view and the part's in one (review round 2).
            // The arrays or byte arrays of a group a run-time test tells
            // apart (INT-120), viewed as what the test proved them where
            // that view reads no element by index (`built_in_view`).
            Reading::Indexed(_) => self.elements_view(node, group, viewed),
            // The arrays beside a class's instance whose union the tree reads no
            // element of (`RegExpMatchArray | [number, string]`, I-512): as
            // `Array.isArray` proves them, their elements at the type
            // TypeScript gives them.
            Reading::Element { bytes: false, .. }
                if super::elements::indexing(&viewed)
                    != Some(super::elements::Indexing::ByElement) =>
            {
                Ok(Type::Array(Box::new(Type::Unknown)))
            }
            // The arrays or byte arrays of a call told apart by kind, whose
            // method the view calls (INT-131).
            _ if matches!(group.test, Test::Array | Test::Bytes) => {
                self.elements_view(node, group, viewed)
            }
            _ => Ok(viewed),
        }
    }

    /// `viewed`, the view of the values of `group`, refined by the types
    /// whose elements they read ([`Self::viewed_type`]).
    fn elements_view(&mut self, node: Node, group: &Group<'l>, viewed: Type) -> Step<Type> {
        let view = if let [only] = group.types.as_slice()
            && self.is_generic_intersection(*only)
        {
            let holder = self.element_holder(*only);
            let part = self.indexed_part_of(holder).unwrap_or(holder);
            let lowered = self.lower_type_at(part, node)?;
            if matches!(&viewed, Type::Refined { ty, .. } if **ty == lowered) {
                viewed
            } else {
                self.refinement(node, viewed, lowered)?
            }
        } else if let Some(elements) = self.generic_elements_view(group) {
            // (The values' own type, not its view through their bounds,
            // refined by what they read elements as.)
            let lowered = self.lower_type_at(elements, node)?;
            let whole = match viewed {
                Type::Refined { original, .. } => *original,
                viewed => viewed,
            };
            let elements = self.kind_view(group, lowered);
            return self.refinement(node, whole, elements);
        } else {
            match super::keyed::indexed_view(&viewed) {
                Some(parts) => self.refinement(node, viewed, parts)?,
                None => viewed,
            }
        };
        Ok(self.kind_view(group, view))
    }

    /// `viewed`, the view of the values of `group`, as what its run-time
    /// test proved them where that tells kinds of objects apart
    /// ([`Self::built_in_view`]).
    fn kind_view(&self, group: &Group<'l>, viewed: Type) -> Type {
        match group.test {
            Test::Array | Test::Bytes => self.built_in_view(group, viewed),
            Test::Tag | Test::Class(_) => viewed,
        }
    }

    /// The view of the values of `group`, a group of arrays or of byte
    /// arrays that its run-time test told apart ([`Test::Array`],
    /// [`Test::Bytes`]), whose own view is `viewed`: `unknown[]` where the
    /// test admits an array of another type ([`Group::admits`]); else that
    /// view where the tree reads elements of it by index as the test's values
    /// read them (a union of arrays and tuples, a byte array); else, of byte
    /// arrays, the prelude's `Uint8Array`; of arrays, a regex match array
    /// where the group holds one, whose element read is every array's (the
    /// host's `$Array`), with the test of a group that took no part, which no
    /// other array has; else `unknown[]`, the type `Array.isArray` proves,
    /// whose elements the tree reads at the type TypeScript gives them (a
    /// value of an object type that the array is, I-299).
    pub(super) fn built_in_view(&self, group: &Group<'l>, viewed: Type) -> Type {
        let reads_by_index = matches!(
            super::elements::indexing(&viewed),
            Some(super::elements::Indexing::ByElement)
        ) && !viewed.is_string_shaped();
        match group.test {
            Test::Bytes if matches!(viewed.peel(), Type::Uint8Array) => viewed,
            Test::Bytes => Type::Uint8Array,
            _ if group.admits => Type::Array(Box::new(Type::Unknown)),
            _ if reads_by_index && !viewed.is_regexp_match_array() => viewed,
            // (A `RegExpMatchArray` before an exec array: every array of
            // the group is one at run time, `keyed`'s
            // `views_hold_every_value`.)
            _ => match viewed.peel() {
                Type::Union(members) => members
                    .iter()
                    .find(|member| super::keyed::is_prelude_interface(member, "RegExpMatchArray"))
                    .or_else(|| members.iter().find(|member| member.is_regexp_match_array()))
                    .cloned()
                    .unwrap_or_else(|| Type::Array(Box::new(Type::Unknown))),
                _ if viewed.is_regexp_match_array() => viewed,
                _ => Type::Array(Box::new(Type::Unknown)),
            },
        }
    }

    /// The view of a value of `whole`, an intersection, as its part
    /// `part`: the refinement of the one by the other.
    /// The part is the lowered intersection's own member of it (an alias's
    /// label kept, `A` of an `A & { e?: number }` with `type A =
    /// number[]`), which is what the view refines (round 4).
    /// `around` is the checker's type `whole` lowers: a part of an alias's
    /// body is lowered inside it (`type R = R[] & { e?: number }`: the
    /// part `R[]` holds the alias's back-edge, as the body does; round 6).
    /// A part no member of the lowered intersection is (a defence) is
    /// refused as the member of an intersection the base refused.
    pub(super) fn part_view_type(
        &mut self,
        node: Node,
        whole: Type,
        part: TypeId,
        around: Option<TypeId>,
    ) -> Step<Type> {
        // A part of the base constraint of a value of a type parameter or
        // of a generic intersection (I-173, I-174): the value's own type
        // (`whole`, not its bound's view) refined by the part, lowered on its own,
        // as the bound's view is (`refined_by_bound`): the bound's view
        // and the part's in one.
        if let Some(around) = around
            && self.generic_constraint(around).is_some()
        {
            let lowered = self.lower_type_at(part, node)?;
            return self.refinement(node, whole, lowered);
        }
        let lowered = match around {
            Some(around) => self.lower_type_inside_alias_at(part, around, node)?,
            None => self.lower_type_at(part, node)?,
        };
        let Some(part) = own_part(&whole, &lowered) else {
            return Err(self.refuse_member_not_of_one_interface(
                node,
                super::members::NotOneInterface::Intersection,
            ));
        };
        self.refinement(node, whole, part)
    }

    /// The refinement of `original` by `ty`, within the contract's limits
    /// of a type (a level above its types), at `node`.
    pub(super) fn refinement(&mut self, node: Node, original: Type, ty: Type) -> Step<Type> {
        let refined = Type::Refined {
            original: Box::new(original),
            ty: Box::new(ty),
        };
        if let Err(exceeded) = submilli_front_end::type_size::check(&refined) {
            let span = self.span(node)?;
            return Err(super::script::Stop::Failed(
                super::types::TypeLimit::from(exceeded).into_failure(Some(span)),
            ));
        }
        Ok(refined)
    }

    /// Has the next lowering of the receiver `receiver` view it as the
    /// part `part` of its intersection ([`Reading::Part`]).
    pub(super) fn view_as_part(&mut self, receiver: Node, part: TypeId) {
        let receiver = super::expressions::skip_parentheses(self.ast, receiver);
        self.dispatch_state.part = Some((receiver, part));
    }

    /// Has the next lowering of the receiver `receiver` view it as the
    /// instance of the class `class` (the checker's declared type of the
    /// class), which every value of the receiver is: a `Cast` with no
    /// check, an upcast (`classes`' `view_class_receiver`).
    pub(super) fn view_as_class(&mut self, receiver: Node, class: TypeId) {
        let receiver = super::expressions::skip_parentheses(self.ast, receiver);
        self.dispatch_state.class = Some((receiver, class, false));
    }

    /// Has the next lowering of the receiver `receiver` view it as the
    /// instance of the class `class` through a checked `Cast`: a value the
    /// contract writes as no class's instance (an intersection with one,
    /// written as one object type), whose private name is read on it
    /// (`private_names`).
    pub(super) fn view_as_checked_class(&mut self, receiver: Node, class: TypeId) {
        let receiver = super::expressions::skip_parentheses(self.ast, receiver);
        self.dispatch_state.class = Some((receiver, class, true));
    }

    /// The class to view the receiver `receiver` as, and whether the view
    /// is checked ([`Self::view_as_class`],
    /// [`Self::view_as_checked_class`]), taken. (The check is the view's
    /// own, so that a view taken inside the receiver's lowering, of a
    /// nested access, cannot change it.)
    pub(super) fn take_class_view(&mut self, receiver: Node) -> Option<(TypeId, bool)> {
        let receiver = super::expressions::skip_parentheses(self.ast, receiver);
        match self.dispatch_state.class {
            Some((viewed, class, checked)) if viewed == receiver => {
                self.dispatch_state.class = None;
                Some((class, checked))
            }
            _ => None,
        }
    }

    /// The part to view the receiver `receiver` as ([`Self::view_as_part`]),
    /// taken: the receiver's lowering views it so.
    pub(super) fn take_part_view(&mut self, receiver: Node) -> Option<TypeId> {
        let receiver = super::expressions::skip_parentheses(self.ast, receiver);
        match self.dispatch_state.part {
            Some((viewed, part)) if viewed == receiver => {
                self.dispatch_state.part = None;
                Some(part)
            }
            _ => None,
        }
    }

    /// The type the values of `group` are viewed as, before a part's view
    /// ([`Self::viewed_type`]).
    fn group_view(&mut self, node: Node, receiver: &HeldReceiver, group: &Group<'l>) -> Step<Type> {
        // Instances of one class at several instantiations (I-362): the
        // class's one view of them (`class_group_view`).
        if group.class().is_some() && receiver.bound_view.is_none() {
            return self.class_group_view(node, &receiver.temporary, group);
        }
        if receiver
            .checker_ty
            .is_some_and(|ty| group.types.as_slice() == [ty])
        {
            return Ok(receiver
                .bound_view
                .clone()
                .unwrap_or_else(|| receiver.temporary.ty.clone()));
        }
        if group.class().is_some() && group.types.len() > 1 {
            // (Of a receiver read through its bound, that view of the value.)
            let instance = self.class_group_view(node, &receiver.temporary, group)?;
            return self.refinement_within_limits(node, receiver.temporary.ty.clone(), instance);
        }
        let union = self.checker.get_union_type(&group.types);
        // A receiver of an alias holds its body's members as the body
        // writes them (a recursive alias's back-edge, `AliasRef`): the
        // group's types are lowered there.
        let group_ty = match (receiver.checker_ty, &receiver.temporary.ty) {
            (Some(around), Type::Alias { .. }) if union == around => receiver.temporary.ty.clone(),
            (Some(around), Type::Alias { .. }) => {
                self.lower_type_inside_alias_at(union, around, node)?
            }
            _ => self.lower_type_at(union, node)?,
        };
        let (original, ty) = match &receiver.bound_view {
            Some(_) => (receiver.temporary.ty.clone(), group_ty),
            None => match self.group_bounds(node, group)? {
                // (A form the tree writes as its bound already, `T & {}`.)
                Some(bounds) if matches!(&group_ty, Type::Refined { ty, .. } if **ty == bounds) => {
                    return Ok(group_ty);
                }
                Some(bounds) => (group_ty, bounds),
                None => return Ok(group_ty),
            },
        };
        self.refinement_within_limits(node, original, ty)
    }

    /// The type of `group`'s values with each type parameter as its bound,
    /// as a member is read through a bound (`lower_receiver`), and each other
    /// generic form as the interface that bounds it
    /// ([`Self::interface_bound`]); `None` where the group holds neither.
    pub(super) fn group_bounds(&mut self, node: Node, group: &Group<'l>) -> Step<Option<Type>> {
        let mut has_parameter = false;
        let mut bounds = Vec::with_capacity(group.types.len());
        for ty in group.types.clone() {
            if let Some(bound) = self.interface_bound(ty) {
                has_parameter = true;
                bounds.push(bound);
                continue;
            }
            if !self
                .checker
                .ty(ty)
                .flags
                .intersects(TypeFlags::TYPE_PARAMETER)
            {
                bounds.push(ty);
                continue;
            }
            has_parameter = true;
            let bound = self.checker.get_base_constraint_of_type(ty);
            // A defence: the pin finds no member on a type
            // parameter of no bound (TS2339).
            if bound.is_nil()
                || self
                    .checker
                    .ty(bound)
                    .flags
                    .intersects(TypeFlags::TYPE_PARAMETER)
            {
                return Err(self.refuse_kind(node));
            }
            bounds.push(bound);
        }
        if !has_parameter {
            return Ok(None);
        }
        let bounded = self.checker.get_union_type(&bounds);
        Ok(Some(self.lower_type_at(bounded, node)?))
    }

    /// The refinement of `original` by `ty`, within the contract's limits
    /// of a type.
    pub(super) fn refinement_within_limits(
        &mut self,
        node: Node,
        original: Type,
        ty: Type,
    ) -> Step<Type> {
        let refined = Type::Refined {
            original: Box::new(original),
            ty: Box::new(ty),
        };
        // The refinement is a level above its types: every type of the
        // tree is within the contract's limits.
        if let Err(exceeded) = submilli_front_end::type_size::check(&refined) {
            let span = self.span(node)?;
            return Err(super::script::Stop::Failed(
                super::types::TypeLimit::from(exceeded).into_failure(Some(span)),
            ));
        }
        Ok(refined)
    }

    /// The held receiver viewed as `viewed_ty`, a level below the current
    /// one, its read one below the view: [`VIEW_LEVELS`] levels.
    fn view(
        &mut self,
        node: Node,
        span: Span,
        receiver: &HeldReceiver,
        (group, proof): (&Group<'l>, Proof),
        viewed_ty: Type,
    ) -> Step<ExprId> {
        self.enter(node)?;
        let value = self.enter(node).and_then(|()| {
            let value = self.read_temporary(span, &receiver.temporary);
            self.leave();
            value
        });
        let viewed = value.and_then(|value| {
            self.push_expr(
                TypedExprKind::Cast {
                    value,
                    target_ty: viewed_ty.clone(),
                    check: None,
                },
                span,
                viewed_ty.clone(),
            )
        });
        self.leave();
        // (An interface over an array is one by its declaration, which the
        // tree's type only names.)
        if let Ok(view) = viewed
            && proof == Proof::Types
            && (matches!(group.test, Test::Array | Test::Bytes)
                || matches!(group.reading, Reading::Element { .. }))
        {
            self.externals.kind_views.insert(view);
        }
        viewed
    }

    /// The held receiver viewed as `group`'s values, as a read's branch
    /// views them ([`Self::viewed_type`]), a level below the current one,
    /// the read of the temporary two: the receiver of a write by the
    /// values' kind (`keyed`'s `write_by_element`).
    pub(super) fn group_receiver_view(
        &mut self,
        node: Node,
        span: Span,
        receiver: &HeldReceiver,
        (group, proof): (&Group<'l>, Proof),
    ) -> Step<ExprId> {
        let viewed_ty = self.viewed_type(node, receiver, group)?;
        self.view(node, span, receiver, (group, proof), viewed_ty)
    }

    /// A read of the temporary `temp`, at `span`.
    pub(super) fn read_temporary(&mut self, span: Span, temp: &Temporary) -> Step<ExprId> {
        self.push_expr(
            TypedExprKind::LocalRef {
                ident: Ident {
                    name: temp.name.name.clone(),
                    span,
                },
                boxed: false,
            },
            span,
            temp.ty.clone(),
        )
    }
}

/// A dispatch's held receiver: its temporary, its type in the tree and the
/// checker's type of the receiver.
pub(super) struct HeldReceiver {
    /// The temporary that holds the receiver, of the receiver's type.
    temporary: Temporary,
    checker_ty: Option<TypeId>,
    /// Of a value of a type parameter, its view through the bound.
    bound_view: Option<Type>,
}

impl HeldReceiver {
    /// The temporary that holds the receiver.
    pub(super) fn temporary(&self) -> &Temporary {
        &self.temporary
    }
}

/// The call `Array.isArray(<value>)` but its argument
/// ([`Lowerer::is_array_call`]).
pub(super) struct IsArrayCall {
    /// The read of the global `Array`.
    global: ExprId,
    /// The prelude's `ArrayConstructor`.
    iface: MangledName,
    /// The type the method's predicate asserts.
    asserted: Type,
}

impl IsArrayCall {
    /// The call of `value`, at `span`.
    pub(super) fn of(self, value: ExprId, span: Span) -> TypedExprKind {
        TypedExprKind::GenericMethodCall {
            private_name: None,
            receiver: self.global,
            iface: self.iface,
            member: submilli_front_end::Member::Named(Ident {
                name: IS_ARRAY.into(),
                span,
            }),
            type_args: Vec::new(),
            args: vec![submilli_front_end::typed_ast::GenericArgument {
                expr: value,
                is_generic: true,
            }],
            return_cast: None,
            type_predicate: Some(Box::new(submilli_front_end::TypePredicate {
                parameter_index: 0,
                asserted_type: self.asserted,
                kind: submilli_front_end::PredicateKind::Guard,
                subject: submilli_front_end::PredicateSubject::Parameter,
            })),
        }
    }
}

/// How a group's values call the member.
enum GroupCall<'l> {
    /// The method of an interface.
    Method(Method<'l>),
    /// The function a field holds.
    Field,
    /// None: a primitive that has not the member its type has (a branded
    /// primitive's brand's method), whose call throws `TypeError`.
    Absent,
    /// None: the group holds no value ([`Reading::Unreached`]).
    Unreached,
}

/// The groups of a receiver's values for a member, in tag order.
pub(super) struct Groups<'l>(Vec<Group<'l>>);

impl<'l> Groups<'l> {
    /// The groups `groups`, in the order of their tests.
    pub(super) fn of(groups: Vec<Group<'l>>) -> Self {
        Self(groups)
    }
}

/// The state of the dispatches of one script.
#[derive(Default)]
pub(super) struct DispatchState {
    /// How many temporaries the tree has.
    temporaries: u32,
    /// The held arguments of the call being dispatched.
    pub(super) held: Vec<Temporary>,
    /// The held field function of the call being dispatched, where a
    /// group calls one.
    callee: Option<Temporary>,
    /// The held receiver of the dispatch being built, which a group's call
    /// of the held field function passes as `this` (CD-020 (b)).
    receiver: Option<Temporary>,
    /// The key that runs after the receiver it names, while the receiver
    /// is held (`held_key`): the receiver and the key.
    key: Option<(Node, Node)>,
    /// The receiver to view as a part of its intersection, and the part
    /// (`view_as_part`).
    part: Option<(Node, TypeId)>,
    /// The receiver to view as a class every value of it is an instance
    /// of, the class's instance type, and whether the view is checked
    /// (`view_as_class`, `view_as_checked_class`).
    class: Option<(Node, TypeId, bool)>,
    /// The narrowed `this` a dispatch of a member its class does not
    /// declare holds (`narrowed_this`), which `receivers`' `lower_this`
    /// lowers as its class's instance.
    pub(super) narrowed_this: Option<Node>,
    /// The name an own property's view reads (`Reading::Own`) where the
    /// access names it by a key of several names (`keyed_calls`), not by
    /// its name or a literal key (`narrowed_this`' `own_property_name`).
    pub(super) own_name: Option<String>,
}

/// A temporary of a dispatch: a `Const` of a `#` name (its receiver, its
/// callee or one of its arguments), read at the type it was declared at.
#[derive(Clone)]
pub(super) struct Temporary {
    pub(super) name: Ident,
    pub(super) ty: Type,
}

/// The role of a dispatch's held receiver, whose temporaries are
/// `#member_<n>` (the validator tells them by it).
pub(super) const MEMBER_TEMPORARY: &str = "member";

/// The role of a dispatched call's held arguments, `#argument_<n>` (the
/// validator tells them by it).
pub(super) const ARGUMENT_TEMPORARY: &str = "argument";

/// The role of a dispatched call's held field function, `#callee_<n>`.
pub(super) const CALLEE_TEMPORARY: &str = "callee";

/// The role of an element's key held by its name, `#key_<n>`.
pub(super) const KEY_TEMPORARY: &str = "key";

/// What a dispatch lowers: the read or call `node` of a member of the
/// value `left`, with a call's written `arguments`, of the type `ty`, and
/// the field whose function a call's objects call (`callee`).
pub(super) struct Site {
    pub(super) node: Node,
    pub(super) left: Node,
    pub(super) arguments: Vec<Argument>,
    pub(super) used: Use,
    pub(super) ty: Type,
    pub(super) callee: Option<Ident>,
    /// The receiver, held already where no node of the source writes it:
    /// the value a pattern takes apart (`patterns`), read for `left`, which
    /// is then the pattern's element; and the name of the property read of
    /// it (`None`: an element).
    pub(super) held: Option<(Held, Option<String>)>,
    /// Of a call whose `?.` the dispatch tests (`chains`'
    /// `is_dispatched`, I-349): `undefined` where the value's group holds
    /// no function, before the arguments are held.
    pub(super) optional: bool,
}

/// The method a group whose values read a member as `reading` calls, named
/// at `at`: an interface's method (or a part's of the value's
/// intersection), or a class's, called on the value viewed as the class's
/// instance, as the class's route calls it (`classes`). `None` for any
/// other reading.
pub(super) fn group_method(reading: Reading<'_>, at: Node) -> Option<Method<'_>> {
    match reading {
        Reading::Interface(InterfaceMember {
            owner,
            kind: MemberKind::Method(key, sig),
        })
        | Reading::Part {
            member:
                InterfaceMember {
                    owner,
                    kind: MemberKind::Method(key, sig),
                },
            ..
        } => Some(Method {
            owner,
            key,
            sig,
            overload: None,
            at,
        }),
        Reading::Class(ClassMember {
            owner,
            kind: ClassMemberKind::Method(method, sig),
            ..
        }) => Some(Method {
            owner,
            key: submilli_front_end::MemberKey::Named(method),
            sig,
            overload: None,
            at,
        }),
        Reading::Interface(_)
        | Reading::Part { .. }
        | Reading::Class(_)
        | Reading::Field
        | Reading::ConstraintField { .. }
        | Reading::Absent
        | Reading::Unreached
        | Reading::Own { .. }
        | Reading::Element { .. }
        | Reading::Indexed(_)
        | Reading::Method(_) => None,
    }
}

/// The flags of a primitive type, whose values have its run-time tag.
pub(super) const PRIMITIVE_FLAGS: TypeFlags = TypeFlags::STRING_LIKE
    .union(TypeFlags::NUMBER_LIKE)
    .union(TypeFlags::BOOLEAN_LIKE)
    .union(TypeFlags::BIG_INT_LIKE);

/// The member of the intersection `whole` (without its own labels, or the
/// type a refinement views it as) that is `part` but for the labels of
/// aliases above each.
fn own_part(whole: &Type, part: &Type) -> Option<Type> {
    let mut whole = whole;
    loop {
        match whole {
            Type::Alias { ty, .. } | Type::Readonly(ty) => whole = ty,
            Type::Refined { ty, .. } => whole = ty,
            _ => break,
        }
    }
    let Type::Intersection(parts) = whole else {
        return None;
    };
    let bare = without_alias_labels(part);
    parts
        .iter()
        .find(|member| without_alias_labels(member) == bare)
        .cloned()
}

/// `ty` without the labels of the aliases above it.
fn without_alias_labels(ty: &Type) -> &Type {
    let mut ty = ty;
    while let Type::Alias { ty: inner, .. } = ty {
        ty = inner;
    }
    ty
}

/// The primitive type of `tag` among `primitives`; `None` for an object's.
fn primitive_of(primitives: &[(TypeId, Tag)], tag: Tag) -> Option<TypeId> {
    primitives
        .iter()
        .find(|(_, of)| *of == tag)
        .map(|(primitive, _)| *primitive)
}
