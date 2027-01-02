//! The check of a caller's declarations before the global scope is built
//! from them (INT-133, D-752): a `PackageDeclaration` is the caller's
//! input, and the contract assumes what a front end's declarations hold,
//! which a hand-written one need not. The check rejects, with an internal
//! failure that names the declarations (as upstream's front end fails a
//! request of no prelude), a scope where:
//!
//! - one mangled name is given to two declarations of one space (values,
//!   types) that are not one declaration: the renderer, the lowering and
//!   the back end each find a declaration by its mangled name, and would
//!   find different ones (I-081). A declaration re-exported under
//!   another name, mirrored from a namespace into `types`, or copied into
//!   `runtime_types` (a class without its statics) is one declaration;
//! - a declaration takes a name of the package being compiled (I-081),
//!   which its own declarations hold: a symbol's mangled name, a key of
//!   its runtime tables, a namespace's prefix, or a name it holds (a type
//!   it names, a class's parent or interface, a parameter's default);
//! - a declaration names another as a kind it is not (an alias as an
//!   interface, I-120; a class's parent that is no class; a default's
//!   constant that is no constant, or enum of the other kind), which the
//!   renderer would write by its name and the lowering refuse or miss;
//! - a class's static accessor half is a function that is none of the
//!   class's statics (`<class>#static#…`, CD-038), which the renderer
//!   writes and the lowering has no half of (D-751).
//!
//! A reference to a name no package declares, or of the wrong number of
//! type arguments, is no malformation here: the renderer writes it as an
//! unsupplied type (I-048), and a class whose parent no package declares
//! is upstream's internal failure where its metadata is recorded (I-048).
//! Nor is a refinement (`Type::Refined`, I-111):
//! a package this compiler writes holds them (`T & {...}`), and upstream's
//! back end loads every form (D-752).
//!
//! The global of a static field of a class that no package exports is read
//! as an entry's type is: the scope gives the class the field (D-1368).
//!
//! A value may not take the name of a class's static member or of a
//! closure cache either, which the back end keeps beside the values.
//!
//! It reads what the global scope reads: the packages by name, the
//! type-only transitive ones and a test's modules. Every walk is
//! iterative or bounded by the type limits the declarations passed
//! (`check_declaration_types`), and linear in their size.

use std::collections::{BTreeMap, btree_map};
use std::fmt::Debug;
use std::rc::Rc;

use submilli_front_end::compiler_error::{CompilerFailure, CompilerStage};
use submilli_front_end::package_declaration::method_types;
use submilli_front_end::{
    AccessorSig, ClassExtends, DefaultValue, EnumVariantValue, FieldNarrowingTest,
    GenericParameters, InterfaceNarrowingTest, MethodSig, ModulePath, NamespaceSymbol,
    PackageDeclaration, Param, Type, TypeKind, TypeSymbol, ValueKind, ValueSymbol, mangle,
    stored_index_signatures,
};

use super::completed_statics::static_globals;
use super::scope_packages;
use crate::lowering::Binders;

