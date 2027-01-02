//! The runtime test of an interface of the global scope
//! (`InterfaceNarrowingTest`, which the back end reads where it tests a
//! value against the interface), for every reference to one, with its type
//! arguments (INT-014, INT-005), as upstream's `interface_narrowing_test`
//! (`infer/classes.rs`) builds it:
//!
//! - the members are the declaration's, each of the type it has in the
//!   instance: the checker's type of the member, lowered, where the
//!   instance is a type of the program, and the declaration's with the
//!   type arguments in the place of the type parameters otherwise; a
//!   generic method as a generic function type (upstream's
//!   `method_value_type`, D-240, INT-049); the call signature likewise as
//!   the test's `call` (upstream's `interface_signature`);
//! - the values other than a structural object that satisfy the interface
//!   (its "carriers": a number, a string, an array, a `Map`, …) are found
//!   as upstream finds them, with TypeScript's assignability in the place
//!   of upstream's own relation (D-173): a primitive that is assignable to
//!   the instance, and the arrays, sets and maps that are, tried over the
//!   types the members hold (upstream's `collection_interface_carriers`);
//!   and the host's representation of a prelude or standard-library
//!   interface, which upstream names by the interface's own name.
//!
//! An object type's test is built the same way (upstream's
//! `interface_narrowing_test` of a `Type::Object`, I-673): its fields and
//! index signatures, and the carriers TypeScript's assignability admits
//! over the checker's type it was lowered from, a function's among them
//! (I-679); so is the function carrier of an interface of no call
//! signature. A required member the prelude's `Object` declares at a type
//! TypeScript relates to the member's is optional in a test: every value
//! has it (I-675).
//!
//! What a declaration's member names rule out is read once per
//! declaration ([`Fit`]): a required member that a carrier's interface
//! lacks rules out every instance, so most interfaces ask the relation
//! nothing.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use rustc_hash::{FxHashMap, FxHashSet};
use submilli_front_end::compiler_limits::{MAX_TYPE_DEPTH, MAX_TYPE_NODES};
use submilli_front_end::package_declaration::is_internal_slot;
use submilli_front_end::type_size::{
    TypeLimits, TypeTooLarge, for_each_child, map_children, measure, normalize_tuple,
};
use submilli_front_end::typed_ast::{InterfaceCarrier, InterfaceNarrowingTest, TypeofTagKind};
use submilli_front_end::{
    Dispatch, GenericParameters, IndexSignature, MangledName, MethodSig, ObjectField, Param, Type,
    TypeKind, TypeSymbol, mangle, split_index_signatures,
};

use super::declared::TypeEntry;
use super::elements::holds_mapped_intersection;
use super::kept_memory::{bytes_of, bytes_of_all};
use super::known_members::KnownMembers;
use super::script::Lowerer;
use super::structures::without_undefined;
use super::types::TypeLimit;
use crate::prelude::{IndexInfoId, SignatureKind, SymbolId, TypeData, TypeFlags, TypeId};
use crate::sources::{literal_text, text_of};

/// An interface's members in an instance, its call signature's function
/// type, and the types its properties hold there
/// ([`Lowerer::interface_members`]).
type InstanceMembers = (BTreeMap<String, ObjectField>, Option<Type>, Vec<TypeId>);

/// The prelude interfaces whose values are no structural objects: the
/// primitives' and the collections' (upstream's
/// `primitive_interface_carriers` and `collection_interface_carriers`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Family {
    Number,
    Boolean,
    String,
    BigInt,
    Uint8Array,
    Array,
    Set,
    Map,
}

/// The prelude's interfaces of the arrays that have members of their own: those
/// that a match of a regular expression gives.
const MATCH_ARRAYS: [&str; 2] = ["RegExpMatchArray", "RegExpExecArray"];

const FAMILIES: [Family; 8] = [
    Family::Number,
    Family::Boolean,
    Family::String,
    Family::BigInt,
    Family::Uint8Array,
    Family::Array,
    Family::Set,
    Family::Map,
];

impl Family {
    /// The prelude's interface of the family's values.
    fn interface(self) -> &'static str {
        match self {
            Self::Number => "Number",
            Self::Boolean => "Boolean",
            Self::String => "String",
            Self::BigInt => "BigInt",
            Self::Uint8Array => "Uint8Array",
            Self::Array => "Array",
            Self::Set => "Set",
            Self::Map => "Map",
        }
    }

    fn index(self) -> usize {
        match self {
            Self::Number => 0,
            Self::Boolean => 1,
            Self::String => 2,
            Self::BigInt => 3,
            Self::Uint8Array => 4,
            Self::Array => 5,
            Self::Set => 6,
            Self::Map => 7,
        }
    }
}

/// The run-time test of the values of a carrier that is no object of the
/// script's ([`Lowerer::carried_tests`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum CarriedTest {
    /// `typeof`: a primitive's, or a function's.
    Tag(TypeofTagKind),
    /// `Array.isArray`.
    Array,
    /// `instanceof Uint8Array`.
    Bytes,
}

impl CarriedTest {
    /// Whether functions pass it.
    pub(super) fn is_of_functions(self) -> bool {
        self == Self::Tag(TypeofTagKind::Function)
    }
}

/// How the instantiations of a carrier family relate to an interface, as
/// far as the two declarations' member names decide (upstream's
/// `carrier_fit`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Fit {
    /// No instantiation satisfies the interface: it requires a member the
    /// family's interface lacks, or it is weak (every member optional)
    /// and shares none with the family's.
    None,
    /// Every instantiation compares the same members: none of the
    /// family's members that the interface names mentions the family's
    /// type parameters, and no index signature constrains the others.
    /// One question answers for all.
    Uniform,
    /// It depends on the type arguments: each candidate is tried.
    PerInstantiation,
}

/// The members of a carrier family's interface: each name, and whether
/// the member's type mentions the interface's type parameters.
type FamilyMembers<'l> = BTreeMap<&'l str, bool>;

/// The members of the prelude's carrier interfaces, read once.
#[derive(Default)]
enum Families<'l> {
    #[default]
    Unread,
    /// The prelude lacks a carrier interface.
    Missing,
    Read(Rc<[FamilyMembers<'l>; 8]>),
}

/// What the lowering keeps of the interfaces of the global scope.
#[derive(Default)]
pub(super) struct InterfaceTests<'l> {
    /// The checker's type that each reference to an interface or a class
    /// was lowered from (the first of them): what the relation is asked
    /// about, and where a test's members are read.
    instances: BTreeMap<Type, TypeId>,
    /// The checker's types each such reference was lowered from whose type
    /// arguments hold an intersection with a generic mapped type, every one
    /// of them: type parameters of one name and other bounds are written
    /// alike, and TypeScript knows other members of each.
    mapped_instances: BTreeMap<Type, BTreeSet<TypeId>>,
    /// The checker's types each object type was lowered from, every one
    /// of them: the lowering writes them as one type, whose values are
    /// each one's (INT-142's rust review, round 3).
    object_instances: BTreeMap<Type, BTreeSet<TypeId>>,
    /// How each carrier family fits each interface asked about, by the
    /// interface's declaration.
    fits: FxHashMap<TypeEntry<'l>, [Fit; 8]>,
    families: Families<'l>,
    /// The instances of interfaces the host represents, with the carriers
    /// their interfaces name (I-110), read once, at the first test that
    /// asks ([`Lowerer::host_instances`]).
    hosts: Option<Rc<[HostInstance<'l>]>>,
    /// The interfaces of the global scope the host represents, read once
    /// ([`Lowerer::host_declarations`]).
    host_declarations: Option<Rc<[&'l TypeSymbol]>>,
    /// The checker's function type that stands for every function value
    /// (`() => any` of no members of its own), made once
    /// ([`Lowerer::function_satisfies_instance`]).
    any_function: Option<TypeId>,
    /// How many tests were built.
    built: usize,
    /// How many questions the relation was asked.
    related: usize,
}

impl InterfaceTests<'_> {
    /// How many runtime tests of interfaces were built
    /// ([`Lowerer::interface_test`]): one per reference the table holds.
    pub(super) fn built(&self) -> usize {
        self.built
    }

    /// How many questions the checker's relation was asked.
    pub(super) fn related(&self) -> usize {
        self.related
    }
}

/// An instance the program lowered of an interface the host represents
/// (a `RegExp`, a `Temporal` value, a file's `Stat`, …): its declaration,
/// the checker's type, and the carriers its interface names.
struct HostInstance<'l> {
    entry: &'l TypeSymbol,
    instance: TypeId,
    carriers: BTreeSet<InterfaceCarrier>,
}

/// The instance of an interface whose carriers are asked for: its
/// declaration, how each family fits it, the checker's type of the
/// instance with its type arguments, and their lowerings.
struct Asked<'l, 't> {
    /// The interface's declaration; none for an object type.
    entry: Option<&'l TypeSymbol>,
    fits: [Fit; 8],
    instance: TypeId,
    arguments: Vec<TypeId>,
    args: &'t [Type],
    /// The checker's types of the members the test holds: where the
    /// candidates are collected from.
    seeds: Vec<TypeId>,
}

/// What the map of a pair of candidates is asked about
/// ([`Lowerer::map_fits`]).
#[derive(Clone, Copy)]
enum AskedMap {
    /// The interface's instance, which the map is to satisfy.
    Instance(TypeId),
    /// What an entry of the map is, by its key and its value.
    Entry(TypeId),
}

/// A type as a candidate argument of a carrier: the checker's, and its
/// lowering.
#[derive(Clone)]
struct Candidate {
    checker: TypeId,
    lowered: Type,
}

