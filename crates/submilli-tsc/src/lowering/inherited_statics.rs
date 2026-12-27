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
//! Each names the class that declares it (`inherited_from`, CD-046) where
//! a consumer's checker finds the static up the class's chain, which it
//! then leaves it to, with its visibility, its optional property and each
//! half as TypeScript has them (`class Mine extends Base` calls `Sub.prot()`
//! as TypeScript allows): one that a class the consumer sees declares or
//! lists, whatever classes lie between, and any accessor, which the entry
//! of a class that the root does not export holds too (`runtime_types`). (A
//! `protected` or optional one that such a class declares again below one
//! the consumer sees is found at the latter.)
//! Another, of a class no consumer sees (whose entry has no method and no
//! field), is the listing class's own to the checker, so:
//!
//! - a public one is listed, unmarked, one too that such a class declares
//!   again below a class the consumer sees, whose type or visibility may be
//!   another;
//! - a `protected` one too, but not where another class that extends the
//!   declaring one, and not the listing one, has a static of the name: the
//!   two would each declare one, where TypeScript has one of their base;
//! - an optional field (row `static-field-init`'s error at its
//!   declaration, O-08, which leaves the listing) is not: a listing has
//!   no optional mark, and a class below could not declare it again as
//!   TypeScript lets it.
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
    /// What its declaration allows of its uses.
    access: Access,
    /// The class that declares it, where the listing names one
    /// (`inherited_from`).
    inherited_from: Option<MangledName>,
}

/// A class of the package that lists statics.
struct PlannedClass<'l> {
    entry: &'l TypeSymbol,
    /// The classes it extends, the nearest first.
    ancestors: Vec<&'l TypeSymbol>,
    /// Whether a consumer of the package sees it.
    is_consumers: bool,
}

impl PlannedClass<'_> {
    /// Whether it is `class`, or extends it.
    fn is_or_extends(&self, class: &TypeSymbol) -> bool {
        std::iter::once(&self.entry)
            .chain(&self.ancestors)
            .any(|above| above.mangled_name == class.mangled_name)
    }
}

/// The classes a consumer of the package sees, by their symbols.
struct Seen {
    /// Those the root module exports (every module's, of a build for the
    /// package's tests).
    by_consumers: FxHashSet<SymbolId>,
    /// Those a module exports.
    exported: FxHashSet<SymbolId>,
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
    /// The class the listing names as declaring it.
    inherited_from: Option<MangledName>,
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
    /// (see the module documentation), the bases first; none for a script.
    pub(super) fn plan_listings(&mut self) {
        if self.modules.root_module().is_none() {
            return;
        }
        let Some(script) = self.library.script() else {
            return;
        };
        let roots: Vec<Node> = self.modules.roots().collect();
        let exported = self.symbols_exported_by(&roots);
        let by_consumers = if self.modules.is_test_build() {
            exported.clone()
        } else {
            let root: Vec<Node> = roots
                .into_iter()
                .filter(|root| {
                    self.modules
                        .of_root(*root)
                        .is_some_and(super::module_set::Module::is_package_root)
                })
                .collect();
            self.symbols_exported_by(&root)
        };
        let seen = Seen {
            by_consumers,
            exported,
        };
        // (A class no module exports is listed by no surface: none.)
        let mut classes: Vec<(usize, &'l ScriptType, &'l TypeSymbol)> = Vec::new();
        for script_type in script.classes() {
            if seen.exported.contains(&script_type.symbol)
                && let Some(entry) = script_type.built()
            {
                classes.push((self.ancestors(entry).len(), script_type, entry));
            }
        }
        classes.sort_by_key(|(depth, ..)| *depth);
        let mut plan = ListingPlan::default();
        for &(_, script_type, entry) in &classes {
            let planned = self.planned_listing(script_type, entry, &seen, &plan);
            if !planned.is_empty() {
                plan.insert(entry.mangled_name.clone(), planned);
            }
        }
        let classes: Vec<PlannedClass<'l>> = classes
            .into_iter()
            .map(|(_, script_type, entry)| PlannedClass {
                entry,
                ancestors: self.ancestors(entry),
                is_consumers: seen.by_consumers.contains(&script_type.symbol),
            })
            .collect();
        self.unlist_shared_protected(&classes, &mut plan);
        self.listing_plan = plan;
    }

