//! `PackageDeclaration`s as TypeScript declaration source (D-009, D-104).
//!
//! The global file holds what upstream's `populate_prelude` puts in scope:
//! the prelude's interfaces, aliases and classes, its constructor bindings
//! and named public values, its namespaces, and the host packages'
//! functions and namespaces. Every importable or type-only package is an
//! ambient module, `declare module "<name>"`, of its own file: its exported
//! values and types, of which one that several packages export is declared
//! by one and re-exported by the others, one binding as TypeScript's
//! ([`Renderer::choose_homes`]). The internal file (`internal`) declares, as globals of
//! reserved names, what every package may name but no program may: the
//! packages' namespaces (a program imports only values and types,
//! upstream's `bind_named_import`), the types of other modules
//! (`runtime_types`) that no package exports, and the types whose keys are
//! no identifiers, which their modules export under the caller's keys.
//!
//! **Names.** A name from a caller's declaration reaches the source only as
//! one identifier (`names::binding` encodes any other, and any name the
//! renderer reserves for itself: the `__submilli_` prefix, `globalThis`,
//! TypeScript's predefined type names). **References** never resolve
//! through a scope a caller's names can enter: a global declaration
//! (a hidden one too) is `globalThis.<path>`, a module's exported one
//! `import("<package>").<path>` (its own module's too), a parent class a
//! global `var` of a reserved name, a mapped type's variable a reserved
//! name. A reference to a declaration no rendered package holds names a
//! placeholder of the internal file.
//!
//! Every declaration rendered from an entry is recorded in the side table
//! (`entries`) under its file, its path of names and its meaning.
//!
//! **Bounds.** Types nest at most `type_size`'s depth and namespaces at most
//! `MAX_NAMESPACE_DEPTH`, which `check_declaration_types` enforces before
//! any declaration is rendered; each recursion also carries its depth and is
//! a `Limit` past [`MAX_DEPTH`], a defence. The rendered text and the side
//! table's paths are charged together against [`MAX_RENDERED_BYTES`]: a caller's long names
//! named many times fail with a limit instead of growing without one.

use std::collections::{BTreeMap, BTreeSet, btree_map};
use std::rc::Rc;

use submilli_front_end::compiler_error::{CompilerFailure, CompilerStage};
use submilli_front_end::package_declaration::is_internal_slot;
use submilli_front_end::types::MappedModifier;
use submilli_front_end::{
    AccessorSig, FieldSig, GenericParameters, IndexSignature, MangledName, MethodSig,
    NamespaceSymbol, ObjectField, PackageDeclaration, Param, PredicateKind, StaticAccessorSig,
    Type, TypeKind, TypePredicate, TypeSymbol, ValueKind, ValueSymbol, Visibility, mangle,
};

use super::entries::{Entries, Symbol};
use super::names;

/// Deeper than any type or namespace `check_declaration_types` admits
/// (`type_size`'s 512 levels, `MAX_NAMESPACE_DEPTH`'s 128), so
/// a defence, but for a chain of aliases in a template
/// (`takes_substitution`).
pub(super) const MAX_DEPTH: usize = 1024;

/// The most bytes of declaration source and side-table paths one compile's
/// declarations may render to: far above the runtime's own (about 50 KB)
/// and any real package's. The pin's program over rendered source peaks at
/// about 16 times its size (57 MB rendered: 943 MB resident, measured in
/// review round 8), so 16 MiB keeps a compile near 300 MB (D-114).
pub(super) const MAX_RENDERED_BYTES: usize = 16 << 20;

/// Upstream's host packages whose functions and namespaces are global
/// (`populate_prelude`; `runtime::NUMBER_MODULE_NAME` and
/// `TEMPORAL_MODULE_NAME`).
pub(super) const HOST_PACKAGES: [&str; 2] = ["submilli:number", "submilli:temporal"];

/// The prelude values besides the constructor bindings that upstream puts
/// in scope (`populate_prelude`'s `PUBLIC_PRELUDE_VALUES`).
const PUBLIC_PRELUDE_VALUES: [&str; 8] = [
    "NaN",
    "Infinity",
    "isNaN",
    "isFinite",
    "encodeURIComponent",
    "encodeURI",
    "decodeURIComponent",
    "decodeURI",
];

/// The export of a package that the runtime calls: an import may name it
/// (D-1791), but a host package's is no global function.
const FINALIZER: &str = "finalizer";

/// The global namespace of the hidden declarations, and the start of each
/// one's name in it.
const HIDDEN_NAMESPACE: &str = "__submilli_hidden";
pub(crate) const HIDDEN_PREFIX: &str = "__submilli_hidden_";
/// The start of a module's local name of a class or an enum it declares in
/// a namespace of its own ([`OwnName::namespace`]).
const OWN_ALIAS_PREFIX: &str = "__submilli_own_";
/// The start of a module namespace's exported name.
const NAMESPACE_PREFIX: &str = "__submilli_ns_";
/// The start of a module's local name of an import.
const IMPORT_PREFIX: &str = "__submilli_i_";
/// The start of a module's local name of a global it re-exports
/// ([`ReExport`]).
const RE_EXPORT_PREFIX: &str = "__submilli_t_";

/// The start of the global namespace of a module's exported aliases.
const MODULE_ALIAS_PREFIX: &str = "__submilli_m_";
/// The start of the global `var` that holds a parent class.
const PARENT_PREFIX: &str = "__submilli_parent_";
/// The start of the global alias that names an interface's base.
const BASE_PREFIX: &str = "__submilli_base_";
/// The start of the global alias that stands for an `infer` name whose
/// constraint names others of its clause.
const INFER_PREFIX: &str = "__submilli_infer_";
/// The global alias that declares the `infer` names an `extends` type
/// holds no use of ([`Renderer::extends_type`]): its first type argument.
const FORGOTTEN_INFERS: &str = "__submilli_infer";
/// A mapped type's variable.
const MAPPED_KEY: &str = "__submilli_key";
/// The start of a parameter's name where the caller's is taken.
const PARAMETER_PREFIX: &str = "__submilli_param_";
/// The unique symbol (the internal file's) keying the member that stands
/// for an index signature TypeScript takes for no index, so that no
/// program names the member.
const INVALID_INDEX_MEMBER: &str = "__submilli_index";

/// The file a declaration is rendered into.
pub(super) type FileIndex = usize;

/// A hidden declaration (`__submilli_hidden_<n>_<name>`), as a message
/// that names it is explained (DIA-006): the package that declares it,
/// its own name, whether the package exports it as a type alone, and the
/// first package that re-exports it, with its key there (an enum's one
/// declaration may be of a package the program cannot import, I-876).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Hidden {
    pub(crate) package: String,
    pub(crate) name: String,
    pub(crate) type_only: bool,
    pub(crate) re_exported: Option<(String, String)>,
}

/// One rendered declaration of a mangled name: where it is, and the
/// declaration itself, which says what a reference to it may write (its
/// kind, its number of type parameters, its enum members). Declarations
/// sharing a mangled name may differ: each place keeps its own.
#[derive(Debug)]
struct Place<'d> {
    /// The package and file of an ambient module's export; none for a
    /// global.
    export: Option<(&'d str, FileIndex)>,
    /// The path of names (`Temporal.Duration`, or a hidden declaration's).
    path: Vec<String>,
    /// The name its own module declares it by, where that is not its path's
    /// ([`OwnName`]).
    own: Option<Rc<str>>,
    target: &'d TypeSymbol,
    /// The names of its members, for an enum.
    members: BTreeSet<&'d str>,
    /// The id of the name its own module names it by
    /// ([`Renderer::name_ids`]), for a module's export: the name a type
    /// parameter, or the class, around a reference may shadow.
    key: Option<usize>,
}

/// Where the declarations of one mangled name are rendered: the first of
/// each kind of place, so that a lookup is a map read whatever the number
/// of declarations sharing it.
#[derive(Debug, Default)]
struct Places<'d> {
    /// In the global scope.
    global: Option<Place<'d>>,
    /// Exported by the ambient module of a file; the first (the modules are
    /// placed in the order of their files) is the shared export.
    exported: BTreeMap<FileIndex, Place<'d>>,
}

impl<'d> Places<'d> {
    /// The place every file can name: the global one, else the first
    /// export.
    fn shared(&self) -> Option<&Place<'d>> {
        self.global
            .as_ref()
            .or_else(|| self.exported.first_key_value().map(|(_, place)| place))
    }
}

impl<'d> Place<'d> {
    fn new(
        export: Option<(&'d str, FileIndex)>,
        path: Vec<String>,
        target: &'d TypeSymbol,
    ) -> Self {
        let members = match &target.kind {
            TypeKind::NumberEnum { variants, .. } => {
                variants.iter().map(|(name, _)| name.as_str()).collect()
            }
            TypeKind::StringEnum { variants, .. } => {
                variants.iter().map(|(name, _)| name.as_str()).collect()
            }
            _ => BTreeSet::new(),
        };
        Self {
            export,
            path,
            own: None,
            target,
            members,
            key: None,
        }
    }

    /// The name its own module names it by, for a module's export.
    fn named_in_module(&self) -> Option<&str> {
        self.own
            .as_deref()
            .or_else(|| self.path.first().map(String::as_str))
    }

    /// The bytes this place holds: its path, its member names' entries.
    fn cost(&self) -> usize {
        path_cost(&self.path).saturating_add(
            self.members
                .len()
                .saturating_mul(std::mem::size_of::<&str>().saturating_mul(2)),
        )
    }
}

/// An unknown type a placeholder stands for: a reference that does not
/// resolve, by mangled name; an alias of the scope that is circular, by
/// its own; the read-only view of a collection the internal
/// file declares none of, by the collection's mangled name; an index
/// signature or a template literal TypeScript rejects. Kept apart, so that
/// a caller's mangled name is never one of the renderer's own.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Unknown {
    Reference(String),
    /// The alias of this mangled name, which is circular (TypeScript's
    /// `any`): a type the scope declares, so no unsupplied one.
    Circular(String),
    ReadonlyView(String),
    ReadonlyPastDepth,
    InvalidIndex,
    InvalidTemplate,
}

/// A namespace to render: its package, its local name, its declaration, and
/// whether its values are rendered ([`Renderer::namespace`]).
struct NamespaceAt<'d> {
    package: &'d str,
    local: String,
    namespace: &'d NamespaceSymbol,
    values: bool,
}

/// What a rendered file sees when it names a type.
pub(super) struct Context {
    file: FileIndex,
    /// Whether an ambient module is being rendered, which can import.
    in_module: bool,
}

impl Context {
    pub(super) fn global(file: FileIndex) -> Self {
        Self {
            file,
            in_module: false,
        }
    }

    fn module(file: FileIndex) -> Self {
        Self {
            file,
            in_module: true,
        }
    }
}

/// A placed alias declaration, as a node of [`Renderer::find_circular_aliases`]:
/// its mangled name and its place (the global one, or a module's export).
type AliasNode<'d> = (&'d str, Option<FileIndex>);

/// How a reference names a placed declaration.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Form {
    /// `globalThis.<path>` of a global declaration.
    Global,
    /// `<key>` of the module's own export (or its name there), which no name
    /// around the reference shadows.
    Own,
    /// The module's import of another module's export, or of its own that a
    /// name around the reference shadows, under a reserved local name.
    Imported,
    /// `globalThis.__submilli_m_<file>.<key>` of an exported alias, from a
    /// global file.
    AliasNamespace,
    /// `import("<package>").<key>`: from a global file, or the module's own
    /// enum in a `typeof`. TypeScript never defers its type arguments
    /// ([`Renderer::eager`]).
    ImportType,
}

/// What a `readonly` type stands for, read through aliases and refinements
/// as upstream reads it (`peel_preserving_readonly`, `readonly_collection`).
enum ReadonlyTarget<'t> {
    /// An array or tuple: `readonly T[]`.
    Array(&'t Type),
    /// A prelude collection with a view.
    View(&'static str, &'t [Type]),
    /// Nothing this file can name: the mangled name (none past the depth
    /// bound) and arguments of a placeholder.
    Unknown(Option<&'t str>, &'t [Type]),
    /// Anything else, which `readonly` leaves as it is.
    Itself,
}

/// How a name that an open `extends` clause declares is written there.
enum InferName {
    /// `infer N`.
    Plain,
    /// `infer N extends <constraint>` the first time and `infer N` after
    /// it: one declaration of a name states its constraint for all, so a
    /// name written many times copies it once.
    Constrained(String),
    /// By this reference the first time and `infer N` after it: a
    /// constraint that names others of the clause ([`Renderer::infer_alias`]).
    Reference(String),
}

/// The renderer of one compile's declarations.
pub(super) struct Renderer<'d> {
    places: BTreeMap<&'d str, Places<'d>>,
    /// Placeholders of unknown references, by mangled name and arity.
    placeholders: BTreeMap<(Unknown, usize), String>,
    /// The type parameters in scope, innermost last, by the caller's names,
    /// and how many of each name, so that a lookup is a map read.
    generics: Vec<String>,
    in_scope: BTreeMap<String, usize>,
    /// The names the `extends` clauses of the conditional types being
    /// written declare with `infer` (each `Type::TypeVar` of one there is
    /// written `infer N`), each with what its declarations are in the open
    /// clauses that declare it, innermost last: a lookup is a map read.
    infers: BTreeMap<String, Vec<InferName>>,
    /// The ids of the names the modules' own declarations are written by, so
    /// that whether a name around a reference shadows its place is a lookup
    /// by id.
    name_ids: BTreeMap<String, usize>,
    /// The ids of the names that type parameters around the reference (or a
    /// class's, around its static members, which shadow without binding), or
    /// a class in a namespace of its own ([`OwnName`]), shadow, and how many
    /// times each.
    shadowed_names: BTreeMap<usize, usize>,
    /// The packages' namespaces, which the internal file declares as global
    /// namespaces of reserved names: package, name, namespace.
    module_namespaces: Vec<(&'d str, String, &'d NamespaceSymbol)>,
    /// The declarations the internal file declares as globals of reserved
    /// names: package, declaration, name; and the name of each mangled one.
    /// (Of each mangled name, its first: with its index in `hidden`.)
    hidden: Vec<(&'d str, &'d TypeSymbol, String)>,
    /// What each hidden declaration stands for, by its reserved name, for
    /// the hints of a message that names one (DIA-006).
    hidden_shown: BTreeMap<String, Hidden>,
    hidden_names: BTreeMap<&'d str, (&'d TypeSymbol, String, usize)>,
    /// Each class declaration given a place (kept or not), and each one
    /// [`Renderer::rehide`] makes a place's: the declarations rendered.
    classes: Vec<&'d TypeSymbol>,
    /// Of each of `classes`, by identity, whether it inherits an abstract
    /// member it does not implement ([`Renderer::find_unimplemented_abstract`]).
    unimplemented_abstract: BTreeMap<*const TypeSymbol, bool>,
    /// The global `var` of a reserved name that holds each parent class, by
    /// its mangled name (a class is block-scoped, so `globalThis.<path>` is
    /// no value, and `extends` takes one), and their declarations, which
    /// the internal file holds.
    parents: BTreeMap<&'d str, String>,
    /// The reserved names of the internal file's aliases of interface
    /// bases ([`Self::interface_bases`]), by their declarations' mangled
    /// names; their declarations go with the parents'.
    bases: BTreeMap<&'d str, String>,
    /// How many aliases of `infer` names the internal file declares
    /// ([`Self::infer_alias`]); their declarations go with the parents'.
    infer_aliases: usize,
    /// Whether a file names the alias [`FORGOTTEN_INFERS`].
    declares_forgotten: bool,
    parent_declarations: String,
    /// The read-only views the internal file declares, with their numbers
    /// of type parameters.
    views: BTreeMap<&'static str, usize>,
    /// The aliases the modules export, which the internal file re-declares
    /// in each module's alias namespace: file, package, key, declaration.
    module_aliases: Vec<(FileIndex, &'d str, &'d str, &'d TypeSymbol)>,
    /// The placed aliases that reach themselves where TypeScript resolves a
    /// reference at once, or reach such an alias there: their bodies are
    /// unknown types.
    circular: BTreeSet<AliasNode<'d>>,
    /// The imports of the ambient module being rendered, by the exporting
    /// module's file and key, and their declarations.
    imported: BTreeMap<&'d str, String>,
    imports: String,
    import_count: usize,
    /// Whether the module being rendered imports from a package whose name
    /// the pin reads as relative (a rooted path), which an ambient module
    /// cannot (the pin collects no relative import of an ambient module).
    imports_relative: bool,
    /// The values module of the package being rendered
    /// ([`RenderedModule::values`]); `None` for a package test's module, whose
    /// names no star gives.
    values_module: Option<String>,
    /// Whether an alias's body is a template substitution TypeScript takes,
    /// per placed alias, as many templates may name one.
    template_aliases: BTreeMap<AliasNode<'d>, bool>,
    /// The steps alias-body comparisons took (`aliases::same`).
    comparison_steps: std::cell::Cell<usize>,
    entries: Entries<'d>,
    /// Bytes of the files rendered so far and of the side table's paths.
    charged: usize,
    /// The module that declares each type the modules export, by its mangled
    /// name ([`Self::choose_homes`]): each other exports that declaration.
    type_homes: BTreeMap<&'d str, Home<'d>>,
    /// The same of each value the modules export.
    value_homes: BTreeMap<ExportedValue<'d>, Home<'d>>,
    /// The first importable package that exports each type another declares,
    /// and its key there, by its mangled name.
    re_exporters: BTreeMap<&'d str, (&'d str, &'d str)>,
}

/// What an export of a value names ([`Renderer::choose_homes`]), by mangled
/// names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct ExportedValue<'a> {
    value: &'a str,
    /// The type of the name, where it is one too.
    beside: Option<&'a str>,
}

/// The rendered module of a package ([`Renderer::render_module`]).
pub(super) struct RenderedModule {
    pub(super) text: String,
    pub(super) form: ModuleForm,
    /// The module of the values the package exports as a type alone and
    /// another export of the scope gives, by the name
    /// [`values_module_name`]: the package's is `export type *` of it. A
    /// star of the package and one of an export of the value give the value,
    /// as `export type * from "@t/base"` and `export * from "@t/base"` do in
    /// TypeScript, where one of an `export type { f }` gives the type alone
    /// (`getExportsOfModuleWorker`'s `nonTypeOnlyNames`). A declaration does
    /// not tell the two forms apart (D-1790, CD-351).
    pub(super) values: Option<String>,
}

/// The name of the values module of `package` ([`RenderedModule::values`]),
/// which only a library file resolves (`modules`).
pub(super) fn values_module_name(package: &str) -> String {
    format!("__submilli_values:{package}")
}

/// How a package's module is rendered ([`Renderer::render_module`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ModuleForm {
    /// `declare module "<name>" { … }`, which the checker finds by name.
    Ambient,
    /// A module file, which the program's resolver names by the package's
    /// exact name.
    File,
}

/// The ambient module of one package: its file, its declaration, whether
/// it declares the package's types only (a type-only package), its types
/// exported under a key other than their declarations' names, and the
/// classes and enums it declares under their own names.
pub(super) struct ModulePlan<'d> {
    pub(super) file: FileIndex,
    pub(super) declaration: &'d PackageDeclaration,
    types_only: bool,
    /// Each type exported under a key other than its own declaration's:
    /// the key, the name the module imports it by, and whether it is
    /// exported as a type alone ([`Encoded`]).
    encoded: Vec<Encoded<'d>>,
    /// The classes and enums of `encoded` the module declares, by mangled
    /// name.
    own: BTreeMap<&'d str, OwnName<'d>>,
    /// The types the module exports and another declares.
    re_exports: Vec<ReExport<'d>>,
}

/// The module that declares a type or a value which others export too: its
/// file, its declaration and the key it exports it under.
#[derive(Clone, Copy)]
struct Home<'d> {
    file: FileIndex,
    declaration: &'d PackageDeclaration,
    key: &'d str,
}

impl<'d> Home<'d> {
    /// Whether it is the export `key` of the module of `file`.
    fn is(&self, file: FileIndex, key: &str) -> bool {
        self.file == file && self.key == key
    }

    /// Whether it is an export of the value itself, not of its type alone.
    fn gives_value(&self) -> bool {
        !exports_type_alone(self.declaration, self.key)
    }

    /// Whether the module exports the type `mangled` under the identifier
    /// `key`.
    fn exports_type(&self, key: &str, mangled: &str) -> bool {
        names::binding(key) == *key
            && self
                .declaration
                .types
                .get(key)
                .is_some_and(|symbol| symbol.mangled_name.as_str() == mangled)
    }
}

/// A type a module exports under the key `key` whose one declaration the
/// scope holds elsewhere: a type of another package, or of the package
/// under test.
struct ReExport<'d> {
    key: &'d str,
    mangled: &'d str,
    /// The export it is; `None` for the place every file names `mangled`
    /// by.
    at: Option<Home<'d>>,
    /// Whether the module exports it as a type alone (`export type { … }`:
    /// a class or an enum of a type-only package, or CD-039's).
    type_only: bool,
    /// Whether the module declares a value of the key that it exports by a
    /// specifier, as one of a text no declaration is of, or as a type alone:
    /// the type and the value are one local name, which that specifier gives
    /// (two of one name are an error).
    is_merged: bool,
}

/// A class or an enum a module exports under several keys, or under one that
/// is not its own name (`export { C as D }`). It is one type of its own
/// name, as TypeScript's: a private member, and an enum's name (which
/// relates the declarations two packages give of one enum), tell two
/// declarations apart, and a message names it. So the module declares it
/// once, by its own name, and exports it under each key.
struct OwnName<'d> {
    symbol: &'d TypeSymbol,
    /// The key a reference from another file names it by: its name, where
    /// that is one, else the first that is an identifier.
    key: &'d str,
    /// The name the module names it by: its own, or a reserved one where
    /// `namespace` holds it.
    local: Rc<str>,
    /// Whether one of its keys is `local`.
    exported: bool,
    /// Where the module has something else of its own name: the reserved
    /// namespace that declares it, whose name a message may hold
    /// ([`Hidden`]).
    namespace: Option<String>,
}

/// A type a module exports under its key `key` by importing it as `local`
/// from the name `from` (`import local = from;`), or, where `from` is
/// `None`, by the name `local` the module declares; as a type alone where
/// `type_only` says (`export type { local as key }`).
struct Encoded<'d> {
    key: &'d str,
    local: Rc<str>,
    from: Option<String>,
    type_only: bool,
}

/// The module file of one non-entry module of a package test's owner
/// (`TestModules`, row `test-visibility`), which the test imports by
/// relative path ([`Renderer::place_test_module`]).
pub(super) struct TestModulePlan<'d> {
    file: FileIndex,
    declaration: &'d PackageDeclaration,
    /// Each exported type.
    types: Vec<ReExport<'d>>,
}

impl<'d> Renderer<'d> {
    pub(super) fn new() -> Self {
        Self {
            places: BTreeMap::new(),
            placeholders: BTreeMap::new(),
            generics: Vec::new(),
            in_scope: BTreeMap::new(),
            infers: BTreeMap::new(),
            name_ids: BTreeMap::new(),
            shadowed_names: BTreeMap::new(),
            module_namespaces: Vec::new(),
            hidden: Vec::new(),
            hidden_shown: BTreeMap::new(),
            hidden_names: BTreeMap::new(),
            classes: Vec::new(),
            unimplemented_abstract: BTreeMap::new(),
            parents: BTreeMap::new(),
            bases: BTreeMap::new(),
            infer_aliases: 0,
            declares_forgotten: false,
            parent_declarations: String::new(),
            views: BTreeMap::new(),
            module_aliases: Vec::new(),
            circular: BTreeSet::new(),
            imported: BTreeMap::new(),
            imports: String::new(),
            import_count: 0,
            imports_relative: false,
            values_module: None,
            template_aliases: BTreeMap::new(),
            comparison_steps: std::cell::Cell::new(0),
            entries: Entries::default(),
            charged: 0,
            type_homes: BTreeMap::new(),
            value_homes: BTreeMap::new(),
            re_exporters: BTreeMap::new(),
        }
    }