impl<'l> Lowerer<'l, '_> {
    /// The checker's type that the reference `reference` to an interface
    /// or a class was lowered from, if any was: where the reference's
    /// members are read, and what the relation is asked about. The tests
    /// are built when the script is lowered, so every instance a type of
    /// the program brings is known. A reference that names a type
    /// parameter has none: two parameters of one name and different
    /// bounds are one reference, so its test is its declaration's (the
    /// generic form: the members as declared, the carriers its name
    /// gives).
    pub(super) fn instance_of(&self, reference: &Type) -> Option<TypeId> {
        if names_type_parameter(reference) {
            return None;
        }
        self.interfaces.instances.get(reference).copied()
    }

    /// Notes that `reference`, to the prelude's collection `collection`,
    /// names its instance at the checker's types `arguments`: the
    /// collection of a read-only view, which the checker holds as the
    /// view's own interface.
    pub(super) fn note_collection_instance(
        &mut self,
        reference: &Type,
        collection: &str,
        arguments: &[TypeId],
    ) {
        if self.interfaces.instances.contains_key(reference) {
            return;
        }
        let Some(family) = FAMILIES
            .iter()
            .find(|family| family.interface() == collection)
        else {
            return;
        };
        if let Some(instance) = self.family_type(*family, arguments) {
            self.note_interface_instance(reference, instance);
        }
    }

    /// Notes that the reference `reference` to an interface or a class,
    /// or the object type `reference`, was lowered from the checker's type
    /// `t`.
    pub(super) fn note_interface_instance(&mut self, reference: &Type, t: TypeId) {
        if let Type::ClassRef { args, .. } = reference
            && args.iter().any(holds_mapped_intersection)
        {
            self.interfaces
                .mapped_instances
                .entry(reference.clone())
                .or_default()
                .insert(t);
        }
        if !self.interfaces.instances.contains_key(reference) {
            self.interfaces.instances.insert(reference.clone(), t);
        }
    }

    /// The type arguments `args` of the reference `reference` to a class, as
    /// the tests of its fields compare them: each that holds an intersection
    /// with a generic mapped type by the members TypeScript knows, of any
    /// instance the reference was lowered from.
    pub(super) fn tested_arguments(
        &mut self,
        reference: &Type,
        args: &[Type],
    ) -> Result<Vec<Type>, TypeLimit> {
        let Some(instances) = self.interfaces.mapped_instances.get(reference).cloned() else {
            return Ok(args.to_vec());
        };
        let mut tested = args.to_vec();
        for (position, argument) in tested.iter_mut().enumerate() {
            if !holds_mapped_intersection(argument) {
                continue;
            }
            let mut forms = Vec::with_capacity(instances.len());
            for instance in &instances {
                let written = self
                    .checker
                    .type_arguments_of(*instance)
                    .get(position)
                    .copied();
                if let Some(written) = written
                    && let Some(form) = self.lower_by_members(written)?
                    && !forms.contains(&form)
                {
                    forms.push(form);
                }
            }
            if !forms.is_empty() {
                *argument = Type::union(forms);
            }
        }
        Ok(tested)
    }

    /// Notes that the object type `object` was lowered from the checker's
    /// type `t`, one of the types its test asks about.
    pub(super) fn note_object_instance(&mut self, object: &Type, t: TypeId) {
        if let Some(instances) = self.interfaces.object_instances.get_mut(object) {
            instances.insert(t);
        } else {
            self.interfaces
                .object_instances
                .insert(object.clone(), BTreeSet::from([t]));
        }
    }

    /// The runtime test of `key`, a reference to an interface of the
    /// global scope, or a union of one and `null` or `undefined`
    /// (upstream's `interface_narrowing_test`); `None` for any other type,
    /// and for a reference no declaration of the scope stands behind.
    pub(super) fn interface_test(
        &mut self,
        key: &Type,
    ) -> Result<Option<InterfaceNarrowingTest>, TypeLimit> {
        if let Type::Object {
            fields,
            index,
            more_indexes,
        } = key.peel()
        {
            self.interfaces.built = self.interfaces.built.saturating_add(1);
            return self.object_test(key, fields, index, more_indexes);
        }
        let (reference, nullable, undefined) = match key.peel() {
            Type::InterfaceRef { .. } => (key.peel(), false, false),
            Type::Union(members) => {
                let is_nullish =
                    |member: &&Type| matches!(member.peel(), Type::Null | Type::Undefined);
                let mut others = members.iter().filter(|member| !is_nullish(member));
                let (Some(reference), None) = (others.next(), others.next()) else {
                    return Ok(None);
                };
                (
                    reference.peel(),
                    members
                        .iter()
                        .any(|member| matches!(member.peel(), Type::Null)),
                    members
                        .iter()
                        .any(|member| matches!(member.peel(), Type::Undefined)),
                )
            }
            _ => return Ok(None),
        };
        let Type::InterfaceRef { mangled, args, .. } = reference else {
            return Ok(None);
        };
        let Some((entry, package)) = self.library.type_by_mangled(mangled) else {
            return Ok(None);
        };
        let TypeKind::Interface {
            generics,
            methods,
            index,
            more_indexes,
            dispatch,
            ..
        } = &entry.kind
        else {
            return Ok(None);
        };
        // A defence: a reference has an argument per type parameter.
        if generics.len() != args.len() {
            return Ok(None);
        }
        self.interfaces.built = self.interfaces.built.saturating_add(1);
        let instance = self.instance_of(reference);
        let bindings: BTreeMap<&str, &Type> = generics
            .iter()
            .map(String::as_str)
            .zip(args.iter())
            .collect();
        let (mut members, call, seeds) = self.interface_members(entry, &bindings, instance)?;
        let (index, more_indexes) =
            self.interface_indexes(mangled, index, more_indexes, &bindings, instance)?;
        let mut non_shape_carriers =
            self.interface_carriers(entry, package, args, instance, seeds)?;
        // A function satisfies an interface with a call signature where
        // the signature's function type is assignable to the instance
        // (`interface NumFn { (x: number): number }`, one with optional
        // members or `length` beside it; upstream's
        // `non_shape_interface_carriers`, I-131, INT-053): a closure is
        // tested through the `Function` carrier of its function type.
        // A constructor of the global scope (an interface of static
        // dispatch with a call signature, `StringConstructor`) has a
        // function for its value too: the built-in (`String`).
        let constructor = *dispatch == Dispatch::Static;
        if let (Some(call_ty), Some(instance)) = (&call, instance)
            && matches!(call_ty.peel(), Type::Function { .. })
            && (constructor || self.function_satisfies(instance))
        {
            non_shape_carriers.insert(InterfaceCarrier::Function(call_ty.clone()));
        }
        // An interface of no call signature whose members a function value
        // has (`interface Len { length: number }`, which TypeScript relates
        // a function type to; not a weak one, whose members a function
        // shares none of as its own, TS2559): any function (I-679).
        if call.is_none()
            && let Some(instance) = instance
            && self.function_satisfies_instance(instance)
        {
            non_shape_carriers.insert(InterfaceCarrier::FunctionAny);
        }
        let waived = match instance {
            Some(instance) => self.waive_object_members(&mut members, instance),
            None => BTreeSet::new(),
        };
        // An optional method's test takes a value without it (I-310): the
        // back end reads a method by its name, whatever its flag, and tests
        // what it finds, the `undefined` of an absent one too.
        for member in members.values_mut() {
            if member.method && member.optional && matches!(member.ty, Type::Function { .. }) {
                let ty = std::mem::replace(&mut member.ty, Type::Undefined);
                member.ty = Type::union(vec![ty, Type::Undefined]);
            }
        }
        Ok(Some(InterfaceNarrowingTest {
            index,
            more_indexes,
            members,
            // A waived member is read as data, which the back end lets a
            // value lack where it is optional (a method it reads by the
            // getter and tests whatever its flag).
            methods: methods
                .keys()
                .filter(|name| !waived.contains(*name))
                .cloned()
                .collect(),
            call,
            // A prelude wrapper of a primitive holds the primitive or a
            // structural object (upstream's `is_wrapper_interface`).
            shape_allowed: *dispatch == Dispatch::VTable
                || non_shape_carriers.contains(&InterfaceCarrier::ObjectShape)
                || is_wrapper_interface(mangled),
            non_shape_carriers,
            nullable,
            undefined,
        }))
    }

    /// The runtime test of the object type `key` (its fields `fields`, its
    /// index signatures `index` and `more_indexes`), as upstream's
    /// `interface_narrowing_test` builds it for `Type::Object` (I-673): its
    /// fields and index signatures as the test's members, a structural
    /// value allowed, and the values other than an object that satisfy it
    /// as its carriers, found as an interface's are, with TypeScript's
    /// assignability over the checker's type the object type was lowered
    /// from (`const s: { length: number } = "abc"`): the primitives, the
    /// arrays, sets and maps, the host's values, and a function where a
    /// function type relates to it. An object type no type of the program
    /// was lowered from has no instance to ask about, and no carriers.
    /// `None` where no carrier and no waived member (`waive_object_members`)
    /// sets the test apart from the shape's, which is then the object's.
    fn object_test(
        &mut self,
        key: &Type,
        fields: &BTreeMap<String, ObjectField>,
        index: &Option<IndexSignature>,
        more_indexes: &[IndexSignature],
    ) -> Result<Option<InterfaceNarrowingTest>, TypeLimit> {
        let mut members = fields.clone();
        let mut non_shape_carriers = BTreeSet::new();
        // Each type it was lowered from: a value of any of them is a value
        // of the object type (`{ zz?: number } & Empty`'s number is held
        // by a `{ zz?: number }`, to which it is assignable), so the test
        // carries what any carries and waives what any waives.
        let instances: Vec<TypeId> = self
            .interfaces
            .object_instances
            .get(key)
            .map(|instances| instances.iter().copied().collect())
            .unwrap_or_default();
        let named: Vec<(&str, bool)> = fields
            .iter()
            .map(|(name, field)| (name.as_str(), field.optional))
            .collect();
        let required: Vec<&str> = named
            .iter()
            .filter(|(_, optional)| !optional)
            .map(|(name, _)| *name)
            .collect();
        for instance in instances.iter().copied() {
            // Weak as TypeScript judges the instance (`isWeakType`: an
            // intersection is weak only where every part is).
            self.checker.begin_query();
            let weak = self.checker.is_weak_type(instance);
            if let Some(fits) = self.fits_of_members(&named, index, more_indexes, Some(weak)) {
                let seeds = self.member_types(instance, fields);
                non_shape_carriers =
                    self.family_carriers(None, fits, &[], instance, seeds, non_shape_carriers)?;
            }
            if self.function_satisfies_instance(instance) {
                non_shape_carriers.insert(InterfaceCarrier::FunctionAny);
            }
            self.waive_object_members(&mut members, instance);
        }
        // The host values after every family's: a match array is an
        // array, so where any instance's arrays admit it, its own carrier
        // adds nothing (`host_carriers`), whichever instance was lowered
        // first (INT-142's rust review, round 4).
        for instance in instances {
            self.host_carriers(None, &required, instance, &mut non_shape_carriers);
        }
        // A test no carrier nor waived member sets apart from the shape's
        // is the shape's (`FieldNarrowingTest::Shape`, as before I-673).
        if non_shape_carriers.is_empty() && members == *fields {
            return Ok(None);
        }
        Ok(Some(InterfaceNarrowingTest {
            index: index.clone(),
            more_indexes: more_indexes.to_vec(),
            members,
            methods: BTreeSet::new(),
            call: None,
            shape_allowed: true,
            non_shape_carriers,
            nullable: false,
            undefined: false,
        }))
    }

    /// The checker's types of the members `fields` names of `instance`:
    /// where an object type's collection carriers find their candidate
    /// arguments.
    fn member_types(
        &mut self,
        instance: TypeId,
        fields: &BTreeMap<String, ObjectField>,
    ) -> Vec<TypeId> {
        self.properties_where(instance, |name| fields.contains_key(name))
            .into_iter()
            .map(|(_, ty)| ty)
            .collect()
    }

    /// Whether TypeScript relates a function to the checker's type
    /// `instance` of no call signature: a function type, whose members are
    /// the global `Function`'s and `Object`'s and none of its own (so no
    /// weak type of other members, TS2559), is assignable to it.
    fn function_satisfies_instance(&mut self, instance: TypeId) -> bool {
        let function = self.any_function();
        self.is_related(function, instance)
    }

    /// A function type of no member of its own, made once.
    fn any_function(&mut self) -> TypeId {
        if let Some(function) = self.interfaces.any_function {
            return function;
        }
        let signature = self.checker.any_signature;
        let function = self.checker.new_anonymous_type(
            SymbolId::NIL,
            crate::prelude::SymbolTable::NIL,
            &[signature],
            &[],
            &[],
        );
        self.interfaces.any_function = Some(function);
        function
    }

    /// Makes optional each required member of `members`, a test's of the
    /// checker's type `instance`, that the prelude's `Object` declares at
    /// a type TypeScript relates to the member's (I-675): every value has
    /// `Object`'s members, where TypeScript finds one its type lacks
    /// (`getPropertyOfType`'s fall back to the global `Object`), so a
    /// value that has no member of its own of that name satisfies the type
    /// all the same (a class with `valueOf` and `toString` at `Boolean`,
    /// whose `toJson` is `Object`'s). Returns the names made optional.
    fn waive_object_members(
        &mut self,
        members: &mut BTreeMap<String, ObjectField>,
        instance: TypeId,
    ) -> BTreeSet<String> {
        let mut waived = BTreeSet::new();
        let waivable: Vec<String> = members
            .iter()
            .filter(|(name, member)| !member.optional && self.is_object_member(name))
            .map(|(name, _)| name.clone())
            .collect();
        if waivable.is_empty() {
            return waived;
        }
        let object = self.checker.global_object_type;
        let from_object = self.properties_named(object, &waivable);
        let in_instance = self.properties_named(instance, &waivable);
        for name in waivable {
            let (Some(source), Some(target)) = (from_object.get(&name), in_instance.get(&name))
            else {
                continue;
            };
            if self.is_related(*source, *target)
                && let Some(member) = members.get_mut(&name)
            {
                member.optional = true;
                waived.insert(name);
            }
        }
        waived
    }

    /// The checker's types of the properties of `t` named in `names`.
    fn properties_named(&mut self, t: TypeId, names: &[String]) -> BTreeMap<String, TypeId> {
        self.properties_where(t, |name| names.iter().any(|named| named == name))
            .into_iter()
            .collect()
    }

    /// The properties of `t` whose names (in the literal encoding) `keep`
    /// takes, each with the checker's type, in the checker's order.
    fn properties_where(
        &mut self,
        t: TypeId,
        keep: impl Fn(&str) -> bool,
    ) -> Vec<(String, TypeId)> {
        self.checker.begin_query();
        let symbols = self.checker.get_properties_of_type(t);
        let mut types = Vec::new();
        for symbol in symbols.iter().copied() {
            let name = literal_text(self.ast.names.text(&self.checker.sym(symbol).name));
            if keep(&name) {
                let ty = self.checker.get_type_of_symbol(symbol);
                types.push((name, ty));
            }
        }
        types
    }

    /// The index signatures `index` and `more_indexes` of an interface's
    /// declaration in an instance: their keys and values of the checker's
    /// types in `instance`, lowered, or, where there are none (or another
    /// number of them), of the declaration's with `bindings` for the type
    /// parameters. A signature's key names no type parameter (TypeScript's
    /// keys are `string`, `number`, `symbol` and patterns), so each of the
    /// instance's signatures is the declaration's of its key (not of its
    /// place: the two are stored by flags that may differ).
    fn interface_indexes(
        &mut self,
        mangled: &MangledName,
        index: &Option<IndexSignature>,
        more_indexes: &[IndexSignature],
        bindings: &BTreeMap<&str, &Type>,
        instance: Option<TypeId>,
    ) -> Result<(Option<IndexSignature>, Vec<IndexSignature>), TypeLimit> {
        let declared: Vec<&IndexSignature> =
            submilli_front_end::stored_index_signatures(index, more_indexes).collect();
        if declared.is_empty() {
            return Ok((None, Vec::new()));
        }
        let known = self.known_members_of(mangled);
        let in_instance = match instance {
            Some(instance) => {
                let infos = self.checker.get_index_infos_of_type(instance);
                self.lower_tested_indexes(&infos)?
                    .map(|(index, more)| index.into_iter().chain(more).collect::<Vec<_>>())
                    .filter(|lowered| lowered.len() == declared.len())
            }
            None => None,
        };
        let mut signatures = Vec::with_capacity(declared.len());
        match in_instance {
            Some(lowered) => {
                let mut by_key: BTreeMap<Type, IndexSignature> = lowered
                    .into_iter()
                    .map(|signature| ((*signature.key).clone(), signature))
                    .collect();
                for index in declared {
                    match by_key.remove(&*index.key) {
                        Some(lowered) => signatures.push(IndexSignature {
                            string_keyof_includes_number: index.string_keyof_includes_number,
                            key: lowered.key,
                            value: lowered.value,
                            readonly: index.readonly,
                        }),
                        None => {
                            signatures.push(self.substituted_index(index, &known, bindings)?);
                        }
                    }
                }
            }
            None => {
                for index in declared {
                    signatures.push(self.substituted_index(index, &known, bindings)?);
                }
            }
        }
        Ok(split_index_signatures(signatures))
    }

    /// The members of the interface `entry` in an instance (upstream's
    /// `interface_full_form`): each method as a function type (a generic
    /// one's of its own type parameters, upstream's `method_value_type`)
    /// and each property, of the checker's type of the member in
    /// `instance`, lowered, or, where there is none (no instance is known,
    /// or the type has no lowering), of the declaration's type with
    /// `bindings` for the type parameters; and its call signature as a
    /// function type found the same way (upstream's
    /// `interface_signature`, which keeps a generic one's type parameters;
    /// here they are its own, as a generic method's are). A type that only a declaration
    /// names so has no instance of its own: an interface it refers to has
    /// the carriers its name gives.
    fn interface_members(
        &mut self,
        entry: &'l TypeSymbol,
        bindings: &BTreeMap<&str, &Type>,
        instance: Option<TypeId>,
    ) -> Result<InstanceMembers, TypeLimit> {
        let TypeKind::Interface {
            methods,
            properties,
            call,
            ..
        } = &entry.kind
        else {
            return Ok((BTreeMap::new(), None, Vec::new()));
        };
        let mut seeds = Vec::new();
        // The members of the instance are a question of its own.
        self.checker.begin_query();
        let mut in_instance: BTreeMap<String, Type> = BTreeMap::new();
        let mut instance_call = None;
        if let Some(instance) = instance {
            let symbols = self.checker.get_properties_of_type(instance);
            for symbol in symbols.iter().copied() {
                let name = literal_text(self.ast.names.text(&self.checker.sym(symbol).name));
                let is_member = methods.contains_key(&name) || properties.contains_key(&name);
                // (A method of several signatures is written from its
                // declaration, `method_value_type`.)
                let overloaded = methods
                    .get(&name)
                    .is_some_and(|sig| !sig.overloads.is_empty());
                if !is_member || overloaded {
                    continue;
                }
                let member = self.checker.get_type_of_symbol(symbol);
                if let Some(lowered) = self.lower_tested(member)? {
                    in_instance.insert(name, lowered);
                    seeds.push(member);
                }
            }
            // The call signature is no property of the instance.
            if call.is_some()
                && let [signature] = *self
                    .checker
                    .get_signatures_of_type(instance, SignatureKind::CALL)
            {
                let generic = !self.checker.sig(signature).type_parameters.is_empty();
                instance_call = self.lower_part(|lowerer, walk| {
                    if generic {
                        lowerer.lower_generic_function_type(signature, 1, walk)
                    } else {
                        lowerer.lower_function_type(signature, 1, walk)
                    }
                })?;
            }
        }
        let mut members = BTreeMap::new();
        for (name, sig) in methods {
            let ty = match in_instance.remove(name).map(without_undefined) {
                Some(function @ Type::Function { .. }) => function,
                _ => self.method_value_type(sig, bindings)?,
            };
            members.insert(
                name.clone(),
                ObjectField {
                    ty,
                    optional: sig.optional,
                    readonly: true,
                    method: true,
                },
            );
        }
        let known = self.known_members_of(&entry.mangled_name);
        for (name, property) in properties {
            let ty = match in_instance.remove(name) {
                Some(ty) if property.optional => without_undefined(ty),
                Some(ty) => ty,
                None => {
                    let declared = known.properties.get(name).unwrap_or(&property.ty);
                    self.substituted(declared, bindings)?
                }
            };
            members.insert(
                name.clone(),
                ObjectField {
                    ty,
                    optional: property.optional,
                    readonly: property.readonly,
                    method: false,
                },
            );
        }
        let call = match call.as_ref() {
            Some(sig) => match instance_call.map(without_undefined) {
                Some(function @ Type::Function { .. }) => Some(function),
                _ => Some(self.method_value_type(sig, bindings)?),
            },
            None => None,
        };
        Ok((members, call, seeds))
    }

    /// The values other than a structural object that satisfy the
    /// interface `entry` of `package` in the instance `instance`, whose
    /// type arguments lower to `args` (upstream's
    /// `non_shape_interface_carriers`). Where no instance is known (a
    /// reference no type of the program lowered to), the relation has
    /// nothing to compare, and the carriers are the ones the interface's
    /// own name gives: of the prelude's `Iterable<T>` a `T[]`, whatever `T`
    /// is. The back end tests by the generic form's test each instance of the
    /// interface inside another type (I-1705).
    fn interface_carriers(
        &mut self,
        entry: &'l TypeSymbol,
        package: &str,
        args: &[Type],
        instance: Option<TypeId>,
        seeds: Vec<TypeId>,
    ) -> Result<BTreeSet<InterfaceCarrier>, TypeLimit> {
        let TypeKind::Interface { dispatch, .. } = &entry.kind else {
            return Ok(BTreeSet::new());
        };
        let mut carriers = direct_interface_carriers(package, &entry.name, *dispatch);
        let Some(instance) = instance else {
            if is_prelude(entry, "Iterable")
                && let [element] = args
            {
                let array = Type::Array(Box::new(element.clone()));
                carriers.insert(InterfaceCarrier::Array(array));
            }
            return Ok(carriers);
        };
        let Some(fits) = self.carrier_fits(entry) else {
            return Ok(carriers);
        };
        let mut carriers =
            self.family_carriers(Some(entry), fits, args, instance, seeds, carriers)?;
        let required = required_members(entry);
        self.host_carriers(Some(entry), &required, instance, &mut carriers);
        Ok(carriers)
    }

    /// The carriers of the families (the primitives, the arrays, the sets
    /// and the maps) that satisfy the instance `instance` of `entry` (none
    /// for an object type), which they fit by `fits`, added to `carriers`.
    fn family_carriers(
        &mut self,
        entry: Option<&'l TypeSymbol>,
        fits: [Fit; 8],
        args: &[Type],
        instance: TypeId,
        seeds: Vec<TypeId>,
        mut carriers: BTreeSet<InterfaceCarrier>,
    ) -> Result<BTreeSet<InterfaceCarrier>, TypeLimit> {
        if fits.iter().all(|fit| *fit == Fit::None) {
            return Ok(carriers);
        }
        for (family, carrier) in [
            (Family::Number, InterfaceCarrier::Number),
            (Family::Boolean, InterfaceCarrier::Boolean),
            (Family::String, InterfaceCarrier::String),
            (Family::BigInt, InterfaceCarrier::BigInt),
            (Family::Uint8Array, InterfaceCarrier::Uint8Array),
        ] {
            if fit_of(&fits, family) == Fit::None {
                continue;
            }
            let Some(source) = self.family_type(family, &[]) else {
                continue;
            };
            if self.is_related(source, instance) {
                carriers.insert(carrier);
            }
        }
        let collections = [Family::Array, Family::Set, Family::Map];
        if collections
            .iter()
            .all(|family| fit_of(&fits, *family) == Fit::None)
        {
            return Ok(carriers);
        }
        let asked = Asked {
            entry,
            fits,
            instance,
            arguments: self.instance_arguments(instance, args.len()),
            args,
            seeds,
        };
        // The candidates are collected once, where a family needs them.
        let mut candidates = None;
        self.array_and_set_carriers(&asked, &mut candidates, &mut carriers)?;
        self.map_carriers(&asked, &mut candidates, &mut carriers)?;
        Ok(carriers)
    }

    /// Whether the reference `reference` to an interface names a type
    /// parameter in its type arguments and a value of a carrier family (a
    /// primitive, an array, a set, a map) could be one of its instances by
    /// the two declarations' member names: its test is then the
    /// interface's generic form (I-116), whose carriers are the ones its
    /// name gives, so a string or an array that satisfies the instance
    /// fails it.
    pub(super) fn is_carried_by_instantiation(&mut self, reference: &Type) -> bool {
        let Type::InterfaceRef { mangled, .. } = reference else {
            return false;
        };
        if !names_type_parameter(reference) {
            return false;
        }
        let Some((entry, _)) = self.library.type_by_mangled(mangled) else {
            return false;
        };
        if !matches!(entry.kind, TypeKind::Interface { .. }) {
            return false;
        }
        // (A prelude that lacks a family's interface leaves the fit
        // unknown: possibly carried.)
        if self
            .carrier_fits(entry)
            .is_none_or(|fits| fits.iter().any(|fit| *fit != Fit::None))
        {
            return true;
        }
        // A host value whose interface has every member the instance
        // requires may be one (I-110's carriers, which the generic form
        // lacks): asked of the declarations of the scope, so that what a
        // cast lowered before decides nothing.
        let required = required_members(entry);
        let hosts = self.host_declarations();
        hosts.iter().any(|host| {
            !std::ptr::eq(*host, entry) && required.iter().all(|name| self.has_member(host, name))
        })
    }

    /// Whether a value that is no object of the script's may have a member
    /// `name` of its own kind's: the place of an element (`"0"`), or one that a
    /// carrier family's interface declares, that of an array a match gives, or
    /// the global `Function` or `Object`.
    pub(super) fn is_member_of_carriers(&mut self, name: &str) -> bool {
        if name.bytes().all(|byte| byte.is_ascii_digit()) {
            return true;
        }
        let is_of_match = MATCH_ARRAYS.iter().any(|array| {
            matches!(
                self.library.prelude_type(array).map(|entry| &entry.kind),
                Some(TypeKind::Interface { methods, properties, .. })
                    if methods.contains_key(name) || properties.contains_key(name)
            )
        });
        if is_of_match {
            return true;
        }
        let is_of_family = self
            .family_members()
            .is_some_and(|families| families.iter().any(|members| members.contains_key(name)));
        is_of_family || {
            let function = self.any_function();
            self.checker.begin_query();
            let name = self.ast.names.intern(name);
            !self.checker.get_property_of_type(function, &name).is_nil()
        }
    }

    /// The tests of the values other than a script's object that the checker's
    /// object type `target` takes by what a type parameter it names is: each
    /// primitive's, the arrays', the byte arrays' and the functions' that
    /// TypeScript relates to `open`, `target` with `unknown` for each, and not to
    /// `target`, whose own test takes the others. (A set or a map is an instance
    /// of its class, whose shape a test of the type reads.)
    pub(super) fn carried_tests(&mut self, open: TypeId, target: TypeId) -> Vec<CarriedTest> {
        let checker = &self.checker;
        let mut carriers = vec![
            (checker.string_type, CarriedTest::Tag(TypeofTagKind::String)),
            (checker.number_type, CarriedTest::Tag(TypeofTagKind::Number)),
            (
                checker.boolean_type,
                CarriedTest::Tag(TypeofTagKind::Boolean),
            ),
            (checker.bigint_type, CarriedTest::Tag(TypeofTagKind::BigInt)),
            (checker.any_array_type, CarriedTest::Array),
        ];
        if let Some(bytes) = self.byte_array_type() {
            carriers.push((bytes, CarriedTest::Bytes));
        }
        let function = self.any_function();
        carriers.push((function, CarriedTest::Tag(TypeofTagKind::Function)));
        carriers
            .into_iter()
            .filter(|(carrier, _)| {
                self.is_related(*carrier, open) && !self.is_related(*carrier, target)
            })
            .map(|(_, test)| test)
            .collect()
    }

    /// The interfaces of the global scope that the host represents
    /// (`direct_interface_carriers`), in the scope's order, read once.
    fn host_declarations(&mut self) -> Rc<[&'l TypeSymbol]> {
        if let Some(hosts) = &self.interfaces.host_declarations {
            return Rc::clone(hosts);
        }
        let hosts: Rc<[&'l TypeSymbol]> = self
            .library
            .types()
            .filter(|(entry, package)| match &entry.kind {
                TypeKind::Interface { dispatch, .. } => {
                    !direct_interface_carriers(package, &entry.name, *dispatch).is_empty()
                }
                _ => false,
            })
            .map(|(entry, _)| entry)
            .collect();
        self.interfaces.host_declarations = Some(Rc::clone(&hosts));
        hosts
    }

    /// Whether the interface `entry`, one of its bases (a match array's
    /// `Array`) or the prelude's `Object` has the member `name`. The
    /// bases are read once each, along a work list.
    fn has_member(&mut self, entry: &'l TypeSymbol, name: &str) -> bool {
        if self.is_object_member(name) {
            return true;
        }
        let mut pending = vec![entry];
        let mut seen: BTreeSet<MangledName> = BTreeSet::new();
        while let Some(next) = pending.pop() {
            let TypeKind::Interface {
                methods,
                properties,
                extends,
                ..
            } = &next.kind
            else {
                continue;
            };
            if methods.contains_key(name) || properties.contains_key(name) {
                return true;
            }
            for base in extends {
                if let Type::InterfaceRef { mangled, .. } = base.peel()
                    && seen.insert(mangled.clone())
                    && let Some((base_entry, _)) = self.library.type_by_mangled(mangled)
                {
                    pending.push(base_entry);
                }
            }
        }
        false
    }

    /// The host values of other interfaces that satisfy the instance
    /// `instance` of `entry` (I-110): each instance of an interface the
    /// host represents that the program lowered a type of
    /// ([`Self::host_instances`]), which has every member `entry` requires
    /// and which TypeScript's assignability relates to `instance`, adds
    /// the carriers its own interface names (`interface Printable {
    /// toString(): string }` holds a `RegExp`).
    fn host_carriers(
        &mut self,
        entry: Option<&'l TypeSymbol>,
        required: &[&str],
        instance: TypeId,
        carriers: &mut BTreeSet<InterfaceCarrier>,
    ) {
        let hosts = self.host_instances();
        // A match array is an array: where the arrays' carriers admit it,
        // its own carrier adds nothing.
        let arrays = carriers.iter().any(|carrier| {
            matches!(
                carrier,
                InterfaceCarrier::Array(_) | InterfaceCarrier::ArrayAny
            )
        });
        for host in hosts.iter() {
            let own: BTreeSet<InterfaceCarrier> = host
                .carriers
                .iter()
                .filter(|carrier| {
                    !(arrays
                        && matches!(
                            carrier,
                            InterfaceCarrier::RegExpMatchArray | InterfaceCarrier::RegExpMatch
                        ))
                })
                .cloned()
                .collect();
            // The interface itself is its own carriers', and a host
            // already among them adds nothing.
            if entry.is_some_and(|entry| std::ptr::eq(host.entry, entry)) || own.is_subset(carriers)
            {
                continue;
            }
            // A member `entry` requires and the host's interface lacks
            // rules it out (`Object`'s members every value has).
            if !required
                .iter()
                .all(|name| self.has_member(host.entry, name))
            {
                continue;
            }
            if self.is_related(host.instance, instance) {
                carriers.extend(own);
            }
        }
    }

    /// The instances of interfaces the host represents
    /// (`direct_interface_carriers`) that the program lowered a type of, in
    /// the order of their types, read once: a host value exists only where
    /// an expression of its interface's type (or of a type holding it)
    /// made it, and every expression is lowered before the tests are
    /// built.
    fn host_instances(&mut self) -> Rc<[HostInstance<'l>]> {
        if let Some(hosts) = &self.interfaces.hosts {
            return Rc::clone(hosts);
        }
        let references: Vec<(MangledName, TypeId)> = self
            .interfaces
            .instances
            .iter()
            .filter_map(|(reference, instance)| match reference {
                Type::InterfaceRef { mangled, .. } => Some((mangled.clone(), *instance)),
                _ => None,
            })
            .collect();
        let mut hosts = Vec::new();
        for (mangled, instance) in references {
            let Some((entry, package)) = self.library.type_by_mangled(&mangled) else {
                continue;
            };
            let TypeKind::Interface { dispatch, .. } = &entry.kind else {
                continue;
            };
            let carriers = direct_interface_carriers(package, &entry.name, *dispatch);
            if !carriers.is_empty() {
                hosts.push(HostInstance {
                    entry,
                    instance,
                    carriers,
                });
            }
        }
        let hosts: Rc<[HostInstance<'l>]> = hosts.into();
        self.interfaces.hosts = Some(Rc::clone(&hosts));
        hosts
    }

    /// Whether `name` is a member of the prelude's `Object`, which every
    /// value has.
    pub(super) fn is_object_member(&self, name: &str) -> bool {
        matches!(
            self.library.prelude_type("Object").map(|entry| &entry.kind),
            Some(TypeKind::Interface { methods, properties, .. })
                if methods.contains_key(name) || properties.contains_key(name)
        )
    }

    /// The arrays and sets that satisfy the instance (upstream's
    /// `array_and_set_interface_carriers`): for the prelude's `Iterable`
    /// and `Set`, the ones of the instance's element type; for any other
    /// interface, every one where the type arguments make no difference,
    /// and otherwise the ones of each candidate that fits.
    fn array_and_set_carriers(
        &mut self,
        asked: &Asked<'l, '_>,
        candidates: &mut Option<Rc<Vec<Candidate>>>,
        carriers: &mut BTreeSet<InterfaceCarrier>,
    ) -> Result<(), TypeLimit> {
        let Asked {
            entry,
            fits,
            instance,
            arguments,
            args,
            ..
        } = asked;
        let instance = *instance;
        let exact = entry
            .is_some_and(|entry| is_prelude(entry, "Iterable") || is_prelude(entry, "Set"))
            .then(|| arguments.first().copied().zip(args.first()))
            .flatten();
        if let Some((element, lowered)) = exact {
            if fit_of(fits, Family::Array) != Fit::None {
                let array = self.checker.create_array_type(element);
                if self.is_related(array, instance) {
                    carriers.insert(InterfaceCarrier::Array(Type::Array(Box::new(
                        lowered.clone(),
                    ))));
                }
            }
            if fit_of(fits, Family::Set) != Fit::None
                && let Some(set) = self.family_type(Family::Set, &[element])
                && self.is_related(set, instance)
            {
                carriers.insert(InterfaceCarrier::Set(lowered.clone()));
            }
            return Ok(());
        }
        let unknown = self.checker.unknown_type;
        match fit_of(fits, Family::Array) {
            Fit::None => {}
            Fit::Uniform => {
                let array = self.checker.create_array_type(unknown);
                if self.is_related(array, instance) {
                    carriers.insert(InterfaceCarrier::ArrayAny);
                }
            }
            Fit::PerInstantiation if let Some(element) = self.array_of_iterated(instance)? => {
                carriers.insert(InterfaceCarrier::Array(Type::Array(Box::new(element))));
            }
            Fit::PerInstantiation => {
                let candidates = self.candidates_once(&asked.seeds, candidates)?;
                let mut matches = Vec::new();
                for candidate in candidates.iter() {
                    let array = self.checker.create_array_type(candidate.checker);
                    let fits = self.is_related(array, instance) || {
                        let tuple = self.checker.create_tuple_type(&[candidate.checker]);
                        self.is_related(tuple, instance)
                    };
                    if fits {
                        self.charge_bytes(bytes_of(&candidate.lowered));
                        matches.push(candidate.lowered.clone());
                    }
                }
                if matches.len() == candidates.len() {
                    self.checker.free_memory(bytes_of_all(&matches));
                    carriers.insert(InterfaceCarrier::ArrayAny);
                } else {
                    carriers.extend(
                        matches
                            .into_iter()
                            .map(|element| InterfaceCarrier::Array(Type::Array(Box::new(element)))),
                    );
                }
            }
        }
        match fit_of(fits, Family::Set) {
            Fit::None => {}
            Fit::Uniform => {
                if let Some(set) = self.family_type(Family::Set, &[unknown])
                    && self.is_related(set, instance)
                {
                    carriers.insert(InterfaceCarrier::SetAny);
                }
            }
            Fit::PerInstantiation => {
                let candidates = self.candidates_once(&asked.seeds, candidates)?;
                let mut matches = Vec::new();
                for candidate in candidates.iter() {
                    if let Some(set) = self.family_type(Family::Set, &[candidate.checker])
                        && self.is_related(set, instance)
                    {
                        self.charge_bytes(bytes_of(&candidate.lowered));
                        matches.push(candidate.lowered.clone());
                    }
                }
                if matches.len() == candidates.len() {
                    self.checker.free_memory(bytes_of_all(&matches));
                    carriers.insert(InterfaceCarrier::SetAny);
                } else {
                    carriers.extend(matches.into_iter().map(InterfaceCarrier::Set));
                }
            }
        }
        Ok(())
    }

    /// The maps that satisfy the instance (upstream's
    /// `map_interface_carriers`): for the prelude's `Map`, and for its
    /// `Iterable` of pairs, the map of the instance's key and value; for
    /// any other interface, every map where the type arguments make no
    /// difference, and otherwise the ones of each pair of candidates that
    /// fits.
    fn map_carriers(
        &mut self,
        asked: &Asked<'l, '_>,
        candidates: &mut Option<Rc<Vec<Candidate>>>,
        carriers: &mut BTreeSet<InterfaceCarrier>,
    ) -> Result<(), TypeLimit> {
        let Asked {
            entry,
            fits,
            instance,
            arguments,
            args,
            ..
        } = asked;
        let instance = *instance;
        let fit = fit_of(fits, Family::Map);
        if fit == Fit::None {
            return Ok(());
        }
        let exact = if entry.is_some_and(|entry| is_prelude(entry, "Map")) {
            match (arguments.as_slice(), *args) {
                ([key, value], [lowered_key, lowered_value]) => {
                    Some(((*key, *value), (lowered_key.clone(), lowered_value.clone())))
                }
                _ => None,
            }
        } else if entry.is_some_and(|entry| is_prelude(entry, "Iterable")) {
            self.pair_of(arguments.first().copied(), args.first())
        } else {
            None
        };
        if let Some(((key, value), (lowered_key, lowered_value))) = exact {
            if let Some(map) = self.family_type(Family::Map, &[key, value])
                && self.is_related(map, instance)
            {
                carriers.insert(InterfaceCarrier::Map(lowered_key, lowered_value));
            }
            return Ok(());
        }
        let unknown = self.checker.unknown_type;
        if fit == Fit::Uniform {
            if let Some(map) = self.family_type(Family::Map, &[unknown, unknown])
                && self.is_related(map, instance)
            {
                carriers.insert(InterfaceCarrier::MapAny);
            }
            return Ok(());
        }
        // Of an `Iterable` of what an entry is as an `Iterable` itself, by its
        // key and its value: a map of what that one iterates has every other
        // that fits in it, since a map is tested by its values.
        let element = self.checker.iterated_of_iterable(instance);
        let (mut rest, iterated) = element.map_or((None, Vec::new()), |element| {
            self.iterated_of_members(element)
        });
        let mut fitted = !iterated.is_empty();
        for &ty in &iterated {
            if let Some(map) = self.family_type(Family::Map, &[ty, ty])
                && self.is_related(map, instance)
                && let Some(lowered) = self.lower_type(ty)?
            {
                carriers.insert(InterfaceCarrier::Map(lowered.clone(), lowered));
            } else {
                fitted = false;
            }
        }
        if !fitted {
            // (An interface over `Iterable` that asks for more than a map of
            // that has.)
            rest = None;
        } else if rest.is_none() {
            return Ok(());
        }
        // Each pair of candidates that fit alone is tried, as the key and the
        // value.
        let candidates = self.candidates_once(&asked.seeds, candidates)?;
        let asked_map = rest.map_or(AskedMap::Instance(instance), AskedMap::Entry);
        let (keys, values) = self.map_candidates(asked_map, &candidates);
        let mut matches = Vec::new();
        for key in &keys {
            for value in &values {
                // (The caller's next node reports what the budget holds.)
                if self.checker.out_of_work() {
                    return Ok(());
                }
                if self.map_fits(asked_map, key.checker, value.checker) {
                    // (The test holds a copy of both for each pair that fits.)
                    self.charge_bytes(bytes_of(&key.lowered));
                    self.charge_bytes(bytes_of(&value.lowered));
                    matches.push((key.lowered.clone(), value.lowered.clone()));
                }
            }
        }
        if matches.len() == candidates.len().saturating_mul(candidates.len()) {
            // (Their copies go with the list.)
            let copies = matches.iter().flat_map(|(key, value)| [key, value]);
            self.checker.free_memory(bytes_of_all(copies));
            carriers.insert(InterfaceCarrier::MapAny);
        } else {
            carriers.extend(
                matches
                    .into_iter()
                    .map(|(key, value)| InterfaceCarrier::Map(key, value)),
            );
        }
        Ok(())
    }

    /// Whether a map of the key `key` and the value `value` is one `asked` is
    /// about. None is, once the program's work is spent, which the caller's next
    /// node reports.
    fn map_fits(&mut self, asked: AskedMap, key: TypeId, value: TypeId) -> bool {
        if self.checker.out_of_work() {
            return false;
        }
        match asked {
            AskedMap::Instance(instance) => self
                .family_type(Family::Map, &[key, value])
                .is_some_and(|map| self.is_related(map, instance)),
            AskedMap::Entry(rest) => {
                let entry = self.checker.create_tuple_type(&[key, value]);
                self.is_related(entry, rest)
            }
        }
    }

    /// The `candidates` that may be the key, and those that may be the value,
    /// of a map that `asked` is about: each that fits with `any` in the
    /// other's place. `any` is assignable to every type but `never`, and every
    /// type to it, so a map of a pair that fits still fits with `any` for one of
    /// the two, unless that one is `never`, or holds `void`: a call may leave out
    /// an argument of such a parameter, and none of an `any`. Those are tried
    /// there too. Every pair of the two lists is asked about: what is left out fits with none,
    /// and a union's thousand literals ask a thousand questions, not their square
    /// (I-119).
    fn map_candidates<'c>(
        &mut self,
        asked: AskedMap,
        candidates: &'c [Candidate],
    ) -> (Vec<&'c Candidate>, Vec<&'c Candidate>) {
        let any = self.checker.any_type;
        let mut others = vec![any];
        for candidate in candidates {
            let ty = self.checker.ty(candidate.checker);
            let apart = TypeFlags::NEVER | TypeFlags::VOID;
            let holds = |ty: TypeId| self.checker.ty(ty).flags.intersects(apart);
            if ty.flags.intersects(apart)
                || ty.flags.intersects(TypeFlags::UNION) && ty.types().iter().copied().any(holds)
            {
                others.push(candidate.checker);
            }
        }
        let values: Vec<&Candidate> = candidates
            .iter()
            .filter(|value| {
                others
                    .iter()
                    .any(|key| self.map_fits(asked, *key, value.checker))
            })
            .collect();
        if values.is_empty() {
            return (Vec::new(), values);
        }
        let keys = candidates
            .iter()
            .filter(|key| {
                others
                    .iter()
                    .any(|value| self.map_fits(asked, key.checker, *value))
            })
            .collect();
        (keys, values)
    }

    /// The lowered type of what the interface instance `instance`, one over the
    /// prelude's `Iterable`, iterates, where an array of it satisfies the
    /// instance: that array has every other one that fits in it, since an array
    /// is tested by its elements.
    fn array_of_iterated(&mut self, instance: TypeId) -> Result<Option<Type>, TypeLimit> {
        let Some(element) = self.checker.iterated_of_iterable(instance) else {
            return Ok(None);
        };
        let array = self.checker.create_array_type(element);
        if !self.is_related(array, instance) {
            return Ok(None);
        }
        self.lower_type(element)
    }

    /// What each member of `element` (itself, or a union's) that is the
    /// prelude's `Iterable`, or extends it, iterates; and the union of the
    /// other members that are no primitive, where there are both.
    fn iterated_of_members(&mut self, element: TypeId) -> (Option<TypeId>, Vec<TypeId>) {
        let members = if self.checker.ty(element).flags.intersects(TypeFlags::UNION) {
            self.checker.ty(element).types().to_vec()
        } else {
            vec![element]
        };
        let mut iterated = Vec::new();
        let mut rest = Vec::new();
        for member in members {
            if let Some(ty) = self.checker.iterated_of_iterable(member) {
                iterated.push(ty);
            } else if !self
                .checker
                .ty(member)
                .flags
                .intersects(TypeFlags::PRIMITIVE)
            {
                rest.push(member);
            }
        }
        if iterated.is_empty() || rest.is_empty() {
            return (None, iterated);
        }
        (Some(self.checker.get_union_type(&rest)), iterated)
    }

    /// The two elements of `element`, a tuple of two, which lowers to
    /// `lowered`: the key and the value of an `Iterable` of pairs.
    fn pair_of(
        &mut self,
        element: Option<TypeId>,
        lowered: Option<&Type>,
    ) -> Option<((TypeId, TypeId), (Type, Type))> {
        let element = element?;
        let Type::Tuple(items) = lowered?.peel() else {
            return None;
        };
        let [lowered_key, lowered_value] = items.elements.as_slice() else {
            return None;
        };
        if !self.checker.is_tuple_type(element) {
            return None;
        }
        let elements = self.type_arguments_of(element)?;
        let (key, value) = (*elements.first()?, *elements.get(1)?);
        Some(((key, value), (lowered_key.clone(), lowered_value.clone())))
    }

    /// Whether a function of the one call signature of the checker's
    /// interface instance `instance` is assignable to it (TypeScript's
    /// relation of the signature's function type to the instance): its
    /// other members are a function's own or optional.
    fn function_satisfies(&mut self, instance: TypeId) -> bool {
        let signatures = self
            .checker
            .get_signatures_of_type(instance, crate::prelude::SignatureKind::CALL);
        let [signature] = &*signatures else {
            return false;
        };
        let function = self.checker.get_or_create_type_from_signature(*signature);
        self.is_related(function, instance)
    }

    /// Whether the checker relates `source` to `target` as assignable.
    pub(super) fn is_related(&mut self, source: TypeId, target: TypeId) -> bool {
        self.interfaces.related = self.interfaces.related.saturating_add(1);
        self.checker.begin_query();
        self.checker.is_type_assignable_to(source, target)
    }

    /// The checker's type of the prelude's `Uint8Array`, if it declares
    /// one.
    pub(super) fn byte_array_type(&mut self) -> Option<TypeId> {
        self.family_type(Family::Uint8Array, &[])
    }

    /// The checker's type of the carrier family `family` with the type
    /// arguments `arguments`: the primitive, or the instantiation of the
    /// prelude's interface.
    fn family_type(&mut self, family: Family, arguments: &[TypeId]) -> Option<TypeId> {
        match family {
            Family::Number => return Some(self.checker.number_type),
            Family::Boolean => return Some(self.checker.boolean_type),
            Family::String => return Some(self.checker.string_type),
            Family::BigInt => return Some(self.checker.bigint_type),
            Family::Uint8Array | Family::Array | Family::Set | Family::Map => {}
        }
        let declared = self.family_declared_type(family)?;
        let TypeData::Interface(interface) = &self.checker.ty(declared).data else {
            return None;
        };
        // The checker's reference lists the type's own `this` type after
        // its type parameters.
        let parameters = interface
            .all_type_parameters
            .split_last()
            .map_or(0, |(_, parameters)| parameters.len());
        if parameters == 0 {
            return arguments.is_empty().then_some(declared);
        }
        if parameters < arguments.len() {
            return None;
        }
        // A parameter the prelude's interface has beyond the family's (the
        // pin's `Iterable` has three) is `unknown`.
        let mut all = arguments.to_vec();
        all.resize(parameters, self.checker.unknown_type);
        Some(self.checker.create_type_reference(declared, &all))
    }

    /// The declared type of the prelude's interface of the family
    /// `family`, where the checker's global of that name is the scope's.
    fn family_declared_type(&mut self, family: Family) -> Option<TypeId> {
        // (`Map` and `Set` are classes since SUB-489.)
        let symbol = self.checker.get_global_symbol(
            family.interface(),
            crate::prelude::SymbolFlags::INTERFACE | crate::prelude::SymbolFlags::CLASS,
            None,
        );
        if symbol.is_nil() {
            return None;
        }
        Some(self.checker.get_declared_type_of_symbol(symbol))
    }

    /// The type arguments of `instance`, the first `count` of them.
    fn instance_arguments(&mut self, instance: TypeId, count: usize) -> Vec<TypeId> {
        let mut arguments = self.type_arguments_of(instance).unwrap_or_default();
        arguments.truncate(count);
        arguments
    }

    /// [`carrier_candidates`](Self::carrier_candidates) of `instance`,
    /// collected the first time a family asks for them.
    fn candidates_once(
        &mut self,
        seeds: &[TypeId],
        kept: &mut Option<Rc<Vec<Candidate>>>,
    ) -> Result<Rc<Vec<Candidate>>, TypeLimit> {
        if let Some(candidates) = kept {
            return Ok(Rc::clone(candidates));
        }
        let candidates = Rc::new(self.carrier_candidates(seeds)?);
        *kept = Some(Rc::clone(&candidates));
        Ok(candidates)
    }

    /// The candidate arguments of a collection carrier of an instance
    /// (upstream's `runtime_carrier_candidates`): `unknown`, the
    /// primitives and the byte array, and every type that `seeds`, the
    /// types of the members the instance's test holds, hold, which has a
    /// lowering. An alias met inside its own body is a
    /// candidate and is not followed again: one that names itself at
    /// other type arguments (`Grow<T[]>` in `Grow<T>`) has no end in the
    /// checker's types, where the contract's form, which upstream
    /// follows, ends at the reference.
    fn carrier_candidates(&mut self, seeds: &[TypeId]) -> Result<Vec<Candidate>, TypeLimit> {
        // Each type with the alias body it was met in, if any.
        let mut pending: Vec<(TypeId, Option<usize>)> =
            seeds.iter().rev().map(|seed| (*seed, None)).collect();
        // The alias bodies entered: each alias, and the body around it.
        let mut bodies: Vec<(SymbolId, Option<usize>)> = Vec::new();
        let mut offered: FxHashSet<TypeId> = FxHashSet::default();
        let mut followed: FxHashSet<TypeId> = FxHashSet::default();
        let mut candidates = Vec::new();
        let base = [
            self.checker.unknown_type,
            self.checker.number_type,
            self.checker.boolean_type,
            self.checker.string_type,
            self.checker.bigint_type,
        ];
        for t in base
            .into_iter()
            .chain(self.family_type(Family::Uint8Array, &[]))
        {
            if offered.insert(t)
                && let Some(lowered) = self.lower_type(t)?
            {
                candidates.push(Candidate {
                    checker: t,
                    lowered,
                });
            }
        }
        let mut held = Vec::new();
        while let Some((t, around)) = pending.pop() {
            let flags = self.checker.ty(t).flags;
            if offered.insert(t)
                && !flags.intersects(TypeFlags::VOID | TypeFlags::ANY)
                && let Some(lowered) = self.lower_type(t)?
            {
                candidates.push(Candidate {
                    checker: t,
                    lowered,
                });
            }
            let alias = self.checker.ty(t).alias.as_ref().map(|alias| alias.symbol);
            if let Some(alias) = alias
                && is_inside_body(&bodies, around, alias)
            {
                continue;
            }
            if !followed.insert(t) {
                continue;
            }
            held.clear();
            self.push_held_types(t, &mut held);
            let around = match alias {
                Some(alias) => {
                    bodies.push((alias, around));
                    Some(bodies.len().saturating_sub(1))
                }
                None => around,
            };
            pending.extend(held.iter().map(|held| (*held, around)));
        }
        Ok(candidates)
    }

    /// Pushes the types that `t` holds, as upstream's
    /// `collect_runtime_carrier_candidates` follows them: an array's
    /// element, a tuple's elements, a union's members, an object type's
    /// members and index value, a function's parameters and result, and
    /// the type arguments of a reference to a named type.
    fn push_held_types(&mut self, t: TypeId, pending: &mut Vec<TypeId>) {
        let flags = self.checker.ty(t).flags;
        if flags.intersects(TypeFlags::UNION) {
            if let TypeData::Union(union) = &self.checker.ty(t).data {
                pending.extend(union.union_or_intersection.types.iter());
            }
            return;
        }
        if !flags.intersects(TypeFlags::OBJECT) {
            return;
        }
        // A reference to a named type, an array or a tuple holds its
        // type arguments; a named type of none holds nothing.
        if let Some(arguments) = self.type_arguments_of(t) {
            pending.extend(arguments);
            return;
        }
        if self
            .checker
            .ty(t)
            .object_flags
            .intersects(crate::prelude::ObjectFlags::CLASS_OR_INTERFACE)
        {
            return;
        }
        let calls = self.checker.get_signatures_of_type(t, SignatureKind::CALL);
        for signature in calls.iter().copied() {
            let parameters = self.checker.sig(signature).parameters.clone();
            for parameter in parameters {
                pending.push(self.checker.get_type_of_symbol(parameter));
            }
            pending.push(self.checker.get_return_type_of_signature(signature));
        }
        let indexes = self.checker.get_index_infos_of_type(t);
        for index in indexes.iter().copied() {
            pending.push(self.checker.index_info(index).value_type);
        }
        let properties = self.checker.get_properties_of_type(t);
        for property in properties.iter().copied() {
            pending.push(self.checker.get_type_of_symbol(property));
        }
    }

    /// How each carrier family fits the interface `entry`, by the two
    /// declarations' member names; read once per interface. `None` when
    /// the prelude lacks a carrier interface, so that what its values
    /// satisfy is not known.
    fn carrier_fits(&mut self, entry: &'l TypeSymbol) -> Option<[Fit; 8]> {
        let key = TypeEntry(entry);
        if let Some(fits) = self.interfaces.fits.get(&key) {
            return Some(*fits);
        }
        let TypeKind::Interface {
            methods,
            properties,
            index,
            more_indexes,
            ..
        } = &entry.kind
        else {
            return None;
        };
        let members: Vec<(&str, bool)> = methods
            .iter()
            .map(|(name, sig)| (name.as_str(), sig.optional))
            .chain(
                properties
                    .iter()
                    .map(|(name, property)| (name.as_str(), property.optional)),
            )
            .collect();
        let fits = self.fits_of_members(&members, index, more_indexes, None)?;
        self.interfaces.fits.insert(key, fits);
        Some(fits)
    }

    /// How each carrier family fits a type of the members `members` (each
    /// name, and whether it is optional) and the index signatures `index`
    /// and `more_indexes`, by the member names (upstream's `carrier_fit`).
    /// `None` when the prelude lacks a carrier interface. `weak` is the
    /// checker's judgment of the type (`isWeakType`) where it has one (an
    /// object type's instance); else the members and index signatures
    /// decide it as `isWeakType` does.
    fn fits_of_members(
        &mut self,
        members: &[(&str, bool)],
        index: &Option<IndexSignature>,
        more_indexes: &[IndexSignature],
        weak: Option<bool>,
    ) -> Option<[Fit; 8]> {
        let families = self.family_members()?;
        let required: Vec<&str> = members
            .iter()
            .filter(|(_, optional)| !optional)
            .map(|(name, _)| *name)
            .collect();
        let names = || members.iter().map(|(name, _)| *name);
        // TypeScript's weak type (`isWeakType`): members all optional, and
        // no index signature (a type with one is no weak type, whatever its
        // value type, so a family sharing no member may still fit it).
        let indexed = submilli_front_end::stored_index_signatures(index, more_indexes)
            .next()
            .is_some();
        let weak = weak.unwrap_or(required.is_empty() && !members.is_empty() && !indexed);
        // Every index signature (CD-013), as upstream's `carrier_fit`
        // reads `index_signatures`.
        let index_constrains = submilli_front_end::stored_index_signatures(index, more_indexes)
            .any(|index| !matches!(index.value.peel(), Type::Unknown));
        let mut fits = [Fit::None; 8];
        for (family, fit) in FAMILIES.iter().zip(fits.iter_mut()) {
            let Some(family_members) = families.get(family.index()) else {
                continue;
            };
            if required
                .iter()
                .any(|name| !family_members.contains_key(name))
            {
                continue;
            }
            if weak
                && !family_members.is_empty()
                && !names().any(|name| family_members.contains_key(name))
            {
                continue;
            }
            let mentions =
                names().any(|name| family_members.get(name).is_some_and(|mentions| *mentions));
            *fit = if index_constrains || mentions {
                Fit::PerInstantiation
            } else {
                Fit::Uniform
            };
        }
        Some(fits)
    }

    /// The members of every carrier family's interface, read once.
    fn family_members(&mut self) -> Option<Rc<[FamilyMembers<'l>; 8]>> {
        if matches!(self.interfaces.families, Families::Unread) {
            self.interfaces.families = match self.read_family_members() {
                Some(members) => Families::Read(Rc::new(members)),
                None => Families::Missing,
            };
        }
        match &self.interfaces.families {
            Families::Read(members) => Some(Rc::clone(members)),
            Families::Unread | Families::Missing => None,
        }
    }

    fn read_family_members(&self) -> Option<[FamilyMembers<'l>; 8]> {
        let mut families: [FamilyMembers<'l>; 8] = Default::default();
        for (family, members) in FAMILIES.iter().zip(families.iter_mut()) {
            let entry = self.library.prelude_type(family.interface())?;
            // A collection is a class since SUB-489 (`Map`, `Set`): its
            // methods and its fields, but a private name and an internal
            // slot, which no read by name finds (upstream's `carrier_fit`).
            let (generics, methods, properties): (_, _, Vec<(&'l str, &'l Type)>) =
                match &entry.kind {
                    TypeKind::Interface {
                        generics,
                        methods,
                        properties,
                        ..
                    } => (
                        generics,
                        methods,
                        properties
                            .iter()
                            .map(|(name, property)| (name.as_str(), &property.ty))
                            .collect(),
                    ),
                    TypeKind::Class {
                        generics,
                        methods,
                        fields,
                        ..
                    } => (
                        generics,
                        methods,
                        fields
                            .iter()
                            .filter(|(name, field)| {
                                !field.private_name
                                    && !is_internal_slot(entry.mangled_name.as_str(), name, field)
                            })
                            .map(|(name, field)| (name.as_str(), &field.ty))
                            .collect(),
                    ),
                    _ => return None,
                };
            let mentions = |ty: &Type| mentions_parameter(ty, generics);
            for (name, sig) in methods {
                let mentioned =
                    sig.params.iter().any(|param| mentions(&param.ty)) || mentions(&sig.ret);
                members.insert(name.as_str(), mentioned);
            }
            for (name, ty) in properties {
                members.insert(name, mentions(ty));
            }
            // An array has the `iterator` of the prelude's `Iterable` (row
            // `named-iterator-protocol`), as the checker relates it to that
            // interface and to a mapped type of it, and to no type that
            // declares an `iterator` of its own.
            if *family == Family::Array {
                members.insert("iterator", true);
            }
            // Every value has the members of `Object` too: TypeScript
            // finds a member a type lacks there.
            if let Some(TypeKind::Interface {
                methods,
                properties,
                ..
            }) = self.library.prelude_type("Object").map(|entry| &entry.kind)
            {
                for name in methods.keys().chain(properties.keys()) {
                    members.entry(name.as_str()).or_insert(false);
                }
            }
        }
        Some(families)
    }
}

/// Whether `ty` names a type parameter. Iterative: a type is as deep as
/// the type limits allow.
pub(super) fn names_type_parameter(ty: &Type) -> bool {
    let mut pending = vec![ty];
    while let Some(ty) = pending.pop() {
        if matches!(ty, Type::TypeVar(_) | Type::GenericParam { .. }) {
            return true;
        }
        for_each_child(ty, |child| pending.push(child));
    }
    false
}

/// Whether the alias body at `around` of `bodies`, or one around it, is
/// `alias`'s.
fn is_inside_body(
    bodies: &[(SymbolId, Option<usize>)],
    mut around: Option<usize>,
    alias: SymbolId,
) -> bool {
    while let Some((body, outer)) = around.and_then(|index| bodies.get(index)) {
        if *body == alias {
            return true;
        }
        around = *outer;
    }
    false
}

fn fit_of(fits: &[Fit; 8], family: Family) -> Fit {
    fits.get(family.index()).copied().unwrap_or(Fit::None)
}

/// Whether `entry` is the prelude's interface `name`.
fn is_prelude(entry: &TypeSymbol, name: &str) -> bool {
    entry
        .mangled_name
        .as_str()
        .strip_prefix(mangle::PRELUDE_PACKAGE)
        .and_then(|rest| rest.strip_prefix(mangle::SEP))
        == Some(name)
}

/// Whether `ty` names one of the type parameters `generics`. Iterative:
/// a declaration's type is as deep as the type limits allow.
fn mentions_parameter(ty: &Type, generics: &[String]) -> bool {
    if generics.is_empty() {
        return false;
    }
    let mut pending = vec![ty];
    while let Some(ty) = pending.pop() {
        if let Type::TypeVar(name) | Type::GenericParam { name, .. } = ty
            && generics.contains(name)
        {
            return true;
        }
        for_each_child(ty, |child| pending.push(child));
    }
    false
}

impl Lowerer<'_, '_> {
    /// The function type a read of the method `sig` gives, with `bindings`
    /// for its interface's type parameters (upstream's
    /// `method_value_type`): a generic signature's of its own type
    /// parameters, which shadow the interface's of their names; a method
    /// of several signatures the intersection of theirs, in their order.
    /// A type parameter of its own that a binding's value names is renamed
    /// first (upstream's `rename_capturing_binders`), so the value is not
    /// captured.
    fn method_value_type(
        &mut self,
        sig: &MethodSig,
        bindings: &BTreeMap<&str, &Type>,
    ) -> Result<Type, TypeLimit> {
        if !sig.overloads.is_empty() {
            let mut signatures = Vec::with_capacity(sig.overloads.len().saturating_add(1));
            for signature in sig.signatures() {
                signatures.push(self.method_value_type(&signature, bindings)?);
            }
            let intersection = Type::intersection(signatures);
            submilli_front_end::type_size::check(&intersection)?;
            return Ok(intersection);
        }
        if sig.generics.is_empty() {
            return self.method_type(sig, bindings);
        }
        let mut outer = bindings.clone();
        for name in &sig.generics.names {
            outer.remove(name.as_str());
        }
        // A type parameter of the method that a binding's value names free
        // is renamed, so the value is not captured.
        let captured: rustc_hash::FxHashSet<String> = outer
            .values()
            .flat_map(|value| submilli_front_end::type_size::free_type_vars(value))
            .collect();
        let mut names = Vec::with_capacity(sig.generics.names.len());
        let mut renames: Vec<(&str, Type)> = Vec::new();
        for name in &sig.generics.names {
            if captured.contains(name) {
                let fresh = self.fresh_type_variable_name(name, &captured);
                renames.push((name.as_str(), Type::TypeVar(fresh.clone())));
                names.push(fresh);
            } else {
                names.push(name.clone());
            }
        }
        let mut own = outer;
        for (name, fresh) in &renames {
            own.insert(name, fresh);
        }
        let mut constraints = BTreeMap::new();
        let mut defaults = BTreeMap::new();
        for (name, renamed) in sig.generics.names.iter().zip(&names) {
            if let Some(bound) = sig.generics.constraints.get(name) {
                constraints.insert(renamed.clone(), self.substituted(bound, &own)?);
            }
            if let Some(default) = sig.generics.defaults.get(name) {
                defaults.insert(renamed.clone(), self.substituted(default, &own)?);
            }
        }
        let generics = GenericParameters {
            names,
            constraints: Box::new(constraints),
            defaults: Box::new(defaults),
        };
        let function = self.method_type(sig, &own)?.with_type_parameters(generics);
        submilli_front_end::type_size::check(&function)?;
        Ok(function)
    }

    /// The function type of the method `sig` of no type parameter, with
    /// `bindings` for its interface's type parameters (upstream's
    /// `method_type`): each parameter a caller may omit holds `undefined`
    /// too.
    pub(super) fn method_type(
        &mut self,
        sig: &MethodSig,
        bindings: &BTreeMap<&str, &Type>,
    ) -> Result<Type, TypeLimit> {
        // A method of several signatures (`MethodSig::overloads`) is the
        // intersection of their function types, in their order (upstream's
        // `method_type`): what TypeScript's overloads accept.
        if !sig.overloads.is_empty() {
            let mut signatures = Vec::with_capacity(sig.overloads.len().saturating_add(1));
            for signature in sig.signatures() {
                signatures.push(self.method_type(&signature, bindings)?);
            }
            let intersection = Type::intersection(signatures);
            submilli_front_end::type_size::check(&intersection)?;
            return Ok(intersection);
        }
        let mut params = Vec::with_capacity(sig.params.len());
        for param in &sig.params {
            let ty = self.substituted(&param.ty, bindings)?;
            params.push(ObjectField::widen_optional(param.is_omittable(), ty));
        }
        let function = Type::Function {
            generics: GenericParameters::default(),
            params,
            optional: optional_parameter_count(&sig.params),
            ret: Box::new(self.substituted(&sig.ret, bindings)?),
            predicate: None,
            has_rest: sig.params.last().is_some_and(|param| param.rest),
        };
        // A method's function type is a level or two above its deepest
        // parameter's: one at the limit is past it here. (Where the
        // instance is known the member is lowered from the checker's
        // type, which meets the limit in the walk.)
        submilli_front_end::type_size::check(&function)?;
        Ok(function)
    }

    /// The index signatures `infos` of an instance, as its test compares
    /// them ([`Self::lower_tested`]); `None` where one has no lowering.
    fn lower_tested_indexes(
        &mut self,
        infos: &[IndexInfoId],
    ) -> Result<Option<(Option<IndexSignature>, Vec<IndexSignature>)>, TypeLimit> {
        let lower = |lowerer: &mut Self| {
            lowerer.lower_part(|lowerer, walk| lowerer.lower_index_signatures(infos, 1, walk))
        };
        let lowered = lower(self)?;
        let holds_mapped = lowered.as_ref().is_some_and(|(index, more_indexes)| {
            submilli_front_end::stored_index_signatures(index, more_indexes)
                .any(|signature| holds_mapped_intersection(&signature.value))
        });
        if holds_mapped {
            self.by_members(lower)
        } else {
            Ok(lowered)
        }
    }

    /// The index signature `index` of a declaration, whose types by the
    /// members TypeScript knows are `known`, with `bindings` for the type
    /// parameters.
    fn substituted_index(
        &mut self,
        index: &IndexSignature,
        known: &KnownMembers,
        bindings: &BTreeMap<&str, &Type>,
    ) -> Result<IndexSignature, TypeLimit> {
        Ok(IndexSignature {
            string_keyof_includes_number: index.string_keyof_includes_number,
            key: Box::new(self.substituted(&index.key, bindings)?),
            value: Box::new(self.substituted(
                known.indexes.get(&*index.key).unwrap_or(&index.value),
                bindings,
            )?),
            readonly: index.readonly,
        })
    }

    /// `ty`, a type of a declaration, with `bindings` for the type
    /// parameters it names, rebuilt with each union in the contract's
    /// canonical form, as upstream's substitution of an interface's type
    /// arguments rebuilds a member's type (`substitute_typevars`), also
    /// where there is none to substitute: a hand-written declaration may
    /// hold a union in another order, and a type is a key of the runtime
    /// tests. The result is within the contract's type limits.
    pub(super) fn substituted(
        &mut self,
        ty: &Type,
        bindings: &BTreeMap<&str, &Type>,
    ) -> Result<Type, TypeLimit> {
        let captured = bindings
            .values()
            .flat_map(|value| submilli_front_end::type_size::free_type_vars(value))
            .collect();
        let mut rebuild = Rebuild {
            bindings,
            nodes: 0,
            shadowed: Vec::new(),
            captured,
            normalizing: TypeLimits::default(),
        };
        let result = rebuild.substitute(ty, 1)?;
        // A defence: the rebuild counts what it writes, and a union's
        // canonical form writes no more.
        submilli_front_end::type_size::check(&result)?;
        Ok(result)
    }
}

/// [`Lowerer::substituted`]'s rebuild of one type.
struct Rebuild<'b> {
    bindings: &'b BTreeMap<&'b str, &'b Type>,
    /// The nodes written so far, against the type's limit.
    nodes: u64,
    /// The type parameters of the generic function types around the
    /// place, which no binding replaces there.
    shadowed: Vec<String>,
    /// The work the normalization of the variadic tuples the rebuild
    /// writes draws on (upstream's `substitute_type_vars` normalizes each,
    /// INT-091), a phase's allowance as a backstop: each normalization
    /// builds no more than the type's limit, and what it builds counts
    /// against the rebuild's.
    normalizing: TypeLimits,
    /// The type variables the bindings' values name free: a generic
    /// function type's own type parameter of such a name is renamed before
    /// its body is rebuilt (upstream's `substitute_type_vars` with
    /// `rename_capturing_binders`), so no value is captured.
    captured: BTreeSet<String>,
}

