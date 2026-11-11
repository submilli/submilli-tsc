//! The interfaces of the global scope the lowering expresses (INT-014,
//! D-177) and the runtime test of each (`InterfaceNarrowingTest`, which
//! the back end reads where it tests a value against the interface), built
//! from the interface's declaration as upstream's `interface_narrowing_test`
//! (`infer/classes.rs`) builds it.
//!
//! Upstream finds the values other than a structural object that satisfy
//! an interface (its "carriers": a number, a string, an array, a `Map`, …)
//! with its own assignability relation, which this compiler does not
//! have. So the lowering expresses an interface only when its declaration
//! alone decides them:
//!
//! - it has no type parameter and no index signature;
//! - its members' types are structural: primitives, literals, `unknown`,
//!   and functions, objects, arrays, tuples and unions of these, with no
//!   reference to a named type, so their own runtime tests need no other
//!   declaration; and each member's type in the test is within the
//!   contract's type limits (a method's function type is a level or two
//!   above its deepest parameter's);
//! - it has a required member that none of the prelude's `Number`,
//!   `Boolean`, `String`, `BigInt`, `Uint8Array`, `Array`, `Set` and `Map`
//!   declares, so that no primitive and no collection satisfies it (a
//!   value lacking a required member is not assignable, in TypeScript's
//!   relation as in upstream's `carrier_fit`).
//!
//! Its carriers are then the ones upstream names by the interface's own
//! name (`direct_interface_carriers`). Any other interface type is outside
//! the subset (STC0025, "the type `<T>`"); INT-005 lowers them.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use rustc_hash::FxHashMap;
use submilli_tsc_contract::compiler_limits::MAX_TYPE_DEPTH;
use submilli_tsc_contract::type_size::{TypeTooLarge, check, map_children};
use submilli_tsc_contract::typed_ast::{InterfaceCarrier, InterfaceNarrowingTest};
use submilli_tsc_contract::{
    Dispatch, MangledName, MethodSig, ObjectField, Param, Type, TypeKind, TypeSymbol,
};

use super::script::Lowerer;
use super::types::{TypeLimit, copy_parts};

/// The prelude interfaces whose values are no structural objects: the
/// primitives' and the collections' (upstream's
/// `primitive_interface_carriers` and `collection_interface_carriers`).
const CARRIER_INTERFACES: [&str; 8] = [
    "Number",
    "Boolean",
    "String",
    "BigInt",
    "Uint8Array",
    "Array",
    "Set",
    "Map",
];

/// The names of the members of the prelude's carrier interfaces, read once.
#[derive(Default)]
enum CarrierMembers<'l> {
    #[default]
    Unread,
    /// The prelude lacks a carrier interface.
    Missing,
    Read(Rc<BTreeSet<&'l str>>),
}

/// What the lowering keeps of the interfaces of the global scope.
#[derive(Default)]
pub(super) struct InterfaceTests<'l> {
    /// The runtime test of each interface asked for, by its mangled name
    /// (`None`: one the lowering does not express).
    pub(super) tests: FxHashMap<MangledName, Option<InterfaceNarrowingTest>>,
    /// The members' names of the prelude's carrier interfaces.
    carriers: CarrierMembers<'l>,
    /// How many times a test was asked for by its interface's name.
    asked: usize,
}

impl InterfaceTests<'_> {
    /// How many times a test was asked for by its interface's name
    /// ([`Lowerer::interface_test`]): once per checker type that is an
    /// interface's declared type, never for an instantiation of one.
    pub(super) fn asked(&self) -> usize {
        self.asked
    }
}