    pub(super) fn into_entries(self) -> Entries<'d> {
        self.entries
    }

    /// The hidden declarations, each by its reserved name, with the
    /// package that declares it, its own name (`Temporal.Duration`) and who
    /// re-exports it.
    pub(super) fn hidden_declarations(&mut self) -> BTreeMap<String, Hidden> {
        std::mem::take(&mut self.hidden_shown)
    }

    /// The placeholders that stand for a type no supplied package
    /// declares, each with the mangled name of the type it stands for (a
    /// circular alias is written as a placeholder too, of its own key).
    pub(super) fn unsupplied(&self) -> BTreeMap<String, String> {
        self.placeholders
            .iter()
            .filter_map(|((key, _), name)| match key {
                Unknown::Reference(mangled) | Unknown::ReadonlyView(mangled) => {
                    Some((name.clone(), mangled.clone()))
                }
                Unknown::Circular(_)
                | Unknown::ReadonlyPastDepth
                | Unknown::InvalidIndex
                | Unknown::InvalidTemplate => None,
            })
            .collect()
    }

    /// The placeholders of the aliases that are circular (TypeScript's
    /// `any`), each with the alias's mangled name.
    pub(super) fn circular(&self) -> BTreeMap<String, String> {
        self.placeholders
            .iter()
            .filter_map(|((key, _), name)| match key {
                Unknown::Circular(mangled) => Some((name.clone(), mangled.clone())),
                Unknown::Reference(_)
                | Unknown::ReadonlyView(_)
                | Unknown::ReadonlyPastDepth
                | Unknown::InvalidIndex
                | Unknown::InvalidTemplate => None,
            })
            .collect()
    }

    /// The placeholders every file named, at the end of the internal file.
    pub(super) fn append_placeholders(&self, out: &mut String) {
        let placeholders: Vec<(&str, usize)> = self
            .placeholders
            .iter()
            .map(|((_, arity), name)| (name.as_str(), *arity))
            .collect();
        super::internal::placeholders(out, &placeholders);
    }

    // ---- the budget ---------------------------------------------------

    /// Charges `bytes` of a finished file or of side-table paths.
    fn charge(&mut self, bytes: usize) -> Result<(), CompilerFailure> {
        self.charged = self.charged.saturating_add(bytes);
        self.within_budget(0)
    }

    /// Charges a finished file's text.
    pub(super) fn charge_file(&mut self, text: &str) -> Result<(), CompilerFailure> {
        self.charge(text.len())
    }

    /// Whether the text being rendered, `pending` bytes long, still fits.
    pub(super) fn within_budget(&self, pending: usize) -> Result<(), CompilerFailure> {
        if self.charged.saturating_add(pending) <= MAX_RENDERED_BYTES {
            return Ok(());
        }
        Err(CompilerFailure::Limit {
            stage: CompilerStage::Infer,
            span: None,
            message: format!(
                "the declarations of this compile render to more than {} MiB of declaration source",
                MAX_RENDERED_BYTES >> 20
            ),
            help: vec![
                "a package names a long name many times; shorten the names of its declarations"
                    .to_string(),
            ],
        })
    }

    /// Records `symbol` at `path` of `file` in the side table.
    fn record_entry(
        &mut self,
        file: FileIndex,
        path: Vec<String>,
        package: &'d str,
        symbol: Symbol<'d>,
    ) -> Result<(), CompilerFailure> {
        self.charge(path_cost(&path))?;
        self.entries.insert(file, path, package, symbol);
        Ok(())
    }

    /// Records the entry `symbol` of `package` at `path` of `file`, for a
    /// declaration the internal file renders in its place.
    pub(super) fn record(
        &mut self,
        file: FileIndex,
        path: Vec<String>,
        package: &'d str,
        symbol: &'d TypeSymbol,
    ) -> Result<(), CompilerFailure> {
        self.record_entry(file, path, package, Symbol::Type(symbol))
    }

    // ---- places -------------------------------------------------------

    /// Places `target` in the global scope at `path`, unless a global
    /// declaration of its mangled name is placed already; the path is
    /// charged either way, as building it took its bytes.
    fn add_global(
        &mut self,
        target: &'d TypeSymbol,
        path: Vec<String>,
    ) -> Result<(), CompilerFailure> {
        let place = Place::new(None, path, target);
        self.charge(place.cost())?;
        self.note_class(target);
        let places = self.places.entry(target.mangled_name.as_str()).or_default();
        if places.global.is_none() {
            places.global = Some(place);
        }
        Ok(())
    }

    /// Places `target` as an export of the module of `file`, which declares
    /// it by the name `own`, where that is not its path's.
    fn add_exported(
        &mut self,
        target: &'d TypeSymbol,
        file: FileIndex,
        package: &'d str,
        path: Vec<String>,
        own: Option<Rc<str>>,
    ) -> Result<(), CompilerFailure> {
        let mut place = Place::new(Some((package, file)), path, target);
        place.own = own;
        self.charge(place.cost())?;
        self.note_class(target);
        if let Some(name) = place.named_in_module() {
            let name = name.to_string();
            let next = self.name_ids.len();
            let id = *self.name_ids.entry(name).or_insert(next);
            place.key = Some(id);
        }
        let places = self.places.entry(target.mangled_name.as_str()).or_default();
        places.exported.entry(file).or_insert(place);
        Ok(())
    }

    /// The reserved name of `symbol`'s hidden declaration, which the
    /// internal file declares in the global namespace [`HIDDEN_NAMESPACE`]
    /// (so that a module's `import L = <namespace>.<name>` takes all its
    /// meanings; one identifier would take its namespace only): one per
    /// declaration of a mangled name. An enum's is a namespace that declares
    /// the enum by its own name (the name's path), as TypeScript relates it
    /// to another package's declaration of it by that name (I-872).
    fn hide(
        &mut self,
        package: &'d str,
        symbol: &'d TypeSymbol,
    ) -> Result<String, CompilerFailure> {
        // The same declaration, by identity: comparing two declarations'
        // contents would recurse through types no limit has measured. A
        // class or an enum is one type whatever keys export it.
        if let Some((first, name, _)) = self.hidden_names.get(symbol.mangled_name.as_str())
            && (std::ptr::eq(*first, symbol) || is_value_type(symbol) && is_value_type(first))
        {
            return Ok(name.clone());
        }
        let index = self.hidden.len();
        let reserved = format!(
            "{HIDDEN_PREFIX}{index}_{}",
            names::declarable(local_name(&symbol.name))
        );
        let mut path = vec![HIDDEN_NAMESPACE.to_string(), reserved.clone()];
        let mut name = reserved.clone();
        if is_enum(symbol) {
            let own = own_name(symbol);
            name.push('.');
            name.push_str(&own);
            path.push(own);
        }
        self.add_global(symbol, path)?;
        self.show_hidden(&reserved, package, symbol);
        self.hidden.push((package, symbol, reserved));
        self.hidden_names
            .entry(symbol.mangled_name.as_str())
            .or_insert((symbol, name.clone(), index));
        Ok(name)
    }

    /// Keeps what a message that holds the reserved `name` of `package`'s
    /// `symbol` is explained by.
    fn show_hidden(&mut self, name: &str, package: &str, symbol: &TypeSymbol) {
        self.hidden_shown.insert(
            name.to_string(),
            Hidden {
                package: package.to_string(),
                name: symbol.name.clone(),
                type_only: symbol.type_only,
                re_exported: self
                    .re_exporters
                    .get(symbol.mangled_name.as_str())
                    .map(|(package, key)| ((*package).to_string(), (*key).to_string())),
            },
        );
    }

    /// Writes the namespace `namespace` of the declaration of `symbol` as
    /// `name`, which shadows there what the module declares by that name: a
    /// class of it may name the module's other one.
    fn declare_in(
        &mut self,
        out: &mut String,
        namespace: &str,
        name: &str,
        symbol: &TypeSymbol,
        ctx: &Context,
    ) -> Result<(), CompilerFailure> {
        out.push_str("namespace ");
        out.push_str(namespace);
        out.push_str(" {\n");
        self.shadow_name(name);
        let written = self.type_declaration(out, name, symbol, Scope::Namespace, false, ctx);
        self.unshadow_name(name);
        written?;
        out.push_str("}\n");
        Ok(())
    }

    /// Makes `symbol`, a type of a module of a package that a test imports,
    /// the declaration its hidden one is written from, where the package's
    /// `runtime_types` placed it (`place_runtime_types`): the same type, a
    /// class with its statics, which `runtime_types` clears and the test
    /// reads (I-657).
    fn rehide(&mut self, symbol: &'d TypeSymbol) {
        self.note_class(symbol);
        let mangled = symbol.mangled_name.as_str();
        if let Some((first, _, index)) = self.hidden_names.get_mut(mangled) {
            *first = symbol;
            if let Some((_, hidden, _)) = self.hidden.get_mut(*index) {
                *hidden = symbol;
            }
        }
        if let Some(place) = self
            .places
            .get_mut(mangled)
            .and_then(|places| places.global.as_mut())
        {
            place.target = symbol;
        }
    }

    /// Notes `symbol`, given a place, if it is a class.
    fn note_class(&mut self, symbol: &'d TypeSymbol) {
        if matches!(symbol.kind, TypeKind::Class { .. }) {
            self.classes.push(symbol);
        }
    }

    /// The names of the statics that the class `symbol` lists as inherited
    /// (`inherited_from`, CD-046) and that a class up its chain declares:
    /// one the scope holds, with a static of the name that is its own. (A
    /// declaration whose mark is wrong, whose chain is a circle or whose
    /// parent no package declares keeps its static in the class.)
    fn statics_above<'t>(&self, symbol: &'t TypeSymbol) -> BTreeSet<&'t str> {
        let mut found = BTreeSet::new();
        let mut pending = static_names(symbol, true);
        if pending.is_empty() {
            return found;
        }
        let mut seen = BTreeSet::from([symbol.mangled_name.as_str()]);
        let mut class: &TypeSymbol = symbol;
        // (To the end of the chain, which may be a circle past the last.)
        while let TypeKind::Class {
            extends: Some(extends),
            ..
        } = &class.kind
            && let Some(place) = self
                .places
                .get(extends.parent.as_str())
                .and_then(Places::shared)
        {
            class = place.target;
            if !seen.insert(class.mangled_name.as_str()) {
                return BTreeSet::new();
            }
            if pending.is_empty() {
                continue;
            }
            for name in static_names(class, false) {
                if let Some(name) = pending.take(name) {
                    found.insert(name);
                }
            }
        }
        found
    }

    /// Whether the class `symbol` inherits an abstract member (a field, a
    /// method, an accessor) that neither it nor a class between declares
    /// concretely ([`Self::find_unimplemented_abstract`], which every
    /// rendered class is given to).
    fn inherits_unimplemented_abstract(&self, symbol: &TypeSymbol) -> bool {
        self.unimplemented_abstract
            .get(&std::ptr::from_ref(symbol))
            .copied()
            .unwrap_or(false)
    }

    /// Decides [`Self::inherits_unimplemented_abstract`] for every placed
    /// class, once every declaration is placed: one walk down the forest of
    /// the placed classes (a class's parent is the declaration its `extends`
    /// names where every file can name it), which holds, for each member
    /// name, whether each declaration of it from the root down to the class
    /// at hand is abstract, and how many names are open (their nearest
    /// declaration abstract). A class inherits one unimplemented where more
    /// names are open at its parent than it declares concretely. Work and
    /// memory are linear in the members (a set of open names per class
    /// would be quadratic in a chain that implements them one by one). A
    /// circle of parents, which TypeScript rejects (TS2506), is entered at
    /// the class where a walk up first meets itself, as a root.
    pub(super) fn find_unimplemented_abstract(&mut self) {
        let shared = |mangled: &str| {
            self.places
                .get(mangled)
                .and_then(Places::shared)
                .map(|place| place.target)
                .filter(|target| matches!(target.kind, TypeKind::Class { .. }))
        };
        let parent = |class: &TypeSymbol| match &class.kind {
            TypeKind::Class {
                extends: Some(extends),
                ..
            } => shared(extends.parent.as_str()),
            _ => None,
        };
        // Below each placed class, by its mangled name, the classes it is
        // the parent of; and the classes of no placed parent.
        let mut children: BTreeMap<&'d str, Vec<&'d TypeSymbol>> = BTreeMap::new();
        let mut roots: Vec<&'d TypeSymbol> = Vec::new();
        for &class in &self.classes {
            match parent(class) {
                Some(above) => children
                    .entry(above.mangled_name.as_str())
                    .or_default()
                    .push(class),
                None => roots.push(class),
            }
        }
        let mut walk = OpenWalk::default();
        let mut answers = BTreeMap::new();
        walk.run(roots, &children, &mut answers, &shared);
        // A class no root reaches is below a circle of placed parents: the
        // one where a walk up from its parent first meets itself is a root,
        // and its walk reaches the class. Each walk enters what it meets,
        // so the walks up are linear together.
        for &class in &self.classes {
            if answers.contains_key(&std::ptr::from_ref(class)) {
                continue;
            }
            let mut seen: BTreeSet<&'d str> = BTreeSet::new();
            let mut at = parent(class);
            let mut circle = None;
            while let Some(here) = at {
                if !seen.insert(here.mangled_name.as_str()) {
                    circle = Some(here);
                    break;
                }
                at = parent(here);
            }
            walk.run(
                circle.into_iter().collect(),
                &children,
                &mut answers,
                &shared,
            );
        }
        self.unimplemented_abstract = answers;
    }

    /// The place `file` names the declaration of `mangled` by: its own
    /// module's export first, then the global place, then the first export.
    fn seen(&self, mangled: &MangledName, file: FileIndex) -> Option<&Place<'d>> {
        let places = self.places.get(mangled.as_str())?;
        places.exported.get(&file).or_else(|| places.shared())
    }

    /// Records where the global declarations of `prelude` and the `host`
    /// packages are.
    pub(super) fn place_globals(
        &mut self,
        prelude: &'d PackageDeclaration,
        host: &[&'d PackageDeclaration],
    ) -> Result<(), CompilerFailure> {
        for (key, symbol) in global_prelude_types(prelude) {
            self.add_global(symbol, vec![key.to_string()])?;
        }
        for (collection, view, _) in READONLY_VIEWS {
            if let Some(arity) = view_arity(prelude, collection) {
                self.views.insert(view, arity);
            }
        }
        // The aliases the internal file declares as views, by their names,
        // where it declares the view with the alias's type parameters.
        let package = prelude.package_name.as_str();
        for (key, symbol) in &prelude.types {
            // The utility aliases the internal file writes as TypeScript's
            // text, by their names, too.
            if self.is_declared_view_alias(key, symbol)
                || super::internal::is_utility_alias(key, symbol)
            {
                self.add_global(symbol, vec![key.clone()])?;
            } else if !key.contains(['.', '#'])
                && !is_view_alias(key, symbol)
                && !is_global_prelude_type(key, symbol)
            {
                // Not in scope by its key (an enum, a key that is no
                // identifier, a name the pin's checker keeps): declared
                // hidden, for the declarations that name it.
                self.hide(package, symbol)?;
            }
        }
        for (_, key, namespace) in global_namespaces(prelude, host) {
            self.place_namespace(names::binding(key), namespace, &mut Vec::new())?;
        }
        Ok(())
    }

    /// Whether the prelude's `key` is an alias of a read-only collection
    /// whose view the internal file declares in its place, with the alias's
    /// number of type parameters.
    pub(super) fn is_declared_view_alias(&self, key: &str, symbol: &TypeSymbol) -> bool {
        is_view_alias(key, symbol) && self.views.get(key).copied() == arity(symbol)
    }

    /// Records where the types of a global namespace rendered as `local`
    /// are. A namespace and its members are named by their keys, which the
    /// namespace limits measure, never by their `name` fields.
    fn place_namespace(
        &mut self,
        local: String,
        namespace: &'d NamespaceSymbol,
        path: &mut Vec<String>,
    ) -> Result<(), CompilerFailure> {
        deeper(path.len())?;
        path.push(local);
        for (name, symbol) in &namespace.types {
            let mut at = path.clone();
            at.push(names::binding(name));
            self.add_global(symbol, at)?;
        }
        for (key, inner) in &namespace.namespaces {
            self.place_namespace(names::binding(key), inner, path)?;
        }
        path.pop();
        Ok(())
    }

    /// Chooses the module that declares each type and each value the
    /// `modules` (the first in the file `first_file`, the others after it)
    /// export, whose others export that declaration: a package's re-export
    /// of another package's name is the same binding (CD-041), so a class
    /// of a private member is one class, a `switch` over an enum is
    /// exhaustive (I-876), and a name two stars give is one export.
    ///
    /// A value's is one that exports the value, not its type alone, and of
    /// those its own package's, where that is one of them, else the first. A
    /// value exported beside a type has one with that type, and one with none
    /// where it is exported alone: an alias of an export is of all that the
    /// export names. An enum's is its own package's or the first too; another
    /// type's is first of all one that exports it beside its package's value of
    /// the name, as a name is one export, then one that exports it under an
    /// identifier, a class with its value, as a message names a hidden one by a
    /// reserved name. Where the module hides the type ([`Self::hide`]), the
    /// hidden declaration is the one.
    pub(super) fn choose_homes(
        &mut self,
        modules: &[(&'d PackageDeclaration, bool)],
        first_file: FileIndex,
    ) {
        /// What a module exports beside a type of the name, the best home
        /// first.
        #[derive(PartialEq, Eq, PartialOrd, Ord)]
        enum Pairing {
            /// A value of the type's own package.
            OnePackage,
            /// None.
            Alone,
            /// A value of another package.
            OtherPackage,
        }
        /// Keeps the home of the least rank, the first of those.
        fn keep<'d, K: Ord, R: Ord>(
            homes: &mut BTreeMap<K, (R, Home<'d>)>,
            exported: K,
            rank: R,
            home: Home<'d>,
        ) {
            match homes.entry(exported) {
                btree_map::Entry::Vacant(entry) => {
                    entry.insert((rank, home));
                }
                btree_map::Entry::Occupied(mut entry) => {
                    if rank < entry.get().0 {
                        entry.insert((rank, home));
                    }
                }
            }
        }
        let mut types = BTreeMap::new();
        let mut values = BTreeMap::new();
        for (file, (declaration, types_only)) in (first_file..).zip(modules) {
            let package = declaration.package_name.as_str();
            let is_foreign = |mangled| mangle::package_of(mangled).as_deref() != Some(package);
            for (key, symbol) in module_types(declaration) {
                let is_hidden = !exported_as_is(key, symbol, *types_only);
                // (The value beside it is one name with the type where the
                // type's package declares both; another package's own beside
                // an import of the type is no other module's.)
                let beside = declaration.values.get(key).filter(|_| !types_only);
                let pairing = match beside {
                    Some(value)
                        if mangle::package_of(&value.mangled_name)
                            == mangle::package_of(&symbol.mangled_name) =>
                    {
                        Pairing::OnePackage
                    }
                    None => Pairing::Alone,
                    Some(_) => Pairing::OtherPackage,
                };
                let rank = (
                    pairing,
                    is_hidden && !is_enum(symbol),
                    is_foreign(&symbol.mangled_name),
                    is_hidden,
                );
                let home = Home {
                    file,
                    declaration,
                    key,
                };
                keep(&mut types, symbol.mangled_name.as_str(), rank, home);
            }
            // (A type-only package's module declares no value.)
            for (key, value) in declaration.values.iter().filter(|_| !types_only) {
                // (Under the own name of the type beside it, where there is
                // one: the name its declaration gives it, which messages
                // show.)
                let rank = (
                    value.type_only,
                    is_foreign(&value.mangled_name),
                    declaration
                        .types
                        .get(key)
                        .is_some_and(|symbol| own_name(symbol) != *key),
                );
                let home = Home {
                    file,
                    declaration,
                    key,
                };
                keep(
                    &mut values,
                    exported_value(declaration, key, value),
                    rank,
                    home,
                );
            }
        }
        self.type_homes = types
            .into_iter()
            .map(|(mangled, (_, home))| (mangled, home))
            .collect();
        self.value_homes = values
            .into_iter()
            .map(|(exported, (_, home))| (exported, home))
            .collect();
        for (file, (declaration, types_only)) in (first_file..).zip(modules) {
            if *types_only {
                continue;
            }
            for (key, symbol) in module_types(declaration) {
                if self.is_declared_elsewhere(symbol, file) {
                    self.re_exporters
                        .entry(symbol.mangled_name.as_str())
                        .or_insert((declaration.package_name.as_str(), key.as_str()));
                }
            }
        }
    }

    /// Whether `symbol` is a type that a module other than `file`'s
    /// declares ([`Self::choose_homes`]).
    fn is_declared_elsewhere(&self, symbol: &TypeSymbol, file: FileIndex) -> bool {
        self.type_homes
            .get(symbol.mangled_name.as_str())
            .is_some_and(|home| home.file != file)
    }

    /// The export that declares both the value the module of `declaration`,
    /// in `file`, exports under `key` and the type `symbol` it exports
    /// beside it, where that is another: one name is one export, an alias
    /// of both or a declaration of each.
    fn pair_home(
        &self,
        file: FileIndex,
        declaration: &PackageDeclaration,
        key: &str,
        symbol: &TypeSymbol,
    ) -> Option<Home<'d>> {
        let value = declaration.values.get(key)?;
        // (Of any text: its module merges the type and the value.)
        let home = self.value_homes.get(&ExportedValue {
            value: value.mangled_name.as_str(),
            beside: Some(symbol.mangled_name.as_str()),
        })?;
        // (A type alone gives no value: a package test's module exports the
        // value that its package's root exports so.)
        (!home.is(file, key) && (value.type_only || home.gives_value())).then_some(*home)
    }

    /// The re-export by which the module of `declaration`, in `file`,
    /// exports `symbol` under `key`, where another export declares it;
    /// `None` where the module does.
    fn type_re_export(
        &self,
        file: FileIndex,
        declaration: &PackageDeclaration,
        types_only: bool,
        (key, symbol): (&'d str, &'d TypeSymbol),
    ) -> Option<ReExport<'d>> {
        let mangled = symbol.mangled_name.as_str();
        let re_export = |at, type_only| ReExport {
            key,
            mangled,
            at,
            type_only,
            is_merged: false,
        };
        if is_beside_value(declaration, key, types_only) {
            return self
                .pair_home(file, declaration, key, symbol)
                .map(|home| re_export(Some(home), exports_type_alone(declaration, key)));
        }
        // (Its own module exports an interface or an alias under a text by
        // the one declaration too: TypeScript takes two of one name, from
        // two stars, for two.)
        let is_text = !is_value_type(symbol) && names::binding(key) != *key;
        let home = self
            .type_homes
            .get(mangled)
            .filter(|home| home.file != file || is_text && home.key != key)?;
        if is_value_type(symbol) {
            return Some(re_export(None, types_only || symbol.type_only));
        }
        // An interface or an alias its home exports under several names is a
        // declaration of each: the one of this name, where there is one.
        let at = [key, home.key]
            .into_iter()
            .find(|key| home.exports_type(key, mangled))
            .map(|key| Home { key, ..*home })
            .map(|at| {
                // (That export can be an alias of a type and a value
                // itself, whose module binds no local name to it.)
                self.pair_home(at.file, at.declaration, at.key, symbol)
                    .unwrap_or(at)
            });
        // (With no value beside it here, an alias of an export that has one
        // is of the type alone.)
        let type_only = at.is_some_and(|at| at.declaration.values.contains_key(at.key));
        Some(re_export(at, type_only))
    }

    /// Plans the ambient module of `declaration` in `file` and records where
    /// its types are.
    pub(super) fn place_module(
        &mut self,
        file: FileIndex,
        declaration: &'d PackageDeclaration,
        types_only: bool,
    ) -> Result<ModulePlan<'d>, CompilerFailure> {
        let package = declaration.package_name.as_str();
        let own = own_names(file, declaration, types_only, |symbol| {
            self.is_declared_elsewhere(symbol, file)
        });
        for (symbol, namespace) in own
            .values()
            .filter_map(|own| Some((own.symbol, own.namespace.as_ref()?)))
        {
            self.show_hidden(namespace, package, symbol);
        }
        let mut encoded = Vec::new();
        let mut others = Vec::new();
        let mut type_only_values = Vec::new();
        let mut re_exports = Vec::new();
        for (key, symbol) in module_types(declaration) {
            if let Some(re_export) =
                self.type_re_export(file, declaration, types_only, (key, symbol))
            {
                re_exports.push(re_export);
            } else if exported_as_is(key, symbol, types_only) {
                if !is_beside_value(declaration, key, types_only)
                    && let Some(own) = own.get(symbol.mangled_name.as_str())
                {
                    if own.key == key {
                        let name = (!own.exported).then(|| Rc::clone(&own.local));
                        self.add_exported(symbol, file, package, vec![key.clone()], name)?;
                    }
                    if *own.local == **key {
                        continue;
                    }
                    encoded.push(Encoded {
                        key: key.as_str(),
                        local: Rc::clone(&own.local),
                        from: None,
                        type_only: false,
                    });
                    continue;
                }
                self.add_exported(symbol, file, package, vec![key.clone()], None)?;
                if let TypeKind::Alias { .. } = &symbol.kind {
                    self.module_aliases
                        .push((file, package, key.as_str(), symbol));
                }
            } else if !types_only && symbol.type_only && is_value_type(symbol) {
                type_only_values.push((key.as_str(), symbol));
            } else {
                others.push((key.as_str(), symbol));
            }
        }
        // A key that is no identifier is no export a type reference writes,
        // and a type-only package's class or enum is no value a program may
        // use: the declaration is hidden (but the one a class or an enum
        // has under another key), and the module exports it under the
        // caller's key only, as a type only for a type-only package.
        for (key, symbol) in others {
            let (local, from) = match own.get(symbol.mangled_name.as_str()) {
                Some(own) => (Rc::clone(&own.local), None),
                None => self.hidden_import(package, key, symbol)?,
            };
            encoded.push(Encoded {
                key,
                local,
                from,
                type_only: types_only,
            });
        }
        // A class or an enum the package exports as a type alone (CD-039):
        // the declaration the module exports with its value under another
        // key, where there is one (one class, as TypeScript's `export type
        // { C as D }` beside `export { C }` names it), else its hidden one,
        // exported as a type alone, so that a use of its value is the
        // pin's TS1362.
        for (key, symbol) in type_only_values {
            let mangled = symbol.mangled_name.as_str();
            let (local, from) = if let Some(own) = own.get(mangled) {
                (Rc::clone(&own.local), None)
            } else if let Some(declared) = self
                .places
                .get(mangled)
                .and_then(|places| places.exported.get(&file))
                .and_then(|place| place.path.first())
            {
                (declared.as_str().into(), None)
            } else {
                self.hidden_import(package, key, symbol)?
            };
            encoded.push(Encoded {
                key,
                local,
                from,
                type_only: true,
            });
        }
        // A package's namespace is a global namespace of a reserved name:
        // every package names its types (upstream's type registry holds
        // them), and no program imports it (upstream imports values and
        // types only) or names it (STC0027).
        for (key, namespace) in &declaration.namespaces {
            let name = module_namespace_name(file, key);
            self.place_namespace(name.clone(), namespace, &mut Vec::new())?;
            self.module_namespaces.push((package, name, namespace));
        }
        Ok(ModulePlan {
            file,
            declaration,
            types_only,
            encoded,
            own,
            re_exports,
        })
    }

    /// The local name by which a module exports `symbol`, hidden, under
    /// `key`, and the hidden declaration it imports by it.
    fn hidden_import(
        &mut self,
        package: &'d str,
        key: &str,
        symbol: &'d TypeSymbol,
    ) -> Result<(Rc<str>, Option<String>), CompilerFailure> {
        let hidden = self.hide(package, symbol)?;
        Ok((
            names::binding(key).into(),
            Some(format!("{HIDDEN_NAMESPACE}.{hidden}")),
        ))
    }

    /// Hides the types of other modules that `declaration` names
    /// (`runtime_types`) and no package declares where every file can name
    /// them, once every module's exports are placed.
    pub(super) fn place_runtime_types(
        &mut self,
        declaration: &'d PackageDeclaration,
    ) -> Result<(), CompilerFailure> {
        let package = declaration.package_name.as_str();
        for symbol in declaration.runtime_types.values() {
            let shared = self
                .places
                .get(symbol.mangled_name.as_str())
                .and_then(Places::shared)
                .is_some();
            if !shared {
                self.hide(package, symbol)?;
            }
        }
        Ok(())
    }

    // ---- files --------------------------------------------------------

    /// The global file: the prelude's and the host packages' globals.
    pub(super) fn render_globals(
        &mut self,
        file: FileIndex,
        prelude: &'d PackageDeclaration,
        host: &[&'d PackageDeclaration],
    ) -> Result<String, CompilerFailure> {
        let ctx = Context::global(file);
        let mut out = String::new();
        let package = prelude.package_name.as_str();
        let values = global_values(prelude, host);
        for (key, symbol) in global_prelude_types(prelude) {
            self.record_entry(file, vec![key.to_string()], package, Symbol::Type(symbol))?;
            let beside_value = values.contains_key(key);
            self.type_declaration(&mut out, key, symbol, Scope::Global, beside_value, &ctx)?;
        }
        for (name, (package, symbol)) in values {
            self.record_entry(file, vec![name.clone()], package, Symbol::Value(symbol))?;
            self.value_declaration(&mut out, &name, symbol, Scope::Global, &ctx)?;
        }
        for (package, key, namespace) in global_namespaces(prelude, host) {
            let local = names::binding(key);
            let values = local == *key;
            let named = NamespaceAt {
                package,
                local,
                namespace,
                values,
            };
            self.namespace(&mut out, named, &mut Vec::new(), &ctx)?;
        }
        Ok(out)
    }

    /// The file of the module `plan`, and its form: an ambient module of
    /// the package's name where the pin finds an ambient module of the name
    /// and the module imports from no package whose name the pin reads as
    /// relative, else a module file of the same declarations, which the
    /// program's resolver names by the package's exact name (`modules`,
    /// D-138).
    pub(super) fn render_module(
        &mut self,
        plan: &ModulePlan<'d>,
    ) -> Result<RenderedModule, CompilerFailure> {
        let declaration = plan.declaration;
        let package = declaration.package_name.as_str();
        let ctx = Context::module(plan.file);
        self.imported.clear();
        self.imports.clear();
        self.imports_relative = false;
        self.values_module = Some(String::new());
        let mut out = String::new();
        let re_exported: BTreeSet<&str> = plan.re_exports.iter().map(|one| one.key).collect();
        for (key, symbol) in module_types(declaration) {
            if !exported_as_is(key, symbol, plan.types_only) {
                continue;
            }
            self.record_entry(plan.file, vec![key.clone()], package, Symbol::Type(symbol))?;
            let beside_value = is_beside_value(declaration, key, plan.types_only);
            if re_exported.contains(key.as_str())
                || !beside_value && plan.own.contains_key(symbol.mangled_name.as_str())
            {
                continue;
            }
            // (Beside a value exported as a type alone, both are the module's
            // own, which the value's export gives: declarations of one name
            // are all exported or none is.)
            let scope = if beside_value && exports_type_alone(declaration, key) {
                Scope::Local
            } else {
                Scope::Exported
            };
            self.type_declaration(&mut out, key, symbol, scope, beside_value, &ctx)?;
        }
        for own in plan.own.values() {
            let name = own_name(own.symbol);
            if own.exported {
                self.type_declaration(&mut out, &name, own.symbol, Scope::Exported, false, &ctx)?;
                continue;
            }
            let path: Vec<String> = own
                .namespace
                .iter()
                .chain(std::iter::once(&name))
                .cloned()
                .collect();
            self.charge(path_cost(&path))?;
            self.entries
                .insert_local(plan.file, path, package, Symbol::Type(own.symbol));
            let Some(namespace) = &own.namespace else {
                self.type_declaration(&mut out, &name, own.symbol, Scope::Local, false, &ctx)?;
                continue;
            };
            self.declare_in(&mut out, namespace, &name, own.symbol, &ctx)?;
            out.push_str("import ");
            out.push_str(&own.local);
            out.push_str(" = ");
            out.push_str(namespace);
            out.push('.');
            out.push_str(&name);
            out.push_str(";\n");
        }
        // A type of an encoded key is the hidden global (or the module's
        // own declaration, by its local name), exported under the caller's key
        // only, so no name the renderer made is an export.
        for encoded in &plan.encoded {
            self.within_budget(out.len())?;
            let Encoded {
                key,
                local,
                from,
                type_only,
            } = encoded;
            if let Some(from) = from {
                out.push_str("import ");
                out.push_str(local);
                out.push_str(" = ");
                out.push_str(from);
                out.push_str(";\n");
            }
            // A type-only package's class or enum, and one a package exports
            // as a type alone (CD-039), is exported as a type only.
            if *type_only {
                out.push_str("export type { ");
                out.push_str(local);
                if **local != **key {
                    out.push_str(" as ");
                    names::export_name(&mut out, key);
                }
                out.push_str(" };\n");
            } else {
                export_alias(&mut out, local, key);
            }
        }
        self.re_export(&mut out, plan.file, &plan.re_exports)?;
        if !plan.types_only {
            self.values(&mut out, declaration, (&plan.re_exports, &ctx))?;
        }
        let values = self.values_module.take().filter(|text| !text.is_empty());
        if values.is_some() {
            out.push_str("export type * from ");
            names::string_literal(&mut out, &values_module_name(package));
            out.push_str(";\n");
        }
        // Not an export context: only what is marked `export` is exported.
        let form = if super::is_ambient_module_name(package) && !self.imports_relative {
            ModuleForm::Ambient
        } else {
            ModuleForm::File
        };
        let ambient = form == ModuleForm::Ambient;
        let mut module = String::new();
        if ambient {
            module.push_str("declare module ");
            names::string_literal(&mut module, package);
            module.push_str(" {\n");
        }
        module.push_str("export {};\n");
        module.push_str(&self.imports);
        module.push_str(&out);
        if ambient {
            module.push_str("}\n");
        }
        Ok(RenderedModule {
            text: module,
            form,
            values,
        })
    }

    /// Plans the module file of `declaration`, a non-entry module of a
    /// package test's owner, in `file`, once every package is placed. Its
    /// types are its owner's, which other files name too, so each is
    /// declared once: the module re-exports the place of its mangled name
    /// (a package's export, the owner's included, or a global), or else its
    /// hidden declaration, which it makes the place every file names.
    pub(super) fn place_test_module(
        &mut self,
        file: FileIndex,
        declaration: &'d PackageDeclaration,
    ) -> Result<TestModulePlan<'d>, CompilerFailure> {
        let package = declaration.package_name.as_str();
        let mut types = Vec::new();
        for (key, symbol) in module_types(declaration) {
            let hidden = match self
                .places
                .get(symbol.mangled_name.as_str())
                .and_then(Places::shared)
            {
                None => {
                    self.hide(package, symbol)?;
                    false
                }
                Some(place) => place.path.first().map(String::as_str) == Some(HIDDEN_NAMESPACE),
            };
            if hidden {
                self.rehide(symbol);
            }
            let at = self.pair_home(file, declaration, key, symbol);
            let value = declaration.values.get(key);
            types.push(ReExport {
                key,
                mangled: symbol.mangled_name.as_str(),
                is_merged: at.is_none()
                    && value.is_some_and(|value| value.type_only || names::binding(key) != *key),
                at,
                // (An interface or an alias with no value beside it here is
                // exported as the type it is: its place may be an export
                // with a value of the name.)
                type_only: if is_value_type(symbol) {
                    symbol.type_only
                } else {
                    value.is_none_or(|value| value.type_only)
                },
            });
        }
        Ok(TestModulePlan {
            file,
            declaration,
            types,
        })
    }

    /// Writes the exports `types` of the module of `file`, being rendered:
    /// each an alias of the export that declares it, or, of the place every
    /// file names it by, an import of a package's export or `import <local>
    /// = <path>` of a global.
    fn re_export(
        &mut self,
        out: &mut String,
        file: FileIndex,
        types: &[ReExport<'d>],
    ) -> Result<(), CompilerFailure> {
        for (index, re_export) in types.iter().enumerate() {
            self.within_budget(out.len())?;
            let ReExport {
                key,
                mangled,
                at,
                type_only,
                is_merged,
            } = *re_export;
            if let Some(home) = at {
                let local = self.local_of(home, file)?;
                write_export(out, &local, key, type_only);
                continue;
            }
            // (`place_test_module` placed every type it lists, and a type's
            // home every type.)
            let Some(place) = self.places.get(mangled).and_then(Places::shared) else {
                return Err(CompilerFailure::Internal {
                    stage: CompilerStage::Infer,
                    span: None,
                    message: format!("re_export: the type `{key}` has no place"),
                });
            };
            let merged = is_merged.then(|| names::binding(key));
            let local = if let Some((exporter, exporter_file)) = place.export {
                match &merged {
                    Some(local) => {
                        let exported = place.path.first().cloned().unwrap_or_default();
                        self.import_as(exporter, &exported, local)?;
                        continue;
                    }
                    None => self.import(exporter, exporter_file, mangled)?,
                }
            } else {
                let is_merged = merged.is_some();
                let local = merged.unwrap_or_else(|| format!("{RE_EXPORT_PREFIX}{index}"));
                out.push_str("import ");
                out.push_str(&local);
                out.push_str(" = ");
                if place.path.first().map(String::as_str) != Some(HIDDEN_NAMESPACE) {
                    out.push_str("globalThis.");
                }
                push_path(out, &place.path);
                out.push_str(";\n");
                if is_merged {
                    continue;
                }
                local
            };
            write_export(out, &local, key, type_only);
        }
        Ok(())
    }

    /// The name in the module of `file`, being rendered, of the export
    /// `home`: its own local name, or an import's.
    fn local_of(&mut self, home: Home<'d>, file: FileIndex) -> Result<String, CompilerFailure> {
        if home.file == file {
            return Ok(names::binding(home.key));
        }
        self.import_line(&home.declaration.package_name, home.key)
    }

    /// Writes the values the module of `declaration` exports, each under
    /// its key: declared, or an alias of the export that declares it
    /// ([`Self::choose_homes`]), as a type alone where the package exports it
    /// so (`ValueSymbol::type_only`, CD-103). One that `re_exports` holds a
    /// type of the name of is that alias's too, or is declared beside the
    /// type.
    fn values(
        &mut self,
        out: &mut String,
        declaration: &'d PackageDeclaration,
        (re_exports, ctx): (&[ReExport<'d>], &Context),
    ) -> Result<(), CompilerFailure> {
        let package = declaration.package_name.as_str();
        let exported: BTreeSet<&str> = re_exports
            .iter()
            .filter(|one| one.at.is_some())
            .map(|one| one.key)
            .collect();
        for (name, symbol) in &declaration.values {
            let local = names::binding(name);
            let path = vec![local.clone()];
            self.charge(path_cost(&path))?;
            if symbol.type_only {
                self.entries
                    .insert_local(ctx.file, path, package, Symbol::Value(symbol));
            } else {
                self.entries
                    .insert(ctx.file, path, package, Symbol::Value(symbol));
            }
            if exported.contains(name.as_str()) {
                continue;
            }
            let home = self
                .value_homes
                .get(&exported_value(declaration, name, symbol))
                .copied()
                .filter(|home| !home.is(ctx.file, name) && !declaration.types.contains_key(name))
                .filter(|home| symbol.type_only || home.gives_value());
            if let Some(home) = home {
                self.within_budget(out.len())?;
                // (No star gives a name `default`.)
                if symbol.type_only
                    && home.gives_value()
                    && name != "default"
                    && let Some(values) = &mut self.values_module
                {
                    let written = values.len();
                    write_re_export(values, home, name);
                    let line = values.len().saturating_sub(written);
                    self.charge(line)?;
                    continue;
                }
                let imported = self.local_of(home, ctx.file)?;
                write_export(out, &imported, name, symbol.type_only);
                continue;
            }
            let scope = if local == *name && !symbol.type_only {
                Scope::Exported
            } else {
                Scope::Local
            };
            self.value_declaration(out, &local, symbol, scope, ctx)?;
            if symbol.type_only {
                write_export(out, &local, name, true);
            } else {
                export_alias(out, &local, name);
            }
        }
        Ok(())
    }

    /// The module file of `plan`: its types re-exported from their places
    /// ([`Self::re_export`]), its values declared as a package's are, every
    /// one exported under its key.
    pub(super) fn render_test_module(
        &mut self,
        plan: &TestModulePlan<'d>,
    ) -> Result<String, CompilerFailure> {
        let declaration = plan.declaration;
        let package = declaration.package_name.as_str();
        let ctx = Context::module(plan.file);
        self.imported.clear();
        self.imports.clear();
        self.imports_relative = false;
        self.values_module = None;
        let mut out = String::new();
        self.re_export(&mut out, plan.file, &plan.types)?;
        self.values(&mut out, declaration, (&plan.types, &ctx))?;
        let mut module = String::from("export {};\n");
        module.push_str(&self.imports);
        module.push_str(&out);
        Ok(module)
    }

    /// The global namespace rendered as `local` (see
    /// [`Self::place_namespace`]). Its values only where `values`: a value
    /// is a property of its namespace's object, which a program reaches by
    /// any string (`Temporal[k]`), so a value or namespace under a key that
    /// is no identifier, which upstream names by no identifier either, is
    /// left out, its types kept for the declarations naming them.
    fn namespace(
        &mut self,
        out: &mut String,
        named: NamespaceAt<'d>,
        path: &mut Vec<String>,
        ctx: &Context,
    ) -> Result<(), CompilerFailure> {
        let NamespaceAt {
            package,
            local,
            namespace,
            values,
        } = named;
        deeper(path.len())?;
        if path.is_empty() {
            out.push_str("declare ");
        }
        out.push_str("namespace ");
        out.push_str(&local);
        out.push_str(" {\n");
        path.push(local);
        self.record_entry(
            ctx.file,
            path.clone(),
            package,
            Symbol::Namespace(namespace),
        )?;
        for (key, symbol) in &namespace.types {
            let name = names::binding(key);
            let mut at = path.clone();
            at.push(name.clone());
            self.record_entry(ctx.file, at, package, Symbol::Type(symbol))?;
            let beside_value = values && name == *key && namespace.values.contains_key(key);
            self.type_declaration(out, &name, symbol, Scope::Namespace, beside_value, ctx)?;
        }
        for (name, symbol) in &namespace.values {
            if !values || names::binding(name) != *name {
                continue;
            }
            let mut at = path.clone();
            at.push(name.clone());
            self.record_entry(ctx.file, at, package, Symbol::Value(symbol))?;
            self.value_declaration(out, name, symbol, Scope::Namespace, ctx)?;
        }
        for (key, inner) in &namespace.namespaces {
            let local = names::binding(key);
            let inner_values = values && local == *key;
            let named = NamespaceAt {
                package,
                local,
                namespace: inner,
                values: inner_values,
            };
            self.namespace(out, named, path, ctx)?;
        }
        out.push_str("}\n");
        path.pop();
        Ok(())
    }

    // ---- declarations -------------------------------------------------

    fn value_declaration(
        &mut self,
        out: &mut String,
        name: &str,
        symbol: &ValueSymbol,
        scope: Scope,
        ctx: &Context,
    ) -> Result<(), CompilerFailure> {
        self.within_budget(out.len())?;
        match &symbol.kind {
            // Each signature (`ValueKind::function_signatures`: its own,
            // then its overloads, as TypeScript's overloads, INT-091).
            ValueKind::Function {
                generics,
                params,
                ret,
                type_predicate,
                overloads,
                ..
            } => {
                let own = (generics, params, ret, type_predicate.as_ref());
                let others = overloads.iter().map(|overload| {
                    (
                        &overload.generics,
                        &overload.params,
                        &overload.ret,
                        overload.predicate.as_ref(),
                    )
                });
                for (index, (generics, params, ret, predicate)) in
                    std::iter::once(own).chain(others).enumerate()
                {
                    if index > 0 {
                        out.push_str(";\n");
                        self.within_budget(out.len())?;
                    }
                    out.push_str(scope.value_prefix());
                    out.push_str("function ");
                    out.push_str(name);
                    self.function_signature(out, generics, params, ret, predicate, ctx)?;
                }
            }
            ValueKind::Let { ty, .. } | ValueKind::Const { ty, .. } => {
                out.push_str(scope.value_prefix());
                out.push_str(if matches!(symbol.kind, ValueKind::Let { .. }) {
                    "let "
                } else {
                    "const "
                });
                out.push_str(name);
                out.push_str(": ");
                self.ty(out, ty, ctx, Position::Top, 0)?;
            }
        }
        out.push_str(";\n");
        Ok(())
    }

    /// The declaration of the type `symbol` as `name`; `beside_value` where
    /// its scope declares a value of the name too.
    fn type_declaration(
        &mut self,
        out: &mut String,
        name: &str,
        symbol: &TypeSymbol,
        scope: Scope,
        beside_value: bool,
        ctx: &Context,
    ) -> Result<(), CompilerFailure> {
        self.within_budget(out.len())?;
        let depth = self.generics.len();
        let result = if beside_value && matches!(symbol.kind, TypeKind::Class { .. }) {
            self.class_interface(out, name, symbol, scope, ctx)
        } else {
            self.type_declaration_in_scope(out, name, symbol, scope, ctx, depth)
        };
        self.leave_generics(depth);
        result
    }

    /// The name, in `globalThis`, of the base `extends` of a class that
    /// [`Self::class_interface`] writes: the base's own where it is a class of
    /// no type parameter in the global scope (`Error`, `RangeError`'s), as
    /// TypeScript's library names it, else its alias ([`Self::base_alias`]).
    /// Over an alias TypeScript gives an interface a `this` type, and with it
    /// other messages than its library's.
    fn class_interface_base(
        &mut self,
        extends: &submilli_front_end::ClassExtends,
    ) -> Result<Option<String>, CompilerFailure> {
        if extends.args.is_empty()
            && let Some(place) = self
                .places
                .get(extends.parent.as_str())
                .and_then(Places::shared)
            && place.export.is_none()
            && matches!(place.target.kind, TypeKind::Class { .. })
            && arity(place.target) == Some(0)
        {
            let mut name = String::new();
            push_path(&mut name, &place.path);
            return Ok(Some(name));
        }
        self.base_alias(&extends.parent, extends.args.len())
    }

    /// A class beside a value of its name (the prelude's `RegExp` beside
    /// its `RegExpConstructor` binding, SUB-2580) as TypeScript's library
    /// declares it, an interface of the instance's public members beside
    /// the value (`interface RegExp { … }`, `declare var RegExp:
    /// RegExpConstructor`): a class and a value of one name are duplicates
    /// (TS2300), and the value constructs. A property with accessors is
    /// its field's property, as the library writes it (`readonly source:
    /// string`, `lastIndex: number`); the class's constructor and statics
    /// are the value's.
    fn class_interface(
        &mut self,
        out: &mut String,
        name: &str,
        symbol: &TypeSymbol,
        scope: Scope,
        ctx: &Context,
    ) -> Result<(), CompilerFailure> {
        let TypeKind::Class {
            generics,
            fields,
            methods,
            method_visibility,
            accessors,
            extends,
            ..
        } = &symbol.kind
        else {
            return Ok(());
        };
        self.enter_generics(generics);
        out.push_str(scope.type_prefix());
        out.push_str("interface ");
        out.push_str(name);
        self.type_parameters(out, generics, ctx, 0)?;
        if let Some(extends) = extends
            && let Some(base) = self.class_interface_base(extends)?
        {
            out.push_str(" extends globalThis.");
            out.push_str(&base);
            self.type_arguments(out, &extends.args, ctx, 0)?;
        }
        out.push_str(" {\n");
        for (field, sig) in fields {
            if sig.visibility != Visibility::Public || sig.private_name {
                continue;
            }
            let member = class_member_name(field);
            if sig.method
                && let Type::Function { .. } = &sig.ty
            {
                self.function_member(out, &member, true, &sig.ty, ctx)?;
            } else {
                self.property(out, &member, sig.readonly, sig.optional, &sig.ty, ctx)?;
            }
        }
        for accessor in accessors {
            if fields.contains_key(accessor.name()) || accessor.private_name() {
                continue;
            }
            match accessor {
                AccessorSig::Getter { name, ret_ty, .. } => {
                    out.push_str("get ");
                    out.push_str(&class_member_name(name));
                    out.push_str("(): ");
                    self.ty(out, ret_ty, ctx, Position::Top, 0)?;
                    out.push_str(";\n");
                }
                AccessorSig::Setter { name, param, .. } => {
                    out.push_str("set ");
                    out.push_str(&class_member_name(name));
                    self.parameters(out, std::slice::from_ref(param), ctx)?;
                    out.push_str(";\n");
                }
            }
        }
        for (method, sig) in methods {
            if sig.private_name || visibility_of(method_visibility, method) != Visibility::Public {
                continue;
            }
            self.member(out, &class_member_name(method), sig, ctx)?;
        }
        out.push_str("}\n");
        Ok(())
    }

    /// [`Self::type_declaration`] with its type parameters in scope, which
    /// are entered past `depth` (and left for a class's static members,
    /// which TypeScript does not let name them).
    fn type_declaration_in_scope(
        &mut self,
        out: &mut String,
        name: &str,
        symbol: &TypeSymbol,
        scope: Scope,
        ctx: &Context,
        depth: usize,
    ) -> Result<(), CompilerFailure> {
        if let TypeKind::Interface { generics, .. }
        | TypeKind::Alias { generics, .. }
        | TypeKind::Class { generics, .. } = &symbol.kind
        {
            self.enter_generics(generics);
        }
        match &symbol.kind {
            TypeKind::Interface {
                extends,
                generics,
                methods,
                call,
                construct,
                properties,
                index,
                more_indexes,
                ..
            } => {
                out.push_str(scope.type_prefix());
                out.push_str("interface ");
                out.push_str(name);
                if matches!(scope, Scope::Global) && name == ITERABLE && generics.len() == 1 {
                    // The pin's iteration protocol exists only with a global
                    // `Iterable` of three type parameters
                    // (`getGlobalIterableType`); the two it adds are unused.
                    out.push('<');
                    self.type_parameter_list(out, generics, ctx, 0)?;
                    out.push_str(ITERABLE_PIN_PARAMETERS);
                    out.push('>');
                } else {
                    self.type_parameters(out, generics, ctx, 0)?;
                }
                self.interface_bases(out, extends, ctx)?;
                out.push_str(" {\n");
                for (property, sig) in properties {
                    let written = property_written(property);
                    self.property(out, &written, sig.readonly, sig.optional, &sig.ty, ctx)?;
                }
                for index in submilli_front_end::stored_index_signatures(index, more_indexes) {
                    self.index_signature(out, index, ctx)?;
                }
                for (method, sig) in methods {
                    if matches!(scope, Scope::Global) && is_checker_typed(name, method) {
                        continue;
                    }
                    self.method(out, method, sig, ctx)?;
                }
                // The call and construct signatures (SUB-1524), each with its
                // overloads, apart from every method, as TypeScript's are.
                if let Some(call) = call {
                    self.signatures(out, "", call, ctx)?;
                }
                if let Some(construct) = construct {
                    self.signatures(out, "new ", construct, ctx)?;
                }
                out.push_str("}\n");
            }
            TypeKind::Alias { generics, ty, .. } => {
                out.push_str(scope.type_prefix());
                out.push_str("type ");
                out.push_str(name);
                self.type_parameters(out, generics, ctx, 0)?;
                out.push_str(" = ");
                if self.reaches_circular(ty, ctx)? {
                    // TypeScript would resolve it to `any`; upstream relates
                    // nothing to it.
                    let key = Unknown::Circular(symbol.mangled_name.as_str().to_string());
                    self.placeholder(out, key, generics.len());
                    if !generics.is_empty() {
                        out.push('<');
                        generic_names(out, generics);
                        out.push('>');
                    }
                } else {
                    self.ty(out, ty, ctx, Position::Top, 0)?;
                }
                out.push_str(";\n");
            }
            TypeKind::NumberEnum { variants, .. } => {
                out.push_str(scope.value_prefix());
                out.push_str("enum ");
                out.push_str(name);
                out.push_str(" {\n");
                for (variant, value) in variants {
                    names::property_name(out, variant);
                    out.push_str(" = ");
                    names::number_expression(out, *value);
                    out.push_str(",\n");
                }
                out.push_str("}\n");
            }
            TypeKind::StringEnum { variants, .. } => {
                out.push_str(scope.value_prefix());
                out.push_str("enum ");
                out.push_str(name);
                out.push_str(" {\n");
                for (variant, value) in variants {
                    names::property_name(out, variant);
                    out.push_str(" = ");
                    names::literal_string(out, value);
                    out.push_str(",\n");
                }
                out.push_str("}\n");
            }
            TypeKind::Class {
                generics,
                fields,
                methods,
                method_visibility,
                accessors,
                constructor,
                constructor_visibility,
                statics,
                static_visibility,
                static_fields,
                static_accessors,
                extends,
                ..
            } => {
                out.push_str(scope.value_prefix());
                // A class declared abstract (CD-043), or of an abstract
                // member (the pin's TS1253 otherwise, CD-023, CD-030), is
                // abstract: no `new` constructs it. So is one that inherits
                // an abstract member it does not implement (the pin's
                // TS2515 otherwise): a declaration written before
                // `abstract_class` says it by its chain alone.
                if symbol.kind.is_abstract_class() || self.inherits_unimplemented_abstract(symbol) {
                    out.push_str("abstract ");
                }
                out.push_str("class ");
                out.push_str(name);
                self.type_parameters(out, generics, ctx, 0)?;
                if let Some(extends) = extends {
                    self.extends_clause(out, &extends.parent, &extends.args, ctx)?;
                }
                out.push_str(" {\n");
                // A class's private names (`#x`) are no part of its
                // TypeScript surface; TypeScript's declaration emit writes
                // the one `#private;` that keeps the class nominal (SUB-2503),
                // of a private name the class declares: not of an
                // auto-accessor's storage, which its emit leaves out
                // (I-644).
                if has_declared_private_names(&symbol.kind) {
                    out.push_str("#private;\n");
                }
                visibility(out, *constructor_visibility);
                out.push_str("constructor");
                self.parameters(out, constructor, ctx)?;
                out.push_str(";\n");
                let accessor_names: BTreeSet<&str> = accessors
                    .iter()
                    .map(|accessor| match accessor {
                        AccessorSig::Getter { name, .. } | AccessorSig::Setter { name, .. } => {
                            name.as_str()
                        }
                    })
                    .collect();
                for (field, sig) in fields {
                    // A built-in class's internal slot (`[[MapData]]`) is no
                    // part of its TypeScript surface (SUB-2592).
                    if accessor_names.contains(field.as_str())
                        || sig.private_name
                        || is_internal_slot(symbol.mangled_name.as_str(), field, sig)
                    {
                        continue;
                    }
                    visibility(out, sig.visibility);
                    if sig.abstract_property {
                        out.push_str("abstract ");
                    }
                    let member = class_member_name(field);
                    if sig.method
                        && let Type::Function { .. } = &sig.ty
                    {
                        self.function_member(out, &member, true, &sig.ty, ctx)?;
                    } else {
                        self.property(out, &member, sig.readonly, sig.optional, &sig.ty, ctx)?;
                    }
                }
                // An accessor's visibility is its property's (`FieldSig`).
                for accessor in accessors {
                    let (AccessorSig::Getter { name, .. } | AccessorSig::Setter { name, .. }) =
                        accessor;
                    if accessor.private_name() {
                        continue;
                    }
                    visibility(
                        out,
                        fields
                            .get(name)
                            .map_or(Visibility::Public, |field| field.visibility),
                    );
                    if accessor.abstract_member() {
                        out.push_str("abstract ");
                    }
                    match accessor {
                        AccessorSig::Getter { name, ret_ty, .. } => {
                            out.push_str("get ");
                            out.push_str(&class_member_name(name));
                            out.push_str("(): ");
                            self.ty(out, ret_ty, ctx, Position::Top, 0)?;
                            out.push_str(";\n");
                        }
                        AccessorSig::Setter { name, param, .. } => {
                            out.push_str("set ");
                            out.push_str(&class_member_name(name));
                            self.parameters(out, std::slice::from_ref(param), ctx)?;
                            out.push_str(";\n");
                        }
                    }
                }
                // Each signature of an overloaded method carries the
                // modifiers (TS2385 where they differ).
                for (method, sig) in methods {
                    if sig.private_name {
                        continue;
                    }
                    let mut written = String::new();
                    visibility(&mut written, visibility_of(method_visibility, method));
                    if sig.abstract_member {
                        written.push_str("abstract ");
                    }
                    written.push_str(&class_member_name(method));
                    self.member(out, &written, sig, ctx)?;
                }
                // A static member has no instance, so no class type
                // parameter: one it names is unbound (`unknown`). The names
                // still shadow there, for TypeScript (TS2302), so a module's
                // own type of such a name is written otherwise.
                self.leave_generics(depth);
                self.shadow_on(generics);
                let above = self.statics_above(symbol);
                let rendered = self.statics(
                    out,
                    (static_fields, statics, static_visibility),
                    static_accessors,
                    &above,
                    ctx,
                );
                self.shadow_off(generics);
                rendered?;
                out.push_str("}\n");
            }
        }
        Ok(())
    }

    /// A class's static fields and methods, then its static accessors'
    /// halves (`static get x(): T;`, `static set x(v: T);`, CD-038), each
    /// with its visibility. One the class lists though it inherits it
    /// (`inherited_from`, CD-046) is left to the class that declares it, up
    /// the `extends` chain, where one there declares it (`above`,
    /// [`Self::statics_above`]): the checker finds it there, with that
    /// class's visibility and optional property.
    fn statics(
        &mut self,
        out: &mut String,
        (static_fields, statics, static_visibility): (
            &BTreeMap<String, FieldSig>,
            &BTreeMap<String, MethodSig>,
            &BTreeMap<String, Visibility>,
        ),
        static_accessors: &[StaticAccessorSig],
        above: &BTreeSet<&str>,
        ctx: &Context,
    ) -> Result<(), CompilerFailure> {
        let is_left_out = |name: &str, inherited_from: &Option<MangledName>| {
            inherited_from.is_some() && above.contains(name)
        };
        for (field, sig) in static_fields {
            if sig.private_name || is_left_out(field, &sig.inherited_from) {
                continue;
            }
            visibility(out, sig.visibility);
            out.push_str("static ");
            let member = class_member_name(field);
            self.property(out, &member, sig.readonly, sig.optional, &sig.ty, ctx)?;
        }
        // Each signature of an overloaded static method is `static` (and
        // carries its visibility).
        for (method, sig) in statics {
            if sig.private_name || is_left_out(method, &sig.inherited_from) {
                continue;
            }
            let mut written = String::new();
            visibility(&mut written, visibility_of(static_visibility, method));
            written.push_str("static ");
            written.push_str(&class_member_name(method));
            self.member(out, &written, sig, ctx)?;
        }
        for half in static_accessors {
            if half.accessor.private_name()
                || is_left_out(half.accessor.name(), &half.inherited_from)
            {
                continue;
            }
            visibility(out, half.visibility);
            match &half.accessor {
                AccessorSig::Getter { name, ret_ty, .. } => {
                    out.push_str("static get ");
                    out.push_str(&class_member_name(name));
                    out.push_str("(): ");
                    self.ty(out, ret_ty, ctx, Position::Top, 0)?;
                    out.push_str(";\n");
                }
                AccessorSig::Setter { name, param, .. } => {
                    out.push_str("static set ");
                    out.push_str(&class_member_name(name));
                    self.parameters(out, std::slice::from_ref(param), ctx)?;
                    out.push_str(";\n");
                }
            }
        }
        Ok(())
    }

    /// Marks the type parameters `names` as shadowing a module's own
    /// declaration of their name.
    fn shadow_on(&mut self, names: &[String]) {
        for name in names {
            self.shadow_name(&names::binding(name));
        }
    }

    /// Unmarks what [`Self::shadow_on`] marked for `names`.
    fn shadow_off(&mut self, names: &[String]) {
        for name in names {
            self.unshadow_name(&names::binding(name));
        }
    }

    /// Marks `written`, a name as the source writes it, as shadowing a
    /// module's own declaration of the name.
    fn shadow_name(&mut self, written: &str) {
        if let Some(&id) = self.name_ids.get(written) {
            let count = self.shadowed_names.entry(id).or_insert(0);
            *count = count.saturating_add(1);
        }
    }

    /// Unmarks what [`Self::shadow_name`] marked for `written`.
    fn unshadow_name(&mut self, written: &str) {
        if let Some(&id) = self.name_ids.get(written)
            && let Some(count) = self.shadowed_names.get_mut(&id)
        {
            *count = count.saturating_sub(1);
            if *count == 0 {
                self.shadowed_names.remove(&id);
            }
        }
    }

    /// `<prefix><signature>;` of each of a method's signatures, in their
    /// order (`MethodSig::signatures`: its own, then its overloads), as
    /// TypeScript's overloads.
    fn signatures(
        &mut self,
        out: &mut String,
        prefix: &str,
        sig: &MethodSig,
        ctx: &Context,
    ) -> Result<(), CompilerFailure> {
        let signatures = std::iter::once((&sig.generics, &sig.params, &sig.ret, &sig.predicate))
            .chain(sig.overloads.iter().map(|overload| {
                (
                    &overload.generics,
                    &overload.params,
                    &overload.ret,
                    &overload.predicate,
                )
            }));
        for (generics, params, ret, predicate) in signatures {
            out.push_str(prefix);
            self.function_signature(out, generics, params, ret, predicate.as_ref(), ctx)?;
            out.push_str(";\n");
        }
        Ok(())
    }

    /// A read-only property, for a declaration the internal file derives.
    pub(super) fn readonly_property(
        &mut self,
        out: &mut String,
        name: &str,
        optional: bool,
        ty: &Type,
        ctx: &Context,
    ) -> Result<(), CompilerFailure> {
        self.property(out, &property_written(name), true, optional, ty, ctx)
    }

    /// A method, for a declaration the internal file derives.
    pub(super) fn method_of(
        &mut self,
        out: &mut String,
        name: &str,
        sig: &MethodSig,
        ctx: &Context,
    ) -> Result<(), CompilerFailure> {
        self.method(out, name, sig, ctx)
    }

    fn method(
        &mut self,
        out: &mut String,
        name: &str,
        sig: &MethodSig,
        ctx: &Context,
    ) -> Result<(), CompilerFailure> {
        let mut written = String::new();
        names::property_name(&mut written, name);
        self.member(out, &written, sig, ctx)
    }

    /// A method whose name is `written` as source.
    fn member(
        &mut self,
        out: &mut String,
        written: &str,
        sig: &MethodSig,
        ctx: &Context,
    ) -> Result<(), CompilerFailure> {
        let mut prefix = String::from(written);
        if sig.optional {
            prefix.push('?');
        }
        self.signatures(out, &prefix, sig, ctx)
    }

    /// A property whose name is `written` as source.
    fn property(
        &mut self,
        out: &mut String,
        written: &str,
        readonly: bool,
        optional: bool,
        ty: &Type,
        ctx: &Context,
    ) -> Result<(), CompilerFailure> {
        if readonly {
            out.push_str("readonly ");
        }
        out.push_str(written);
        if optional {
            out.push('?');
        }
        out.push_str(": ");
        self.ty(out, ty, ctx, Position::Top, 0)?;
        out.push_str(";\n");
        Ok(())
    }

    fn index_signature(
        &mut self,
        out: &mut String,
        index: &IndexSignature,
        ctx: &Context,
    ) -> Result<(), CompilerFailure> {
        self.index_member(out, index, ctx, 0)?;
        out.push('\n');
        Ok(())
    }

    /// `[key: K]: V;` of an index signature. One whose key TypeScript takes
    /// for no index (`isValidIndexKeyType`; it would drop the signature, and
    /// the library is not checked) is a member of a reserved name whose type
    /// is an unknown type of the key and value types: nothing but the type
    /// itself is assignable to it, as upstream relates nothing to a
    /// signature it cannot index by.
    fn index_member(
        &mut self,
        out: &mut String,
        index: &IndexSignature,
        ctx: &Context,
        depth: usize,
    ) -> Result<(), CompilerFailure> {
        if !is_index_key(&index.key) {
            out.push_str("readonly [");
            out.push_str(INVALID_INDEX_MEMBER);
            out.push_str("]: ");
            self.placeholder(out, Unknown::InvalidIndex, 2);
            out.push('<');
            self.ty(out, &index.key, ctx, Position::Top, depth)?;
            out.push_str(", ");
            self.ty(out, &index.value, ctx, Position::Top, depth)?;
            out.push_str(">;");
            return Ok(());
        }
        if index.readonly {
            out.push_str("readonly ");
        }
        out.push_str("[key: ");
        self.index_key(out, &index.key, ctx, depth)?;
        out.push_str("]: ");
        self.ty(out, &index.value, ctx, Position::Top, depth)?;
        out.push(';');
        Ok(())
    }

    /// An index key [`is_index_key`] admits, its aliases and refinements
    /// written as their bodies: a reference to an alias would index only
    /// where it resolves to a key, and TypeScript would drop the signature
    /// silently where it does not.
    fn index_key(
        &mut self,
        out: &mut String,
        key: &Type,
        ctx: &Context,
        depth: usize,
    ) -> Result<(), CompilerFailure> {
        let depth = deeper(depth)?;
        match key {
            Type::Alias { ty, .. } => self.index_key(out, ty, ctx, depth),
            Type::Refined { original, .. } => self.index_key(out, original, ctx, depth),
            Type::Union(members) => {
                for (index, member) in members.iter().enumerate() {
                    if index > 0 {
                        out.push_str(" | ");
                    }
                    self.index_key(out, member, ctx, depth)?;
                }
                Ok(())
            }
            other => self.ty(out, other, ctx, Position::Member, depth),
        }
    }

    /// `<G>(params): ret` of a declared function or method.
    fn function_signature(
        &mut self,
        out: &mut String,
        generics: &GenericParameters,
        params: &[Param],
        ret: &Type,
        predicate: Option<&TypePredicate>,
        ctx: &Context,
    ) -> Result<(), CompilerFailure> {
        // Entered first: a bound may name any of them (`U extends T`).
        let depth = self.enter_generics(generics);
        let result = self
            .type_parameters(out, generics, ctx, 0)
            .and_then(|()| self.parameters(out, params, ctx))
            .and_then(|names| {
                out.push_str(": ");
                self.return_type(out, ret, predicate, &names, ctx, 0)
            });
        self.leave_generics(depth);
        result
    }

    /// `(params)`, and the names given to them. A parameter a call may
    /// leave out (`Param::is_omittable`: optional, or with a default) is
    /// optional.
    fn parameters(
        &mut self,
        out: &mut String,
        params: &[Param],
        ctx: &Context,
    ) -> Result<Vec<String>, CompilerFailure> {
        out.push('(');
        let mut given = Vec::with_capacity(params.len());
        let mut taken: BTreeSet<String> = BTreeSet::new();
        for (index, param) in params.iter().enumerate() {
            if index > 0 {
                out.push_str(", ");
            }
            if param.rest {
                out.push_str("...");
            }
            // The caller's name where it binds nothing of the renderer's
            // (a reserved name, `globalThis`) and is new, else a reserved one.
            let usable = names::is_binding_name(&param.name)
                && !param.name.starts_with(names::RESERVED_PREFIX)
                && param.name != "globalThis"
                && !taken.contains(&param.name);
            let name = if usable {
                param.name.clone()
            } else {
                format!("{PARAMETER_PREFIX}{index}")
            };
            taken.insert(name.clone());
            out.push_str(&name);
            if param.is_omittable() && !param.rest {
                out.push('?');
            }
            out.push_str(": ");
            self.ty(out, &param.ty, ctx, Position::Top, 0)?;
            given.push(name);
        }
        out.push(')');
        Ok(given)
    }

    fn return_type(
        &mut self,
        out: &mut String,
        ret: &Type,
        predicate: Option<&TypePredicate>,
        names: &[String],
        ctx: &Context,
        depth: usize,
    ) -> Result<(), CompilerFailure> {
        let subject = predicate.and_then(|predicate| {
            // (`this is T`, `asserts this is T`, `asserts this`: CD-037.)
            if predicate.subject.is_this() {
                return Some(("this", &predicate.asserted_type));
            }
            let index = usize::try_from(predicate.parameter_index).ok()?;
            Some((names.get(index)?.as_str(), &predicate.asserted_type))
        });
        // `x is T`, `asserts x is T` or `asserts x` (CD-012).
        match (subject, predicate.map(|predicate| predicate.kind)) {
            (Some((name, _)), Some(PredicateKind::AssertsTruthy)) => {
                out.push_str("asserts ");
                out.push_str(name);
                Ok(())
            }
            (Some((name, asserted)), kind) => {
                if kind == Some(PredicateKind::Asserts) {
                    out.push_str("asserts ");
                }
                out.push_str(name);
                out.push_str(" is ");
                self.ty(out, asserted, ctx, Position::Top, depth)
            }
            (None, _) => self.ty(out, ret, ctx, Position::Top, depth),
        }
    }

    /// A property whose type is a function, written as a method; `optional`
    /// for a class's bodyless optional method (`FieldSig.method`).
    fn function_member(
        &mut self,
        out: &mut String,
        written: &str,
        optional: bool,
        ty: &Type,
        ctx: &Context,
    ) -> Result<(), CompilerFailure> {
        out.push_str(written);
        if optional {
            out.push('?');
        }
        self.function_type(out, ty, ctx, ":", 0)?;
        out.push_str(";\n");
        Ok(())
    }

    // ---- types --------------------------------------------------------

    /// `ty` at `position`.
    pub(super) fn ty(
        &mut self,
        out: &mut String,
        ty: &Type,
        ctx: &Context,
        position: Position,
        depth: usize,
    ) -> Result<(), CompilerFailure> {
        let depth = deeper(depth)?;
        self.within_budget(out.len())?;
        match ty {
            Type::Number => out.push_str("number"),
            Type::NumberLiteral(value) => names::number_literal_type(out, value.0),
            Type::BigInt => out.push_str("bigint"),
            // A text no bigint literal holds widens, as a non-finite number.
            Type::BigIntLiteral(value) if names::is_bigint_text(value) => {
                out.push_str(value);
                out.push('n');
            }
            Type::BigIntLiteral(_) => out.push_str("bigint"),
            Type::String => out.push_str("string"),
            Type::StringLiteral(value) => names::literal_string(out, value),
            // One whose substitution TypeScript rejects would be `string`;
            // upstream relates nothing to it: an unknown type, branded a
            // string so that a template around it stays one.
            Type::TemplateLiteral { substitutions, .. }
                if !self.takes_substitutions(substitutions, ctx, depth)? =>
            {
                out.push('(');
                self.placeholder(out, Unknown::InvalidTemplate, substitutions.len());
                self.type_arguments(out, substitutions, ctx, depth)?;
                out.push_str(" & string)");
            }
            Type::TemplateLiteral {
                parts,
                substitutions,
            } => {
                out.push('`');
                for (index, part) in parts.iter().enumerate() {
                    names::template_text(out, part);
                    if let Some(substitution) = substitutions.get(index) {
                        out.push_str("${");
                        self.ty(out, substitution, ctx, Position::Top, depth)?;
                        out.push('}');
                    }
                }
                out.push('`');
            }
            Type::Uint8Array => out.push_str("globalThis.Uint8Array"),
            Type::Boolean => out.push_str("boolean"),
            Type::BooleanLiteral(value) => out.push_str(if *value { "true" } else { "false" }),
            Type::Null => out.push_str("null"),
            Type::Undefined => out.push_str("undefined"),
            Type::Void => out.push_str("void"),
            Type::Unknown => out.push_str("unknown"),
            // Upstream's poison accepts every value without a diagnostic;
            // a published declaration never holds it.
            Type::Error => out.push_str("any"),
            Type::Never => out.push_str("never"),
            Type::NonPrimitive => out.push_str("object"),
            // A name the `extends` clause around it declares.
            Type::TypeVar(name) if self.is_infer(name) => self.infer_name(out, name, position),
            // A type variable no declaration around it declares means nothing
            // a program may use: `unknown`, which upstream's unbound
            // variable is as much.
            Type::TypeVar(name) | Type::GenericParam { name, .. } => {
                if self.in_scope.contains_key(name) {
                    out.push_str(&names::binding(name));
                } else {
                    out.push_str("unknown");
                }
            }
            Type::Refined { original, .. } => self.ty(out, original, ctx, position, depth)?,
            // The type operators that stay generic (CD-004), present only
            // while they mention a type parameter: TypeScript's own syntax.
            Type::Mapped {
                key,
                constraint,
                name,
                template,
                optional,
                readonly,
            } => self.mapped(
                out,
                Mapped {
                    key,
                    constraint,
                    name: name.as_deref(),
                    template,
                    optional: *optional,
                    readonly: *readonly,
                },
                ctx,
                depth,
            )?,
            Type::Conditional {
                check,
                extends,
                infers,
                infer_constraints,
                true_ty,
                false_ty,
            } => {
                // It binds looser than a union, an intersection or an array.
                let wrap = position != Position::Top;
                if wrap {
                    out.push('(');
                }
                self.ty(out, check, ctx, Position::Member, depth)?;
                out.push_str(" extends ");
                self.enter_infers(out.len(), infers, infer_constraints, ctx, depth)?;
                let extended = self.extends_type(out, extends, infers, ctx, depth);
                self.leave_infers(infers);
                extended?;
                out.push_str(" ? ");
                // The `infer` names are in scope in the true branch only.
                let scope = self.enter_generics(infers);
                let written = self.ty(out, true_ty, ctx, Position::Top, depth);
                self.leave_generics(scope);
                written?;
                out.push_str(" : ");
                self.ty(out, false_ty, ctx, Position::Top, depth)?;
                if wrap {
                    out.push(')');
                }
            }
            // A union, function or conditional member is wrapped, as in an
            // array; the whole binds tighter than a union.
            Type::Intersection(members) => {
                let wrap = position == Position::Element;
                if wrap {
                    out.push('(');
                }
                for (index, member) in members.iter().enumerate() {
                    if index > 0 {
                        out.push_str(" & ");
                    }
                    self.ty(out, member, ctx, Position::Element, depth)?;
                }
                if wrap {
                    out.push(')');
                }
            }
            // `keyof T` and `T[K]` over a type parameter (upstream's
            // `KeyOf` and `IndexedAccess`, present only while an operand
            // mentions one): TypeScript's own operators. The operand of
            // `keyof` and the object of `T[K]` bind as an array element
            // does, so a union or function there is wrapped.
            Type::KeyOf(operand) => {
                let wrap = position == Position::Element;
                if wrap {
                    out.push('(');
                }
                out.push_str("keyof ");
                self.ty(out, operand, ctx, Position::Element, depth)?;
                if wrap {
                    out.push(')');
                }
            }
            Type::IndexedAccess { object, index } => {
                self.ty(out, object, ctx, Position::Element, depth)?;
                out.push('[');
                self.ty(out, index, ctx, Position::Top, depth)?;
                out.push(']');
            }
            Type::Function { .. } => {
                let wrap = position != Position::Top;
                if wrap {
                    out.push('(');
                }
                self.function_type(out, ty, ctx, " =>", depth)?;
                if wrap {
                    out.push(')');
                }
            }
            Type::Object {
                fields,
                index,
                more_indexes,
            } => {
                let signatures: Vec<&IndexSignature> =
                    submilli_front_end::stored_index_signatures(index, more_indexes).collect();
                // `{ fields } & { [key in string]: V }` binds looser than `[]`.
                let wrap =
                    position == Position::Element && is_intersection_of_mapped(fields, &signatures);
                if wrap {
                    out.push('(');
                }
                self.object_type(out, fields, &signatures, ctx, depth)?;
                if wrap {
                    out.push(')');
                }
            }
            Type::Array(element) => {
                self.ty(out, element, ctx, Position::Element, depth)?;
                out.push_str("[]");
            }
            Type::Tuple(tuple) => {
                out.push('[');
                // (A variadic tuple's element, `[string, ...U, boolean]`, is
                // written at its position, the elements before it optional
                // from its required prefix's end, INT-091.)
                let required = tuple.required_prefix_len();
                let variadic = tuple
                    .variadic
                    .as_ref()
                    .map(|variadic| (tuple.fixed_prefix_len(), variadic.ty.as_ref()));
                let mut written = false;
                for (index, element) in tuple.elements.iter().enumerate() {
                    if let Some((at, spread)) = variadic
                        && at == index
                    {
                        if written {
                            out.push_str(", ");
                        }
                        out.push_str("...");
                        self.ty(out, spread, ctx, Position::Element, depth)?;
                        written = true;
                    }
                    if written {
                        out.push_str(", ");
                    }
                    written = true;
                    let optional = index >= required && variadic.is_none_or(|(at, _)| index < at);
                    self.ty(
                        out,
                        element,
                        ctx,
                        if optional {
                            Position::Element
                        } else {
                            Position::Top
                        },
                        depth,
                    )?;
                    if optional {
                        out.push('?');
                    }
                }
                if let Some((at, spread)) = variadic
                    && at >= tuple.elements.len()
                {
                    if written {
                        out.push_str(", ");
                    }
                    out.push_str("...");
                    self.ty(out, spread, ctx, Position::Element, depth)?;
                }
                out.push(']');
            }
            Type::Readonly(inner) => match self.readonly_target(inner) {
                ReadonlyTarget::Array(collection) => {
                    let wrap = position == Position::Element;
                    if wrap {
                        out.push('(');
                    }
                    out.push_str("readonly ");
                    self.ty(out, collection, ctx, Position::Top, depth)?;
                    if wrap {
                        out.push(')');
                    }
                }
                // A read-only collection (`readonly_collection`): its view.
                ReadonlyTarget::View(view, args) => {
                    out.push_str("globalThis.");
                    out.push_str(view);
                    self.type_arguments(out, args, ctx, depth)?;
                }
                // A view the internal file does not declare, or not with
                // these arguments, or a generic alias's body, is unknown:
                // not the mutable type, which would accept the writes
                // upstream rejects.
                ReadonlyTarget::Unknown(key, args) => {
                    let key = key.map_or(Unknown::ReadonlyPastDepth, |key| {
                        Unknown::ReadonlyView(key.to_string())
                    });
                    self.placeholder(out, key, args.len());
                    self.type_arguments(out, args, ctx, depth)?;
                }
                // Upstream wraps nothing else; `readonly` forbids writes only.
                ReadonlyTarget::Itself => self.ty(out, inner, ctx, position, depth)?,
            },
            Type::InterfaceRef { mangled, args, .. }
            | Type::ClassRef { mangled, args, .. }
            | Type::AliasRef { mangled, args, .. } => {
                self.reference(out, mangled, args, ctx, depth)?;
            }
            Type::Alias {
                mangled, args, ty, ..
            } => {
                if self.declares_body(mangled, args, ty, ctx)? {
                    self.reference(out, mangled, args, ctx, depth)?;
                } else {
                    // An alias no package declares, or one whose declaration
                    // is another body: the body it carries is at hand, and
                    // upstream reads it (`Type::peel`).
                    self.ty(out, ty, ctx, position, depth)?;
                }
            }
            Type::NumberEnum {
                mangled, member, ..
            } => {
                let member = member.as_ref().map(|member| &member.name);
                self.enum_type(out, mangled, member, ctx, depth)?;
            }
            Type::StringEnum {
                mangled, member, ..
            } => {
                let member = member.as_ref().map(|member| &member.name);
                self.enum_type(out, mangled, member, ctx, depth)?;
            }
            // No member: no value.
            Type::Union(members) if members.is_empty() => out.push_str("never"),
            Type::Union(members) => {
                let wrap = position == Position::Element;
                if wrap {
                    out.push('(');
                }
                for (index, member) in members.iter().enumerate() {
                    if index > 0 {
                        out.push_str(" | ");
                    }
                    self.ty(out, member, ctx, Position::Member, depth)?;
                }
                if wrap {
                    out.push(')');
                }
            }
        }
        Ok(())
    }

    /// Whether the declaration `ctx` names for the alias `mangled` is an
    /// alias whose body, with `args` for its type parameters, is `body`: so
    /// that a reference to it means what the reference carries.
    fn declares_body(
        &self,
        mangled: &MangledName,
        args: &[Type],
        body: &Type,
        ctx: &Context,
    ) -> Result<bool, CompilerFailure> {
        let Some(place) = self.seen(mangled, ctx.file) else {
            return Ok(false);
        };
        let TypeKind::Alias { generics, ty, .. } = &place.target.kind else {
            return Ok(false);
        };
        if generics.len() != args.len() {
            return Ok(false);
        }
        let bindings: BTreeMap<&str, &Type> = generics
            .iter()
            .map(String::as_str)
            .zip(args.iter())
            .collect();
        super::aliases::same(ty, body, &bindings, &self.comparison_steps, 0)
    }

    /// The place `ctx` names `mangled` by, with its node, where a reference
    /// of `args` resolves to it.
    fn resolved(
        &self,
        mangled: &MangledName,
        args: &[Type],
        ctx: &Context,
    ) -> Option<(AliasNode<'d>, &Place<'d>)> {
        let (&key, places) = self.places.get_key_value(mangled.as_str())?;
        let (file, place) = match places.exported.get(&ctx.file) {
            Some(place) => (Some(ctx.file), place),
            None => match &places.global {
                Some(place) => (None, place),
                None => {
                    let (&file, place) = places.exported.first_key_value()?;
                    (Some(file), place)
                }
            },
        };
        (arity(place.target) == Some(args.len())).then_some(((key, file), place))
    }

    /// Finds the placed aliases that reach themselves where TypeScript
    /// resolves a reference at once ([`Self::eager`]), and those that reach
    /// such an alias there: TypeScript resolves each to `any`. A depth-first
    /// walk with an explicit stack over every placed alias, each visited
    /// once, in the context its place renders it in.
    pub(super) fn find_circular_aliases(&mut self) -> Result<(), CompilerFailure> {
        let mut nodes: Vec<(AliasNode<'d>, &'d TypeSymbol)> = Vec::new();
        for (&mangled, places) in &self.places {
            // A utility type of the prelude is written as TypeScript's
            // text (`internal`), not as its declared body, which names the
            // utility itself as its marker: no cycle of the rendered file.
            if let Some(place) = &places.global
                && matches!(place.target.kind, TypeKind::Alias { .. })
                && !matches!(
                    place.path.as_slice(),
                    [key] if super::internal::is_utility_alias(key, place.target)
                )
            {
                nodes.push(((mangled, None), place.target));
            }
            for (&file, place) in &places.exported {
                if matches!(place.target.kind, TypeKind::Alias { .. }) {
                    nodes.push(((mangled, Some(file)), place.target));
                }
            }
        }
        let targets: BTreeMap<AliasNode<'d>, &'d TypeSymbol> = nodes.iter().copied().collect();
        let mut open: BTreeSet<AliasNode<'d>> = BTreeSet::new();
        let mut done: BTreeSet<AliasNode<'d>> = BTreeSet::new();
        let mut circular: BTreeSet<AliasNode<'d>> = BTreeSet::new();
        for (root, target) in nodes {
            if done.contains(&root) {
                continue;
            }
            let first = self.alias_successors(root, target)?;
            let mut stack: Vec<(AliasNode<'d>, std::vec::IntoIter<AliasNode<'d>>)> =
                vec![(root, first.into_iter())];
            open.insert(root);
            while let Some((node, next)) = stack.last_mut() {
                let node = *node;
                match next.next() {
                    Some(child) if open.contains(&child) => {
                        circular.insert(node);
                    }
                    Some(child) if done.contains(&child) => {
                        if circular.contains(&child) {
                            circular.insert(node);
                        }
                    }
                    Some(child) => match targets.get(&child) {
                        Some(&child_target) => {
                            let successors = self.alias_successors(child, child_target)?;
                            open.insert(child);
                            stack.push((child, successors.into_iter()));
                        }
                        None => {}
                    },
                    None => {
                        stack.pop();
                        open.remove(&node);
                        done.insert(node);
                        if circular.contains(&node)
                            && let Some((parent, _)) = stack.last()
                        {
                            circular.insert(*parent);
                        }
                    }
                }
            }
        }
        self.circular = circular;
        Ok(())
    }

    /// The aliases the body of the placed alias `node` reaches at once, in
    /// the context its place renders it in, its type parameters in scope.
    fn alias_successors(
        &mut self,
        node: AliasNode<'d>,
        target: &'d TypeSymbol,
    ) -> Result<Vec<AliasNode<'d>>, CompilerFailure> {
        let TypeKind::Alias { generics, ty, .. } = &target.kind else {
            return Ok(Vec::new());
        };
        let ctx = match node.1 {
            Some(file) => Context::module(file),
            // Rendered in a global file, which consults no module's exports.
            None => Context::global(super::GLOBALS_INDEX),
        };
        let depth = self.enter_generics(generics);
        let mut found = Vec::new();
        let result = self.eager(ty, &ctx, &mut found, 0);
        self.leave_generics(depth);
        result.map(|()| found)
    }

    /// Whether the body `ty` of an alias declaration rendered in `ctx`, its
    /// type parameters in scope, reaches a circular alias at once.
    fn reaches_circular(&mut self, ty: &Type, ctx: &Context) -> Result<bool, CompilerFailure> {
        if self.circular.is_empty() {
            return Ok(false);
        }
        let mut found = Vec::new();
        self.eager(ty, ctx, &mut found, 0)?;
        Ok(found.iter().any(|node| self.circular.contains(node)))
    }

    /// Pushes the aliases `ty`, as rendered in `ctx`, names where
    /// TypeScript resolves a reference at once: at the top, as a union
    /// member or a template's substitution, a refinement's original, the
    /// operand of `keyof` and both of `T[K]`, an alias reference's
    /// arguments and an `import()` type's; an array's or
    /// tuple's elements and a class or interface reference's arguments
    /// unless one may name an alias ([`Self::may_name_alias`]), which
    /// defers them all (`isDeferredTypeReferenceNode`); never inside a
    /// function or object type.
    fn eager(
        &mut self,
        ty: &Type,
        ctx: &Context,
        out: &mut Vec<AliasNode<'d>>,
        depth: usize,
    ) -> Result<(), CompilerFailure> {
        let depth = deeper(depth)?;
        match ty {
            Type::Union(members) => {
                for member in members {
                    self.eager(member, ctx, out, depth)?;
                }
            }
            Type::Refined { original, .. } => self.eager(original, ctx, out, depth)?,
            // `getIndexType` and `getIndexedAccessType` of the operands'
            // types, at once.
            Type::KeyOf(operand) => self.eager(operand, ctx, out, depth)?,
            Type::IndexedAccess { object, index } => {
                self.eager(object, ctx, out, depth)?;
                self.eager(index, ctx, out, depth)?;
            }
            Type::TemplateLiteral { substitutions, .. } => {
                if self.takes_substitutions(substitutions, ctx, depth)? {
                    for substitution in substitutions {
                        self.eager(substitution, ctx, out, depth)?;
                    }
                } else {
                    self.eager_unless_deferred(substitutions, ctx, out, depth)?;
                }
            }
            Type::Array(element) => {
                self.eager_unless_deferred(std::iter::once(element.as_ref()), ctx, out, depth)?;
            }
            // A variadic tuple's element, written `...X` (INT-091): the
            // pin's `mayResolveTypeAlias` of a rest element holds unless
            // `X` is written as an array type (`...E[]`), whose element
            // decides with the others.
            Type::Tuple(tuple) => {
                match tuple.variadic.as_ref().map(|variadic| variadic.ty.as_ref()) {
                    None => self.eager_unless_deferred(&tuple.elements, ctx, out, depth)?,
                    Some(Type::Array(element)) => self.eager_unless_deferred(
                        tuple
                            .elements
                            .iter()
                            .chain(std::iter::once(element.as_ref())),
                        ctx,
                        out,
                        depth,
                    )?,
                    Some(_) => {}
                }
            }
            Type::Readonly(inner) => match self.readonly_target(inner) {
                ReadonlyTarget::Array(collection) => self.eager(collection, ctx, out, depth)?,
                ReadonlyTarget::View(_, args) | ReadonlyTarget::Unknown(_, args) => {
                    self.eager_unless_deferred(args, ctx, out, depth)?;
                }
                ReadonlyTarget::Itself => self.eager(inner, ctx, out, depth)?,
            },
            Type::InterfaceRef { mangled, args, .. }
            | Type::ClassRef { mangled, args, .. }
            | Type::AliasRef { mangled, args, .. } => {
                self.eager_reference(mangled, args, ctx, out, depth)?;
            }
            Type::Alias {
                mangled, args, ty, ..
            } => {
                if self.declares_body(mangled, args, ty, ctx)? {
                    self.eager_reference(mangled, args, ctx, out, depth)?;
                } else {
                    self.eager(ty, ctx, out, depth)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// [`Self::eager`] of a reference to `mangled` with `args`.
    fn eager_reference(
        &mut self,
        mangled: &MangledName,
        args: &[Type],
        ctx: &Context,
        out: &mut Vec<AliasNode<'d>>,
        depth: usize,
    ) -> Result<(), CompilerFailure> {
        let resolved = self.resolved(mangled, args, ctx).map(|(node, place)| {
            (
                node,
                matches!(place.target.kind, TypeKind::Alias { .. }),
                self.form(place, ctx),
            )
        });
        match resolved {
            Some((node, true, _)) => {
                out.push(node);
                for arg in args {
                    self.eager(arg, ctx, out, depth)?;
                }
            }
            Some((_, false, Form::ImportType)) => {
                for arg in args {
                    self.eager(arg, ctx, out, depth)?;
                }
            }
            // A class or interface by a type reference, or a placeholder.
            _ => self.eager_unless_deferred(args, ctx, out, depth)?,
        }
        Ok(())
    }

    /// [`Self::eager`] of each of `types`, unless one may name an alias.
    fn eager_unless_deferred<'t>(
        &mut self,
        types: impl IntoIterator<Item = &'t Type, IntoIter: Clone>,
        ctx: &Context,
        out: &mut Vec<AliasNode<'d>>,
        depth: usize,
    ) -> Result<(), CompilerFailure> {
        let types = types.into_iter();
        for ty in types.clone() {
            if self.may_name_alias(ty, ctx, depth)? {
                return Ok(());
            }
        }
        for ty in types {
            self.eager(ty, ctx, out, depth)?;
        }
        Ok(())
    }

    /// Whether `ty`, as rendered in `ctx`, is a type reference that may
    /// resolve to an alias, or a union of one (`mayResolveTypeAlias`).
    fn may_name_alias(
        &self,
        ty: &Type,
        ctx: &Context,
        depth: usize,
    ) -> Result<bool, CompilerFailure> {
        let depth = deeper(depth)?;
        Ok(match ty {
            Type::InterfaceRef { mangled, args, .. }
            | Type::ClassRef { mangled, args, .. }
            | Type::AliasRef { mangled, args, .. } => self.names_alias(mangled, args, ctx),
            Type::Alias {
                mangled, args, ty, ..
            } => {
                if self.declares_body(mangled, args, ty, ctx)? {
                    self.names_alias(mangled, args, ctx)
                } else {
                    self.may_name_alias(ty, ctx, depth)?
                }
            }
            Type::Union(members) => {
                let mut any = false;
                for member in members {
                    if self.may_name_alias(member, ctx, depth)? {
                        any = true;
                        break;
                    }
                }
                any
            }
            Type::Refined { original, .. } => self.may_name_alias(original, ctx, depth)?,
            Type::KeyOf(operand) => self.may_name_alias(operand, ctx, depth)?,
            Type::IndexedAccess { object, index } => {
                self.may_name_alias(object, ctx, depth)?
                    || self.may_name_alias(index, ctx, depth)?
            }
            Type::Readonly(inner) => match self.readonly_target(inner) {
                ReadonlyTarget::Itself => self.may_name_alias(inner, ctx, depth)?,
                _ => false,
            },
            _ => false,
        })
    }

    /// Whether a reference to `mangled` with `args` names an alias by a
    /// type reference.
    fn names_alias(&self, mangled: &MangledName, args: &[Type], ctx: &Context) -> bool {
        self.resolved(mangled, args, ctx).is_some_and(|(_, place)| {
            matches!(place.target.kind, TypeKind::Alias { .. })
                && self.form(place, ctx) != Form::ImportType
        })
    }

    /// What `readonly <inner>` stands for in `ctx`.
    /// An alias reference (which carries no body: upstream writes one at a
    /// recursion's back edge) is unknown: its declared body would be copied
    /// per reference, out of its own scope.
    fn readonly_target<'t>(&self, inner: &'t Type) -> ReadonlyTarget<'t> {
        let mut current = inner;
        for _ in 0..MAX_DEPTH {
            match current {
                Type::Array(_) | Type::Tuple(_) => return ReadonlyTarget::Array(current),
                // `Map` and `Set` are classes since SUB-489.
                Type::InterfaceRef { mangled, args, .. } | Type::ClassRef { mangled, args, .. } => {
                    return match readonly_view(current) {
                        Some(view) if self.views.get(view) == Some(&args.len()) => {
                            ReadonlyTarget::View(view, args)
                        }
                        Some(_) => ReadonlyTarget::Unknown(Some(mangled.as_str()), args),
                        None => ReadonlyTarget::Itself,
                    };
                }
                Type::Alias { ty, .. } => current = ty,
                Type::Refined { original, .. } => current = original,
                Type::AliasRef { mangled, args, .. } => {
                    return ReadonlyTarget::Unknown(Some(mangled.as_str()), args);
                }
                _ => return ReadonlyTarget::Itself,
            }
        }
        ReadonlyTarget::Unknown(None, &[])
    }

    /// Whether TypeScript takes each of a template's `substitutions`
    /// (`getTemplateLiteralType`): a string, number, bigint, boolean, `null`
    /// or `undefined` type, their literals, an enum this file declares, a
    /// type variable in scope, a template (which renders as a string, a
    /// valid one or a branded unknown one), an operator that stays generic
    /// (`keyof T`, `T[K]`, a conditional type), which TypeScript keeps
    /// until it is resolved, an intersection with one of those (`T &
    /// string`), or a union or alias of those.
    fn takes_substitutions(
        &mut self,
        substitutions: &[Type],
        ctx: &Context,
        depth: usize,
    ) -> Result<bool, CompilerFailure> {
        for substitution in substitutions {
            if !self.takes_substitution(substitution, ctx, depth)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn takes_substitution(
        &mut self,
        ty: &Type,
        ctx: &Context,
        depth: usize,
    ) -> Result<bool, CompilerFailure> {
        // (Past it, as a chain of aliases may be: a type nothing relates to,
        // as any substitution TypeScript does not take.)
        let Ok(depth) = deeper(depth) else {
            return Ok(false);
        };
        Ok(match ty {
            Type::String
            | Type::Number
            | Type::BigInt
            | Type::Boolean
            | Type::Null
            | Type::Undefined
            | Type::Error
            | Type::StringLiteral(_)
            | Type::NumberLiteral(_)
            | Type::BigIntLiteral(_)
            | Type::BooleanLiteral(_)
            | Type::TemplateLiteral { .. } => true,
            Type::TypeVar(name) | Type::GenericParam { name, .. } => {
                // (`${infer N}` is one: TypeScript implies its `string`.)
                self.is_infer(name) || self.in_scope.contains_key(name)
            }
            Type::NumberEnum {
                mangled, member, ..
            } => self.declares_enum(mangled, member.as_ref().map(|member| &member.name), ctx),
            Type::StringEnum {
                mangled, member, ..
            } => self.declares_enum(mangled, member.as_ref().map(|member| &member.name), ctx),
            Type::Union(members) => {
                let mut all = true;
                for member in members {
                    if !self.takes_substitution(member, ctx, depth)? {
                        all = false;
                        break;
                    }
                }
                all
            }
            Type::KeyOf(_) | Type::IndexedAccess { .. } | Type::Conditional { .. } => true,
            Type::Intersection(members) => {
                let mut any = false;
                for member in members {
                    if self.takes_substitution(member, ctx, depth)? {
                        any = true;
                        break;
                    }
                }
                any
            }
            Type::Refined { original, .. } => self.takes_substitution(original, ctx, depth)?,
            // The body an alias carries is what it means, written as a
            // reference or not.
            Type::Alias { ty, .. } => self.takes_substitution(ty, ctx, depth)?,
            Type::AliasRef { mangled, args, .. } => self.alias_takes(mangled, args, ctx, depth)?,
            _ => false,
        })
    }

    /// Whether the alias a reference to `mangled` with `args` names is a
    /// substitution TypeScript takes: its body, once per placed alias, a
    /// type parameter of its own taken for one (an argument that is none
    /// gives TypeScript's `string`).
    fn alias_takes(
        &mut self,
        mangled: &MangledName,
        args: &[Type],
        ctx: &Context,
        depth: usize,
    ) -> Result<bool, CompilerFailure> {
        let Some((node, place)) = self.resolved(mangled, args, ctx) else {
            return Ok(false);
        };
        let target = place.target;
        // A utility type of the prelude is TypeScript's text, not its
        // declared body, which names itself.
        if let (None, [key]) = (node.1, place.path.as_slice())
            && super::internal::is_utility_alias(key, target)
        {
            return Ok(!super::internal::is_mapping_utility(key));
        }
        if let Some(known) = self.template_aliases.get(&node) {
            return Ok(*known);
        }
        let TypeKind::Alias {
            generics: own_generics,
            ty,
            ..
        } = &target.kind
        else {
            return Ok(false);
        };
        // Judged once, in the alias's own place, with no type parameter of
        // the reference's around it. Assumed not, until known: a cycle
        // through templates is none.
        self.template_aliases.insert(node, false);
        let own = match node.1 {
            Some(file) => Context::module(file),
            None => Context::global(super::GLOBALS_INDEX),
        };
        let generics = std::mem::take(&mut self.generics);
        let in_scope = std::mem::take(&mut self.in_scope);
        let shadowed = std::mem::take(&mut self.shadowed_names);
        let infers = std::mem::take(&mut self.infers);
        let scope = self.enter_generics(own_generics);
        let known = self.takes_substitution(ty, &own, depth);
        self.leave_generics(scope);
        self.infers = infers;
        self.generics = generics;
        self.in_scope = in_scope;
        self.shadowed_names = shadowed;
        let known = known?;
        self.template_aliases.insert(node, known);
        Ok(known)
    }

    /// Whether `ctx` names an enum of `mangled` that has `member`, as
    /// `enum_type` writes it.
    fn declares_enum(&self, mangled: &MangledName, member: Option<&String>, ctx: &Context) -> bool {
        self.seen(mangled, ctx.file).is_some_and(|place| {
            matches!(
                place.target.kind,
                TypeKind::NumberEnum { .. } | TypeKind::StringEnum { .. }
            ) && member.is_none_or(|member| place.members.contains(member.as_str()))
        })
    }

    /// The modules' alias namespaces, as global namespaces of the file
    /// `in_file` (the internal file): `type K<T> = import("<package>").K<T>`,
    /// each recorded as its declaration's entry, as the checker names an
    /// instance by it.
    pub(super) fn render_module_aliases(
        &mut self,
        out: &mut String,
        in_file: FileIndex,
    ) -> Result<(), CompilerFailure> {
        let mut open_file = None;
        for (file, package, key, symbol) in std::mem::take(&mut self.module_aliases) {
            self.within_budget(out.len())?;
            let namespace = module_alias_namespace(file);
            self.record_entry(
                in_file,
                vec![namespace.clone(), key.to_string()],
                package,
                Symbol::Type(symbol),
            )?;
            let unconstrained = GenericParameters::default();
            let generics = match &symbol.kind {
                TypeKind::Alias { generics, .. } => generics,
                _ => &unconstrained,
            };
            if open_file != Some(file) {
                if open_file.is_some() {
                    out.push_str("}\n");
                }
                out.push_str("declare namespace ");
                out.push_str(&namespace);
                out.push_str(" {\n");
                open_file = Some(file);
            }
            // The alias's own type parameter names: its body names nothing
            // else they could capture. Its bounds are repeated, as the
            // reference must meet them; they are written in this file.
            let mut arguments = String::new();
            generic_list(&mut arguments, generics);
            out.push_str("type ");
            out.push_str(key);
            let depth = self.enter_generics(generics);
            let bounds = self.type_parameters(out, generics, &Context::global(in_file), 0);
            self.leave_generics(depth);
            bounds?;
            out.push_str(" = import(");
            names::string_literal(out, package);
            out.push_str(").");
            out.push_str(key);
            out.push_str(&arguments);
            out.push_str(";\n");
        }
        if open_file.is_some() {
            out.push_str("}\n");
        }
        Ok(())
    }

    /// The enum `mangled`, or its `member`: `E.A`, or `(typeof E)["my-key"]`
    /// for a member whose name is no identifier (`E["my-key"]` would index
    /// the enum's type, not name the member's).
    fn enum_type(
        &mut self,
        out: &mut String,
        mangled: &MangledName,
        member: Option<&String>,
        ctx: &Context,
        depth: usize,
    ) -> Result<(), CompilerFailure> {
        if !self.declares_enum(mangled, member, ctx) {
            // No enum declares it: an unknown type.
            self.placeholder(out, Unknown::Reference(mangled.as_str().to_string()), 0);
            return Ok(());
        }
        match member {
            None => self.reference(out, mangled, &[], ctx, depth),
            Some(member) if names::is_identifier_name(member) => {
                self.reference(out, mangled, &[], ctx, depth)?;
                out.push('.');
                out.push_str(member);
                Ok(())
            }
            // `typeof` reads a value, and a value of the module's own key
            // could be a parameter around the reference: the module's own
            // enum is named by `import()` there, which nothing captures.
            Some(member) => {
                out.push_str("(typeof ");
                self.write_reference(out, mangled, ctx, |form| match form {
                    Form::Own => Form::ImportType,
                    form => form,
                })?;
                out.push_str(")[");
                names::literal_string(out, member);
                out.push(']');
                Ok(())
            }
        }
    }

    /// `<T extends C>(arg0: A, arg1?: B, ...arg2: C) <arrow> R` of a
    /// function type, its own type parameters (a generic function type's,
    /// SUB-2137) in scope in their bounds, its parameters and its result.
    fn function_type(
        &mut self,
        out: &mut String,
        ty: &Type,
        ctx: &Context,
        arrow: &str,
        depth: usize,
    ) -> Result<(), CompilerFailure> {
        let Type::Function { generics, .. } = ty else {
            return self.ty(out, ty, ctx, Position::Top, depth);
        };
        let scope = self.enter_generics(&generics.names);
        let written = self
            .type_parameters(out, generics, ctx, depth)
            .and_then(|()| self.function_type_in_scope(out, ty, ctx, arrow, depth));
        self.leave_generics(scope);
        written
    }

    /// `(arg0: A, arg1?: B, ...arg2: C) <arrow> R` of a function type,
    /// whose type parameters [`Self::function_type`] wrote.
    fn function_type_in_scope(
        &mut self,
        out: &mut String,
        ty: &Type,
        ctx: &Context,
        arrow: &str,
        depth: usize,
    ) -> Result<(), CompilerFailure> {
        let Type::Function {
            generics: _,
            params,
            optional,
            ret,
            predicate,
            has_rest,
        } = ty
        else {
            return self.ty(out, ty, ctx, Position::Top, depth);
        };
        let fixed = if *has_rest {
            params.len().saturating_sub(1)
        } else {
            params.len()
        };
        let first_optional = fixed.saturating_sub(*optional);
        out.push('(');
        let mut names = Vec::with_capacity(params.len());
        for (index, param) in params.iter().enumerate() {
            if index > 0 {
                out.push_str(", ");
            }
            let name = format!("arg{index}");
            if index >= fixed {
                out.push_str("...");
            }
            out.push_str(&name);
            if index < fixed && index >= first_optional {
                out.push('?');
            }
            out.push_str(": ");
            self.ty(out, param, ctx, Position::Top, depth)?;
            names.push(name);
        }
        out.push(')');
        out.push_str(arrow);
        out.push(' ');
        self.return_type(out, ret, predicate.as_deref(), &names, ctx, depth)
    }

    /// An object type of `fields` and the index signatures `signatures`
    /// (`index`, then `more_indexes`, CD-013).
    fn object_type(
        &mut self,
        out: &mut String,
        fields: &BTreeMap<String, ObjectField>,
        signatures: &[&IndexSignature],
        ctx: &Context,
        depth: usize,
    ) -> Result<(), CompilerFailure> {
        // A string key whose `keyof` holds no number is a mapped type's
        // (`Record<string, V>`); an index signature's `keyof` holds `number`.
        let (mapped, members): (Vec<&IndexSignature>, Vec<&IndexSignature>) = signatures
            .iter()
            .copied()
            .partition(|index| is_mapped(index));
        if let [index] = mapped.as_slice()
            && fields.is_empty()
            && members.is_empty()
        {
            return self.mapped_type(out, index, ctx, depth);
        }
        out.push_str("{ ");
        for (name, field) in fields {
            if field.method
                && let Type::Function { .. } = &field.ty
            {
                names::property_name(out, name);
                if field.optional {
                    out.push('?');
                }
                self.function_type(out, &field.ty, ctx, ":", depth)?;
            } else {
                if field.readonly {
                    out.push_str("readonly ");
                }
                names::property_name(out, name);
                if field.optional {
                    out.push('?');
                }
                out.push_str(": ");
                self.ty(out, &field.ty, ctx, Position::Top, depth)?;
            }
            out.push_str("; ");
        }
        for index in members {
            self.index_member(out, index, ctx, depth)?;
            out.push(' ');
        }
        out.push('}');
        for index in mapped {
            out.push_str(" & ");
            self.mapped_type(out, index, ctx, depth)?;
        }
        Ok(())
    }

    /// `{ readonly [K in C as N]?: X }` of a mapped type that stays generic
    /// (CD-004): its key is in scope in `as` and the template, not in the
    /// constraint.
    fn mapped(
        &mut self,
        out: &mut String,
        mapped: Mapped<'_>,
        ctx: &Context,
        depth: usize,
    ) -> Result<(), CompilerFailure> {
        out.push_str(match mapped.readonly {
            MappedModifier::Keep => "{ [",
            MappedModifier::Add => "{ readonly [",
            MappedModifier::Remove => "{ -readonly [",
        });
        out.push_str(&names::binding(mapped.key));
        out.push_str(" in ");
        self.ty(out, mapped.constraint, ctx, Position::Top, depth)?;
        let scope = self.enter_generics(std::slice::from_ref(mapped.key));
        let written = self.mapped_rest(out, &mapped, ctx, depth);
        self.leave_generics(scope);
        written?;
        out.push_str("; }");
        Ok(())
    }

    /// The `as` clause, the modifier and the template of [`Self::mapped`].
    fn mapped_rest(
        &mut self,
        out: &mut String,
        mapped: &Mapped<'_>,
        ctx: &Context,
        depth: usize,
    ) -> Result<(), CompilerFailure> {
        if let Some(name) = mapped.name {
            out.push_str(" as ");
            self.ty(out, name, ctx, Position::Top, depth)?;
        }
        out.push_str(match mapped.optional {
            MappedModifier::Keep => "]: ",
            MappedModifier::Add => "]?: ",
            MappedModifier::Remove => "]-?: ",
        });
        self.ty(out, mapped.template, ctx, Position::Top, depth)
    }

    /// Whether `name` is declared by an `extends` clause being written
    /// (`infer name`), as upstream's `is_infer` reads it: an `extends`
    /// clause inside another's is still inside the outer one.
    fn is_infer(&self, name: &str) -> bool {
        self.infers.contains_key(name)
    }

    /// Writes a use of `name`, which an open `extends` clause declares: a
    /// declaration of it, `infer N` or `infer N extends C`. Both bind
    /// tighter than nothing, so an array of one is `(infer N)[]`; a
    /// constrained one is wrapped wherever a type may follow it, where its
    /// constraint would take the rest (`infer N extends C | D`).
    fn infer_name(&mut self, out: &mut String, name: &str, position: Position) {
        let declared = self
            .infers
            .get_mut(name)
            .and_then(|open| open.last_mut())
            .map_or(InferName::Plain, |declared| {
                std::mem::replace(declared, InferName::Plain)
            });
        let constraint = match declared {
            InferName::Plain => None,
            InferName::Constrained(constraint) => Some(constraint),
            InferName::Reference(reference) => {
                out.push_str(&reference);
                return;
            }
        };
        let wrap = match position {
            Position::Top => false,
            Position::Member => constraint.is_some(),
            Position::Element => true,
        };
        if wrap {
            out.push('(');
        }
        out.push_str("infer ");
        out.push_str(&names::binding(name));
        if let Some(constraint) = constraint {
            out.push_str(" extends ");
            out.push_str(&constraint);
        }
        if wrap {
            out.push(')');
        }
    }

    /// Opens an `extends` clause that declares `names` with `infer`, each
    /// with its constraint of `constraints`, by position (none has one
    /// where that is empty), after `pending` bytes of the text.
    fn enter_infers(
        &mut self,
        pending: usize,
        names: &[String],
        constraints: &[Option<Type>],
        ctx: &Context,
        depth: usize,
    ) -> Result<(), CompilerFailure> {
        // A constraint is written outside every clause: TypeScript finds
        // no name an open `extends` clause declares there, but the
        // constrained name itself.
        let around = std::mem::take(&mut self.infers);
        let declared = self.infer_names(pending, names, constraints, ctx, depth);
        self.infers = around;
        for (name, declared) in names.iter().zip(declared?) {
            self.infers.entry(name.clone()).or_default().push(declared);
        }
        Ok(())
    }

    /// How each of `names` is declared, given `constraints`
    /// ([`Self::enter_infers`]).
    fn infer_names(
        &mut self,
        pending: usize,
        names: &[String],
        constraints: &[Option<Type>],
        ctx: &Context,
        depth: usize,
    ) -> Result<Vec<InferName>, CompilerFailure> {
        let mut declared = Vec::with_capacity(names.len());
        let mut constraints = constraints.iter();
        let mut siblings: Option<BTreeSet<&str>> = None;
        for name in names {
            let Some(constraint) = constraints.next().and_then(Option::as_ref) else {
                declared.push(InferName::Plain);
                continue;
            };
            let siblings =
                siblings.get_or_insert_with(|| names.iter().map(String::as_str).collect());
            let named = type_variables(constraint);
            declared.push(
                if named
                    .iter()
                    .any(|other| *other != name.as_str() && siblings.contains(other))
                {
                    self.infer_alias(name, constraint, &named, siblings, depth)?
                } else {
                    let scope = self.enter_generics(std::slice::from_ref(name));
                    let text = self.aside(pending, |renderer, out| {
                        renderer.ty(out, constraint, ctx, Position::Member, depth)
                    });
                    self.leave_generics(scope);
                    InferName::Constrained(text?)
                },
            );
        }
        Ok(declared)
    }

    /// What `write` writes, on its own: a part of the text whose first
    /// `pending` bytes are written, which the budget counts meanwhile.
    fn aside(
        &mut self,
        pending: usize,
        write: impl FnOnce(&mut Self, &mut String) -> Result<(), CompilerFailure>,
    ) -> Result<String, CompilerFailure> {
        self.charged = self.charged.saturating_add(pending);
        let mut text = String::new();
        let written = write(self, &mut text);
        self.charged = self.charged.saturating_sub(pending);
        written.map(|()| text)
    }

    /// The reference that declares the `infer` name `name` with a
    /// `constraint` that names others of its clause (`siblings`): the
    /// second name of a `Pick<infer T, infer K>`, whose constraint is
    /// `keyof T`. TypeScript implies such a constraint by the type
    /// reference that holds the names, and has no syntax for it
    /// (`infer K extends keyof T` finds no `T`). So the name is written by
    /// a reference that implies it, to a global alias of a reserved name
    /// that the internal file declares: `__submilli_infer_N<infer T, infer
    /// K>` of a `type __submilli_infer_N<T, K extends keyof T> = K`, whose
    /// type is `K` alone. `named` are the type variables the constraint
    /// names: those in scope are type arguments too.
    fn infer_alias(
        &mut self,
        name: &str,
        constraint: &Type,
        named: &BTreeSet<&str>,
        siblings: &BTreeSet<&str>,
        depth: usize,
    ) -> Result<InferName, CompilerFailure> {
        let alias = format!("{INFER_PREFIX}{}", self.infer_aliases);
        self.infer_aliases = self.infer_aliases.saturating_add(1);
        let mut parameters: Vec<String> = Vec::new();
        let mut arguments = String::new();
        for other in named.iter().copied().filter(|other| *other != name) {
            let is_sibling = siblings.contains(other);
            if !is_sibling && !self.in_scope.contains_key(other) {
                continue;
            }
            if is_sibling {
                arguments.push_str("infer ");
            }
            arguments.push_str(&names::binding(other));
            arguments.push_str(", ");
            parameters.push(other.to_string());
        }
        let own = names::binding(name);
        let mut declaration = format!("type {alias}<");
        for parameter in &parameters {
            declaration.push_str(&names::binding(parameter));
            declaration.push_str(", ");
        }
        declaration.push_str(&own);
        declaration.push_str(" extends ");
        parameters.push(name.to_string());
        // In the internal file's scope, where the alias's own type
        // parameters alone are.
        let in_scope = std::mem::take(&mut self.in_scope);
        let generics = std::mem::take(&mut self.generics);
        let shadowed = std::mem::take(&mut self.shadowed_names);
        let scope = self.enter_generics(&parameters);
        let written = self.ty(
            &mut declaration,
            constraint,
            &Context::global(super::INTERNAL_INDEX),
            Position::Top,
            depth,
        );
        self.leave_generics(scope);
        self.in_scope = in_scope;
        self.generics = generics;
        self.shadowed_names = shadowed;
        written?;
        declaration.push_str("> = ");
        declaration.push_str(&own);
        declaration.push_str(";\n");
        self.charge(declaration.len())?;
        self.parent_declarations.push_str(&declaration);
        Ok(InferName::Reference(format!(
            "globalThis.{alias}<{arguments}infer {own}>"
        )))
    }

    /// Writes the `extends` type of a conditional type that declares
    /// `names` with `infer`. An alias may forget its argument (`K<infer
    /// N>` of a `type K<X> = string` is `string`), and the type then holds
    /// no declaration of the name, which the true branch may still use:
    /// such names are declared in the second type argument of a global
    /// alias of a reserved name that forgets it, too
    /// (`__submilli_infer<string, [infer N extends unknown]>`). One with no
    /// constraint stated is left undeclared, and its uses unresolved: a
    /// declaration states `unknown` for a name of none, so the name has one
    /// that the contract has no form for.
    fn extends_type(
        &mut self,
        out: &mut String,
        extends: &Type,
        names: &[String],
        ctx: &Context,
        depth: usize,
    ) -> Result<(), CompilerFailure> {
        let held = if names.is_empty() {
            BTreeSet::new()
        } else {
            type_variables(extends)
        };
        let forgotten: Vec<&str> = names
            .iter()
            .map(String::as_str)
            .filter(|name| !held.contains(name) && self.has_stated_constraint(name))
            .collect();
        if forgotten.is_empty() {
            return self.ty(out, extends, ctx, Position::Member, depth);
        }
        self.declares_forgotten = true;
        // Inside a tuple, which stays one: TypeScript defers `[T] extends
        // [U]` by the two tuples it sees written (`isSimpleTupleType`).
        let (start, holder, rest, end) = match extends {
            Type::Tuple(tuple) if tuple.optional == 0 && tuple.variadic.is_none() => {
                match tuple.elements.split_first() {
                    Some((first, rest)) => ("[", first, rest, "]"),
                    None => ("", extends, [].as_slice(), ""),
                }
            }
            _ => ("", extends, [].as_slice(), ""),
        };
        out.push_str(start);
        out.push_str("globalThis.");
        out.push_str(FORGOTTEN_INFERS);
        out.push('<');
        self.ty(out, holder, ctx, Position::Top, depth)?;
        out.push_str(", [");
        for (index, name) in forgotten.into_iter().enumerate() {
            if index > 0 {
                out.push_str(", ");
            }
            self.infer_name(out, name, Position::Top);
        }
        out.push_str("]>");
        for element in rest {
            out.push_str(", ");
            self.ty(out, element, ctx, Position::Top, depth)?;
        }
        out.push_str(end);
        Ok(())
    }

    /// Whether the innermost open clause that declares `name`, which no use
    /// has been written of, states a constraint of it.
    fn has_stated_constraint(&self, name: &str) -> bool {
        self.infers
            .get(name)
            .and_then(|open| open.last())
            .is_some_and(|declared| !matches!(declared, InferName::Plain))
    }

    /// Closes the clause [`Self::enter_infers`] opened for `names`.
    fn leave_infers(&mut self, names: &[String]) {
        for name in names {
            if let btree_map::Entry::Occupied(mut open) = self.infers.entry(name.clone()) {
                open.get_mut().pop();
                if open.get().is_empty() {
                    open.remove();
                }
            }
        }
    }

    /// `{ [k in K]: V }`, readonly or not, its variable a reserved name.
    fn mapped_type(
        &mut self,
        out: &mut String,
        index: &IndexSignature,
        ctx: &Context,
        depth: usize,
    ) -> Result<(), CompilerFailure> {
        out.push_str("{ ");
        if index.readonly {
            out.push_str("readonly ");
        }
        out.push('[');
        out.push_str(MAPPED_KEY);
        out.push_str(" in ");
        self.ty(out, &index.key, ctx, Position::Top, depth)?;
        out.push_str("]: ");
        self.ty(out, &index.value, ctx, Position::Top, depth)?;
        out.push_str("; }");
        Ok(())
    }

    /// A reference to the declaration of `mangled`, with `args`, in a form
    /// no inner name captures.
    fn reference(
        &mut self,
        out: &mut String,
        mangled: &MangledName,
        args: &[Type],
        ctx: &Context,
        depth: usize,
    ) -> Result<(), CompilerFailure> {
        // A reference whose arguments its declaration does not take would
        // not resolve: an unknown type of its arity.
        let resolves = self
            .seen(mangled, ctx.file)
            .is_some_and(|place| arity(place.target) == Some(args.len()));
        if resolves {
            self.write_reference(out, mangled, ctx, |form| form)?;
        } else {
            let key = Unknown::Reference(mangled.as_str().to_string());
            self.placeholder(out, key, args.len());
        }
        self.type_arguments(out, args, ctx, depth)
    }

    /// How a reference in `ctx` names `place`.
    fn form(&self, place: &Place<'d>, ctx: &Context) -> Form {
        match place.export {
            None => Form::Global,
            Some((_, file)) if ctx.in_module && file == ctx.file => {
                if place
                    .key
                    .is_some_and(|id| self.shadowed_names.contains_key(&id))
                {
                    Form::Imported
                } else {
                    Form::Own
                }
            }
            Some(_) if ctx.in_module => Form::Imported,
            Some(_) if matches!(place.target.kind, TypeKind::Alias { .. }) => Form::AliasNamespace,
            Some(_) => Form::ImportType,
        }
    }

    /// Writes the reference `ctx` makes to the place of `mangled`, of the
    /// form [`Self::form`] chooses as `adjust` changes it: the place's path
    /// borrowed, an import made at most once per export, so that the work
    /// is the reference's own and the text written.
    fn write_reference(
        &mut self,
        out: &mut String,
        mangled: &MangledName,
        ctx: &Context,
        adjust: impl Fn(Form) -> Form,
    ) -> Result<(), CompilerFailure> {
        let Some((&key, places)) = self.places.get_key_value(mangled.as_str()) else {
            return Ok(());
        };
        let place = match places.exported.get(&ctx.file) {
            Some(place) => place,
            None => match places.shared() {
                Some(place) => place,
                None => return Ok(()),
            },
        };
        match (adjust(self.form(place, ctx)), place.export) {
            (Form::Imported, Some((package, file))) => {
                let local = self.import(package, file, key)?;
                out.push_str(&local);
            }
            (form, _) => write_form(out, form, place),
        }
        Ok(())
    }

    /// The local name in the module being rendered of the export of
    /// `mangled` by the module of `file` (its `package`): one import per
    /// export, keyed by the mangled name a reference carries, its
    /// declaration (which names the export's key) charged.
    fn import(
        &mut self,
        package: &'d str,
        file: FileIndex,
        mangled: &'d str,
    ) -> Result<String, CompilerFailure> {
        if let Some(local) = self.imported.get(mangled) {
            return Ok(local.clone());
        }
        let key = self
            .places
            .get(mangled)
            .and_then(|places| places.exported.get(&file))
            .and_then(|place| place.path.first())
            .cloned()
            .unwrap_or_default();
        let local = self.import_line(package, &key)?;
        self.imported.insert(mangled, local.clone());
        Ok(local)
    }

    /// The local name of a new import, in the module being rendered, of the
    /// export `key` of `package`, its declaration charged.
    fn import_line(&mut self, package: &str, key: &str) -> Result<String, CompilerFailure> {
        let local = format!("{IMPORT_PREFIX}{}", self.import_count);
        self.import_count = self.import_count.saturating_add(1);
        self.import_as(package, key, &local)?;
        Ok(local)
    }

    /// Imports the export `key` of `package` as `local` in the module being
    /// rendered, the declaration charged.
    fn import_as(&mut self, package: &str, key: &str, local: &str) -> Result<(), CompilerFailure> {
        let mut line = String::from("import { ");
        names::export_name(&mut line, key);
        line.push_str(" as ");
        line.push_str(local);
        line.push_str(" } from ");
        names::string_literal(&mut line, package);
        line.push_str(";\n");
        self.imports_relative |= crate::frontend::tspath::is_external_module_name_relative(package);
        self.charge(line.len())?;
        self.imports.push_str(&line);
        Ok(())
    }

    fn type_arguments(
        &mut self,
        out: &mut String,
        args: &[Type],
        ctx: &Context,
        depth: usize,
    ) -> Result<(), CompilerFailure> {
        if !args.is_empty() {
            out.push('<');
            for (index, arg) in args.iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                self.ty(out, arg, ctx, Position::Top, depth)?;
            }
            out.push('>');
        }
        Ok(())
    }

    /// ` extends <parent><args>`: a value, so the parent class is a global
    /// `var` of a reserved name that the internal file declares, one per
    /// parent, as `typeof` its global or first exported place (a class is
    /// block-scoped, so `globalThis.<path>` is no value). A parent no
    /// rendered package declares gives no clause: a class extends only a
    /// class value.
    fn extends_clause(
        &mut self,
        out: &mut String,
        parent: &MangledName,
        args: &[Type],
        ctx: &Context,
    ) -> Result<(), CompilerFailure> {
        let Some((&key, place)) = self
            .places
            .get_key_value(parent.as_str())
            .and_then(|(key, places)| Some((key, places.shared()?)))
        else {
            return Ok(());
        };
        // Only a class is a parent; one of the wrong arity is none either.
        if !matches!(place.target.kind, TypeKind::Class { .. })
            || arity(place.target) != Some(args.len())
        {
            return Ok(());
        }
        // The first `extends` of a parent writes its declaration; the
        // internal file names a global by its path itself.
        let target = (!self.parents.contains_key(key)).then(|| {
            let mut target = String::new();
            write_parent_place(&mut target, place);
            target
        });
        let count = self.parents.len();
        out.push_str(" extends globalThis.");
        let declaration = match self.parents.entry(key) {
            std::collections::btree_map::Entry::Occupied(alias) => {
                out.push_str(alias.get());
                None
            }
            std::collections::btree_map::Entry::Vacant(slot) => {
                let alias = format!("{PARENT_PREFIX}{count}");
                out.push_str(&alias);
                let mut declaration = String::from("declare var ");
                declaration.push_str(&alias);
                declaration.push_str(": typeof ");
                declaration.push_str(target.as_deref().unwrap_or_default());
                declaration.push_str(";\n");
                slot.insert(alias);
                Some(declaration)
            }
        };
        if let Some(declaration) = declaration {
            self.charge(declaration.len())?;
            self.parent_declarations.push_str(&declaration);
        }
        self.type_arguments(out, args, ctx, 0)
    }

    /// ` extends <base>, ...` of an interface's bases (CD-005, D-220), in
    /// their order. TypeScript takes a base only as a name with type
    /// arguments, and an `import()` type is none, so each base declaration
    /// is a global alias of a reserved name that the internal file
    /// declares, one per declaration, over its global or first exported
    /// place: `type __submilli_base_N<P0, ...> = <place><P0, ...>`. A base
    /// that names no declaration a rendered package holds, or names one at
    /// another arity, gives no clause: the members it gave are the
    /// interface's own already (`TypeKind::Interface` keeps every member
    /// TypeScript resolves), and TypeScript would take no such base.
    fn interface_bases(
        &mut self,
        out: &mut String,
        extends: &[Type],
        ctx: &Context,
    ) -> Result<(), CompilerFailure> {
        let mut first = true;
        for base in extends {
            let Some((mangled, args)) = base_reference(base) else {
                continue;
            };
            let Some(alias) = self.base_alias(mangled, args.len())? else {
                continue;
            };
            out.push_str(if first { " extends " } else { ", " });
            first = false;
            out.push_str("globalThis.");
            out.push_str(&alias);
            self.type_arguments(out, args, ctx, 0)?;
        }
        Ok(())
    }

    /// The reserved name of the internal file's alias of the base
    /// declaration `mangled` (see [`Self::interface_bases`]), declared the
    /// first time a base names it; `None` where no rendered package
    /// declares it at `arity` type parameters, or it is an enum.
    fn base_alias(
        &mut self,
        mangled: &MangledName,
        arity: usize,
    ) -> Result<Option<String>, CompilerFailure> {
        let Some((&key, place)) = self
            .places
            .get_key_value(mangled.as_str())
            .and_then(|(key, places)| Some((key, places.shared()?)))
        else {
            return Ok(None);
        };
        if !matches!(
            place.target.kind,
            TypeKind::Interface { .. } | TypeKind::Alias { .. } | TypeKind::Class { .. }
        ) || self::arity(place.target) != Some(arity)
        {
            return Ok(None);
        }
        if let Some(alias) = self.bases.get(key) {
            return Ok(Some(alias.clone()));
        }
        let alias = format!("{BASE_PREFIX}{}", self.bases.len());
        let target = place.target;
        let mut written_place = String::new();
        write_parent_place(&mut written_place, place);
        // The declaration's own type parameters with their bounds, written
        // in the internal file's scope, where no type parameter of the
        // interface being rendered is (TypeScript checks a base's
        // arguments against them, TS2344).
        let generics = match &target.kind {
            TypeKind::Interface { generics, .. }
            | TypeKind::Alias { generics, .. }
            | TypeKind::Class { generics, .. } => generics.clone(),
            TypeKind::NumberEnum { .. } | TypeKind::StringEnum { .. } => {
                GenericParameters::default()
            }
        };
        let in_scope = std::mem::take(&mut self.in_scope);
        let around = std::mem::take(&mut self.generics);
        let depth = self.enter_generics(&generics);
        let mut parameters = String::new();
        let written = self.type_parameters(
            &mut parameters,
            &generics,
            &Context::global(super::INTERNAL_INDEX),
            0,
        );
        self.leave_generics(depth);
        self.in_scope = in_scope;
        self.generics = around;
        written?;
        let mut arguments = String::new();
        if !generics.is_empty() {
            arguments.push('<');
            for (index, name) in generics.iter().enumerate() {
                if index > 0 {
                    arguments.push_str(", ");
                }
                arguments.push_str(&names::binding(name));
            }
            arguments.push('>');
        }
        let mut declaration = String::from("type ");
        declaration.push_str(&alias);
        declaration.push_str(&parameters);
        declaration.push_str(" = ");
        declaration.push_str(&written_place);
        declaration.push_str(&arguments);
        declaration.push_str(";\n");
        self.charge(declaration.len())?;
        self.parent_declarations.push_str(&declaration);
        self.bases.insert(key, alias.clone());
        Ok(Some(alias))
    }

    /// The packages' namespaces, as global namespaces of the file `file`.
    pub(super) fn render_module_namespaces(
        &mut self,
        out: &mut String,
        file: FileIndex,
    ) -> Result<(), CompilerFailure> {
        let ctx = Context::global(file);
        for (package, name, namespace) in std::mem::take(&mut self.module_namespaces) {
            // Named by a reserved name, which no program may write.
            let named = NamespaceAt {
                package,
                local: name,
                namespace,
                values: true,
            };
            self.namespace(out, named, &mut Vec::new(), &ctx)?;
        }
        Ok(())
    }

    /// `<T extends C = D, U>` of `generics`, which [`Self::enter_generics`]
    /// has put in scope (a bound or a default may name any of them), each
    /// name declarable ([`names::binding`]) and each bound
    /// (`GenericParameters::constraints`) and default (`defaults`) as `ctx`
    /// writes types at `depth` (a declaration's are at `0`, a generic
    /// function type's at the type's own); nothing for none.
    pub(super) fn type_parameters(
        &mut self,
        out: &mut String,
        generics: &GenericParameters,
        ctx: &Context,
        depth: usize,
    ) -> Result<(), CompilerFailure> {
        if generics.is_empty() {
            return Ok(());
        }
        out.push('<');
        self.type_parameter_list(out, generics, ctx, depth)?;
        out.push('>');
        Ok(())
    }

    /// `T extends C = D, U` of `generics`, as [`Self::type_parameters`].
    fn type_parameter_list(
        &mut self,
        out: &mut String,
        generics: &GenericParameters,
        ctx: &Context,
        depth: usize,
    ) -> Result<(), CompilerFailure> {
        for (index, name) in generics.iter().enumerate() {
            if index > 0 {
                out.push_str(", ");
            }
            out.push_str(&names::binding(name));
            if let Some(bound) = generics.constraints.get(name) {
                out.push_str(" extends ");
                self.ty(out, bound, ctx, Position::Top, depth)?;
            }
            // Its default (CD-036), which a consumer's checker fills an
            // omitted type argument with.
            if let Some(default) = generics.defaults.get(name) {
                out.push_str(" = ");
                self.ty(out, default, ctx, Position::Top, depth)?;
            }
        }
        Ok(())
    }

    /// Puts the type parameters `generics` in scope until
    /// [`Self::leave_generics`] with the depth it returns.
    pub(super) fn enter_generics(&mut self, generics: &[String]) -> usize {
        let depth = self.generics.len();
        for name in generics {
            let count = self.in_scope.entry(name.clone()).or_insert(0);
            *count = count.saturating_add(1);
            self.generics.push(name.clone());
        }
        self.shadow_on(generics);
        depth
    }

    /// Leaves the type parameters entered past `depth`.
    pub(super) fn leave_generics(&mut self, depth: usize) {
        while self.generics.len() > depth {
            let Some(name) = self.generics.pop() else {
                break;
            };
            if let Some(count) = self.in_scope.get_mut(&name) {
                *count = count.saturating_sub(1);
                if *count == 0 {
                    self.in_scope.remove(&name);
                }
            }
            self.shadow_off(std::slice::from_ref(&name));
        }
    }

    /// The hidden declarations, in the global namespace
    /// [`HIDDEN_NAMESPACE`] of the file `file`.
    pub(super) fn render_hidden(
        &mut self,
        out: &mut String,
        file: FileIndex,
    ) -> Result<(), CompilerFailure> {
        let hidden = std::mem::take(&mut self.hidden);
        if hidden.is_empty() {
            return Ok(());
        }
        let ctx = Context::global(file);
        out.push_str("declare namespace ");
        out.push_str(HIDDEN_NAMESPACE);
        out.push_str(" {\n");
        for (package, symbol, name) in hidden {
            let mut path = vec![HIDDEN_NAMESPACE.to_string(), name.clone()];
            if is_enum(symbol) {
                let own = own_name(symbol);
                path.push(own.clone());
                self.record_entry(file, path, package, Symbol::Type(symbol))?;
                self.declare_in(out, &name, &own, symbol, &ctx)?;
            } else {
                self.record_entry(file, path, package, Symbol::Type(symbol))?;
                self.type_declaration(out, &name, symbol, Scope::Namespace, false, &ctx)?;
            }
        }
        out.push_str("}\n");
        Ok(())
    }

    /// `declare var <alias>: typeof <parent>;` of each parent class, at the
    /// top of a global file, where the parent names the class itself, and
    /// the aliases of interface bases and `infer` names.
    pub(super) fn parent_declarations(&self, out: &mut String) {
        out.push_str(&self.parent_declarations);
        if self.declares_forgotten {
            out.push_str("type ");
            out.push_str(FORGOTTEN_INFERS);
            out.push_str("<T, U> = T;\n");
        }
    }

    /// The placeholder of the unknown type `key` of `arity` type
    /// parameters. Its name carries the declaration's own
    /// (`__submilli_unresolved_0_Unit`), a fact for the reader of a message.
    fn placeholder(&mut self, out: &mut String, key: Unknown, arity: usize) {
        let count = self.placeholders.len();
        let name = self
            .placeholders
            .entry((key, arity))
            .or_insert_with_key(|(key, _)| {
                // (A mangled name's last segment as the source writes it.)
                let last = match key {
                    Unknown::Reference(mangled)
                    | Unknown::Circular(mangled)
                    | Unknown::ReadonlyView(mangled) => mangle::unescape_segment(
                        mangled.rsplit(mangle::SEP).next().unwrap_or(mangled),
                    ),
                    Unknown::ReadonlyPastDepth => "readonly".into(),
                    Unknown::InvalidIndex => "index".into(),
                    Unknown::InvalidTemplate => "template".into(),
                };
                let own = local_name(&last);
                format!(
                    "{}{count}_{}",
                    super::internal::PLACEHOLDER_PREFIX,
                    names::declarable(own)
                )
            });
        out.push_str(name);
    }
}

/// The names of the type variables in `ty`, those it binds itself too.
pub(crate) fn type_variables(ty: &Type) -> BTreeSet<&str> {
    let mut names = BTreeSet::new();
    let mut pending = vec![ty];
    while let Some(ty) = pending.pop() {
        if let Type::TypeVar(name) | Type::GenericParam { name, .. } = ty {
            names.insert(name.as_str());
        }
        submilli_front_end::type_size::for_each_child(ty, |child| pending.push(child));
    }
    names
}

/// Where a type is written, for the parentheses it needs.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Position {
    /// A whole type.
    Top,
    /// A member of a union: a function type is wrapped.
    Member,
    /// An array element or optional tuple element: a union, function or
    /// `readonly` type is wrapped.
    Element,
}

/// Where a declaration is written, for its modifiers.
#[derive(Clone, Copy)]
enum Scope {
    /// At the top of a global file.
    Global,
    /// At the top of an ambient module, exported.
    Exported,
    /// At the top of an ambient module, not exported.
    Local,
    /// In a namespace (ambient already).
    Namespace,
}

impl Scope {
    fn value_prefix(self) -> &'static str {
        match self {
            Self::Global => "declare ",
            Self::Exported => "export ",
            Self::Local | Self::Namespace => "",
        }
    }

    fn type_prefix(self) -> &'static str {
        match self {
            Self::Exported => "export ",
            Self::Global | Self::Local | Self::Namespace => "",
        }
    }
}

