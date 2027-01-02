//! The statics a package's class holds for a consumer (INT-135, D-756).
//!
//! JavaScript reads a static through a subclass that inherits it: `D.m()`
//! runs the base's method with `this` `D`, `D.s` reads `D`'s own property
//! where a write through `D` gave it one and the base's otherwise. Within
//! a package the lowering writes both: a copy of each static that reads
//! `this` in each subclass (`static_copies`), and an own property of the
//! subclass over each static field written through it (`static_shadows`).
//! A consumer of the package reads its declaration, whose class entry
//! holds a static under the class that declares it alone (upstream's, a
//! static resolved up the `extends` chain at the use), so it would run the
//! base's function on `D` and read the base's global through `D`.
//!
//! So a package's declaration lists, on each class a module of it exports,
//! every static the class inherits from a class of the package, as the
//! subclass's own: a static method (its copy where it reads `this`, the
//! declaring class's function otherwise), a static accessor's half (its
//! copy, or the declaring class's function), a static field (the
//! subclass's own property, an accessor of the subclass, where the field
//! is writable: a package gives each class it exports an own property
//! over every writable static field it lists, `static_shadows`; the
//! declaring class's global where it is `readonly`), under the subclass's
//! own name (`<class>#static#<name>`, an export entry naming the function
//! or global that holds it). A consumer's lowering then names the
//! subclass's, whatever the static reads (`dependency_statics`).
//!
//! Each names the class that declares it (`inherited_from`, CD-046), one
//! that no module exports too: a consumer's checker finds the static there,
//! as TypeScript does, with its visibility and each half as TypeScript has
//! them (`class Mine extends Base` calls `Sub.prot()` as TypeScript
//! allows). The entry of a class that is not exported has no static method
//! and no static field of its own (`runtime_types`), and the marks say
//! which it declares (`global_scope`'s `completed_statics`, D-1318). (An
//! optional field, row `static-field-init`'s error at its declaration,
//! O-08, is listed as one of `T | undefined`: a listing has no optional
//! mark.)
//!
//! A static the class declares itself and a `private` one (the class's
//! alone, CD-045 rejected; an accessor's `private` half too) are not
//! listed; nor a method, an accessor or a `readonly` field of another
//! package's class, which a consumer reaches there as this package does;
//! nor `name` and `length`, which JavaScript gives each class as its own
//! (I-661). (A listed static's name is no other function's or global's of
//! the tree: the class declares no static of the name, and `mangle`
//! escapes every other name, `static_names`.)
//!
//! The listing is the declaration's alone: the tree's functions and
//! globals are the copies and own properties the package's own code runs,
//! and `runtime_types` keeps a class's layout without its statics
//! (upstream's).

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

use rustc_hash::{FxHashMap, FxHashSet};
use submilli_front_end::typed_ast::{ExportEntry, ExportKind};
use submilli_front_end::{
    AccessorSig, FieldSig, MangledName, MethodSig, Param, Span, StaticAccessorSig, Type, TypeKind,
    TypeSymbol, Visibility, mangle,
};

use super::classes::{ClassMember, ClassMemberKind};
use super::declarations::{ScriptType, ShadowOver};
use super::kept_memory::LISTED_STATIC_BYTES;
use super::script::Lowerer;
use super::static_copies::{Copied, Half};
use super::static_names;
use crate::prelude::{Node, SymbolId};

/// The statics each class of the package lists though it inherits it, by
/// the class's mangled name, then the static's, decided before any static
/// is lowered (`Lowerer::plan_listings`): `static_shadows` gives the class
/// an own property over each writable field of them.
pub(super) type ListingPlan<'l> = FxHashMap<MangledName, BTreeMap<String, Planned<'l>>>;

/// A static a class lists though it inherits it.
#[derive(Clone)]
pub(super) struct Planned<'l> {
    /// The nearest class up the chain that has it: one of the tree that
    /// declares it, or a dependency's that declares or lists it.
    pub(super) member: ClassMember<'l>,
    /// The class that declares it (`inherited_from`).
    inherited_from: MangledName,
}

/// The statics a class of the package inherits that its declaration
/// lists as its own (see the module documentation), in the order of their
/// names.
#[derive(Debug, Default)]
pub(super) struct Listing {
    statics: Vec<Listed>,
}

/// One static a class lists as its own.
#[derive(Debug)]
struct Listed {
    /// Its name.
    name: String,
    /// The class that declares it (a class of the tree), or, for an own
    /// property, the class it is inherited from (of the tree or a
    /// dependency's).
    owner: MangledName,
    /// The class that declares it.
    inherited_from: MangledName,
    what: ListedKind,
}

