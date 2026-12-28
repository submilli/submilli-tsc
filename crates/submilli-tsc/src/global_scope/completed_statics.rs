//! The statics of dependencies' classes that their declarations say, but
//! not in the class's own entry (INT-182, INT-279, D-1318, D-1319, D-1368).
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
//!   marked with the class that declares it. Where that class is one the
//!   package does not export, no declaration has the field: its own global,
//!   with no flag, says that it declares it, and at what type, so the field
//!   is added there too. (A `readonly` field has no slot below its class,
//!   and a `private` one's have no flag: neither is told by a slot.)
//!
//! Upstream's codegen states a global as `unknown` where a value of the
//! field may be of another type than the written one. A slot so stated is
//! the field's all the same; a hidden class's field is not added, as nothing
//! says the written type.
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
    AccessorSig, DocComment, FieldSig, MangledName, MethodSig, ModulePath, PackageDeclaration,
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
type AddedStatics<'d> = FxHashMap<&'d MangledName, BTreeMap<Cow<'d, str>, Added<'d>>>;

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
                .entry(Cow::Borrowed(name))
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
                let field = writable_field(ret_ty, half.visibility, half.doc.clone());
                add(class, name, Added::Field(field));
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

/// The writable static field of the type `ty` that something other than a
/// field's own entry stands for: an own property's getter, or a global.
fn writable_field(ty: &Type, visibility: Visibility, doc: Option<DocComment>) -> FieldSig {
    FieldSig {
        ty: ty.clone(),
        visibility,
        readonly: false,
        optional: false,
        method: false,
        over_prototype: false,
        abstract_property: false,
        private_name: false,
        inherited_from: None,
        doc,
    }
}

/// Adds to `added` the inherited static fields that a class's package has a
/// slot of the class for, and each to the class that declares it where no
/// package exports that class.
fn add_slots<'d>(packages: &[&'d PackageDeclaration], added: &mut AddedStatics<'d>) {
    // (A class that is not exported has slots too, which no other package
    // imports.)
    let exported: FxHashSet<&str> = packages
        .iter()
        .flat_map(|declaration| declaration.types.values())
        .map(|symbol| symbol.mangled_name.as_str())
        .collect();
    let (slots, fields): (Vec<_>, Vec<_>) = packages
        .iter()
        .flat_map(|declaration| static_globals(declaration))
        .partition(|global| global.is_slot);
    let slots: Vec<StaticGlobal<'d>> = slots
        .into_iter()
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
    let mut hidden_fields = HiddenFields::default();
    for StaticGlobal {
        class, name, ty, ..
    } in fields
    {
        if !exported.contains(class) {
            hidden_fields.entry(class).or_default().insert(name, ty);
        }
    }
    let mut above = StaticsAbove {
        classes: &classes,
        hidden_fields: &hidden_fields,
        nearest: FxHashMap::default(),
    };
    for StaticGlobal {
        class, name, ty, ..
    } in slots
    {
        // (Upstream's own condition for a consumer to use it,
        // `imported_static_global_missing`.)
        if let Some(symbol) = classes.get(class).copied()
            && let Some(declared) = above.inherited(symbol, &name)
            && (*ty == Type::Unknown || ty.lowered() == declared.ty.lowered())
        {
            let field = match declared.entry {
                Some(entry) => entry.clone(),
                None => {
                    let field = writable_field(declared.ty, Visibility::Public, None);
                    add_field(added, declared.class, name.clone(), field.clone());
                    field
                }
            };
            let field = FieldSig {
                inherited_from: Some(declared.class.clone()),
                ..field
            };
            add_field(added, &symbol.mangled_name, name, field);
        }
    }
}

/// Adds the static field `field` of the name `name` to the class `class`,
/// where `added` has none for it.
fn add_field<'d>(
    added: &mut AddedStatics<'d>,
    class: &'d MangledName,
    name: Cow<'d, str>,
    field: FieldSig,
) {
    added
        .entry(class)
        .or_default()
        .entry(name)
        .or_insert(Added::Field(field));
}

/// The global of a package's module that holds a class's static field: one
/// that the class declares, or a slot of its own for one that it inherits.
pub(super) struct StaticGlobal<'d> {
    pub(super) class: &'d str,
    pub(super) name: Cow<'d, str>,
    pub(super) ty: &'d Type,
    pub(super) is_slot: bool,
}