/// Rejects the declarations a global scope of `packages`, `transitive` and
/// a test's `test_modules` would be built from (the arguments of
/// `GlobalScope::with_test_modules`) if they are malformed, for a compile of the
/// package `compiled`. The declarations must have passed
/// `check_declaration_types`.
///
/// # Errors
///
/// An internal failure naming the first malformed declaration, in the
/// order of the scope's packages.
pub(crate) fn check_well_formed(
    compiled: &str,
    packages: &[&PackageDeclaration],
    transitive: &[&PackageDeclaration],
    test_modules: &[(&ModulePath, &PackageDeclaration)],
) -> Result<(), CompilerFailure> {
    let compiled = &Compiled::new(compiled);
    let (by_name, type_only) = scope_packages(packages, transitive);
    let mut owners: Vec<(Owner<'_>, &PackageDeclaration)> = by_name
        .values()
        .chain(type_only.values())
        .map(|declaration| (Owner::Package, *declaration))
        .collect();
    owners.extend(
        test_modules
            .iter()
            .map(|(path, declaration)| (Owner::TestModule(path), *declaration)),
    );
    let mut entries = Vec::new();
    for (owner, declaration) in &owners {
        collect_entries(*owner, declaration, &mut entries);
        check_runtime_keys(compiled, *owner, declaration)?;
    }
    let taken = derived_names(&owners, &entries);
    // The first entry of each mangled name, per space.
    let mut values: Firsts<'_, &ValueSymbol> = BTreeMap::new();
    let mut types = Types::default();
    for entry in &entries {
        let mangled = entry.mangled();
        if takes_name_of(mangled, compiled) {
            return Err(malformed(format!(
                "{} is declared under `{mangled}`, a name of the package being compiled (`{compiled}`)",
                entry.describe()
            )));
        }
        match entry.declared {
            Declared::Value(symbol) => {
                if let Some(derived) = taken.get(mangled) {
                    return Err(malformed(format!(
                        "{} is declared under `{mangled}`, the name of {derived}",
                        entry.describe()
                    )));
                }
                check_one_declaration(&mut values, entry, symbol, |first, second| {
                    is_same_value(&first.kind, &second.kind)
                })?;
            }
            Declared::Type { symbol, runtime } => {
                // A runtime copy is compared without its statics with the
                // first full declaration, and a full one with the first
                // copy; each with the first of its own table in whole (a
                // copy's statics are none).
                let (own, other) = if runtime {
                    (&mut types.runtime, &types.full)
                } else {
                    (&mut types.full, &types.runtime)
                };
                if let Some((first, first_symbol)) = other.get(mangled) {
                    if !is_same_instance(&first_symbol.kind, &symbol.kind) {
                        return Err(two_declarations(first, entry, mangled));
                    }
                }
                check_one_declaration(own, entry, symbol, |first, second| {
                    same(&first.kind, &second.kind)
                })?;
            }
        }
    }
    let scope = Scope {
        compiled,
        values: &values,
        types: &types,
    };
    for entry in &entries {
        let mut failure = None;
        entry.for_each_type(&mut |root| {
            if failure.is_none() {
                failure = check_references(root, &|| entry.describe(), &scope).err();
            }
        });
        if let Some(failure) = failure {
            return Err(failure);
        }
        let (roots, bound) = entry.types_outside_type_parameters();
        for root in roots {
            check_type_parameters(root, bound, &|| entry.describe())?;
        }
        check_names(entry, &scope)?;
    }
    for (_, declaration) in &owners {
        check_hidden_static_fields(declaration, &scope)?;
    }
    Ok(())
}

/// Rejects a type of a global that holds a static field of a class no
/// package exports as [`check_references`] does an entry's: the scope gives
/// the class the field at that type (`completed_statics`, D-1368).
fn check_hidden_static_fields(
    declaration: &PackageDeclaration,
    scope: &Scope<'_, '_>,
) -> Result<(), CompilerFailure> {
    for global in static_globals(declaration) {
        let is_hidden = !global.is_slot
            && !scope.types.full.contains_key(global.class)
            && scope.types.runtime.contains_key(global.class);
        if is_hidden {
            let describe = || {
                format!(
                    "the global of the static field `{}` of `{}` of `{}`",
                    global.name, global.class, declaration.package_name
                )
            };
            check_references(global.ty, &describe, scope)?;
            let own = match scope.types.get(global.class) {
                Some((
                    _,
                    TypeSymbol {
                        kind: TypeKind::Class { generics, .. },
                        ..
                    },
                )) => generics.names.as_slice(),
                _ => &[],
            };
            check_type_parameters(global.ty, own, &describe)?;
        }
    }
    Ok(())
}

/// The first full declaration and the first runtime copy of each mangled
/// name of a type.
#[derive(Default)]
struct Types<'e> {
    full: Firsts<'e, &'e TypeSymbol>,
    runtime: Firsts<'e, &'e TypeSymbol>,
}

impl<'e> Types<'e> {
    /// The declaration of the type `mangled`: its first full one, else its
    /// first copy (of one kind, as they were compared).
    fn get(&self, mangled: &str) -> Option<&(&'e Entry<'e>, &'e TypeSymbol)> {
        self.full.get(mangled).or_else(|| self.runtime.get(mangled))
    }
}

/// What the names a declaration holds are checked against.
struct Scope<'s, 'e> {
    compiled: &'s Compiled<'s>,
    values: &'s Firsts<'e, &'e ValueSymbol>,
    types: &'s Types<'e>,
}

/// The first entry of each mangled name of a space, with its symbol.
type Firsts<'e, S> = BTreeMap<&'e str, (&'e Entry<'e>, S)>;

/// Records `entry`, of `symbol`, as the first of its mangled name, or
/// rejects it where the first is not the same declaration (`same`, which
/// reads the kinds: whatever its key, name, span and `type_only`, a
/// declaration re-exported under another key, mirrored or copied is one).
fn check_one_declaration<'e, S: Copy>(
    firsts: &mut Firsts<'e, S>,
    entry: &'e Entry<'e>,
    symbol: S,
    same: impl Fn(&S, &S) -> bool,
) -> Result<(), CompilerFailure> {
    let mangled = entry.mangled();
    match firsts.entry(mangled) {
        btree_map::Entry::Vacant(vacant) => {
            vacant.insert((entry, symbol));
            Ok(())
        }
        btree_map::Entry::Occupied(occupied) => {
            let (first, first_symbol) = occupied.get();
            if same(first_symbol, &symbol) {
                return Ok(());
            }
            Err(two_declarations(first, entry, mangled))
        }
    }
}