/// What a listed static is, and what holds it.
#[derive(Debug)]
enum ListedKind {
    /// The owner's static method, under the class's `public` name, held
    /// by the function `target` (the class's copy, or the owner's own).
    Method {
        public: MangledName,
        target: MangledName,
    },
    /// The owner's `readonly` static field, under the class's `public`
    /// name, held by the owner's global `target`.
    Field {
        public: MangledName,
        target: MangledName,
    },
    /// A half of the owner's static accessor, under the class's `public`
    /// function, held by `target` (the class's copy, itself; or the
    /// owner's own half).
    Half {
        is_getter: bool,
        public: MangledName,
        target: MangledName,
    },
    /// A half of the class's own property over the owner's writable static
    /// field or accessor (`static_shadows`), its function `function`, of
    /// the type `ty`, and whether it reads `this`.
    Own {
        is_getter: bool,
        function: MangledName,
        ty: Type,
        reads_this: bool,
    },
}

impl Listed {
    /// The export entry of the listed static: its public name, and the
    /// function or global that holds it.
    fn entry(&self, at: Span) -> ExportEntry {
        let (public, target, kind) = match &self.what {
            ListedKind::Method { public, target } | ListedKind::Half { public, target, .. } => {
                (public, target, ExportKind::Function)
            }
            ListedKind::Field { public, target } => (public, target, ExportKind::Global),
            ListedKind::Own { function, .. } => (function, function, ExportKind::Function),
        };
        ExportEntry {
            public_name: public.clone(),
            target: target.clone(),
            kind,
            span: at,
        }
    }

    /// Whether the function or global that holds the listed static has
    /// the name it is listed under: a copy's or an own property's half.
    fn is_own_named(&self) -> bool {
        match &self.what {
            ListedKind::Method { public, target }
            | ListedKind::Field { public, target }
            | ListedKind::Half { public, target, .. } => public == target,
            ListedKind::Own { .. } => true,
        }
    }

    /// The name it is listed under.
    fn public(&self) -> &MangledName {
        match &self.what {
            ListedKind::Method { public, .. }
            | ListedKind::Field { public, .. }
            | ListedKind::Half { public, .. } => public,
            ListedKind::Own { function, .. } => function,
        }
    }
}

/// The listings of the package's classes, by the class's mangled name.
pub(super) type Listings = FxHashMap<MangledName, Listing>;