    /// Takes from `plan` each `protected` static that a class of `classes`
    /// lists as its own where another that extends the class declaring it,
    /// and not the listing one, has a static of the name too: the consumer's
    /// checker would find two declarations, neither derived from the other,
    /// where TypeScript finds one of their base (`typeof B extends typeof
    /// A`). With it goes what the classes below list on its strength.
    fn unlist_shared_protected(&self, classes: &[PlannedClass<'l>], plan: &mut ListingPlan<'l>) {
        // Those listed as the class's own, by the class that declares them
        // and their name.
        let mut listed: FxHashMap<&MangledName, BTreeMap<&str, Vec<&PlannedClass<'l>>>> =
            FxHashMap::default();
        for class in classes {
            for (name, planned) in plan.get(&class.entry.mangled_name).into_iter().flatten() {
                if planned.inherited_from.is_none() && planned.access == Access::Protected {
                    listed
                        .entry(&planned.member.owner.mangled_name)
                        .or_default()
                        .entry(name)
                        .or_default()
                        .push(class);
                }
            }
        }
        if listed.is_empty() {
            return;
        }
        // Those of several classes, none of which extends another, or the
        // one would have its static marked; then those of one class.
        let mut shared: FxHashMap<&MangledName, BTreeSet<String>> = FxHashMap::default();
        let mut alone: FxHashMap<&MangledName, Vec<(&str, &PlannedClass<'l>)>> =
            FxHashMap::default();
        for (owner, names) in &listed {
            for (name, listers) in names {
                let by_consumers = listers.iter().filter(|lister| lister.is_consumers).count();
                for lister in listers {
                    // (One of no consumer's shares it with any other.)
                    let sharing = if lister.is_consumers {
                        by_consumers
                    } else {
                        listers.len()
                    };
                    if sharing > 1 {
                        shared
                            .entry(&lister.entry.mangled_name)
                            .or_default()
                            .insert((*name).to_string());
                    } else {
                        alone.entry(owner).or_default().push((name, lister));
                    }
                }
            }
        }
        for other in classes {
            for owner in &other.ancestors {
                for (name, lister) in alone.get(&owner.mangled_name).into_iter().flatten() {
                    if (other.is_consumers || !lister.is_consumers)
                        && !other.is_or_extends(lister.entry)
                        && (self.own_static(other.entry, name).is_some()
                            || plan
                                .get(&other.entry.mangled_name)
                                .is_some_and(|listing| listing.contains_key(*name)))
                    {
                        shared
                            .entry(&lister.entry.mangled_name)
                            .or_default()
                            .insert((*name).to_string());
                    }
                }
            }
        }
        if shared.is_empty() {
            return;
        }
        let shared: FxHashMap<MangledName, BTreeSet<String>> = shared
            .into_iter()
            .map(|(class, names)| (class.clone(), names))
            .collect();
        let seen: FxHashSet<&MangledName> = classes
            .iter()
            .map(|class| &class.entry.mangled_name)
            .collect();
        for class in classes {
            let Some(listing) = plan.get_mut(&class.entry.mangled_name) else {
                continue;
            };
            // (Below a class a consumer sees that declares the name itself,
            // it is that one's.)
            let mut declared: BTreeSet<&str> = BTreeSet::new();
            for above in std::iter::once(&class.entry).chain(&class.ancestors) {
                for name in shared.get(&above.mangled_name).into_iter().flatten() {
                    // (A public one is another declaration's.)
                    if !declared.contains(name.as_str())
                        && listing
                            .get(name)
                            .is_some_and(|planned| planned.access != Access::Public)
                    {
                        listing.remove(name);
                    }
                }
                if seen.contains(&above.mangled_name) {
                    declared.extend(declared_statics(above));
                }
            }
        }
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

    /// The statics that the class `script_type` (built as `entry`) lists,
    /// where `plan` holds those of the classes it extends.
    fn planned_listing(
        &mut self,
        script_type: &ScriptType,
        entry: &'l TypeSymbol,
        seen: &Seen,
        plan: &ListingPlan<'l>,
    ) -> BTreeMap<String, Planned<'l>> {
        let own = declared_statics(entry);
        let ancestors = self.ancestors(entry);
        // The classes of the package a consumer of this one sees; another
        // package's, always.
        let is_consumers = seen.by_consumers.contains(&script_type.symbol);
        let by_consumers = if is_consumers {
            &seen.by_consumers
        } else {
            &seen.exported
        };
        let is_seen: Vec<bool> = ancestors
            .iter()
            .map(|ancestor| {
                self.library
                    .script()
                    .and_then(|script| script.of_entry(ancestor))
                    .is_none_or(|ancestor| by_consumers.contains(&ancestor.symbol))
            })
            .collect();
        // What the nearest class above that a consumer sees lists: each
        // static of a class above it that any class between lists.
        let above = ancestors
            .iter()
            .zip(&is_seen)
            .find(|(_, is_seen)| **is_seen)
            .and_then(|(ancestor, _)| plan.get(&ancestor.mangled_name));
        let mut planned = BTreeMap::new();
        let mut decided: FxHashSet<&'l str> = FxHashSet::default();
        let chain: Vec<(&'l TypeSymbol, bool)> = ancestors.into_iter().zip(is_seen).collect();
        for (index, &(owner, is_seen)) in chain.iter().enumerate() {
            let mut halves: Option<Halves<'l>> = None;
            for name in declared_statics(owner) {
                // (Each name at the nearest class that has it. JavaScript
                // gives each class its own `name` and `length`, which an
                // inherited static of either name does not reach through
                // the subclass: I-661.)
                if own.contains(name) || is_own_of_every_class(name) || !decided.insert(name) {
                    continue;
                }
                let Some(member) = self.own_static(owner, name) else {
                    continue;
                };
                let halves = halves.get_or_insert_with(|| halves_by_name(owner));
                let Some(access) = self.listed_access(member, halves) else {
                    continue;
                };
                // (A public one that an unseen class declares again is
                // the class's own: another above has its type and its
                // visibility.)
                let is_above = above
                    .and_then(|listed| listed.get(name))
                    .is_some_and(|above| {
                        access != Access::Public
                            || above.member.owner.mangled_name == owner.mangled_name
                    });
                let is_marked = is_seen
                    || is_above
                    || matches!(member.kind, ClassMemberKind::StaticAccessor(..))
                    || access != Access::Public && self.is_seen_above(name, &chain, index);
                if access == Access::Optional && !is_marked {
                    continue;
                }
                let inherited_from = is_marked.then(|| match member.kind {
                    // (One a dependency's class lists itself.)
                    ClassMemberKind::StaticAccessor(_, accessor) => accessor
                        .inherited_from
                        .clone()
                        .unwrap_or_else(|| owner.mangled_name.clone()),
                    _ => owner.mangled_name.clone(),
                });
                planned.insert(
                    name.to_string(),
                    Planned {
                        member,
                        access,
                        inherited_from,
                    },
                );
            }
        }
        planned
    }

    /// Whether a class that a consumer sees, above the class at `index` of
    /// `chain` (a class's ancestors, each with whether it is seen), has a
    /// static `name` that the one at `index`, unseen, declares again: the
    /// consumer's checker finds the one above.
    fn is_seen_above(&self, name: &str, chain: &[(&'l TypeSymbol, bool)], index: usize) -> bool {
        chain
            .iter()
            .skip(index)
            .any(|(class, is_seen)| *is_seen && self.own_static(class, name).is_some())
    }

    /// What the declaration of the static `member` allows of its uses, of
    /// its class's accessors' halves `halves`; `None` where no class that
    /// inherits it lists it (see the module documentation).
    fn listed_access(&mut self, member: ClassMember<'l>, halves: &Halves<'_>) -> Option<Access> {
        if mangle::is_builtin(&member.owner.mangled_name) {
            return None;
        }
        let is_foreign = self.is_dependency_class(member.owner);
        let TypeKind::Class {
            static_visibility, ..
        } = &member.owner.kind
        else {
            return None;
        };
        match member.kind {
            ClassMemberKind::StaticMethod(name, sig) => {
                if is_foreign || sig.private_name {
                    return None;
                }
                let visibility = static_visibility.get(name).copied();
                Access::of(&[visibility.unwrap_or(Visibility::Public)])
            }
            ClassMemberKind::StaticField(_, sig) => {
                if sig.private_name || is_foreign && sig.readonly {
                    return None;
                }
                let access = Access::of(&[sig.visibility])?;
                Some(if sig.optional {
                    Access::Optional
                } else {
                    access
                })
            }
            ClassMemberKind::StaticAccessor(name, accessor) => {
                if accessor.private_name || is_foreign && !self.is_data_property(member) {
                    return None;
                }
                let visibilities: Vec<Visibility> = halves
                    .get(name)?
                    .iter()
                    .map(|half| half.visibility)
                    .collect();
                Access::of(&visibilities)
            }
            ClassMemberKind::Field(..) | ClassMemberKind::Method(..) => None,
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
                            inherited_from: listed.inherited_from.clone(),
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
                            inherited_from: listed.inherited_from.clone(),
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
                            inherited_from: listed.inherited_from.clone(),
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
                        inherited_from: listed.inherited_from.clone(),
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

/// What a static's declaration says of its uses, as far as a class that
/// lists it as its own would say otherwise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Access {
    /// Every use.
    Public,
    /// Not every use: a `protected` static, or an accessor with a half that
    /// is not public.
    Protected,
    /// An optional field, `protected` or not.
    Optional,
}

impl Access {
    /// Of a static whose parts (its own, or each half's) have the
    /// visibilities `visibilities`; `None` where each is `private`.
    fn of(visibilities: &[Visibility]) -> Option<Self> {
        if visibilities.iter().all(|one| *one == Visibility::Private) {
            None
        } else if visibilities.iter().all(|one| *one == Visibility::Public) {
            Some(Self::Public)
        } else {
            Some(Self::Protected)
        }
    }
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

/// Whether JavaScript gives every class an own property `name` (its
/// `name` and `length`, a function's), which a static of the name a base
/// declares does not reach through a subclass (I-661): such a static is
/// not listed.
pub(super) fn is_own_of_every_class(name: &str) -> bool {
    matches!(name, "name" | "length")
}