/// The names a value may not take, each with what it names: a class's
/// static members (`<class>#static#<name>`: its static methods and fields,
/// and its static accessors' halves), which the back end keeps beside the
/// package's values, and the global of each function whose closure is
/// cached (`<function>#<closure>`, of the functions `closure_caches` lists). A class
/// declared under several keys gives its names once.
fn derived_names<'e>(
    owners: &[(Owner<'_>, &'e PackageDeclaration)],
    entries: &'e [Entry<'e>],
) -> BTreeMap<String, String> {
    let mut taken = BTreeMap::new();
    for entry in entries {
        let Declared::Type {
            symbol,
            runtime: false,
        } = entry.declared
        else {
            continue;
        };
        let TypeKind::Class {
            statics,
            static_fields,
            static_accessors,
            ..
        } = &symbol.kind
        else {
            continue;
        };
        let class = &symbol.mangled_name;
        for name in statics.keys().chain(static_fields.keys()) {
            taken
                .entry(mangle::static_member(class, name).as_str().to_string())
                .or_insert_with(|| format!("the static `{name}` of {}", entry.describe()));
        }
        for half in static_accessors {
            taken
                .entry(half.function.as_str().to_string())
                .or_insert_with(|| {
                    format!(
                        "a half of the static accessor `{}` of {}",
                        half.accessor.name(),
                        entry.describe()
                    )
                });
        }
    }
    for (_, declaration) in owners {
        for function in &declaration.closure_caches {
            taken
                .entry(mangle::closure_cache(function).as_str().to_string())
                .or_insert_with(|| {
                    format!(
                        "the closure cache of `{}`, which `{}` lists",
                        function.as_str(),
                        declaration.package_name.as_str()
                    )
                });
        }
    }
    taken
}

/// The failure of two declarations of one mangled name.
fn two_declarations(first: &Entry<'_>, second: &Entry<'_>, mangled: &str) -> CompilerFailure {
    malformed(format!(
        "{} and {} are two declarations of one mangled name, `{mangled}`",
        first.describe(),
        second.describe()
    ))
}

/// Whose declaration holds an entry: a package's, or the module of a test's
/// owner (named after the owning package).
#[derive(Clone, Copy)]
enum Owner<'d> {
    Package,
    TestModule(&'d ModulePath),
}

/// A declaration of one of the scope's packages.
struct Entry<'d> {
    owner: Owner<'d>,
    package: &'d str,
    /// The namespaces around it, shared by every entry of its namespace
    /// (a path is read only to name a malformed entry).
    namespaces: Rc<[&'d str]>,
    /// Its key.
    key: &'d str,
    declared: Declared<'d>,
}

#[derive(Clone, Copy)]
enum Declared<'d> {
    Value(&'d ValueSymbol),
    /// A type of `types` or a namespace's, or, `runtime`, of
    /// `runtime_types`.
    Type {
        symbol: &'d TypeSymbol,
        runtime: bool,
    },
}

impl<'d> Entry<'d> {
    fn mangled(&self) -> &'d str {
        match self.declared {
            Declared::Value(symbol) => symbol.mangled_name.as_str(),
            Declared::Type { symbol, .. } => symbol.mangled_name.as_str(),
        }
    }

    /// The entry as a failure names it: "the value `Temporal.Now.instant`
    /// of `submilli:prelude`".
    fn describe(&self) -> String {
        let what = match self.declared {
            Declared::Value(_) => "value",
            Declared::Type { runtime: false, .. } => "type",
            Declared::Type { runtime: true, .. } => "runtime type",
        };
        let path = self
            .namespaces
            .iter()
            .chain([&self.key])
            .copied()
            .collect::<Vec<_>>()
            .join(".");
        match self.owner {
            Owner::Package => format!("the {what} `{path}` of `{}`", self.package),
            Owner::TestModule(module) => format!(
                "the {what} `{path}` of `{}`'s module `{}`",
                self.package,
                module.as_str()
            ),
        }
    }

    /// The types of the declaration that stand in no scope of a type parameter,
    /// a variable's and a class's static fields', and the names that they may
    /// have all the same: a class's own, which its static field does not see
    /// (`unknown`, as TypeScript gives).
    fn types_outside_type_parameters(&self) -> (Vec<&'d Type>, &'d [String]) {
        match self.declared {
            Declared::Value(ValueSymbol {
                kind: ValueKind::Let { ty, .. } | ValueKind::Const { ty, .. },
                ..
            }) => (vec![ty], &[]),
            Declared::Type {
                symbol:
                    TypeSymbol {
                        kind:
                            TypeKind::Class {
                                generics,
                                static_fields,
                                ..
                            },
                        ..
                    },
                ..
            } => (
                static_fields.values().map(|field| &field.ty).collect(),
                &generics.names,
            ),
            _ => (Vec::new(), &[]),
        }
    }

    /// Calls `visit` on every type the entry's declaration holds.
    fn for_each_type(&self, visit: &mut dyn FnMut(&Type)) {
        match self.declared {
            Declared::Value(symbol) => value_types(&symbol.kind, visit),
            Declared::Type { symbol, .. } => type_kind_types(&symbol.kind, visit),
        }
    }
}