impl<'l> Lowerer<'l, '_> {
    /// The runtime test of `interface`, which `package` declares, when the
    /// lowering expresses the interface (see the module documentation);
    /// built once per interface.
    pub(super) fn interface_test(
        &mut self,
        interface: &'l TypeSymbol,
        package: &'l str,
    ) -> Result<Option<&InterfaceNarrowingTest>, TypeLimit> {
        self.interfaces.asked = self.interfaces.asked.saturating_add(1);
        if !self.interfaces.tests.contains_key(&interface.mangled_name) {
            let test = self.build_interface_test(interface, package);
            if let Some(test) = &test {
                // The members are copies of the declaration's types.
                let parts = test.members.values().fold(0u64, |parts, field| {
                    parts.saturating_add(copy_parts(&field.ty))
                });
                self.charge_test_parts(parts)?;
            }
            self.interfaces
                .tests
                .insert(interface.mangled_name.clone(), test);
        }
        Ok(self
            .interfaces
            .tests
            .get(&interface.mangled_name)
            .and_then(Option::as_ref))
    }

    fn build_interface_test(
        &mut self,
        interface: &'l TypeSymbol,
        package: &str,
    ) -> Option<InterfaceNarrowingTest> {
        let carriers = self.carrier_member_names()?;
        let TypeKind::Interface {
            generics,
            methods,
            properties,
            index,
            dispatch,
            ..
        } = &interface.kind
        else {
            return None;
        };
        if !generics.is_empty() || index.is_some() {
            return None;
        }
        // The interface's full form (upstream's `interface_full_form`): a
        // generic method has no function type and is left out.
        let mut members: BTreeMap<String, ObjectField> = BTreeMap::new();
        for (name, sig) in methods {
            if !sig.generics.is_empty() {
                continue;
            }
            members.insert(
                name.clone(),
                ObjectField {
                    ty: within_limits(method_type(sig)?)?,
                    optional: sig.optional,
                    readonly: true,
                    method: true,
                },
            );
        }
        for (name, property) in properties {
            members.insert(
                name.clone(),
                ObjectField {
                    ty: structural(&property.ty)?,
                    optional: property.optional,
                    readonly: property.readonly,
                    method: false,
                },
            );
        }
        let distinguished = members
            .iter()
            .any(|(name, member)| !member.optional && !carriers.contains(name.as_str()));
        if !distinguished {
            return None;
        }
        let non_shape_carriers = direct_interface_carriers(package, &interface.name, *dispatch);
        Some(InterfaceNarrowingTest {
            index: None,
            members,
            methods: methods.keys().cloned().collect(),
            shape_allowed: *dispatch == Dispatch::VTable
                || non_shape_carriers.contains(&InterfaceCarrier::ObjectShape),
            non_shape_carriers,
            nullable: false,
            undefined: false,
        })
    }

    /// The names of the members of every carrier interface, read once;
    /// `None` when the prelude lacks one, so that what its values satisfy
    /// is not known.
    fn carrier_member_names(&mut self) -> Option<Rc<BTreeSet<&'l str>>> {
        if matches!(self.interfaces.carriers, CarrierMembers::Unread) {
            self.interfaces.carriers = match self.read_carrier_member_names() {
                Some(names) => CarrierMembers::Read(Rc::new(names)),
                None => CarrierMembers::Missing,
            };
        }
        match &self.interfaces.carriers {
            CarrierMembers::Read(names) => Some(Rc::clone(names)),
            CarrierMembers::Unread | CarrierMembers::Missing => None,
        }
    }

    fn read_carrier_member_names(&self) -> Option<BTreeSet<&'l str>> {
        let mut names = BTreeSet::new();
        for carrier in CARRIER_INTERFACES {
            let TypeKind::Interface {
                methods,
                properties,
                ..
            } = &self.library.prelude_type(carrier)?.kind
            else {
                return None;
            };
            names.extend(methods.keys().map(String::as_str));
            names.extend(properties.keys().map(String::as_str));
        }
        Some(names)
    }
}

/// The function type of a method of no type parameter whose parameters'
/// and result's types are structural (upstream's `method_type`): each
/// parameter a caller may omit holds `undefined` too.
fn method_type(sig: &MethodSig) -> Option<Type> {
    let params = sig
        .params
        .iter()
        .map(|param| {
            structural(&param.ty).map(|ty| ObjectField::widen_optional(param.is_omittable(), ty))
        })
        .collect::<Option<Vec<Type>>>()?;
    Some(Type::Function {
        params,
        optional: optional_parameter_count(&sig.params),
        ret: Box::new(structural(&sig.ret)?),
        predicate: None,
        has_rest: sig.params.last().is_some_and(|param| param.rest),
    })
}

/// `ty`, a member's type as the runtime test holds it, when it is within
/// the contract's type limits, as every type of the tree is.
fn within_limits(ty: Type) -> Option<Type> {
    check(&ty).ok()?;
    Some(ty)
}