/// The prelude's iteration protocol interface.
pub(super) const ITERABLE: &str = "Iterable";

/// The type parameters the pin's `Iterable` has beyond upstream's one.
pub(super) const ITERABLE_PIN_PARAMETERS: &str =
    ", __submilli_return = unknown, __submilli_next = unknown";

/// The read-only views of the prelude's collections: the collection's
/// local name in the prelude, the view's name, the members upstream rejects
/// on a read-only receiver (`is_mutating_array_method`;
/// `readonly_collection` and the members `set`, `add`, `delete`, `clear`).
pub(super) const READONLY_VIEWS: [(&str, &str, &[&str]); 3] = [
    (
        "Array",
        "ReadonlyArray",
        &[
            "push",
            "pop",
            "shift",
            "unshift",
            "splice",
            "reverse",
            "sort",
            "fill",
            "copyWithin",
        ],
    ),
    ("Map", "ReadonlyMap", &["set", "delete", "clear"]),
    ("Set", "ReadonlySet", &["add", "delete", "clear"]),
];

/// The number of type parameters of the read-only view of the prelude's
/// `collection`, which the internal file declares where the collection is
/// an interface.
pub(super) fn view_arity(prelude: &PackageDeclaration, collection: &str) -> Option<usize> {
    match prelude.types.get(collection).map(|symbol| &symbol.kind) {
        Some(TypeKind::Interface { generics, .. } | TypeKind::Class { generics, .. }) => {
            Some(generics.len())
        }
        _ => None,
    }
}