/// Appends the entries of `declaration`: its values and types, its runtime
/// types, and its namespaces' values and types, walked with a stack of
/// their own (a namespace nests as deep as the namespace limits allow).
/// Each namespace's path is built once, as deep as it nests, and shared by
/// its entries.
fn collect_entries<'d>(
    owner: Owner<'d>,
    declaration: &'d PackageDeclaration,
    entries: &mut Vec<Entry<'d>>,
) {
    let package = declaration.package_name.as_str();
    let entry = |namespaces: &Rc<[&'d str]>, key: &'d str, declared| Entry {
        owner,
        package,
        namespaces: Rc::clone(namespaces),
        key,
        declared,
    };
    let top: Rc<[&'d str]> = Rc::from([]);
    for (key, symbol) in &declaration.values {
        entries.push(entry(&top, key, Declared::Value(symbol)));
    }
    for (key, symbol) in &declaration.types {
        entries.push(entry(
            &top,
            key,
            Declared::Type {
                symbol,
                runtime: false,
            },
        ));
    }
    for symbol in declaration.runtime_types.values() {
        entries.push(entry(
            &top,
            &symbol.name,
            Declared::Type {
                symbol,
                runtime: true,
            },
        ));
    }
    // Each namespace with the path of the namespaces around it and its key.
    let mut pending: Vec<(Rc<[&'d str]>, &'d str, &'d NamespaceSymbol)> = declaration
        .namespaces
        .iter()
        .map(|(key, namespace)| (Rc::clone(&top), key.as_str(), namespace))
        .collect();
    while let Some((around, name, namespace)) = pending.pop() {
        let path: Rc<[&'d str]> = around.iter().copied().chain([name]).collect();
        for (key, symbol) in &namespace.values {
            entries.push(entry(&path, key, Declared::Value(symbol)));
        }
        for (key, symbol) in &namespace.types {
            entries.push(entry(
                &path,
                key,
                Declared::Type {
                    symbol,
                    runtime: false,
                },
            ));
        }
        pending.extend(
            namespace
                .namespaces
                .iter()
                .map(|(key, inner)| (Rc::clone(&path), key.as_str(), inner)),
        );
    }
}

/// Rejects a key of `declaration`'s runtime tables, or a namespace's
/// prefix, that is a name of the package `compiled`.
fn check_runtime_keys(
    compiled: &Compiled<'_>,
    owner: Owner<'_>,
    declaration: &PackageDeclaration,
) -> Result<(), CompilerFailure> {
    let package = declaration.package_name.as_str();
    let PackageDeclaration {
        runtime_functions,
        runtime_globals,
        runtime_generics,
        closure_caches,
        namespaces,
        ..
    } = declaration;
    let tables = [
        (
            "runtime_functions",
            runtime_functions.keys().collect::<Vec<_>>(),
        ),
        ("runtime_globals", runtime_globals.keys().collect()),
        ("runtime_generics", runtime_generics.iter().collect()),
        ("closure_caches", closure_caches.iter().collect()),
    ];
    let named = |what: String| match owner {
        Owner::Package => format!("`{package}` {what}"),
        Owner::TestModule(module) => format!("`{package}`'s module `{}` {what}", module.as_str()),
    };
    for (table, keys) in tables {
        if let Some(key) = keys
            .into_iter()
            .find(|key| takes_name_of(key.as_str(), compiled))
        {
            return Err(malformed(format!(
                "{}, a name of the package being compiled (`{compiled}`)",
                named(format!("lists `{key}` in its `{table}`"))
            )));
        }
    }
    let mut pending: Vec<&NamespaceSymbol> = namespaces.values().collect();
    while let Some(namespace) = pending.pop() {
        let prefix = namespace.mangled_prefix.as_str();
        if takes_name_of(prefix, compiled) {
            return Err(malformed(format!(
                "{}, a name of the package being compiled (`{compiled}`)",
                named(format!(
                    "declares the namespace `{}` under `{prefix}`",
                    namespace.name
                ))
            )));
        }
        pending.extend(namespace.namespaces.values());
    }
    Ok(())
}

/// Rejects a type within `root`, a type that what `describe` names holds,
/// that names the
/// package `compiled`'s declaration, or a declaration of the scope as a
/// kind it is not. Iterative: a declaration's type is as deep as the type
/// limits allow.
fn check_references(
    root: &Type,
    describe: &dyn Fn() -> String,
    scope: &Scope<'_, '_>,
) -> Result<(), CompilerFailure> {
    let mut pending = vec![root];
    while let Some(ty) = pending.pop() {
        if let Some((mangled, named)) = reference(ty) {
            check_type_name(describe, mangled.as_str(), &[named], scope)?;
        }
        submilli_front_end::type_size::for_each_child(ty, |child| pending.push(child));
    }
    Ok(())
}

/// Rejects a type within `root`, a type that what `describe` names holds and
/// that stands in no scope of a type parameter, that names one that none of
/// the types around it binds and that is none of `bound`. Iterative, as
/// [`check_references`].
fn check_type_parameters(
    root: &Type,
    bound: &[String],
    describe: &dyn Fn() -> String,
) -> Result<(), CompilerFailure> {
    let mut binders = Binders::default();
    let mut pending = vec![(root, 0)];
    while let Some((ty, scope)) = pending.pop() {
        if let Type::TypeVar(name) = ty
            && !binders.binds(scope, name)
            && !bound.contains(name)
        {
            return Err(malformed(format!(
                "{} names the type parameter `{name}`, which nothing around it declares",
                describe()
            )));
        }
        binders.push_children(ty, scope, &mut pending);
    }
    Ok(())
}

/// Rejects `mangled`, a type that what `describe` names holds as one of `named` (any kind
/// where empty), if it is a name of the package being compiled or the
/// scope declares it as another kind. A name the scope does not declare is
/// no malformation (I-048).
fn check_type_name(
    describe: &dyn Fn() -> String,
    mangled: &str,
    named: &[Kind],
    scope: &Scope<'_, '_>,
) -> Result<(), CompilerFailure> {
    let compiled = scope.compiled;
    if takes_name_of(mangled, compiled) {
        return Err(malformed(format!(
            "{} names `{mangled}`, a type of the package being compiled (`{compiled}`)",
            describe()
        )));
    }
    if let (Some((declaration, symbol)), Some(first)) = (scope.types.get(mangled), named.first()) {
        let declared = Kind::of(&symbol.kind);
        if !named.contains(&declared) {
            return Err(malformed(format!(
                "{} names `{mangled}` as {}, but {} is {}",
                describe(),
                first.article(),
                declaration.describe(),
                declared.article()
            )));
        }
    }
    Ok(())
}

/// Rejects a name `entry` holds outside its types: a class's parent (a
/// class) and the interfaces it implements (a type TypeScript lets a class
/// implement, an interface or a class: only the compiled package's names
/// are rejected), a parameter's default constant (a constant) or enum
/// member (an enum of its value's kind), and a static accessor half's
/// function (one of the class's statics).
fn check_names(entry: &Entry<'_>, scope: &Scope<'_, '_>) -> Result<(), CompilerFailure> {
    let mut failure = Ok(());
    let mut check_param = |param: &Param| {
        if failure.is_ok() {
            failure = check_default(entry, param, scope);
        }
    };
    match entry.declared {
        Declared::Value(symbol) => value_params(&symbol.kind, &mut check_param),
        Declared::Type { symbol, .. } => type_kind_params(&symbol.kind, &mut check_param),
    }
    failure?;
    let Declared::Type { symbol, .. } = entry.declared else {
        return Ok(());
    };
    let TypeKind::Class {
        extends,
        implements,
        static_accessors,
        ..
    } = &symbol.kind
    else {
        return Ok(());
    };
    if let Some(ClassExtends { parent, args: _ }) = extends {
        check_type_name(&|| entry.describe(), parent.as_str(), &[Kind::Class], scope)?;
    }
    for interface in implements {
        check_type_name(&|| entry.describe(), interface.as_str(), &[], scope)?;
    }
    let statics = mangle::static_member(&symbol.mangled_name, "");
    if let Some(half) = static_accessors.iter().find(|half| {
        !half.accessor.private_name() && !half.function.as_str().starts_with(statics.as_str())
    }) {
        return Err(malformed(format!(
            "{} declares a half of its static accessor `{}` as the function `{}`, which is none of its statics (`{}…`)",
            entry.describe(),
            half.accessor.name(),
            half.function.as_str(),
            statics.as_str()
        )));
    }
    Ok(())
}

/// Rejects the default of `param` that names a value or a type of the
/// package being compiled, or a declaration of the scope of another kind.
fn check_default(
    entry: &Entry<'_>,
    param: &Param,
    scope: &Scope<'_, '_>,
) -> Result<(), CompilerFailure> {
    match &param.default {
        Some(DefaultValue::GlobalConst(mangled)) => {
            let mangled = mangled.as_str();
            let compiled = scope.compiled;
            if takes_name_of(mangled, compiled) {
                return Err(malformed(format!(
                    "{} names `{mangled}`, a value of the package being compiled (`{compiled}`)",
                    entry.describe()
                )));
            }
            if let Some((declaration, symbol)) = scope.values.get(mangled)
                && !matches!(symbol.kind, ValueKind::Const { .. })
            {
                return Err(malformed(format!(
                    "{} names `{mangled}` as a constant, but {} is not one",
                    entry.describe(),
                    declaration.describe()
                )));
            }
            Ok(())
        }
        Some(DefaultValue::EnumVariant {
            enum_mangled,
            value,
            ..
        }) => {
            let kind = match value {
                EnumVariantValue::Number(_) => Kind::NumberEnum,
                EnumVariantValue::String(_) => Kind::StringEnum,
            };
            check_type_name(&|| entry.describe(), enum_mangled.as_str(), &[kind], scope)
        }
        Some(_) | None => Ok(()),
    }
}

/// The kind of a named type declaration, as a reference names it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Interface,
    Class,
    Alias,
    NumberEnum,
    StringEnum,
}

impl Kind {
    fn of(kind: &TypeKind) -> Self {
        match kind {
            TypeKind::Interface { .. } => Self::Interface,
            TypeKind::Class { .. } => Self::Class,
            TypeKind::Alias { .. } => Self::Alias,
            TypeKind::NumberEnum { .. } => Self::NumberEnum,
            TypeKind::StringEnum { .. } => Self::StringEnum,
        }
    }

    fn article(self) -> &'static str {
        match self {
            Self::Interface => "an interface",
            Self::Class => "a class",
            Self::Alias => "an alias",
            Self::NumberEnum => "a numeric enum",
            Self::StringEnum => "a string enum",
        }
    }
}

/// The declaration `ty` names by its mangled name, and as what.
fn reference(ty: &Type) -> Option<(&mangle::MangledName, Kind)> {
    match ty {
        Type::InterfaceRef { mangled, .. } => Some((mangled, Kind::Interface)),
        Type::ClassRef { mangled, .. } => Some((mangled, Kind::Class)),
        Type::AliasRef { mangled, .. } | Type::Alias { mangled, .. } => {
            Some((mangled, Kind::Alias))
        }
        Type::NumberEnum { mangled, .. } => Some((mangled, Kind::NumberEnum)),
        Type::StringEnum { mangled, .. } => Some((mangled, Kind::StringEnum)),
        _ => None,
    }
}

/// The package being compiled: its name, and what every public name of it
/// begins with ([`mangle::package_symbol`]), made once for the many names
/// compared.
struct Compiled<'s> {
    name: &'s str,
    prefix: mangle::MangledName,
}

impl<'s> Compiled<'s> {
    fn new(name: &'s str) -> Self {
        Self {
            name,
            prefix: mangle::package_symbol(name, ""),
        }
    }
}

impl std::fmt::Display for Compiled<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name)
    }
}

