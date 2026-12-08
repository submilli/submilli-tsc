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
//! over every writable static field it inherits, `static_shadows`; the
//! declaring class's global where it is `readonly`), under the subclass's
//! own name (`<class>#static#<name>`, an export entry naming the function
//! or global that holds it). A consumer's checker then reads each as the
//! subclass's own, and its lowering names the subclass's, whatever the
//! static reads. A static the class declares itself, a private one (the
//! class's alone), a `protected` one (listed on the subclass, it would be
//! the subclass's for TypeScript's check of a protected access, which
//! allows one in a class derived from the declaring class: a consumer's
//! sibling subclass would get TS2445 where TypeScript accepts; CD-046,
//! INT-138, D-760) and one of a class of another package (whose body the
//! package has not: what it runs on a class of the package is a
//! dependency's static run on a class of the tree, refused until the
//! declaration says whether it reads `this`, CD-042, INT-138) are not
//! listed; nor a static whose name would be another function's or
//! global's of the tree (a name holding `#`, INT-137), nor `name` and
//! `length`, which JavaScript gives each class as its own (I-661).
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
    AccessorSig, MangledName, Param, Span, StaticAccessorSig, Type, TypeKind, TypeSymbol,
    Visibility, mangle,
};

use super::declarations::{ScriptType, ShadowOver};
use super::script::Lowerer;
use super::static_copies::{Copied, Half};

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
    /// the type `ty`.
    Own {
        is_getter: bool,
        function: MangledName,
        ty: Type,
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
    /// Notes the listing of each class of the package that inherits a
    /// static from a class of it, or has an own property over one it
    /// inherits (see the module documentation), once its statics are
    /// lowered; none for a script.
    pub(super) fn note_inherited_statics(&mut self) {
        if self.modules.root_module().is_none() {
            return;
        }
        let Some(script) = self.library.script() else {
            return;
        };
        // (A listed static's name is apart from each function and global
        // of the tree, and from each other listed one's.)
        let mut taken: FxHashSet<MangledName> = self
            .typed_ast
            .functions
            .iter()
            .map(|function| function.mangled_name.clone())
            .chain(
                self.typed_ast
                    .globals
                    .iter()
                    .map(|global| global.mangled_name.clone()),
            )
            .collect();
        // (A class no module exports is listed by no surface: none.)
        let exported = self.exported_symbols();
        let mut listings = Listings::default();
        for script_type in script.classes() {
            if !exported.contains(&script_type.symbol) {
                continue;
            }
            let Some(entry) = script_type.built() else {
                continue;
            };
            let listing = self.listing_of(script_type, entry, &mut taken);
            if !listing.statics.is_empty() {
                listings.insert(entry.mangled_name.clone(), listing);
            }
        }
        self.inherited_statics = listings;
    }

    /// The listing of the class `script_type` (built as `entry`), each
    /// name it lists taken in `taken`.
    fn listing_of(
        &mut self,
        script_type: &ScriptType,
        entry: &'l TypeSymbol,
        taken: &mut FxHashSet<MangledName>,
    ) -> Listing {
        let class = &entry.mangled_name;
        let own = static_names(entry);
        // The nearest class up the chain that declares each name the class
        // does not.
        let mut inherited: BTreeMap<&'l str, &'l TypeSymbol> = BTreeMap::new();
        let mut seen: FxHashSet<&MangledName> = FxHashSet::default();
        seen.insert(class);
        let mut next = self.parent_class(entry);
        while let Some(ancestor) = next.take() {
            if !seen.insert(&ancestor.mangled_name) {
                break;
            }
            for name in static_names(ancestor) {
                // (JavaScript gives each class its own `name` and
                // `length`, which an inherited static of either name does
                // not reach through the subclass: I-661.)
                if !own.contains(name) && !is_own_of_every_class(name) {
                    inherited.entry(name).or_insert(ancestor);
                }
            }
            next = self.parent_class(ancestor);
        }
        let shadows = script_type.static_shadows();
        // Each owner's static accessors' halves by name, made once.
        let mut halves: FxHashMap<&'l MangledName, Halves<'l>> = FxHashMap::default();
        let mut listing = Listing::default();
        for (name, owner) in inherited {
            let owner_halves = halves
                .entry(&owner.mangled_name)
                .or_insert_with(|| halves_by_name(owner));
            let listed = match shadows.and_then(|shadows| shadows.get(name)) {
                Some(shadow) if shadow.over != ShadowOver::Own => {
                    if shadow.accessor.private_name || !is_listed_own(owner, owner_halves, name) {
                        continue;
                    }
                    let keys = &shadow.accessor.keys;
                    let halves = [
                        (true, shadow.accessor.getter.as_ref(), keys.first()),
                        (false, shadow.accessor.setter.as_ref(), keys.get(1)),
                    ];
                    halves
                        .into_iter()
                        .filter_map(|(is_getter, ty, key)| {
                            Some(Listed {
                                name: name.to_string(),
                                owner: owner.mangled_name.clone(),
                                what: ListedKind::Own {
                                    is_getter,
                                    function: mangle::static_member(class, key?),
                                    ty: ty?.clone(),
                                },
                            })
                        })
                        .collect()
                }
                _ if !self.is_script_entry(owner) => continue,
                _ => self.listed_inherited(script_type, class, name, owner, owner_halves),
            };
            // A name another function or global of the tree holds is not
            // listed (a consumer reads it as the chain's, refused).
            // (A copy's own function is its name already.)
            let publics: Vec<&MangledName> = listed
                .iter()
                .filter(|listed| !listed.is_own_named())
                .map(Listed::public)
                .collect();
            if publics.iter().any(|public| taken.contains(*public)) {
                continue;
            }
            for public in publics {
                taken.insert(public.clone());
            }
            listing.statics.extend(listed);
        }
        listing
    }

    /// The static `name` that the class `class` (`script_type`) inherits
    /// from the class of the tree `owner`, as the class lists it: none
    /// where it is private, or a writable field it has no own property
    /// over.
    fn listed_inherited(
        &self,
        script_type: &ScriptType,
        class: &MangledName,
        name: &str,
        owner: &TypeSymbol,
        owner_halves: &Halves<'_>,
    ) -> Vec<Listed> {
        let TypeKind::Class {
            statics,
            static_visibility,
            static_fields,
            ..
        } = &owner.kind
        else {
            return Vec::new();
        };
        let listed = |what| Listed {
            name: name.to_string(),
            owner: owner.mangled_name.clone(),
            what,
        };
        if let Some(method) = statics.get(name) {
            if method.private_name || !is_listed(static_visibility.get(name).copied()) {
                return Vec::new();
            }
            let copied = Copied {
                owner: owner.mangled_name.clone(),
                name: name.to_string(),
                half: Half::Method,
            };
            let target = match script_type.static_copy(&copied) {
                Some(key) => mangle::static_member(class, key),
                None => self.static_method_function(owner, name),
            };
            return vec![listed(ListedKind::Method {
                public: mangle::static_member(class, name),
                target,
            })];
        }
        if let Some(field) = static_fields.get(name) {
            // (A writable one is the class's own property, listed above
            // where it has one.)
            if field.private_name || !is_listed(Some(field.visibility)) || !field.readonly {
                return Vec::new();
            }
            return vec![listed(ListedKind::Field {
                public: mangle::static_member(class, name),
                target: mangle::static_member(&owner.mangled_name, name),
            })];
        }
        // (Each half it declares, or none: one alone would make the property
        // read-only or write-only for a consumer, or one half's visibility
        // the other's.)
        let named = owner_halves
            .get(name)
            .map(Vec::as_slice)
            .unwrap_or_default();
        if !is_listed_halves(named) {
            return Vec::new();
        }
        named
            .iter()
            .map(|half| {
                let is_getter = matches!(half.accessor, AccessorSig::Getter { .. });
                let copied = Copied {
                    owner: owner.mangled_name.clone(),
                    name: name.to_string(),
                    half: if is_getter {
                        Half::Getter
                    } else {
                        Half::Setter
                    },
                };
                let (public, target) = match script_type.static_copy(&copied) {
                    Some(key) => {
                        let copy = mangle::static_member(class, key);
                        (copy.clone(), copy)
                    }
                    None => {
                        let suffix = super::classes::static_accessor_suffix(is_getter);
                        (
                            mangle::static_member(class, &format!("{name}{suffix}")),
                            half.function.clone(),
                        )
                    }
                };
                listed(ListedKind::Half {
                    is_getter,
                    public,
                    target,
                })
            })
            .collect()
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
                        statics.insert(listed.name.clone(), method.clone());
                        let visibility = owner_visibility
                            .get(&listed.name)
                            .copied()
                            .unwrap_or(Visibility::Public);
                        static_visibility.insert(listed.name.clone(), visibility);
                    }
                }
                ListedKind::Field { .. } => {
                    if let Some(field) = owner_fields.get(&listed.name) {
                        static_fields.insert(listed.name.clone(), field.clone());
                    }
                }
                ListedKind::Half {
                    is_getter, public, ..
                } => {
                    let half = named.iter().copied().find(|half| {
                        matches!(half.accessor, AccessorSig::Getter { .. }) == *is_getter
                    });
                    if let Some(half) = half {
                        static_accessors.push(StaticAccessorSig {
                            function: public.clone(),
                            ..half.clone()
                        });
                    }
                }
                ListedKind::Own {
                    is_getter,
                    function,
                    ty,
                } => {
                    // Of the visibility and the doc of what it is over.
                    let (visibility, doc) = owner_fields
                        .get(&listed.name)
                        .map(|field| (field.visibility, field.doc.clone()))
                        .or_else(|| {
                            named
                                .first()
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
pub(super) fn static_names(class: &TypeSymbol) -> FxHashSet<&str> {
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

/// Whether a static of the visibility `visibility` (public where the
/// entry has none) is listed: a public one, neither private nor
/// `protected` (see the module documentation).
fn is_listed(visibility: Option<Visibility>) -> bool {
    matches!(visibility, None | Some(Visibility::Public))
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

/// Whether the class's own property over the static `name` of the class
/// `owner` (a writable field, or an accessor, `owner_halves` its halves by
/// name) is listed: a public field, not of a private name nor optional (a
/// consumer's checker would read an accessor of `T | undefined` where
/// TypeScript reads an optional property; CD-046), or an accessor whose
/// halves are each listed ([`is_listed_halves`]).
fn is_listed_own(owner: &TypeSymbol, owner_halves: &Halves<'_>, name: &str) -> bool {
    let TypeKind::Class { static_fields, .. } = &owner.kind else {
        return false;
    };
    match static_fields.get(name) {
        Some(field) => !field.private_name && !field.optional && is_listed(Some(field.visibility)),
        None => is_listed_halves(
            owner_halves
                .get(name)
                .map(Vec::as_slice)
                .unwrap_or_default(),
        ),
    }
}

/// Whether the halves `halves` of a static accessor are listed: some, each
/// public and not of a private name (a `protected` or `private` half
/// listed would be the subclass's, or take the other's visibility; CD-046).
fn is_listed_halves(halves: &[&StaticAccessorSig]) -> bool {
    !halves.is_empty()
        && halves
            .iter()
            .all(|half| !half.accessor.private_name() && is_listed(Some(half.visibility)))
}

/// Whether JavaScript gives every class an own property `name` (its
/// `name` and `length`, a function's), which a static of the name a base
/// declares does not reach through a subclass (I-661): such a static is
/// not listed.
pub(super) fn is_own_of_every_class(name: &str) -> bool {
    matches!(name, "name" | "length")
}