/// The prelude's collection that `view` is the read-only view of.
pub(crate) fn viewed_collection(view: &str) -> Option<&'static str> {
    READONLY_VIEWS
        .iter()
        .find(|(_, name, _)| *name == view)
        .map(|(collection, _, _)| *collection)
}

/// The view `readonly <ty>` renders as, for a prelude `Map` or `Set` (an
/// interface before SUB-489, a class since).
fn readonly_view(ty: &Type) -> Option<&'static str> {
    match ty {
        Type::InterfaceRef { mangled, .. } | Type::ClassRef { mangled, .. } => {
            readonly_view_of(mangled)
        }
        _ => None,
    }
}

/// The view a `readonly` collection of `mangled` renders as: `Map`'s and
/// `Set`'s (an array's is TypeScript's own `readonly T[]`).
fn readonly_view_of(mangled: &MangledName) -> Option<&'static str> {
    READONLY_VIEWS
        .iter()
        .filter(|(collection, _, _)| *collection != "Array")
        .find(|(collection, _, _)| *mangled == submilli_front_end::mangle::prelude(collection))
        .map(|(_, view, _)| *view)
}

/// The prelude's methods whose type upstream's checker computes instead
/// of reading it from the declaration, by interface: `Array#flat`
/// (`array_flat_return_type`: the element type un-nested by a literal
/// depth). The internal file declares them as TypeScript types them.
pub(super) const CHECKER_TYPED_METHODS: [(&str, &str); 1] = [("Array", "flat")];