/// Whether `mangled` is a name of the package `package`: a public one
/// (`<package>#…`) or a module's (`mod:<package>#…`), as `mangle` writes
/// them (the package's name escaped, as each segment of a name is).
fn takes_name_of(mangled: &str, package: &Compiled<'_>) -> bool {
    let unprefixed = mangled.strip_prefix("mod:").unwrap_or(mangled);
    unprefixed.starts_with(package.prefix.as_str())
}

/// Whether two type declarations declare one instance: of two classes,
/// every part but the statics, which a runtime type leaves out (as
/// upstream's `runtime_types` holds a class); of any other kind, the
/// whole.
fn is_same_instance(first: &TypeKind, second: &TypeKind) -> bool {
    let (
        TypeKind::Class {
            abstract_class,
            generics,
            fields,
            narrowing_checks,
            methods,
            method_visibility,
            accessors,
            constructor,
            constructor_visibility,
            statics: _,
            static_visibility: _,
            static_fields: _,
            static_accessors: _,
            extends,
            implements,
            doc,
        },
        TypeKind::Class {
            abstract_class: other_abstract_class,
            generics: other_generics,
            fields: other_fields,
            narrowing_checks: other_narrowing_checks,
            methods: other_methods,
            method_visibility: other_method_visibility,
            accessors: other_accessors,
            constructor: other_constructor,
            constructor_visibility: other_constructor_visibility,
            statics: _,
            static_visibility: _,
            static_fields: _,
            static_accessors: _,
            extends: other_extends,
            implements: other_implements,
            doc: other_doc,
        },
    ) = (first, second)
    else {
        return same(first, second);
    };
    abstract_class == other_abstract_class
        && same(generics, other_generics)
        && same(fields, other_fields)
        && same(narrowing_checks, other_narrowing_checks)
        && same(methods, other_methods)
        && same(method_visibility, other_method_visibility)
        && same(accessors, other_accessors)
        && same(constructor, other_constructor)
        && same(constructor_visibility, other_constructor_visibility)
        && same(extends, other_extends)
        && same(implements, other_implements)
        && same(doc, other_doc)
}