impl Rebuild<'_> {
    /// The rebuild of `ty` at `depth` of the type. An argument written at
    /// each of a parameter's places is measured against what is left of
    /// the type's limits before it is copied, so nothing is built past
    /// them. The checks of the
    /// declaration's own nodes are a defence: a declaration's types have
    /// passed the type limits (`GlobalScope::new`).
    fn substitute(&mut self, ty: &Type, depth: u32) -> Result<Type, TypeLimit> {
        if depth > MAX_TYPE_DEPTH {
            return Err(TypeTooLarge::Depth.into());
        }
        self.nodes = self.nodes.saturating_add(1);
        if self.nodes > MAX_TYPE_NODES {
            return Err(TypeTooLarge::Nodes.into());
        }
        if let Type::Function { generics, .. } = ty
            && !generics.is_empty()
        {
            if generics
                .names
                .iter()
                .any(|name| self.captured.contains(name))
            {
                let renamed =
                    submilli_front_end::type_size::rename_capturing_binders(ty, &self.captured);
                return self.substitute_generic_function(&renamed, depth);
            }
            return self.substitute_generic_function(ty, depth);
        }
        if let Type::TypeVar(name) | Type::GenericParam { name, .. } = ty
            && !self.shadowed.contains(name)
            && let Some(argument) = self.bindings.get(name.as_str())
        {
            let remaining = MAX_TYPE_NODES.saturating_sub(self.nodes);
            let remaining_depth = MAX_TYPE_DEPTH.saturating_sub(depth.saturating_sub(1));
            let extent = measure(argument, remaining, remaining_depth)?;
            self.nodes = self.nodes.saturating_add(extent.nodes);
            return Ok((*argument).clone());
        }
        let rebuilt = map_children(ty, |child| self.substitute(child, depth.saturating_add(1)))?;
        // A variadic tuple whose variadic element the bindings make a
        // tuple or an array (`[string, ...U]` of `U = [number]`) is the
        // tuple TypeScript's `createNormalizedTupleType` makes of it
        // (`[string, number]`), as upstream's substitution writes it.
        match rebuilt {
            Type::Tuple(tuple) if tuple.is_variadic() => {
                // The bindings it splices were counted where substituted:
                // what counts against the rebuild's limit is what the
                // normalization adds (a prefix and a suffix per member of a
                // union it distributes over), so each next normalization
                // starts within it; the walks that measure it draw on the
                // normalizations' work allowance.
                let rebuilt = Type::Tuple(tuple);
                let before = measure(&rebuilt, MAX_TYPE_NODES, MAX_TYPE_DEPTH)?;
                let mut budget = self.normalizing.budget();
                budget.charge_work(before.nodes)?;
                let normalized = normalize_tuple(rebuilt, &mut budget)?;
                let after = measure(&normalized, MAX_TYPE_NODES, MAX_TYPE_DEPTH)?;
                budget.charge_work(after.nodes)?;
                self.nodes = self
                    .nodes
                    .saturating_add(after.nodes.saturating_sub(before.nodes));
                if self.nodes > MAX_TYPE_NODES {
                    return Err(TypeTooLarge::Nodes.into());
                }
                Ok(normalized)
            }
            rebuilt => Ok(rebuilt),
        }
    }

    /// The rebuild of the generic function type `ty`, whose own type
    /// parameters (none of which a binding's value names) shadow the
    /// bindings of their names inside it.
    fn substitute_generic_function(&mut self, ty: &Type, depth: u32) -> Result<Type, TypeLimit> {
        let Type::Function { generics, .. } = ty else {
            return map_children(ty, |child| self.substitute(child, depth.saturating_add(1)));
        };
        let around = self.shadowed.len();
        self.shadowed.extend(generics.names.iter().cloned());
        let rebuilt = map_children(ty, |child| self.substitute(child, depth.saturating_add(1)));
        self.shadowed.truncate(around);
        rebuilt
    }
}

