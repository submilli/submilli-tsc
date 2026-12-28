//! The statics of dependencies' classes that their declarations say, but
//! not in the class's own entry (INT-182, D-1318, D-1319).
//!
//! A consumer's checker finds a static up the `extends` chain, at the class
//! that declares it, and its lowering names the entry of the nearest class
//! that has one (`lowering`'s `dependency_statics`). Two things a package's
//! declaration says elsewhere are put there before the scope is rendered:
//!
//! - **A class the package does not export.** Its entry (`runtime_types`)
//!   holds its layout and its static accessors, but no static method and no
//!   static field. Each exported class below it lists those it inherits,
//!   marked with the class (`inherited_from`, CD-046), so the marks say
//!   what the class declares: a method or a `readonly` field as it is
//!   listed, and a writable field from the halves of the own property that
//!   stands for it (the class's entry holds every accessor it declares, so
//!   halves of a name it does not hold are a field's). The checker then
//!   finds one declaration, as TypeScript does, whatever number of classes
//!   list it.
//! - **An inherited static field of a package that upstream's front end
//!   compiled.** Its declaration lists no inherited static, but its Wasm
//!   gives each class a slot of its own for every writable static field it
//!   inherits, `<class>#static#<field>`, with a flag that says whether it
//!   was written (`…#own`; `runtime_globals`). A read or a write of that
//!   global is JavaScript's of the class, so the class lists the field,
//!   marked with the class that declares it.
//!
//! The completed declarations are the scope's alone: a package that exports
//! a dependency's class again publishes the entry as its package wrote it
//! (`GlobalScope::entry_as_declared`). No program names a class a package
//! does not export, and the lowering names a static by the nearest entry,
//! so the tree names nothing the package's Wasm lacks. A
//! static that a class's entry holds already is left as it is, as is a mark
//! that names a class some package exports.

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

use std::borrow::Cow;
use std::collections::BTreeMap;

use rustc_hash::{FxHashMap, FxHashSet};
use submilli_front_end::{
    AccessorSig, FieldSig, MangledName, MethodSig, ModulePath, PackageDeclaration,
    StaticAccessorSig, Type, TypeKind, TypeSymbol, Visibility, mangle,
};

/// The declarations of a compile's packages, each completed where one says
/// a static outside its class's entry (see the module documentation).
pub(crate) struct CompletedPackages<'d> {
    packages: Vec<Cow<'d, PackageDeclaration>>,
    transitive: Vec<Cow<'d, PackageDeclaration>>,
    /// The exported classes completed, as their packages wrote them, by
    /// mangled name (the entries of one name are one declaration,
    /// `check_well_formed`; that of `runtime_types`, which has no static, is
    /// not one a package exports again).
    declared: FxHashMap<&'d MangledName, &'d TypeSymbol>,
}

impl<'d> CompletedPackages<'d> {
    /// Of the importable `packages` and the `transitive` ones, where a
    /// test's owner's modules are `test_modules`. The declarations must be
    /// well formed (`check_well_formed`).
    pub(crate) fn new(
        packages: &[&'d PackageDeclaration],
        transitive: &[&'d PackageDeclaration],
        test_modules: &[(&'d ModulePath, &'d PackageDeclaration)],
    ) -> Self {
        let every: Vec<&'d PackageDeclaration> =
            packages.iter().chain(transitive).copied().collect();
        let mut added = hidden_statics(&every, test_modules);
        add_slots(&every, &mut added);
        let complete = |declarations: &[&'d PackageDeclaration]| {
            declarations
                .iter()
                .map(|declaration| completed(declaration, &added))
                .collect()
        };
        let declared = every
            .iter()
            .flat_map(|declaration| declaration.types.values())
            .filter(|symbol| added.contains_key(&symbol.mangled_name))
            .map(|symbol| (&symbol.mangled_name, symbol))
            .collect();
        Self {
            packages: complete(packages),
            transitive: complete(transitive),
            declared,
        }
    }

    /// The exported classes completed, as their packages wrote them.
    pub(super) fn declared(&self) -> &FxHashMap<&'d MangledName, &'d TypeSymbol> {
        &self.declared
    }

    /// The importable packages.
    pub(super) fn packages(&self) -> Vec<&PackageDeclaration> {
        self.packages.iter().map(Cow::as_ref).collect()
    }

    /// The transitive packages.
    pub(super) fn transitive(&self) -> Vec<&PackageDeclaration> {
        self.transitive.iter().map(Cow::as_ref).collect()
    }
}

/// A static to add to a class's entry.
enum Added<'d> {
    Method(&'d MethodSig, Visibility),
    Field(FieldSig),
}

/// The statics to add to each class, by its mangled name, then theirs.
type AddedStatics<'d> = FxHashMap<&'d MangledName, BTreeMap<&'d str, Added<'d>>>;

/// The statics of the classes no package exports, as the marks of the
/// classes that list them say.
fn hidden_statics<'d>(
    packages: &[&'d PackageDeclaration],
    test_modules: &[(&'d ModulePath, &'d PackageDeclaration)],
) -> AddedStatics<'d> {
    let mut added = AddedStatics::default();
    let surfaces = || {
        packages
            .iter()
            .copied()
            .chain(test_modules.iter().map(|(_, module)| *module))
            .flat_map(|declaration| declaration.types.values())
    };
    let exported: FxHashSet<&MangledName> = surfaces().map(|symbol| &symbol.mangled_name).collect();
    // The accessors that the entries of the marked classes hold.
    let mut hidden: FxHashMap<&MangledName, FxHashSet<&str>> = FxHashMap::default();
    for declaration in packages {
        for symbol in declaration.runtime_types.values() {
            if let TypeKind::Class {
                static_accessors, ..
            } = &symbol.kind
                && !exported.contains(&symbol.mangled_name)
            {
                hidden.entry(&symbol.mangled_name).or_insert_with(|| {
                    static_accessors
                        .iter()
                        .map(|half| half.accessor.name())
                        .collect()
                });
            }
        }
    }
    if hidden.is_empty() {
        return added;
    }
    let mut add = |class: &'d MangledName, name: &'d str, added_static: Added<'d>| {
        if hidden
            .get(class)
            .is_some_and(|accessors| !accessors.contains(name))
        {
            added
                .entry(class)
                .or_default()
                .entry(name)
                .or_insert(added_static);
        }
    };
    for symbol in surfaces() {
        let TypeKind::Class {
            statics,
            static_visibility,
            static_fields,
            static_accessors,
            ..
        } = &symbol.kind
        else {
            continue;
        };
        for (name, method) in statics {
            if let Some(class) = &method.inherited_from {
                let visibility = static_visibility.get(name).copied().unwrap_or_default();
                add(class, name, Added::Method(method, visibility));
            }
        }
        for (name, field) in static_fields {
            if let Some(class) = &field.inherited_from {
                add(class, name, Added::Field(own_field(field)));
            }
        }
        for half in static_accessors {
            if let Some(class) = &half.inherited_from
                && let AccessorSig::Getter { name, ret_ty, .. } = &half.accessor
            {
                add(class, name, Added::Field(field_of_halves(half, ret_ty)));
            }
        }
    }
    added
}