/// Whether `first` and `second`, of one mangled name, are the same value:
/// every part but its documentation and the display names of the types it
/// names, which are of the export and not of the value. Upstream's
/// `@functions` package gives each function's `run` a text of its own
/// (`synthesize_function_doc`) and the names it exports the types by
/// (`with_public_type_names`), another package's function exported as `run`
/// too (D-1792).
fn is_same_value(first: &ValueKind, second: &ValueKind) -> bool {
    same(first, second)
        || matches!(
            (value_itself(first), value_itself(second)),
            (Some(first), Some(second)) if first == second
        )
}

/// The serialized `kind` without what is of its export: its `doc`, and the
/// display `name` beside each `mangled`; `None` where it has no such form.
/// The walk is iterative, over a form as large as the declaration.
fn value_itself(kind: &ValueKind) -> Option<serde_json::Value> {
    let mut form = serde_json::to_value(kind).ok()?;
    if let Some(variants) = form.as_object_mut() {
        for fields in variants.values_mut() {
            if let Some(fields) = fields.as_object_mut() {
                fields.remove("doc");
            }
        }
    }
    let mut pending = vec![&mut form];
    while let Some(node) = pending.pop() {
        match node {
            serde_json::Value::Object(fields) => {
                // (A reference's is a text; an object type's own property
                // `mangled` is a field.)
                if fields
                    .get("mangled")
                    .is_some_and(serde_json::Value::is_string)
                {
                    fields.remove("name");
                }
                pending.extend(fields.values_mut());
            }
            serde_json::Value::Array(items) => pending.extend(items),
            _ => {}
        }
    }
    Some(form)
}