/// Whether the prelude's `interface`'s `method` is in
/// [`CHECKER_TYPED_METHODS`].
pub(super) fn is_checker_typed(interface: &str, method: &str) -> bool {
    CHECKER_TYPED_METHODS.contains(&(interface, method))
}

/// The prelude's types that upstream puts in scope by their key: its
/// interfaces, aliases and classes (`populate_prelude`); a namespaced key
/// (`Temporal#Duration`) is the namespace's type, rendered there, and a key
/// that is no plain name (one `names::binding` would encode) no program
/// can name.
pub(super) fn global_prelude_types(
    prelude: &PackageDeclaration,
) -> impl Iterator<Item = (&str, &TypeSymbol)> {
    prelude
        .types
        .iter()
        .filter(|(key, symbol)| is_global_prelude_type(key, symbol))
        .map(|(key, symbol)| (key.as_str(), symbol))
}

/// Whether the prelude's `key` is one of [`global_prelude_types`]: an
/// interface, alias or class of a plain name, no view's alias, no utility
/// alias the internal file writes as TypeScript's text
/// ([`super::internal::is_utility_alias`]), and none of the names the pin's
/// checker gives its own meaning ([`super::internal::is_checkers_name`]:
/// `Function`, `Symbol`, ...), which the runtime's prelude does not declare
/// (D-117).
fn is_global_prelude_type(key: &str, symbol: &TypeSymbol) -> bool {
    matches!(
        symbol.kind,
        TypeKind::Interface { .. } | TypeKind::Alias { .. } | TypeKind::Class { .. }
    ) && names::binding(key) == *key
        && !is_view_alias(key, symbol)
        && !super::internal::is_utility_alias(key, symbol)
        && !super::internal::is_checkers_name(key)
}