/// `field` as the class that declares it has it.
fn own_field(field: &FieldSig) -> FieldSig {
    FieldSig {
        inherited_from: None,
        ..field.clone()
    }
}

/// The writable static field that the own property of the getter `getter`,
/// of the type `ty`, stands for.
fn field_of_halves(getter: &StaticAccessorSig, ty: &Type) -> FieldSig {
    FieldSig {
        ty: ty.clone(),
        visibility: getter.visibility,
        readonly: false,
        optional: false,
        method: false,
        over_prototype: false,
        abstract_property: false,
        private_name: false,
        inherited_from: None,
        doc: getter.doc.clone(),
    }
}

/// Adds to `added` the inherited static fields that a class's package has a
/// slot of the class for.
fn add_slots<'d>(packages: &[&'d PackageDeclaration], added: &mut AddedStatics<'d>) {
    // (A class that is not exported has slots too, which no other package
    // imports.)
    let exported: FxHashSet<&str> = packages
        .iter()
        .flat_map(|declaration| declaration.types.values())
        .map(|symbol| symbol.mangled_name.as_str())
        .collect();
    let slots: Vec<Slot<'d>> = packages
        .iter()
        .flat_map(|declaration| slots(declaration))
        .filter(|slot| exported.contains(slot.class))
        .collect();
    if slots.is_empty() {
        return;
    }
    // (An exported class's entry has its statics; the first, as the scope
    // reads a class that several packages export.)
    let mut classes: FxHashMap<&'d str, &'d TypeSymbol> = FxHashMap::default();
    let entries = packages.iter().flat_map(|one| one.types.values());
    let others = packages.iter().flat_map(|one| one.runtime_types.values());
    for symbol in entries.chain(others) {
        classes
            .entry(symbol.mangled_name.as_str())
            .or_insert(symbol);
    }
    let mut above = StaticsAbove {
        classes: &classes,
        nearest: FxHashMap::default(),
    };
    for Slot { class, name, ty } in slots {
        // (Upstream's own condition for a consumer to use it,
        // `imported_static_global_missing`.)
        if let Some(symbol) = classes.get(class).copied()
            && let Some((name, field, declaring)) = above.inherited(symbol, &name)
            && ty.lowered() == field.ty.lowered()
        {
            let field = FieldSig {
                inherited_from: Some(declaring.clone()),
                ..field.clone()
            };
            added
                .entry(&symbol.mangled_name)
                .or_default()
                .entry(name)
                .or_insert(Added::Field(field));
        }
    }
}

/// A class's own global for a static field that it inherits.
struct Slot<'d> {
    class: &'d str,
    name: Cow<'d, str>,
    ty: &'d Type,
}