/// The optional fixed parameters at the end of a signature, without its
/// rest slot (upstream's `optional_parameter_count`).
fn optional_parameter_count(params: &[Param]) -> usize {
    params
        .iter()
        .rev()
        .skip_while(|param| param.rest)
        .take_while(|param| param.is_omittable())
        .count()
}

/// The members the interface `entry` requires: its methods and
/// properties that are not optional.
fn required_members(entry: &TypeSymbol) -> Vec<&str> {
    let TypeKind::Interface {
        methods,
        properties,
        ..
    } = &entry.kind
    else {
        return Vec::new();
    };
    methods
        .iter()
        .filter(|(_, sig)| !sig.optional)
        .map(|(name, _)| name.as_str())
        .chain(
            properties
                .iter()
                .filter(|(_, property)| !property.optional)
                .map(|(name, _)| name.as_str()),
        )
        .collect()
}

/// The carriers upstream names by an interface's own name
/// (`direct_interface_carriers`): the host's representation of a prelude
/// or standard-library interface that is not dispatched through a vtable.
fn direct_interface_carriers(
    package: &str,
    name: &str,
    dispatch: Dispatch,
) -> BTreeSet<InterfaceCarrier> {
    let mut carriers = BTreeSet::new();
    if dispatch == Dispatch::VTable {
        return carriers;
    }
    let by_name = match name {
        // (`RegExp`, the `Temporal` types, `TextEncoder` and `TextDecoder`
        // are classes since SUB-2580..2582, tested by `InstanceOf`.)
        "RegExpMatchArray" => Some(InterfaceCarrier::RegExpMatchArray),
        "RegExpExecArray" => Some(InterfaceCarrier::RegExpMatch),
        _ => None,
    };
    carriers.extend(by_name);
    let by_package = match (package, name) {
        ("submilli:fs", "Stat") => Some(InterfaceCarrier::FsStat),
        ("submilli:fs", "Peek") => Some(InterfaceCarrier::FsPeek),
        ("submilli:fs", "DirEntry") => Some(InterfaceCarrier::FsDirEntry),
        ("submilli:fs", "Info") => Some(InterfaceCarrier::FsInfo),
        ("submilli:fs", "MountInfo") => Some(InterfaceCarrier::FsMountInfo),
        ("submilli:fs", "FileWriter") => Some(InterfaceCarrier::FsFileWriter),
        ("submilli:http", "Response") => Some(InterfaceCarrier::HttpResponse),
        ("submilli:http", "DownloadResult") => Some(InterfaceCarrier::HttpDownloadResult),
        ("submilli:session", "Entry") => Some(InterfaceCarrier::SessionEntry),
        ("submilli:session", "Page") => Some(InterfaceCarrier::SessionPage),
        ("submilli:url", "URL") => Some(InterfaceCarrier::Url),
        _ => None,
    };
    carriers.extend(by_package);
    carriers
}

/// Whether `mangled` names a prelude wrapper of a primitive (`Number`,
/// `Boolean`, `String`, `BigInt`; upstream's `wrapper_interface_name`).
fn is_wrapper_interface(mangled: &MangledName) -> bool {
    ["Number", "Boolean", "String", "BigInt"]
        .into_iter()
        .any(|name| *mangled == mangle::prelude(name))
}