/// The global namespaces: the prelude's and the host packages', by package
/// and key, but those named as the pin's checker's own names (D-117).
fn global_namespaces<'d>(
    prelude: &'d PackageDeclaration,
    host: &[&'d PackageDeclaration],
) -> impl Iterator<Item = (&'d str, &'d String, &'d NamespaceSymbol)> {
    std::iter::once(prelude)
        .chain(host.iter().copied())
        .flat_map(|declaration| {
            declaration
                .namespaces
                .iter()
                .map(move |(key, namespace)| (declaration.package_name.as_str(), key, namespace))
        })
        .filter(|(_, key, _)| !super::internal::is_checkers_name(key))
}

/// Whether the prelude's `key` is an alias of a read-only collection
/// (`type ReadonlyMap<K, V> = readonly Map<K, V>`), which the internal file
/// declares as the collection's view of that name instead.
pub(super) fn is_view_alias(key: &str, symbol: &TypeSymbol) -> bool {
    matches!(
        &symbol.kind,
        TypeKind::Alias { ty: Type::Readonly(inner), .. }
            if matches!(&**inner, Type::InterfaceRef { mangled, .. } | Type::ClassRef { mangled, .. } if readonly_view_of(mangled) == Some(key))
    )
}

/// The global values, by name, as upstream's `populate_prelude` fills its
/// table, a later entry replacing an earlier one of the same name: the
/// prelude's constructor bindings (a constant of an interface type) and
/// [`PUBLIC_PRELUDE_VALUES`] by key, those by symbol name where the key is
/// a dispatch key, then the host packages' functions, but a [`FINALIZER`];
/// without the names a declaration cannot have.
pub(super) fn global_values<'d>(
    prelude: &'d PackageDeclaration,
    host: &[&'d PackageDeclaration],
) -> BTreeMap<String, (&'d str, &'d ValueSymbol)> {
    let mut values: BTreeMap<String, (&'d str, &'d ValueSymbol)> = BTreeMap::new();
    let prelude_name = prelude.package_name.as_str();
    for (key, symbol) in &prelude.values {
        let constructor_binding = matches!(
            &symbol.kind,
            ValueKind::Const {
                ty: Type::InterfaceRef { .. },
                ..
            }
        );
        if constructor_binding || PUBLIC_PRELUDE_VALUES.contains(&key.as_str()) {
            values.insert(key.clone(), (prelude_name, symbol));
        }
    }
    for (key, symbol) in &prelude.values {
        if *key != symbol.name && PUBLIC_PRELUDE_VALUES.contains(&symbol.name.as_str()) {
            values.insert(symbol.name.clone(), (prelude_name, symbol));
        }
    }
    for declaration in host {
        for (key, symbol) in &declaration.values {
            if key != FINALIZER && matches!(symbol.kind, ValueKind::Function { .. }) {
                values.insert(key.clone(), (declaration.package_name.as_str(), symbol));
            }
        }
    }
    values.retain(|name, _| {
        names::binding(name) == *name && !super::internal::is_checkers_name(name)
    });
    values
}