impl<'l> Lowerer<'l, '_> {
    /// Decides the statics each class a module of the package exports lists
    /// (see the module documentation); none for a script.
    pub(super) fn plan_listings(&mut self) {
        if self.modules.root_module().is_none() {
            return;
        }
        let Some(script) = self.library.script() else {
            return;
        };
        let roots: Vec<Node> = self.modules.roots().collect();
        let exported = self.symbols_exported_by(&roots);
        // (A class no module exports is listed by no surface: none.)
        let mut plan = ListingPlan::default();
        for script_type in script.classes() {
            if exported.contains(&script_type.symbol)
                && let Some(entry) = script_type.built()
            {
                let planned = self.planned_listing(entry);
                if !planned.is_empty() {
                    plan.insert(entry.mangled_name.clone(), planned);
                }
            }
        }
        self.listing_plan = plan;
    }

    /// The classes the class `entry` extends, the nearest first, each once.
    fn ancestors(&mut self, entry: &'l TypeSymbol) -> Vec<&'l TypeSymbol> {
        let mut ancestors = Vec::new();
        let mut seen: FxHashSet<&MangledName> = FxHashSet::default();
        seen.insert(&entry.mangled_name);
        let mut next = self.parent_class(entry);
        while let Some(ancestor) = next.take() {
            if !seen.insert(&ancestor.mangled_name) {
                break;
            }
            ancestors.push(ancestor);
            next = self.parent_class(ancestor);
        }
        ancestors
    }

    /// The statics that the class `entry` lists.
    fn planned_listing(&mut self, entry: &'l TypeSymbol) -> BTreeMap<String, Planned<'l>> {
        let own = declared_statics(entry);
        let mut planned = BTreeMap::new();
        let mut decided: FxHashSet<&'l str> = FxHashSet::default();
        for owner in self.ancestors(entry) {
            let mut halves: Option<Halves<'l>> = None;
            for name in declared_statics(owner) {
                // (Each name at the nearest class that has it. JavaScript
                // gives each class its own `name` and `length`, which an
                // inherited static of either name does not reach through
                // the subclass: `class_own_names`.)
                if own.contains(name)
                    || super::class_own_names::is_own_of_every_class(name)
                    || !decided.insert(name)
                {
                    continue;
                }
                let Some(member) = self.own_static(owner, name) else {
                    continue;
                };
                let halves = halves.get_or_insert_with(|| halves_by_name(owner));
                if !self.is_listed(member, halves) {
                    continue;
                }
                // (A use of one through the class is refused, D-1323; listed,
                // it would give a consumer the value of the class above.)
                if self.is_dependency_class(owner) && self.is_redeclared_between(entry, member) {
                    continue;
                }
                // (One a dependency's class lists names the class that
                // declares it.)
                let declaring = member.inherited_from().unwrap_or(&owner.mangled_name);
                planned.insert(
                    name.to_string(),
                    Planned {
                        member,
                        inherited_from: declaring.clone(),
                    },
                );
            }
        }
        planned
    }

    /// Whether a class that inherits the static `member`, of its class's
    /// accessors' halves `halves`, lists it (see the module documentation).
    fn is_listed(&mut self, member: ClassMember<'l>, halves: &Halves<'_>) -> bool {
        if mangle::is_builtin(&member.owner.mangled_name) {
            return false;
        }
        let is_foreign = self.is_dependency_class(member.owner);
        let TypeKind::Class {
            static_visibility, ..
        } = &member.owner.kind
        else {
            return false;
        };
        match member.kind {
            ClassMemberKind::StaticMethod(name, sig) => {
                !is_foreign
                    && !sig.private_name
                    && static_visibility.get(name) != Some(&Visibility::Private)
            }
            ClassMemberKind::StaticField(_, sig) => {
                !sig.private_name
                    && !(is_foreign && sig.readonly)
                    && sig.visibility != Visibility::Private
            }
            ClassMemberKind::StaticAccessor(name, accessor) => {
                !accessor.private_name
                    && (!is_foreign || self.is_data_property(member))
                    && halves.get(name).is_some_and(|halves| {
                        halves
                            .iter()
                            .any(|half| half.visibility != Visibility::Private)
                    })
            }
            ClassMemberKind::Field(..) | ClassMemberKind::Method(..) => false,
        }
    }

    /// Notes the listing of each class of the package, as
    /// [`Self::plan_listings`] decided it, once its statics are lowered.
    pub(super) fn note_inherited_statics(&mut self) {
        let Some(script) = self.library.script() else {
            return;
        };
        let plan = std::mem::take(&mut self.listing_plan);
        let mut listings = Listings::default();
        for script_type in script.classes() {
            if let Some(entry) = script_type.built()
                && let Some(planned) = plan.get(&entry.mangled_name)
            {
                self.charge_bytes(planned.len().saturating_mul(LISTED_STATIC_BYTES));
                if self.check_budget().is_err() {
                    return;
                }
                let listing = self.listing_of(script_type, entry, planned);
                listings.insert(entry.mangled_name.clone(), listing);
            }
        }
        self.inherited_statics = listings;
    }

    /// The listing of the statics `planned` of the class `script_type`
    /// (built as `entry`).
    fn listing_of(
        &self,
        script_type: &ScriptType,
        entry: &'l TypeSymbol,
        planned: &BTreeMap<String, Planned<'l>>,
    ) -> Listing {
        let class = &entry.mangled_name;
        let shadows = script_type.static_shadows();
        // Each owner's static accessors' halves by name, made once.
        let mut halves: FxHashMap<&'l MangledName, Halves<'l>> = FxHashMap::default();
        let mut listing = Listing::default();
        for (name, planned) in planned {
            let owner = planned.member.owner;
            let named = halves
                .entry(&owner.mangled_name)
                .or_insert_with(|| halves_by_name(owner))
                .get(name.as_str())
                .map(Vec::as_slice)
                .unwrap_or_default();
            let kinds = match shadows.and_then(|shadows| shadows.get(name)) {
                Some(shadow) if shadow.over != ShadowOver::Own => {
                    let over_field = shadow.over == ShadowOver::Field;
                    let halves = [
                        (true, shadow.accessor.getter.as_ref()),
                        (false, shadow.accessor.setter.as_ref()),
                    ];
                    halves
                        .into_iter()
                        .filter_map(|(is_getter, ty)| {
                            // (Over a field, both; over an accessor, each half
                            // it declares that is not `private`.)
                            let half = half_of(named, is_getter);
                            if !over_field
                                && half.is_none_or(|half| half.visibility == Visibility::Private)
                            {
                                return None;
                            }
                            // (A write through a class below gives that class
                            // a property of its own, never this one's.)
                            let reads_this = !is_getter
                                || !over_field && half.is_some_and(|half| half.reads_this);
                            Some(ListedKind::Own {
                                is_getter,
                                function: shadow.accessor.function(is_getter).clone(),
                                ty: ty?.clone(),
                                reads_this,
                            })
                        })
                        .collect()
                }
                _ => self.listed_inherited(script_type, class, planned.member, named),
            };
            listing.statics.extend(kinds.into_iter().map(|what| Listed {
                name: name.clone(),
                owner: owner.mangled_name.clone(),
                inherited_from: planned.inherited_from.clone(),
                what,
            }));
        }
        listing
    }

    /// What the class `class` (`script_type`) lists of the static `member`
    /// of a class it extends, `halves` its halves where it is an accessor's
    /// property: nothing of a writable field, whose own property it lists.
    fn listed_inherited(
        &self,
        script_type: &ScriptType,
        class: &MangledName,
        member: ClassMember<'l>,
        halves: &[&StaticAccessorSig],
    ) -> Vec<ListedKind> {
        let owner = member.owner;
        let name = member.name();
        let copy = |half| {
            script_type.static_copy(&Copied {
                owner: owner.mangled_name.clone(),
                name: name.to_string(),
                half,
            })
        };
        match member.kind {
            ClassMemberKind::StaticMethod(..) => vec![ListedKind::Method {
                public: mangle::static_member(class, name),
                target: copy(Half::Method)
                    .cloned()
                    .unwrap_or_else(|| self.static_method_function(owner, name)),
            }],
            ClassMemberKind::StaticField(_, field) if field.readonly => vec![ListedKind::Field {
                public: mangle::static_member(class, name),
                target: mangle::static_member(&owner.mangled_name, name),
            }],
            ClassMemberKind::StaticAccessor(..) => halves
                .iter()
                .filter(|half| half.visibility != Visibility::Private)
                .map(|half| {
                    let is_getter = matches!(half.accessor, AccessorSig::Getter { .. });
                    let copy = copy(if is_getter {
                        Half::Getter
                    } else {
                        Half::Setter
                    });
                    let (public, target) = match copy {
                        Some(copy) => (copy.clone(), copy.clone()),
                        None => (
                            static_names::marked(class, name, &[static_names::half(is_getter)]),
                            half.function.clone(),
                        ),
                    };
                    ListedKind::Half {
                        is_getter,
                        public,
                        target,
                    }
                })
                .collect(),
            ClassMemberKind::StaticField(..)
            | ClassMemberKind::Field(..)
            | ClassMemberKind::Method(..) => Vec::new(),
        }
    }

    /// The export entries of the statics the class `class` lists (see the
    /// module documentation), at `at`.
    pub(super) fn inherited_static_entries(
        &self,
        class: &MangledName,
        at: Span,
    ) -> Vec<ExportEntry> {
        self.inherited_statics
            .get(class)
            .map(|listing| {
                listing
                    .statics
                    .iter()
                    .map(|listed| listed.entry(at))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Whether the class `symbol` lists statics that it inherits.
    pub(super) fn is_listing(&self, symbol: &TypeSymbol) -> bool {
        self.inherited_statics
            .get(&symbol.mangled_name)
            .is_some_and(|listing| !listing.statics.is_empty())
    }

    /// Adds to the class `symbol` of a module's surface the statics it
    /// lists, each with its owner's signature in `documented` (the owners'
    /// entries, documented, by mangled name): each that its own name holds
    /// (a copy's, an own property's half), and each other that the tree's
    /// exports name (`exported`, of the root's export of the class's
    /// value). A class of a module's surface alone is a test's, whose
    /// build exports each of its statics under its own name (upstream's
    /// `test_exports`), which holds no other; and a class is the same
    /// declaration in every surface that holds it.
    pub(super) fn list_inherited_statics(
        &self,
        symbol: &mut TypeSymbol,
        documented: &BTreeMap<MangledName, TypeSymbol>,
        exported: &BTreeSet<MangledName>,
    ) {
        let Some(listing) = self.inherited_statics.get(&symbol.mangled_name) else {
            return;
        };
        let TypeKind::Class {
            statics,
            static_visibility,
            static_fields,
            static_accessors,
            ..
        } = &mut symbol.kind
        else {
            return;
        };
        // Each owner's static accessors' halves by name, made once.
        let mut halves: FxHashMap<&MangledName, Halves<'_>> = FxHashMap::default();
        for listed in &listing.statics {
            if !listed.is_own_named() && !exported.contains(listed.public()) {
                continue;
            }
            let Some(owner) = documented.get(&listed.owner) else {
                continue;
            };
            let owner_halves = halves
                .entry(&listed.owner)
                .or_insert_with(|| halves_by_name(owner));
            let named = owner_halves
                .get(listed.name.as_str())
                .map(Vec::as_slice)
                .unwrap_or_default();
            let TypeKind::Class {
                statics: owner_statics,
                static_visibility: owner_visibility,
                static_fields: owner_fields,
                ..
            } = &owner.kind
            else {
                continue;
            };
            match &listed.what {
                ListedKind::Method { .. } => {
                    if let Some(method) = owner_statics.get(&listed.name) {
                        let method = MethodSig {
                            inherited_from: Some(listed.inherited_from.clone()),
                            ..method.clone()
                        };
                        statics.insert(listed.name.clone(), method);
                        let visibility = owner_visibility
                            .get(&listed.name)
                            .copied()
                            .unwrap_or(Visibility::Public);
                        static_visibility.insert(listed.name.clone(), visibility);
                    }
                }
                ListedKind::Field { .. } => {
                    if let Some(field) = owner_fields.get(&listed.name) {
                        let field = FieldSig {
                            inherited_from: Some(listed.inherited_from.clone()),
                            ..field.clone()
                        };
                        static_fields.insert(listed.name.clone(), field);
                    }
                }
                ListedKind::Half {
                    is_getter, public, ..
                } => {
                    if let Some(half) = half_of(named, *is_getter) {
                        static_accessors.push(StaticAccessorSig {
                            function: public.clone(),
                            inherited_from: Some(listed.inherited_from.clone()),
                            ..half.clone()
                        });
                    }
                }
                ListedKind::Own {
                    is_getter,
                    function,
                    ty,
                    reads_this,
                } => {
                    // Of the visibility and the doc of what it is over.
                    let (visibility, doc) = owner_fields
                        .get(&listed.name)
                        .map(|field| (field.visibility, field.doc.clone()))
                        .or_else(|| {
                            half_of(named, *is_getter)
                                .map(|half| (half.visibility, half.doc.clone()))
                        })
                        .unwrap_or((Visibility::Public, None));
                    let accessor = if *is_getter {
                        AccessorSig::Getter {
                            name: listed.name.clone(),
                            ret_ty: ty.clone(),
                            private_name: false,
                            abstract_member: false,
                        }
                    } else {
                        AccessorSig::Setter {
                            name: listed.name.clone(),
                            param: Param {
                                name: "value".to_string(),
                                ty: ty.clone(),
                                default: None,
                                optional: false,
                                rest: false,
                            },
                            private_name: false,
                            abstract_member: false,
                        }
                    };
                    static_accessors.push(StaticAccessorSig {
                        accessor,
                        function: function.clone(),
                        visibility,
                        inherited_from: Some(listed.inherited_from.clone()),
                        reads_this: *reads_this,
                        doc,
                    });
                }
            }
        }
    }

    /// The owners of the statics the package's classes list, each once by
    /// its mangled name, whose signatures [`Self::list_inherited_statics`]
    /// copies.
    pub(super) fn listed_owners(&self) -> Vec<MangledName> {
        let mut owners: Vec<MangledName> = self
            .inherited_statics
            .values()
            .flat_map(|listing| listing.statics.iter().map(|listed| listed.owner.clone()))
            .collect();
        owners.sort();
        owners.dedup();
        owners
    }
}

/// The names of the statics the class `class` declares: its static
/// methods', fields' and accessors' properties'.
pub(super) fn declared_statics(class: &TypeSymbol) -> FxHashSet<&str> {
    let TypeKind::Class {
        statics,
        static_fields,
        static_accessors,
        ..
    } = &class.kind
    else {
        return FxHashSet::default();
    };
    statics
        .keys()
        .chain(static_fields.keys())
        .map(String::as_str)
        .chain(static_accessors.iter().map(|half| half.accessor.name()))
        .collect()
}

/// A class's static accessors' halves, by the property's name.
type Halves<'t> = FxHashMap<&'t str, Vec<&'t StaticAccessorSig>>;

/// The static accessors' halves of `class`, by the property's name, each
/// name's in the class's order.
fn halves_by_name(class: &TypeSymbol) -> Halves<'_> {
    let mut halves: Halves<'_> = FxHashMap::default();
    if let TypeKind::Class {
        static_accessors, ..
    } = &class.kind
    {
        for half in static_accessors {
            halves.entry(half.accessor.name()).or_default().push(half);
        }
    }
    halves
}

/// The getter of the halves `halves` (where `is_getter` says), or the
/// setter.
fn half_of<'t>(halves: &[&'t StaticAccessorSig], is_getter: bool) -> Option<&'t StaticAccessorSig> {
    halves
        .iter()
        .copied()
        .find(|half| matches!(half.accessor, AccessorSig::Getter { .. }) == is_getter)
}