/// The globals of the package `declaration` that hold static fields:
/// `<class>#static#<field>` (`mangle::static_member`), a slot where a flag
/// beside it says whether it was written (upstream's
/// `inherited_static_own_flag`).
pub(super) fn static_globals(
    declaration: &PackageDeclaration,
) -> impl Iterator<Item = StaticGlobal<'_>> {
    let globals = &declaration.runtime_globals;
    globals.iter().filter_map(|(global, ty)| {
        let (statics, _) = global.as_str().rsplit_once('#')?;
        let class = statics.strip_suffix("#static")?;
        Some(StaticGlobal {
            class,
            name: mangle::last_segment(global),
            ty,
            is_slot: globals.contains_key(&mangle::extend(global, "own")),
        })
    })
}

/// The types of the globals that hold the static fields of the classes no
/// package exports, by the class and the field.
type HiddenFields<'d> = FxHashMap<&'d str, FxHashMap<Cow<'d, str>, &'d Type>>;

/// A writable static field, at the class that declares it.
#[derive(Clone, Copy)]
struct DeclaredField<'d> {
    class: &'d MangledName,
    ty: &'d Type,
    /// The field in a class's entry; `None` of a class no package exports,
    /// whose entry has no static.
    entry: Option<&'d FieldSig>,
}

/// The static of a name that a class has of its own.
enum Own<'d> {
    Writable(DeclaredField<'d>),
    /// A writable field of a class no package exports, whose written type
    /// nothing says.
    Untold,
    /// A method, an accessor, or a `readonly` or `private` field.
    Other,
}

/// The nearest statics up the `extends` chains of the classes, each class
/// asked once for each name.
struct StaticsAbove<'c, 'd> {
    classes: &'c FxHashMap<&'d str, &'d TypeSymbol>,
    hidden_fields: &'c HiddenFields<'d>,
    /// What each class asked, by its mangled name, reaches by a name, its
    /// own static included: a writable field, or no such.
    nearest: FxHashMap<(&'d str, String), Option<DeclaredField<'d>>>,
}

impl<'d> StaticsAbove<'_, 'd> {
    /// The static `name` that the class `symbol` inherits, where the nearest
    /// class above it that has one has a writable static field. A field whose
    /// type nothing says is passed over for one above it alone that a class's
    /// entry holds at the type `unknown` (I-1946).
    fn inherited(&mut self, symbol: &'d TypeSymbol, name: &str) -> Option<DeclaredField<'d>> {
        if self.own_static(symbol, name).is_some() {
            return None;
        }
        let mut passed = Vec::new();
        // How many of `passed` are at or below a field whose type nothing says.
        let mut untold = 0;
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
            match self.own_static(class, name) {
                Some(Own::Writable(field)) => {
                    found = Some(field);
                    break;
                }
                Some(Own::Other) => break,
                Some(Own::Untold) => {
                    untold = passed.len();
                    next = self.parent(class);
                }
                None => next = self.parent(class),
            }
        }
        let past_untold =
            found.filter(|field| field.entry.is_some() && *field.ty.lowered() == Type::Unknown);
        for (index, key) in passed.into_iter().enumerate() {
            let reached = if index < untold { past_untold } else { found };
            self.nearest.insert(key, reached);
        }
        if untold > 0 { past_untold } else { found }
    }

    /// The static `name` that the class `symbol` has of its own: in its
    /// entry or, of a class no package exports, a field's global.
    fn own_static(&self, symbol: &'d TypeSymbol, name: &str) -> Option<Own<'d>> {
        own_static_of_entry(symbol, name).or_else(|| {
            let fields = self.hidden_fields.get(symbol.mangled_name.as_str())?;
            let ty = *fields.get(name)?;
            Some(match ty {
                Type::Unknown | Type::Error => Own::Untold,
                _ => Own::Writable(DeclaredField {
                    class: &symbol.mangled_name,
                    ty,
                    entry: None,
                }),
            })
        })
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
fn own_static_of_entry<'d>(symbol: &'d TypeSymbol, name: &str) -> Option<Own<'d>> {
    let TypeKind::Class {
        statics,
        static_fields,
        static_accessors,
        ..
    } = &symbol.kind
    else {
        return None;
    };
    if let Some(field) = static_fields.get(name) {
        let class = field
            .inherited_from
            .as_ref()
            .unwrap_or(&symbol.mangled_name);
        let is_writable = !field.readonly && field.visibility != Visibility::Private;
        return Some(if is_writable {
            Own::Writable(DeclaredField {
                class,
                ty: &field.ty,
                entry: Some(field),
            })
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
fn add_statics(symbol: &mut TypeSymbol, added: &BTreeMap<Cow<'_, str>, Added<'_>>) {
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
                statics.entry(name.to_string()).or_insert(method);
                static_visibility
                    .entry(name.to_string())
                    .or_insert(*visibility);
            }
            Added::Field(field) => {
                static_fields
                    .entry(name.to_string())
                    .or_insert_with(|| field.clone());
            }
        }
    }
}