/// A package's types at the top of its module: its exports, whatever text
/// names them (`export { T as "a.b" }`). A namespace's types are mirrored
/// into `types` ([`mirrors_namespace_type`]) and rendered in their
/// namespace.
fn module_types(declaration: &PackageDeclaration) -> impl Iterator<Item = (&String, &TypeSymbol)> {
    declaration
        .types
        .iter()
        .filter(|(key, _)| !mirrors_namespace_type(&declaration.namespaces, key))
}

/// Whether `key` is what a type of `namespaces` is mirrored under
/// (`NamespaceSymbol`): the names of its namespaces, from the top, and its
/// own, with a `.` or a `#` (the prelude's `Temporal#Instant`) between.
fn mirrors_namespace_type(namespaces: &BTreeMap<String, NamespaceSymbol>, key: &str) -> bool {
    let mut within = namespaces;
    let mut rest = key;
    while let Some((name, inner)) = rest.split_once(['.', '#']) {
        let Some(namespace) = within.get(name) else {
            return false;
        };
        if namespace.types.contains_key(inner) {
            return true;
        }
        within = &namespace.namespaces;
        rest = inner;
    }
    false
}

/// The global name of the namespace `key` of the package in `file`.
fn module_namespace_name(file: FileIndex, key: &str) -> String {
    format!("{NAMESPACE_PREFIX}{file}_{}", names::binding(key))
}