/// The slots of the package `declaration`: its globals
/// `<class>#static#<field>` (`mangle::static_member`) with a flag beside
/// them that says whether they were written (upstream's
/// `inherited_static_own_flag`).
fn slots(declaration: &PackageDeclaration) -> impl Iterator<Item = Slot<'_>> {
    let globals = &declaration.runtime_globals;
    globals.iter().filter_map(|(global, ty)| {
        let (statics, _) = global.as_str().rsplit_once('#')?;
        let class = statics.strip_suffix("#static")?;
        globals
            .contains_key(&mangle::extend(global, "own"))
            .then(|| Slot {
                class,
                name: mangle::last_segment(global),
                ty,
            })
    })
}

/// A writable static field: its name, the field, and the class that
/// declares it.
type WritableField<'d> = (&'d str, &'d FieldSig, &'d MangledName);

/// The static of a name that a class has of its own.
enum Own<'d> {
    Writable(WritableField<'d>),
    /// A method, an accessor, or a `readonly` or `private` field.
    Other,
}

/// The nearest statics up the `extends` chains of the classes, each class
/// asked once for each name.
struct StaticsAbove<'c, 'd> {
    classes: &'c FxHashMap<&'d str, &'d TypeSymbol>,
    /// What each class asked, by its mangled name, reaches by a name, its
    /// own static included: a writable field, or no such.
    nearest: FxHashMap<(&'d str, String), Option<WritableField<'d>>>,
}

impl<'d> StaticsAbove<'_, 'd> {
    /// The static `name` that the class `symbol` inherits, where the nearest
    /// class above it that has one has a writable static field.
    fn inherited(&mut self, symbol: &'d TypeSymbol, name: &str) -> Option<WritableField<'d>> {
        if own_static(symbol, name).is_some() {
            return None;
        }
        let mut passed = Vec::new();
        let mut next = self.parent(symbol);
        let mut found = None;
        while let Some(class) = next {
            let key = (class.mangled_name.as_str(), name.to_string());
            if let Some(known) = self.nearest.get(&key) {
                found = *known;
                break;
            }
            // (Asked: a chain that comes back to it ends.)
            self.nearest.insert(key.clone(), None);
            passed.push(key);
            match own_static(class, name) {
                Some(Own::Writable(field)) => {
                    found = Some(field);
                    break;
                }
                Some(Own::Other) => break,
                None => next = self.parent(class),
            }
        }
        for key in passed {
            self.nearest.insert(key, found);
        }
        found
    }

    /// The class that `symbol` extends.
    fn parent(&self, symbol: &'d TypeSymbol) -> Option<&'d TypeSymbol> {
        let TypeKind::Class {
            extends: Some(extends),
            ..
        } = &symbol.kind
        else {
            return None;
        };
        self.classes.get(extends.parent.as_str()).copied()
    }
}

/// The static `name` that the entry `symbol` of a class has.
fn own_static<'d>(symbol: &'d TypeSymbol, name: &str) -> Option<Own<'d>> {
    let TypeKind::Class {
        statics,
        static_fields,
        static_accessors,
        ..
    } = &symbol.kind
    else {
        return None;
    };
    if let Some((name, field)) = static_fields.get_key_value(name) {
        let declaring = field
            .inherited_from
            .as_ref()
            .unwrap_or(&symbol.mangled_name);
        let is_writable = !field.readonly && field.visibility != Visibility::Private;
        return Some(if is_writable {
            Own::Writable((name, field, declaring))
        } else {
            Own::Other
        });
    }
    let is_own = statics.contains_key(name)
        || static_accessors
            .iter()
            .any(|half| half.accessor.name() == name);
    is_own.then_some(Own::Other)
}

/// `declaration` with the statics of `added` in the entries of its classes.
fn completed<'d>(
    declaration: &'d PackageDeclaration,
    added: &AddedStatics<'d>,
) -> Cow<'d, PackageDeclaration> {
    let lacks = |symbol: &TypeSymbol| added.contains_key(&symbol.mangled_name);
    let mut entries = declaration
        .types
        .values()
        .chain(declaration.runtime_types.values());
    if added.is_empty() || !entries.any(lacks) {
        return Cow::Borrowed(declaration);
    }
    let mut completed = declaration.clone();
    for symbol in completed
        .types
        .values_mut()
        .chain(completed.runtime_types.values_mut())
    {
        if let Some(statics) = added.get(&symbol.mangled_name) {
            add_statics(symbol, statics);
        }
    }
    Cow::Owned(completed)
}

/// Adds `added` to the entry `symbol` of a class.
fn add_statics(symbol: &mut TypeSymbol, added: &BTreeMap<&str, Added<'_>>) {
    let TypeKind::Class {
        statics,
        static_visibility,
        static_fields,
        ..
    } = &mut symbol.kind
    else {
        return;
    };
    for (name, one) in added {
        match one {
            Added::Method(method, visibility) => {
                let method = MethodSig {
                    inherited_from: None,
                    ..(*method).clone()
                };
                statics.entry((*name).to_string()).or_insert(method);
                static_visibility
                    .entry((*name).to_string())
                    .or_insert(*visibility);
            }
            Added::Field(field) => {
                static_fields
                    .entry((*name).to_string())
                    .or_insert_with(|| field.clone());
            }
        }
    }
}