/// Whether two parts of declarations are the same. The derived equality
/// is not reflexive for a float that is not a number (the prelude's
/// `Number(value?)` declares its omitted default as `undefined: NaN`), so
/// parts it finds unequal are compared by their derived `Debug` forms,
/// which write each float exactly (the shortest digits that read back as
/// it) and every NaN alike; they also tell apart what the derived
/// equality ignores (a reference's `package` stamp, a predicate's fields
/// outside its key), so twins that differ only there and hold a NaN are
/// two declarations, which no writer gives (D-752). Both walks recurse as
/// deep as the declaration's types, which the preflight's type limits
/// bound.
fn same<T: PartialEq + Debug>(first: &T, second: &T) -> bool {
    first == second || format!("{first:?}") == format!("{second:?}")
}

/// Calls `visit` on every type a value's declaration holds: its
/// signatures' type parameters, parameters, results and predicates, or
/// its type.
pub(crate) fn value_types(kind: &ValueKind, visit: &mut dyn FnMut(&Type)) {
    match kind {
        ValueKind::Function {
            overloads,
            generics,
            params,
            ret,
            type_predicate,
            doc: _,
        } => {
            for overload in overloads {
                generic_types(&overload.generics, visit);
                overload.params.iter().for_each(|param| visit(&param.ty));
                visit(&overload.ret);
                if let Some(predicate) = &overload.predicate {
                    visit(&predicate.asserted_type);
                }
            }
            generic_types(generics, visit);
            params.iter().for_each(|param| visit(&param.ty));
            visit(ret);
            if let Some(predicate) = type_predicate {
                visit(&predicate.asserted_type);
            }
        }
        ValueKind::Let { ty, doc: _ } | ValueKind::Const { ty, doc: _ } => visit(ty),
    }
}