/// Whether a module's type of `key` is declared and exported as itself:
/// its key is an identifier, and it is no value (a class or enum) of a
/// type-only package or one the package exports as a type alone
/// (`TypeSymbol::type_only`, CD-039).
fn exported_as_is(key: &str, symbol: &TypeSymbol, types_only: bool) -> bool {
    names::binding(key) == *key && !((types_only || symbol.type_only) && is_value_type(symbol))
}

/// Whether the module of `declaration` declares a value beside its type of
/// the key `key`: a class there is an interface beside it (D-703).
fn is_beside_value(declaration: &PackageDeclaration, key: &str, types_only: bool) -> bool {
    !types_only && declaration.values.contains_key(key)
}

/// The value `value` that `declaration` exports under `key`, with the type
/// it exports beside it.
fn exported_value<'a>(
    declaration: &'a PackageDeclaration,
    key: &str,
    value: &'a ValueSymbol,
) -> ExportedValue<'a> {
    ExportedValue {
        value: value.mangled_name.as_str(),
        beside: declaration
            .types
            .get(key)
            .map(|symbol| symbol.mangled_name.as_str()),
    }
}

/// Whether the module of `declaration` exports the value of the key `key`
/// as a type alone, and so the type beside it.
fn exports_type_alone(declaration: &PackageDeclaration, key: &str) -> bool {
    declaration
        .values
        .get(key)
        .is_some_and(|value| value.type_only)
}

/// The name a class or an enum is declared by, whatever a package exports
/// it as: the last of its mangled name, encoded where no declaration binds
/// it.
fn own_name(symbol: &TypeSymbol) -> String {
    names::binding(&mangle::last_segment(&symbol.mangled_name))
}

/// The classes and enums the module of `declaration`, in `file`, exports
/// under another key than their own names ([`OwnName`]), by mangled name:
/// each that it exports under an identifier, but those `is_elsewhere` says
/// another module declares.
fn own_names(
    file: FileIndex,
    declaration: &PackageDeclaration,
    types_only: bool,
    is_elsewhere: impl Fn(&TypeSymbol) -> bool,
) -> BTreeMap<&str, OwnName<'_>> {
    let is_plain = |key: &str, symbol: &TypeSymbol| {
        is_value_type(symbol)
            && exported_as_is(key, symbol, types_only)
            && !is_beside_value(declaration, key, types_only)
    };
    let renamed: BTreeSet<&str> = module_types(declaration)
        .filter(|(key, symbol)| {
            is_value_type(symbol) && **key != own_name(symbol) && !is_elsewhere(symbol)
        })
        .map(|(_, symbol)| symbol.mangled_name.as_str())
        .collect();
    let mut own: BTreeMap<&str, OwnName<'_>> = BTreeMap::new();
    let mut taken: BTreeSet<Rc<str>> = BTreeSet::new();
    for (key, symbol) in module_types(declaration) {
        let mangled = symbol.mangled_name.as_str();
        if !renamed.contains(mangled) || !is_plain(key, symbol) || own.contains_key(mangled) {
            continue;
        }
        // What the module exports by its name: itself, where one of its keys
        // is that, or something else, which the module binds the name to (an
        // export as a type alone, too, which imports its hidden declaration
        // by its key). The name is read as written, and two names encoded
        // (`infer`) are one only where they are written one.
        let written = mangle::last_segment(&symbol.mangled_name);
        let name: Rc<str> = names::binding(&written).into();
        let named = declaration.types.get_key_value(&*written);
        let is_itself = named.is_none_or(|(_, other)| other.mangled_name == symbol.mangled_name);
        let declared = match named {
            Some((key, other)) if is_itself && is_plain(key, other) => OwnName {
                symbol: other,
                key,
                local: name,
                exported: true,
                namespace: None,
            },
            _ if is_itself
                && !is_beside_value(declaration, &written, types_only)
                && taken.insert(Rc::clone(&name)) =>
            {
                OwnName {
                    symbol,
                    key,
                    local: name,
                    exported: false,
                    namespace: None,
                }
            }
            _ => {
                let index = own.len();
                OwnName {
                    symbol,
                    key,
                    local: format!("{OWN_ALIAS_PREFIX}{index}").into(),
                    exported: false,
                    namespace: Some(format!("{HIDDEN_PREFIX}m{file}_{index}_{name}")),
                }
            }
        };
        own.insert(mangled, declared);
    }
    own
}

/// Whether `symbol` is an enum.
fn is_enum(symbol: &TypeSymbol) -> bool {
    matches!(
        symbol.kind,
        TypeKind::NumberEnum { .. } | TypeKind::StringEnum { .. }
    )
}

/// Whether `symbol` is a type that carries a value: a class or an enum.
fn is_value_type(symbol: &TypeSymbol) -> bool {
    matches!(
        symbol.kind,
        TypeKind::Class { .. } | TypeKind::NumberEnum { .. } | TypeKind::StringEnum { .. }
    )
}

/// `export { local as name };`, of the type alone where `type_only` says.
fn write_export(out: &mut String, local: &str, name: &str, type_only: bool) {
    out.push_str(if type_only {
        "export type { "
    } else {
        "export { "
    });
    out.push_str(local);
    out.push_str(" as ");
    names::export_name(out, name);
    out.push_str(" };\n");
}

/// `export { key as name } from "package";`, of the export `home`.
fn write_re_export(out: &mut String, home: Home<'_>, name: &str) {
    out.push_str("export { ");
    names::export_name(out, home.key);
    out.push_str(" as ");
    names::export_name(out, name);
    out.push_str(" } from ");
    names::string_literal(out, &home.declaration.package_name);
    out.push_str(";\n");
}

/// `export { local as "name" };` when a declaration exported as `local`
/// has another name of its own. A name `default` is exported too: a
/// default import binds the module's namespace in `submilli` mode (row
/// `default-import-namespace`), so only `import { default as d }` names it,
/// as upstream's named import does (I-039).
fn export_alias(out: &mut String, local: &str, name: &str) {
    if local != name {
        write_export(out, local, name, false);
    }
}

/// The number of type parameters a reference to `target` takes: an enum
/// none; `None` for a target no type reference names.
fn arity(target: &TypeSymbol) -> Option<usize> {
    match &target.kind {
        TypeKind::Interface { generics, .. }
        | TypeKind::Alias { generics, .. }
        | TypeKind::Class { generics, .. } => Some(generics.len()),
        TypeKind::NumberEnum { .. } | TypeKind::StringEnum { .. } => Some(0),
    }
}

/// The declaration and type arguments an interface's base names: a
/// reference, or an alias's label carrying its body.
fn base_reference(base: &Type) -> Option<(&MangledName, &[Type])> {
    match base {
        Type::InterfaceRef { mangled, args, .. }
        | Type::ClassRef { mangled, args, .. }
        | Type::AliasRef { mangled, args, .. }
        | Type::Alias { mangled, args, .. } => Some((mangled, args)),
        _ => None,
    }
}

/// An interface's or object type's property name as source.
fn property_written(name: &str) -> String {
    let mut written = String::new();
    names::property_name(&mut written, name);
    written
}

/// A class member's name as source: a member named `constructor` is
/// written computed, as `constructor` and `"constructor"` both declare the
/// class's constructor.
fn class_member_name(name: &str) -> String {
    if name == "constructor" {
        return "[\"constructor\"]".to_string();
    }
    property_written(name)
}

/// The bytes a path of names holds: its vector, each name's string and
/// its text.
fn path_cost(path: &[String]) -> usize {
    path.iter()
        .fold(std::mem::size_of::<Vec<String>>(), |sum, name| {
            sum.saturating_add(std::mem::size_of::<String>())
                .saturating_add(name.len())
        })
}

/// A reference of `form` (other than an import) to the place of `export`
/// at `path`.
fn write_form(out: &mut String, form: Form, place: &Place<'_>) {
    let path = &place.path;
    match (form, place.export) {
        (Form::Own, _) => out.push_str(place.named_in_module().unwrap_or_default()),
        (Form::AliasNamespace, Some((_, file))) => {
            out.push_str("globalThis.");
            out.push_str(&module_alias_namespace(file));
            out.push('.');
            push_path(out, path);
        }
        (Form::ImportType | Form::Imported, Some((package, _))) => {
            out.push_str("import(");
            names::string_literal(out, package);
            out.push_str(").");
            push_path(out, path);
        }
        (_, _) => {
            out.push_str("globalThis.");
            push_path(out, path);
        }
    }
}

/// A parent class's place as the internal file names it in `typeof`: a
/// global by its path, an export by `import("<package>").<path>`.
fn write_parent_place(out: &mut String, place: &Place<'_>) {
    if let Some((package, _)) = place.export {
        out.push_str("import(");
        names::string_literal(out, package);
        out.push_str(").");
    }
    push_path(out, &place.path);
}

/// The global namespace of the aliases the module of `file` exports.
fn module_alias_namespace(file: FileIndex) -> String {
    format!("{MODULE_ALIAS_PREFIX}{file}")
}

fn push_path(out: &mut String, path: &[String]) {
    for (index, segment) in path.iter().enumerate() {
        if index > 0 {
            out.push('.');
        }
        out.push_str(segment);
    }
}

/// The last segment of a dotted type name (`Temporal.Duration`).
fn local_name(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}

/// `<T, U>`: the names as type arguments, each declarable
/// ([`names::binding`]); nothing for none. A declaration's list, with its
/// bounds, is [`Renderer::type_parameters`].
pub(super) fn generic_list(out: &mut String, generics: &[String]) {
    if generics.is_empty() {
        return;
    }
    out.push('<');
    generic_names(out, generics);
    out.push('>');
}

/// `T, U` of `generics`, each declarable.
fn generic_names(out: &mut String, generics: &[String]) {
    for (index, name) in generics.iter().enumerate() {
        if index > 0 {
            out.push_str(", ");
        }
        out.push_str(&names::binding(name));
    }
}

/// A class member's modifier, TypeScript's for its visibility: a
/// `protected` member (CD-006, at the pin since `fe70ef28`) stays reachable
/// from a subclass, a `private` one only inside its class.
fn visibility(out: &mut String, visibility: Visibility) {
    out.push_str(match visibility {
        Visibility::Public => "",
        Visibility::Private => "private ",
        Visibility::Protected => "protected ",
    });
}

fn visibility_of(table: &BTreeMap<String, Visibility>, name: &str) -> Visibility {
    table.get(name).copied().unwrap_or_default()
}

/// Whether TypeScript indexes by `key` (`isValidIndexKeyType`): `string`,
/// `number`, a pattern template (`${string}-x`), or a union of those.
pub(super) fn is_index_key(key: &Type) -> bool {
    is_index_key_within(key, 0)
}

/// [`is_index_key`] of a key `depth` levels down; none past [`MAX_DEPTH`].
fn is_index_key_within(key: &Type, depth: usize) -> bool {
    let Ok(depth) = deeper(depth) else {
        return false;
    };
    match key {
        Type::String | Type::Number => true,
        Type::TemplateLiteral { substitutions, .. } => {
            !substitutions.is_empty()
                && substitutions.iter().all(|substitution| {
                    matches!(substitution, Type::String | Type::Number | Type::BigInt)
                })
        }
        Type::Union(members) => {
            !members.is_empty()
                && members
                    .iter()
                    .all(|member| is_index_key_within(member, depth))
        }
        Type::Refined { original, .. } => is_index_key_within(original, depth),
        Type::Alias { ty, .. } => is_index_key_within(ty, depth),
        _ => false,
    }
}

/// Whether an object's index renders as a mapped type: a `string` key
/// whose `keyof` holds no number (`IndexSignature::string_keyof_includes_number`).
fn is_mapped(index: &IndexSignature) -> bool {
    !index.string_keyof_includes_number && *index.key == Type::String
}

/// Whether [`Renderer::object_type`] writes `fields` and `signatures` as an
/// intersection with a mapped type, which binds looser than `[]`.
fn is_intersection_of_mapped(
    fields: &BTreeMap<String, ObjectField>,
    signatures: &[&IndexSignature],
) -> bool {
    let mapped = signatures.iter().filter(|index| is_mapped(index)).count();
    mapped > 0 && (!fields.is_empty() || signatures.len() > 1)
}

/// The parts of a [`Type::Mapped`].
struct Mapped<'t> {
    key: &'t String,
    constraint: &'t Type,
    name: Option<&'t Type>,
    template: &'t Type,
    optional: MappedModifier,
    readonly: MappedModifier,
}

/// `depth` one level down, or a failure past [`MAX_DEPTH`].
pub(super) fn deeper(depth: usize) -> Result<usize, CompilerFailure> {
    match depth.checked_add(1) {
        Some(next) if next <= MAX_DEPTH => Ok(next),
        // A defence: `check_declaration_types` measures every type.
        _ => Err(CompilerFailure::Limit {
            stage: CompilerStage::Infer,
            span: None,
            message: format!("a declaration nests deeper than {MAX_DEPTH} levels"),
            help: vec!["flatten the declaration's types".to_string()],
        }),
    }
}

/// The names of the statics of the class `symbol` that TypeScript sees:
/// those it lists as inherited (`inherited_from`) where `inherited` says,
/// else its own.
fn static_names(symbol: &TypeSymbol, inherited: bool) -> BTreeSet<&str> {
    let TypeKind::Class {
        statics,
        static_fields,
        static_accessors,
        ..
    } = &symbol.kind
    else {
        return BTreeSet::new();
    };
    let methods = statics
        .iter()
        .filter(|(_, sig)| !sig.private_name && sig.inherited_from.is_some() == inherited)
        .map(|(name, _)| name.as_str());
    let fields = static_fields
        .iter()
        .filter(|(_, sig)| !sig.private_name && sig.inherited_from.is_some() == inherited)
        .map(|(name, _)| name.as_str());
    let accessors = static_accessors
        .iter()
        .filter(|half| !half.accessor.private_name() && half.inherited_from.is_some() == inherited)
        .map(|half| half.accessor.name());
    methods.chain(fields).chain(accessors).collect()
}

/// Whether the class `kind` has a member of a private name its source
/// declares ([`TypeKind::has_private_names`]), not counting the storage of
/// an auto-accessor, whose name no source writes (D-758): TypeScript's
/// declaration emit writes `#private;` for the one and not the other
/// (I-644).
fn has_declared_private_names(kind: &TypeKind) -> bool {
    let TypeKind::Class {
        fields,
        methods,
        statics,
        static_fields,
        accessors,
        static_accessors,
        ..
    } = kind
    else {
        return false;
    };
    let declared = |name: &str| !crate::lowering::is_auto_accessor_storage(name);
    fields
        .iter()
        .chain(static_fields.iter())
        .any(|(name, field)| field.private_name && declared(name))
        || methods
            .values()
            .chain(statics.values())
            .any(|method| method.private_name)
        || accessors
            .iter()
            .chain(static_accessors.iter().map(|entry| &entry.accessor))
            .any(AccessorSig::private_name)
}

/// The state of [`Renderer::find_unimplemented_abstract`]'s walk down the
/// placed classes: of each member name, whether each declaration of it on
/// the path from the root is abstract; how many names are open; and the
/// placed classes entered (each once, a circle's included).
#[derive(Default)]
struct OpenWalk<'d> {
    declared: BTreeMap<&'d str, Vec<bool>>,
    open: usize,
    entered: BTreeSet<&'d str>,
}

/// A step of [`OpenWalk::run`]: a class to decide (and enter, where it is
/// the placed one of its name), or the names a class declared, to leave.
enum OpenStep<'d> {
    Decide(&'d TypeSymbol),
    Leave(Vec<&'d str>),
}

impl<'d> OpenWalk<'d> {
    /// Decides `roots` and every class below them, each at the state of its
    /// parent, into `answers`; enters (declares the members of, and walks
    /// below) each placed class (`shared` of its name is itself) once.
    fn run(
        &mut self,
        roots: Vec<&'d TypeSymbol>,
        children: &BTreeMap<&'d str, Vec<&'d TypeSymbol>>,
        answers: &mut BTreeMap<*const TypeSymbol, bool>,
        shared: &dyn Fn(&str) -> Option<&'d TypeSymbol>,
    ) {
        let mut steps: Vec<OpenStep<'d>> = roots.into_iter().map(OpenStep::Decide).collect();
        while let Some(step) = steps.pop() {
            match step {
                OpenStep::Decide(class) => {
                    answers
                        .entry(std::ptr::from_ref(class))
                        .or_insert_with(|| self.leaves_open(class));
                    let mangled = class.mangled_name.as_str();
                    let placed = shared(mangled).is_some_and(|target| std::ptr::eq(target, class));
                    if placed && self.entered.insert(mangled) {
                        steps.push(OpenStep::Leave(self.declare(class)));
                        if let Some(below) = children.get(mangled) {
                            steps.extend(below.iter().copied().map(OpenStep::Decide));
                        }
                    }
                }
                OpenStep::Leave(names) => {
                    for name in names {
                        let before = self.is_open(name);
                        if let Some(declarations) = self.declared.get_mut(name) {
                            declarations.pop();
                        }
                        self.count(before, self.is_open(name));
                    }
                }
            }
        }
    }

    /// Whether the name `name` is open: its nearest declaration abstract.
    fn is_open(&self, name: &str) -> bool {
        self.declared
            .get(name)
            .and_then(|declarations| declarations.last())
            .copied()
            .unwrap_or(false)
    }

    /// Counts a name that was open `before` and is open `after`.
    fn count(&mut self, before: bool, after: bool) {
        match (before, after) {
            (false, true) => self.open = self.open.saturating_add(1),
            (true, false) => self.open = self.open.saturating_sub(1),
            _ => {}
        }
    }

    /// Whether `class`, at its parent's state, leaves an open name open:
    /// more are open than it declares concretely.
    fn leaves_open(&self, class: &TypeSymbol) -> bool {
        let concrete: BTreeSet<&str> = class_members(&class.kind)
            .filter(|&(name, is_abstract)| !is_abstract && self.is_open(name))
            .map(|(name, _)| name)
            .collect();
        self.open > concrete.len()
    }

    /// Declares the members of `class` (of a name declared twice, its last
    /// declaration), returning the names to leave.
    fn declare(&mut self, class: &'d TypeSymbol) -> Vec<&'d str> {
        let own: BTreeMap<&'d str, bool> = class_members(&class.kind).collect();
        let mut names = Vec::with_capacity(own.len());
        for (name, is_abstract) in own {
            let before = self.is_open(name);
            self.declared.entry(name).or_default().push(is_abstract);
            self.count(before, is_abstract);
            names.push(name);
        }
        names
    }
}

/// The instance members of the class `class` (its fields, methods and
/// accessors), each name with whether it is abstract.
fn class_members(class: &TypeKind) -> impl Iterator<Item = (&str, bool)> {
    let (fields, methods, accessors) = match class {
        TypeKind::Class {
            fields,
            methods,
            accessors,
            ..
        } => (Some(fields), Some(methods), Some(accessors)),
        _ => (None, None, None),
    };
    let fields = fields
        .into_iter()
        .flatten()
        .map(|(name, sig)| (name.as_str(), sig.abstract_property));
    let methods = methods
        .into_iter()
        .flatten()
        .map(|(name, sig)| (name.as_str(), sig.abstract_member));
    let accessors = accessors
        .into_iter()
        .flatten()
        .map(|accessor| (accessor.name(), accessor.abstract_member()));
    fields.chain(methods).chain(accessors)
}