/// `ty`, a type of a declaration, as a member's type when it is structural
/// ([`is_structural`]): rebuilt with each union in the contract's canonical
/// form, as upstream's substitution of an interface's type arguments
/// rebuilds a member's type (`substitute_typevars`, `map_children`), also
/// where there is none to substitute. A hand-written declaration may hold
/// a union in another order (`BigInt(value: string | number)`), and a type
/// is a key of the runtime tests.
fn structural(ty: &Type) -> Option<Type> {
    if !is_structural(ty) {
        return None;
    }
    canonical(ty, 1).ok()
}

/// [`structural`]'s rebuild of a structural type, at `depth` of it. A
/// defence: a declaration's types are within the type limits, so the
/// recursion is as deep as one of them.
fn canonical(ty: &Type, depth: u32) -> Result<Type, TypeTooLarge> {
    if depth > MAX_TYPE_DEPTH {
        return Err(TypeTooLarge::Depth);
    }
    map_children(ty, |child| canonical(child, depth.saturating_add(1)))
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

/// Whether `ty`, a type of a declaration, is structural: built of
/// primitives, literals and `unknown` by functions, objects, arrays,
/// tuples and unions, naming no declared type and no type parameter.
/// Iterative: a declaration's type is as deep as the type limits allow.
pub(super) fn is_structural(ty: &Type) -> bool {
    let mut pending = vec![ty];
    while let Some(ty) = pending.pop() {
        match ty {
            Type::Number
            | Type::NumberLiteral(_)
            | Type::BigInt
            | Type::BigIntLiteral(_)
            | Type::String
            | Type::StringLiteral(_)
            | Type::Uint8Array
            | Type::Boolean
            | Type::BooleanLiteral(_)
            | Type::Null
            | Type::Undefined
            | Type::Void
            | Type::Unknown => {}
            Type::Function {
                params,
                ret,
                predicate: None,
                ..
            } => {
                pending.extend(params.iter());
                pending.push(ret);
            }
            Type::Object { fields, index } => {
                pending.extend(fields.values().map(|field| &field.ty));
                if let Some(index) = index {
                    pending.push(&index.key);
                    pending.push(&index.value);
                }
            }
            Type::Array(element) => pending.push(element),
            Type::Tuple(tuple) => pending.extend(tuple.iter()),
            Type::Union(members) => pending.extend(members.iter()),
            // A type guard's function type, a type that names a declaration or a type
            // parameter, and the types the runtime tests have no
            // structural form of.
            Type::Function { .. }
            | Type::TemplateLiteral { .. }
            | Type::Error
            | Type::Never
            | Type::TypeVar(_)
            | Type::GenericParam { .. }
            | Type::Refined { .. }
            | Type::InterfaceRef { .. }
            | Type::ClassRef { .. }
            | Type::NumberEnum { .. }
            | Type::StringEnum { .. }
            | Type::Alias { .. }
            | Type::AliasRef { .. }
            | Type::Readonly(_)
            | Type::NonPrimitive
            | Type::KeyOf(_)
            | Type::IndexedAccess { .. } => return false,
        }
    }
    true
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
        "RegExp" => Some(InterfaceCarrier::RegExp),
        "RegExpMatchArray" => Some(InterfaceCarrier::RegExpMatchArray),
        "RegExpExecArray" => Some(InterfaceCarrier::RegExpMatch),
        "Temporal.Instant" => Some(InterfaceCarrier::TemporalInstant),
        "Temporal.Duration" => Some(InterfaceCarrier::TemporalDuration),
        "Temporal.ZonedDateTime" => Some(InterfaceCarrier::TemporalZonedDateTime),
        "Temporal.PlainDate" => Some(InterfaceCarrier::TemporalPlainDate),
        "Temporal.PlainTime" => Some(InterfaceCarrier::TemporalPlainTime),
        "Temporal.PlainDateTime" => Some(InterfaceCarrier::TemporalPlainDateTime),
        "Temporal.PlainYearMonth" => Some(InterfaceCarrier::TemporalPlainYearMonth),
        "Temporal.PlainMonthDay" => Some(InterfaceCarrier::TemporalPlainMonthDay),
        "TextEncoder" | "TextDecoder" => Some(InterfaceCarrier::ObjectShape),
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