/// Calls `visit` on every type a type declaration holds that the global
/// scope renders or the lowering reads; a class's `narrowing_checks`,
/// the back end's own side table, are neither.
pub(crate) fn type_kind_types(kind: &TypeKind, visit: &mut dyn FnMut(&Type)) {
    match kind {
        TypeKind::Interface {
            extends,
            generics,
            methods,
            call,
            construct,
            properties,
            index,
            more_indexes,
            dispatch: _,
            doc: _,
        } => {
            generic_types(generics, visit);
            extends.iter().for_each(&mut *visit);
            methods
                .values()
                .chain(call)
                .chain(construct)
                .for_each(|method| method_types(method, visit));
            properties.values().for_each(|property| visit(&property.ty));
            for index in index.iter().chain(more_indexes) {
                visit(&index.key);
                visit(&index.value);
            }
        }
        TypeKind::NumberEnum { .. } | TypeKind::StringEnum { .. } => {}
        TypeKind::Alias {
            generics,
            ty,
            doc: _,
        } => {
            generic_types(generics, visit);
            visit(ty);
        }
        TypeKind::Class {
            abstract_class: _,
            generics,
            fields,
            narrowing_checks: _,
            methods,
            method_visibility: _,
            accessors,
            constructor,
            constructor_visibility: _,
            statics,
            static_visibility: _,
            static_fields,
            static_accessors,
            extends,
            implements: _,
            doc: _,
        } => {
            generic_types(generics, visit);
            fields
                .values()
                .chain(static_fields.values())
                .for_each(|field| visit(&field.ty));
            methods
                .values()
                .chain(statics.values())
                .for_each(|method| method_types(method, visit));
            for accessor in accessors
                .iter()
                .chain(static_accessors.iter().map(|entry| &entry.accessor))
            {
                match accessor {
                    AccessorSig::Getter { ret_ty, .. } => visit(ret_ty),
                    AccessorSig::Setter { param, .. } => visit(&param.ty),
                }
            }
            constructor.iter().for_each(|param| visit(&param.ty));
            // (The parent and the interfaces are names: `check_names`.)
            if let Some(ClassExtends { parent: _, args }) = extends {
                args.iter().for_each(&mut *visit);
            }
        }
    }
}

/// Calls `visit` on every parameter of a value's signatures.
fn value_params(kind: &ValueKind, visit: &mut dyn FnMut(&Param)) {
    if let ValueKind::Function {
        overloads, params, ..
    } = kind
    {
        overloads
            .iter()
            .flat_map(|overload| &overload.params)
            .chain(params)
            .for_each(visit);
    }
}

/// Calls `visit` on every parameter of a type's members' signatures.
fn type_kind_params(kind: &TypeKind, visit: &mut dyn FnMut(&Param)) {
    let mut method = |method: &MethodSig| {
        method
            .overloads
            .iter()
            .flat_map(|overload| &overload.params)
            .chain(&method.params)
            .for_each(&mut *visit);
    };
    match kind {
        TypeKind::Interface {
            methods,
            call,
            construct,
            ..
        } => methods
            .values()
            .chain(call)
            .chain(construct)
            .for_each(&mut method),
        TypeKind::Class {
            methods,
            statics,
            accessors,
            static_accessors,
            constructor,
            ..
        } => {
            methods
                .values()
                .chain(statics.values())
                .for_each(&mut method);
            for accessor in accessors
                .iter()
                .chain(static_accessors.iter().map(|entry| &entry.accessor))
            {
                if let AccessorSig::Setter { param, .. } = accessor {
                    visit(param);
                }
            }
            constructor.iter().for_each(&mut *visit);
        }
        TypeKind::Alias { .. } | TypeKind::NumberEnum { .. } | TypeKind::StringEnum { .. } => {}
    }
}

/// Calls `visit` on the bounds and defaults of `generics`.
fn generic_types(generics: &GenericParameters, visit: &mut dyn FnMut(&Type)) {
    let GenericParameters {
        names: _,
        constraints,
        defaults,
    } = generics;
    constraints.values().for_each(&mut *visit);
    defaults.values().for_each(&mut *visit);
}

/// The failure of a malformed declaration: an internal one (upstream's
/// kind for a request it cannot serve), whose projected help asks for a
/// report of the program, so the message says whose input is at fault.
fn malformed(message: String) -> CompilerFailure {
    CompilerFailure::Internal {
        stage: CompilerStage::Infer,
        span: None,
        message: format!(
            "malformed package declaration: {message}{}",
            " (the caller's package declarations are to be rebuilt or repaired; the program is not at fault)"
        ),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]
mod tests;
