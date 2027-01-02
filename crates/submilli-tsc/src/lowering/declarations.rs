//! The script's own type declarations (INT-016, D-199, D-214): each
//! `interface`, `type` and `enum` of a script is a `TypedTypeDecl` of the
//! typed AST and an entry of the script's package (a `TypeSymbol`, as
//! upstream's front end binds one: an interface dispatched through a
//! vtable), under its mangled name.
//!
//! The entries are found before anything is lowered ([`ScriptTypes`]),
//! each with what a type that names it needs at once (its key, its type
//! parameters, an enum's members, whether an alias names itself), so that
//! a declaration's members can name any type of the script, in any
//! order. Each declaration is then built from the checker's types of its
//! members ([`Lowerer::declare_types`]); the lowering reads a built entry
//! as it reads one of the global scope (`declared`), so a type that names
//! it, an interface's runtime test, a member read or call and an enum's
//! test need nothing of their own.
//!
//! An interface declared more than once is one entry and one declaration,
//! the first's, of the members and bases of each declaration in the
//! source's order (repeated interfaces merge, O-73; INT-025).
//!
//! A type declared in a block is lifted to the script's types under a key
//! of its own, as upstream's `lower_local_types` keys one: its name, `%`,
//! the start of its block, and, where it lifts the type parameters of the
//! function around it (which become its leading type parameters), `%`
//! and their count.
//!
//! A declaration the lowering cannot express is one STC0025 error at the
//! declaration, and a type that names it is refused without an error of
//! its own: an interface that extends another (CD-005, approved: INT-017), merged
//! declarations but an interface's or an enum's (a class merged with
//! an interface, the operator's rejection O-73), a member of no lowering, an enum of number and
//! string members (row `enum-forms`) or of a member computed at run time.

use std::cell::{Cell, OnceCell};
use std::collections::{BTreeMap, BTreeSet};

use rustc_hash::{FxHashMap, FxHashSet};
use submilli_front_end::compiler_error::CompilerFailure;
use submilli_front_end::typed_ast::{
    TypedInterfaceDecl, TypedInterfaceMember, TypedNumberEnumDecl, TypedNumberEnumMember,
    TypedParam, TypedStringEnumDecl, TypedStringEnumMember, TypedTypeAliasDecl, TypedTypeDecl,
};
use submilli_front_end::{
    Dispatch, GenericParameters, Ident, IndexSignature, MangledName, MemberKey, MethodOverload,
    MethodSig, Param, PropertySig, Span, StaticAccessorSig, Type, TypeKind, TypeSymbol, mangle,
};

use super::kept_memory::{bytes_of_declared, bytes_of_type, failure_of_budget};
use super::module_set::ModuleSet;
use super::parameters::PastStop;
use super::script::{Lowerer, Step, Stop, present};
use super::structures::{SignaturePredicate, without_undefined};
use super::types::{Cause, Lowered, NotLowered, Outside, Walk};
use crate::ast::Ast;
use crate::enum_values::{EnumValues, enum_values, is_run_time_value};
use crate::prelude::{
    Checker, IndexInfoId, LiteralValue, ModifierFlags, Node, SignatureId, SignatureKind,
    SymbolFlags, SymbolId, SyntaxKind, TypeId,
};
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::{Files, literal_text, text_of};
use submilli_front_end::type_size::TypeTooLarge;

/// The kind of a type the script declares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DeclarationKind {
    Interface,
    Alias,
    Enum,
    Class,
}

/// How far a declaration got.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// Found; its entry is not built yet.
    Found,
    /// Its entry and its `TypedTypeDecl` are built.
    Built,
    /// Refused, with its error.
    Refused,
}

/// What a declaration of each kind holds beside what all have.
enum Form {
    Interface,
    Alias {
        /// Whether its declaration names it again, itself or through
        /// other aliases of the script.
        recursive: bool,
        /// For each of its type parameters, whether its body names it.
        used: Vec<bool>,
    },
    Enum {
        /// The members of every declaration, in the source's order.
        values: EnumValues,
        /// Each declaration (the first, then its parts), with, for an enum
        /// of the top level but a `const` one, the index of its statement
        /// there, before which a function the statements name may run
        /// (`EarlyReaders`) where the declaration's members are not yet
        /// set.
        positions: Vec<(Node, Option<usize>)>,
    },
    /// A class of the top level (`classes`, INT-024).
    Class,
}

/// A type the script declares.
///
/// Its state and its built entry are cells: they are set once each, by
/// `Lowerer::declare_types`, while the lowering reads every declaration of
/// the script through the `Library` (a declaration's members name the
/// others, which are found, built or refused), so the registry is shared
/// from the start; a state only moves from `Found` to `Built` or
/// `Refused`.
pub(super) struct ScriptType {
    pub(super) declaration: Node,
    pub(super) symbol: SymbolId,
    /// The name it declares.
    name: String,
    /// Its key: its name, or for a type declared in a block the name with
    /// the block's start and the count of the type parameters it lifts.
    pub(super) key: String,
    /// The type parameters it lifts from the function around it, the
    /// checker's, in order: its leading type parameters.
    lifted: Vec<TypeId>,
    /// Their names as the function names them, which a type that names
    /// the declaration inside the function passes.
    lifted_names: Vec<String>,
    /// How it merges with another declaration of the script of its name.
    merged: Merged,
    /// An interface's later declarations, which merge with this first one
    /// (repeated interfaces merge, O-73): its members, bases and
    /// documentation are theirs too, in the source's order.
    parts: Vec<Node>,
    /// The declaration whose type parameters are its own: of an
    /// interface, its part of the most (each other part's are a start of
    /// them); of any other, its declaration.
    generic_declaration: Node,
    form: Form,
    /// What a type that names it reads before it is built: its key,
    /// mangled name, type parameters and an enum's members.
    stub: TypeSymbol,
    state: Cell<State>,
    built: OnceCell<TypeSymbol>,
    /// A class's static accessors, by their property's name, which its
    /// entry has no place for (`classes`): noted where the entry is built.
    static_accessors: OnceCell<std::collections::BTreeMap<String, StaticAccessor>>,
    /// A class's own properties over the static fields it inherits, by
    /// their name (`classes`' `StaticShadow`): noted once for every class,
    /// before any static is lowered.
    static_shadows: OnceCell<std::collections::BTreeMap<String, StaticShadow>>,
    /// The names of a class's static methods a write names, each held in a
    /// static field (`static_shadows`), whose functions are named apart
    /// from the fields' globals (`static_names::HELD`): noted where the
    /// entry is built.
    held_statics: OnceCell<std::collections::BTreeSet<String>>,
    /// The copies a class has of the static methods and accessors' halves
    /// that read `this`, of its own class and of the classes it extends
    /// (`static_copies`), each with its function's name: noted once for
    /// every class, before any static is lowered.
    static_copies: OnceCell<std::collections::BTreeMap<super::static_copies::Copied, MangledName>>,
    /// The global of whether a class of the top level whose static
    /// initialization may run code is defined, which each use of its name
    /// outside its body in a function reads first (`outer_bindings`,
    /// I-425): noted once for every class, with its copies; `None` for any
    /// other class.
    outer_guard: OnceCell<Option<MangledName>>,
}

/// How a declaration of the script merges with another of its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Merged {
    /// It merges with none (an interface's later declarations are its
    /// parts, no other declaration).
    No,
    /// A class merged with an interface: the operator's rejection (O-73,
    /// row `interface-merging`), reported at the interface.
    ClassWithInterface,
    /// Any other merge: one the pin rejects (an interface beside an alias,
    /// TS2300), refused.
    Other,
}

/// A class's own property over a static field of a class of its chain
/// (`D.s = 1` of a `D` that inherits `B`'s `s`, which JavaScript gives `D`
/// as an own property, leaving `B`'s), or over a static accessor it
/// inherits, which a base's field written through `super` in a static
/// member run on it gives it (I-352): two globals, its value and whether
/// it is present, behind a static accessor of the class (`accessor`, its
/// halves functions of the tree, `static_shadows`) whose getter reads the
/// value where it is present and the chain's otherwise, and whose setter
/// writes it present (over an accessor, the accessor's setter where no
/// own property is along the chain).
#[derive(Debug)]
pub(super) struct StaticShadow {
    /// The accessor its reads and writes call: of the field's type, or of
    /// the inherited accessor's getter's.
    pub(super) accessor: StaticAccessor,
    /// The global of its value.
    pub(super) value: submilli_front_end::MangledName,
    /// The global of whether it is present.
    pub(super) present: submilli_front_end::MangledName,
    /// What it is an own property over.
    pub(super) over: ShadowOver,
}

/// What a class's own property (`StaticShadow`) is over: the nearest
/// static of its name the class inherits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ShadowOver {
    /// A static field, which a write through the class defines the
    /// property over (the setter defines it).
    Field,
    /// A static accessor of the class `owner`, whose getter and setter run
    /// on the class while no own property is along the chain; a write
    /// through `super` defines the property by its own function,
    /// `define`.
    Accessor {
        owner: submilli_front_end::MangledName,
        define: submilli_front_end::MangledName,
    },
    /// The class's own static field, which redeclares a static the class
    /// inherits and which code of its class may read before its
    /// initializer has run (I-354): JavaScript's class has no own property
    /// of the name until the initializer defines it, and reads the
    /// inherited one before. Its value is the field's global; its
    /// initializer makes it present.
    Own,
}

/// A static accessor's property of a class of the script (`static get x()`,
/// `static set x(v)`): the type of each half it declares. Each half is a
/// function of the tree (`classes`).
#[derive(Debug)]
pub(super) struct StaticAccessor {
    /// The getter's result, where it declares one.
    pub(super) getter: Option<submilli_front_end::Type>,
    /// The setter's parameter's type, where it declares one.
    pub(super) setter: Option<submilli_front_end::Type>,
    /// The names of its getter's and its setter's functions
    /// (`static_names`; a package's class's, the ones its declaration
    /// gives).
    pub(super) functions: [submilli_front_end::MangledName; 2],
    /// Whether the property is a private name (`static get #g()`, `static
    /// accessor #a`).
    pub(super) private_name: bool,
    /// Whether its getter and its setter read `this`, as the declaration of
    /// a dependency's class says (`StaticAccessorSig::reads_this`,
    /// `dependency_statics`); a class of the tree's reads its own bodies.
    pub(super) reads_this: [bool; 2],
    /// The class a dependency's class lists it as inherited from, where its
    /// declaration says one (`StaticAccessorSig::inherited_from`).
    pub(super) inherited_from: Option<submilli_front_end::MangledName>,
}

/// The static accessors of the classes `types` of the global scope, each
/// class's by its mangled name, then by the property's: each half's type,
/// and its function (CD-038, `<class>#static#…` as the halves the script's
/// own classes name, D-425). A private name's is none (the renderer writes it nowhere); nor a
/// property of a half whose function is not so named, which a consumer
/// would not call (a caller's malformed declaration, which
/// `global_scope::check_well_formed` rejects before the scope is built,
/// INT-133: no declaration reaches this defence). A half the property
/// lacks takes the key the script's own would.
fn declared_static_accessors<'t>(
    types: impl Iterator<Item = &'t TypeSymbol>,
) -> FxHashMap<MangledName, BTreeMap<String, StaticAccessor>> {
    let mut by_class = FxHashMap::default();
    for symbol in types {
        let TypeKind::Class {
            static_accessors, ..
        } = &symbol.kind
        else {
            continue;
        };
        if static_accessors.is_empty() {
            continue;
        }
        let prefix = submilli_front_end::mangle::static_member(&symbol.mangled_name, "");
        let mut halves: BTreeMap<&str, [Option<(&Type, &StaticAccessorSig)>; 2]> = BTreeMap::new();
        let mut malformed: BTreeSet<&str> = BTreeSet::new();
        for half in static_accessors {
            let name = half.accessor.name();
            if half.accessor.private_name() {
                continue;
            }
            if !half.function.as_str().starts_with(prefix.as_str()) {
                malformed.insert(name);
                continue;
            }
            let [getter, setter] = halves.entry(name).or_default();
            match &half.accessor {
                submilli_front_end::AccessorSig::Getter { ret_ty, .. } => {
                    *getter = Some((ret_ty, half));
                }
                submilli_front_end::AccessorSig::Setter { param, .. } => {
                    *setter = Some((&param.ty, half));
                }
            }
        }
        let accessors: BTreeMap<String, StaticAccessor> = halves
            .into_iter()
            .filter(|(name, _)| !malformed.contains(name))
            .map(|(name, [getter, setter])| {
                let function = |half: Option<(&Type, &StaticAccessorSig)>, is_getter: bool| {
                    half.map_or_else(
                        || {
                            let half = super::static_names::half(is_getter);
                            super::static_names::marked(&symbol.mangled_name, name, &[half])
                        },
                        |(_, sig)| sig.function.clone(),
                    )
                };
                let accessor = StaticAccessor {
                    reads_this: [getter, setter]
                        .map(|half| half.is_some_and(|(_, sig)| sig.reads_this)),
                    inherited_from: getter
                        .or(setter)
                        .and_then(|(_, sig)| sig.inherited_from.clone()),
                    getter: getter.map(|(ty, _)| ty.clone()),
                    setter: setter.map(|(ty, _)| ty.clone()),
                    functions: [function(getter, true), function(setter, false)],
                    private_name: false,
                };
                (name.to_string(), accessor)
            })
            .collect();
        by_class
            .entry(symbol.mangled_name.clone())
            .or_insert(accessors);
    }
    by_class
}

impl StaticAccessor {
    /// The function of its getter (where `is_getter` says) or its setter.
    pub(super) fn function(&self, is_getter: bool) -> &MangledName {
        let [getter, setter] = &self.functions;
        if is_getter { getter } else { setter }
    }
}

impl ScriptType {
    /// Whether its declaration was refused.
    pub(super) fn is_refused(&self) -> bool {
        self.state.get() == State::Refused
    }

    /// Its entry: the built one, or what a type that names it reads
    /// before.
    pub(super) fn entry(&self) -> &TypeSymbol {
        self.built.get().unwrap_or(&self.stub)
    }

    /// Its built entry.
    pub(super) fn built(&self) -> Option<&TypeSymbol> {
        self.built.get()
    }

    /// The static accessor's property `name` of the class, where its
    /// entry was built with one.
    pub(super) fn static_accessor(&self, name: &str) -> Option<(&str, &StaticAccessor)> {
        self.static_accessors
            .get()?
            .get_key_value(name)
            .map(|(name, accessor)| (name.as_str(), accessor))
    }

    /// The class's static accessors, once its entry is built.
    pub(super) fn static_accessors(
        &self,
    ) -> Option<&std::collections::BTreeMap<String, StaticAccessor>> {
        self.static_accessors.get()
    }

    /// Notes the class's static accessors, as its entry is built (the
    /// first build's, which every later one repeats).
    pub(super) fn note_static_accessors(
        &self,
        accessors: std::collections::BTreeMap<String, StaticAccessor>,
    ) {
        let _ = self.static_accessors.set(accessors);
    }

    /// Whether the static method `name` of the class is held in a static
    /// field, once its entry is built.
    pub(super) fn is_held_static(&self, name: &str) -> bool {
        self.held_statics
            .get()
            .is_some_and(|held| held.contains(name))
    }

    /// Notes the names of its held static methods (the first build's,
    /// which every later one repeats).
    pub(super) fn note_held_statics(&self, held: std::collections::BTreeSet<String>) {
        let _ = self.held_statics.set(held);
    }

    /// The own property `name` of the class over a static field, where it
    /// has one (`StaticShadow`), once noted.
    pub(super) fn static_shadow(&self, name: &str) -> Option<(&str, &StaticShadow)> {
        self.static_shadows
            .get()?
            .get_key_value(name)
            .map(|(name, shadow)| (name.as_str(), shadow))
    }

    /// The class's own properties over static fields, once noted.
    pub(super) fn static_shadows(
        &self,
    ) -> Option<&std::collections::BTreeMap<String, StaticShadow>> {
        self.static_shadows.get()
    }

    /// Whether its own properties over static fields were noted.
    pub(super) fn static_shadows_noted(&self) -> bool {
        self.static_shadows.get().is_some()
    }

    /// Notes the class's own properties over static fields (once).
    pub(super) fn note_static_shadows(
        &self,
        shadows: std::collections::BTreeMap<String, StaticShadow>,
    ) {
        let _ = self.static_shadows.set(shadows);
    }

    /// The function of the class's copy of `copied`, where it has one, once
    /// noted (`static_copies`).
    pub(super) fn static_copy(
        &self,
        copied: &super::static_copies::Copied,
    ) -> Option<&MangledName> {
        self.static_copies.get()?.get(copied)
    }

    /// The class's copies of statics that read `this`, once noted.
    pub(super) fn static_copies(
        &self,
    ) -> Option<&std::collections::BTreeMap<super::static_copies::Copied, MangledName>> {
        self.static_copies.get()
    }

    /// Notes the class's copies of statics that read `this` (once).
    pub(super) fn note_static_copies(
        &self,
        copies: std::collections::BTreeMap<super::static_copies::Copied, MangledName>,
    ) {
        let _ = self.static_copies.set(copies);
    }

    /// The global of whether the class is defined, where its name's uses
    /// outside its body read it first (`outer_bindings`), once noted.
    pub(super) fn outer_guard(&self) -> Option<&MangledName> {
        self.outer_guard.get()?.as_ref()
    }

    /// Notes the global of whether the class is defined, or none (once).
    pub(super) fn note_outer_guard(&self, guard: Option<MangledName>) {
        let _ = self.outer_guard.set(guard);
    }

    /// How many type parameters it lifts from the function around it.
    pub(super) fn lifted_count(&self) -> usize {
        self.lifted.len()
    }

    /// The lifted parameters it renames (one its own shadows, and each one
    /// `named` says the lowering writes by another name where it is
    /// declared: a generic closure's, INT-038), with their names in it.
    fn renamed_lifted(&self, named: impl Fn(TypeId) -> bool) -> FxHashMap<TypeId, String> {
        let names = match &self.stub.kind {
            TypeKind::Interface { generics, .. } | TypeKind::Alias { generics, .. } => {
                generics.names.as_slice()
            }
            TypeKind::Class { generics, .. } => generics.names.as_slice(),
            TypeKind::NumberEnum { .. } | TypeKind::StringEnum { .. } => &[],
        };
        self.lifted
            .iter()
            .zip(names)
            .zip(&self.lifted_names)
            .filter(|((parameter, new), old)| new != old || named(**parameter))
            .map(|((parameter, new), _)| (*parameter, new.clone()))
            .collect()
    }

    /// Its kind.
    pub(super) fn kind(&self) -> DeclarationKind {
        match self.form {
            Form::Interface => DeclarationKind::Interface,
            Form::Alias { .. } => DeclarationKind::Alias,
            Form::Enum { .. } => DeclarationKind::Enum,
            Form::Class => DeclarationKind::Class,
        }
    }

    /// Whether it is an alias whose declaration names it again.
    pub(super) fn is_recursive_alias(&self) -> bool {
        matches!(
            self.form,
            Form::Alias {
                recursive: true,
                ..
            }
        )
    }

    /// For an alias, whether its body names each of its type parameters
    /// (a lifted one is taken as named).
    pub(super) fn parameters_named(&self) -> Option<&[bool]> {
        match &self.form {
            Form::Alias { used, .. } => Some(used),
            Form::Interface | Form::Enum { .. } | Form::Class => None,
        }
    }

    /// For an enum of the top level but a `const` one, the index of its
    /// statement there.
    fn top_level_position(&self, part: Node) -> Option<usize> {
        match &self.form {
            Form::Enum { positions, .. } => positions
                .iter()
                .find(|(declaration, _)| *declaration == part)
                .and_then(|(_, position)| *position),
            Form::Interface | Form::Alias { .. } | Form::Class => None,
        }
    }

    /// The declaration of a merged enum that declares the member `member`
    /// (an `EnumMember`), where it is a part after the first: its members
    /// are set when it runs (INT-072). None of a `const enum`.
    pub(super) fn later_part_of(&self, member: Node, ast: &Ast) -> Option<Node> {
        // A `const enum`'s members are their values anywhere (O-66).
        if self
            .declaration
            .modifier_flags(ast)
            .intersects(ModifierFlags::CONST)
        {
            return None;
        }
        let part = member.parent(ast);
        (part != self.declaration && self.parts.contains(&part)).then_some(part)
    }

    /// The name it declares.
    pub(super) fn name(&self) -> &str {
        &self.name
    }
}

/// The types the script declares, found before the lowering starts.
pub(super) struct ScriptTypes {
    package: String,
    types: Vec<ScriptType>,
    by_symbol: FxHashMap<SymbolId, usize>,
    by_declaration: FxHashMap<Node, usize>,
    by_mangled: FxHashMap<MangledName, usize>,
    /// The order their declarations are built in: each after the ones it
    /// names.
    build_order: Vec<Vec<usize>>,
    /// The script's top-level functions that its top-level statements
    /// run, each with the first statement that does.
    early_readers: FxHashMap<Node, (usize, Node)>,
    /// The static accessors of the global scope's classes (a package's
    /// declaration, CD-038), by the class's mangled name, then the
    /// property's ([`declared_static_accessors`]).
    declared_static_accessors: FxHashMap<MangledName, BTreeMap<String, StaticAccessor>>,
}

impl ScriptTypes {
    /// No type yet, of `package`.
    fn none(package: &str) -> Self {
        Self {
            package: package.to_string(),
            types: Vec::new(),
            by_symbol: FxHashMap::default(),
            by_declaration: FxHashMap::default(),
            by_mangled: FxHashMap::default(),
            build_order: Vec::new(),
            early_readers: FxHashMap::default(),
            declared_static_accessors: FxHashMap::default(),
        }
    }

    /// Notes the static accessors of the global scope's classes `types`
    /// ([`declared_static_accessors`]).
    pub(super) fn note_declared_static_accessors<'t>(
        &mut self,
        types: impl Iterator<Item = &'t TypeSymbol>,
    ) {
        self.declared_static_accessors = declared_static_accessors(types);
    }

    /// The static accessor's property `name` of the global scope's class
    /// `class` (its mangled name), where its declaration holds one.
    pub(super) fn declared_static_accessor(
        &self,
        class: &MangledName,
        name: &str,
    ) -> Option<(&str, &StaticAccessor)> {
        self.declared_static_accessors
            .get(class)?
            .get_key_value(name)
            .map(|(name, accessor)| (name.as_str(), accessor))
    }

    /// The top-level statement that runs the function `function`, if
    /// one before the declaration `part` of the enum `script_type` (its
    /// first, or the part that declares the member read) does, where
    /// TypeScript's enum is a `var` not yet initialized (`undefined`), or
    /// the part's members are not yet set.
    pub(super) fn statement_reading_early(
        &self,
        script_type: &ScriptType,
        part: Node,
        function: Option<Node>,
    ) -> Option<Node> {
        let position = script_type.top_level_position(part)?;
        let (reached_at, statement) = self.early_readers.get(&function?)?;
        (*reached_at < position).then_some(*statement)
    }

    /// The types that the modules `modules` declare, at their top level
    /// and in the blocks of their functions, in the order of the source,
    /// a package's modules in their evaluation order.
    ///
    /// # Errors
    ///
    /// An internal failure for a node whose range does not fit its file.
    pub(super) fn find(
        ast: &Ast,
        checker: &mut Checker<'_>,
        files: &Files<'_>,
        modules: &ModuleSet,
    ) -> Result<Self, CompilerFailure> {
        let package = modules.package_name();
        let mut found = Self::none(package);
        found.early_readers = functions_run_early(ast, checker, modules);
        // The start of each scope, found once: the trivia before a block
        // is as long as its author wrote, and a block declares any number
        // of types.
        let mut scope_starts: FxHashMap<Node, u32> = FxHashMap::default();
        // The position of each top-level statement in the order the
        // modules run.
        let positions_of: FxHashMap<Node, usize> = top_level_positions(ast, modules);
        let declarations: Vec<(Node, Option<Node>)> = modules
            .roots()
            .flat_map(|root| type_declarations(ast, root))
            .collect();
        // The declarations of each interface, in the source's order: the
        // first is its entry, the rest its parts (O-73).
        let mut interfaces: FxHashMap<SymbolId, Vec<Node>> = FxHashMap::default();
        // And each enum's (TypeScript merges them; INT-072, D-454).
        let mut enums: FxHashMap<SymbolId, Vec<Node>> = FxHashMap::default();
        for (declaration, _) in &declarations {
            let merging = match declaration.kind(ast) {
                SyntaxKind::InterfaceDeclaration => &mut interfaces,
                SyntaxKind::EnumDeclaration => &mut enums,
                _ => continue,
            };
            let symbol = checker.get_symbol_of_declaration(*declaration);
            if symbol.is_some() {
                merging.entry(symbol).or_default().push(*declaration);
            }
        }
        for (declaration, block) in declarations {
            let root = crate::ast::get_source_file_of_node(ast, declaration);
            let kind = match declaration.kind(ast) {
                SyntaxKind::InterfaceDeclaration => DeclarationKind::Interface,
                SyntaxKind::TypeAliasDeclaration => DeclarationKind::Alias,
                SyntaxKind::ClassDeclaration => DeclarationKind::Class,
                _ => DeclarationKind::Enum,
            };
            let name_node = declaration.name(ast);
            // The parser names each of these declarations but a class (`export
            // default class {}`, a package's, INT-007): one of no name is
            // refused when the walk meets it.
            if name_node.is_nil() || name_node.kind(ast) != SyntaxKind::Identifier {
                continue;
            }
            let name = literal_text(name_node.text(ast));
            let symbol = checker.get_symbol_of_declaration(declaration);
            if symbol.is_nil() {
                continue;
            }
            // A later declaration of an interface of the script is a part
            // of its first (`parts`).
            let merging = match kind {
                DeclarationKind::Interface => interfaces.get(&symbol),
                DeclarationKind::Enum => enums.get(&symbol),
                DeclarationKind::Alias | DeclarationKind::Class => None,
            };
            let parts: Vec<Node> = match merging {
                Some(all) => {
                    if all.first() != Some(&declaration) {
                        if let Some(first) = found.by_symbol.get(&symbol).copied() {
                            found.by_declaration.insert(declaration, first);
                            continue;
                        }
                    }
                    // The declarations after this one (its first, unless
                    // a defence below left an earlier one out).
                    all.iter()
                        .skip_while(|part| **part != declaration)
                        .skip(1)
                        .copied()
                        .collect()
                }
                _ => Vec::new(),
            };
            let lifted = match (block, kind) {
                (None, _) | (_, DeclarationKind::Enum | DeclarationKind::Class) => Vec::new(),
                (Some(_), DeclarationKind::Interface) => {
                    checker.get_outer_type_parameters_of_class_or_interface(symbol)
                }
                (Some(_), DeclarationKind::Alias) => {
                    checker.get_outer_type_parameters(declaration, false)
                }
            };
            let key = match block {
                None => name.clone(),
                Some(block) => {
                    let start = match scope_starts.get(&block) {
                        Some(start) => *start,
                        None => {
                            let start = files
                                .span(
                                    root,
                                    get_token_pos_of_node(ast, block, root, false),
                                    block.end(ast),
                                )?
                                .start;
                            scope_starts.insert(block, start);
                            start
                        }
                    };
                    if lifted.is_empty() {
                        format!("{name}%{start}")
                    } else {
                        format!("{name}%{start}%{}", lifted.len())
                    }
                }
            };
            // A defence: the checker names each type parameter it lifts; a
            // declaration whose lifted parameter it does not is left out,
            // and its statement is refused when the walk meets it.
            let Some(lifted_names) = lifted
                .iter()
                .map(|parameter| type_parameter_name(ast, checker, *parameter))
                .collect::<Option<Vec<String>>>()
            else {
                continue;
            };
            // An interface's type parameters are its declaration's of the
            // most (a later part may add some, each of a default:
            // TypeScript's `getLocalTypeParametersOfClassOrInterfaceOrTypeAlias`
            // takes each name once, in order).
            let generic_declaration = parts.iter().fold(declaration, |most, part| {
                if part.type_parameters(ast).len() > most.type_parameters(ast).len() {
                    *part
                } else {
                    most
                }
            });
            let own: Vec<String> = generic_declaration
                .type_parameters(ast)
                .iter()
                .map(|parameter| literal_text(parameter.name(ast).text(ast)))
                .collect();
            // A lifted parameter that a type parameter declared in the
            // declaration shadows (its own, a method's or a call
            // signature's, a mapped type's) takes a name of its own, as
            // upstream's `lower_local_types` gives one (`<name>%<index>`),
            // so that no parameter of the declaration means two.
            let declared = if lifted_names.is_empty() {
                Vec::new()
            } else {
                std::iter::once(declaration)
                    .chain(parts.iter().copied())
                    .flat_map(|declaration| declared_type_parameters(ast, declaration))
                    .collect()
            };
            let mut names: Vec<String> = lifted_names
                .iter()
                .enumerate()
                .map(|(index, name)| {
                    if declared.contains(name) {
                        format!("{name}%{index}")
                    } else {
                        name.clone()
                    }
                })
                .collect();
            names.extend(own);
            let generics = GenericParameters::unconstrained(names);
            let form = match kind {
                DeclarationKind::Interface => Form::Interface,
                DeclarationKind::Alias => Form::Alias {
                    recursive: false,
                    used: alias_parameters_named(ast, checker, declaration, lifted.len()),
                },
                DeclarationKind::Enum => {
                    let all: Vec<Node> = std::iter::once(declaration)
                        .chain(parts.iter().copied())
                        .collect();
                    // (One walk of the top level for all the parts.)
                    let positions = if block.is_none()
                        && !declaration
                            .modifier_flags(ast)
                            .intersects(ModifierFlags::CONST)
                    {
                        all.iter()
                            .map(|part| positions_of.get(part).copied())
                            .collect()
                    } else {
                        vec![None; all.len()]
                    };
                    Form::Enum {
                        values: enum_values(ast, checker, &all),
                        positions: all.into_iter().zip(positions).collect(),
                    }
                }
                DeclarationKind::Class => Form::Class,
            };
            let enum_values = match &form {
                Form::Enum { values, .. } => Some(values),
                Form::Interface | Form::Alias { .. } | Form::Class => None,
            };
            let stub_kind = match (kind, enum_values) {
                (DeclarationKind::Interface, _) => TypeKind::Interface {
                    extends: Vec::new(),
                    generics,
                    methods: BTreeMap::new(),
                    call: None,
                    construct: None,
                    properties: BTreeMap::new(),
                    index: None,
                    more_indexes: Vec::new(),
                    dispatch: Dispatch::VTable,
                    doc: None,
                },
                (DeclarationKind::Alias, _) => TypeKind::Alias {
                    generics,
                    ty: Type::Unknown,
                    doc: None,
                },
                (DeclarationKind::Class, _) => super::classes::class_stub(generics),
                (DeclarationKind::Enum, Some(EnumValues::Strings(variants))) => {
                    TypeKind::StringEnum {
                        variants: variants.clone(),
                        doc: None,
                    }
                }
                (DeclarationKind::Enum, Some(EnumValues::Numbers(variants))) => {
                    TypeKind::NumberEnum {
                        variants: variants.clone(),
                        doc: None,
                    }
                }
                // Refused when it is built: nothing reads its members.
                (DeclarationKind::Enum, _) => TypeKind::NumberEnum {
                    variants: Vec::new(),
                    doc: None,
                },
            };
            let index = found.types.len();
            let mangled = modules.top_symbol(root, &key);
            // A second declaration of a name in its scope takes an entry
            // name of its own. One that does not merge with the first
            // (the pin's error, TS2300) is a symbol of its own, and a
            // type names the declaration it means; ones that merge are
            // refused, and nothing names the second.
            let (key, mangled) = if found.by_mangled.contains_key(&mangled) {
                let key = format!("{key}%duplicate%{index}");
                let mangled = modules.top_symbol(root, &key);
                (key, mangled)
            } else {
                (key, mangled)
            };
            let span = files.span(
                root,
                get_token_pos_of_node(ast, name_node, root, false),
                name_node.end(ast),
            )?;
            let merged = match found.by_symbol.get(&symbol) {
                Some(first) => {
                    let merged = match found.types.get(*first).map(ScriptType::kind) {
                        Some(DeclarationKind::Class) if kind == DeclarationKind::Interface => {
                            Merged::ClassWithInterface
                        }
                        Some(DeclarationKind::Interface) if kind == DeclarationKind::Class => {
                            Merged::ClassWithInterface
                        }
                        _ => Merged::Other,
                    };
                    if let Some(first) = found.types.get_mut(*first)
                        && first.merged != Merged::ClassWithInterface
                    {
                        first.merged = merged;
                    }
                    merged
                }
                None => {
                    found.by_symbol.insert(symbol, index);
                    Merged::No
                }
            };
            found.by_declaration.insert(declaration, index);
            found.by_mangled.entry(mangled.clone()).or_insert(index);
            found.types.push(ScriptType {
                declaration,
                symbol,
                name,
                key: key.clone(),
                lifted,
                lifted_names,
                merged,
                parts,
                generic_declaration,
                form,
                stub: TypeSymbol {
                    name: key,
                    mangled_name: mangled,
                    declaration_span: span,
                    kind: stub_kind,
                    type_only: false,
                },
                state: Cell::new(State::Found),
                built: OnceCell::new(),
                static_accessors: OnceCell::new(),
                static_shadows: OnceCell::new(),
                held_statics: OnceCell::new(),
                static_copies: OnceCell::new(),
                outer_guard: OnceCell::new(),
            });
        }
        found.mark_recursive_aliases(ast, checker, modules);
        Ok(found)
    }

    /// The script's package.
    pub(super) fn package(&self) -> &str {
        &self.package
    }

    /// The type the script declares that `symbol` names.
    pub(super) fn of_symbol(&self, symbol: SymbolId) -> Option<&ScriptType> {
        self.types.get(*self.by_symbol.get(&symbol)?)
    }

    /// The type the declaration `declaration` declares.
    pub(super) fn of_declaration(&self, declaration: Node) -> Option<&ScriptType> {
        self.types.get(*self.by_declaration.get(&declaration)?)
    }

    /// The index of the script's type whose mangled name is `mangled`.
    fn index_of_mangled(&self, mangled: &MangledName) -> Option<usize> {
        self.by_mangled.get(mangled).copied()
    }

    /// The type of the script whose mangled name is `mangled`.
    pub(super) fn of_mangled(&self, mangled: &MangledName) -> Option<&ScriptType> {
        self.types.get(*self.by_mangled.get(mangled)?)
    }

    /// Every entry built, in the declarations' order.
    #[cfg(test)]
    pub(super) fn built_entries(&self) -> Vec<TypeSymbol> {
        self.types
            .iter()
            .filter_map(|script_type| script_type.built().cloned())
            .collect()
    }

    /// The script type whose entry `entry` is, built or not.
    pub(super) fn of_entry(&self, entry: &TypeSymbol) -> Option<&ScriptType> {
        self.of_mangled(&entry.mangled_name).filter(|script_type| {
            std::ptr::eq(&script_type.stub, entry)
                || script_type
                    .built
                    .get()
                    .is_some_and(|built| std::ptr::eq(built, entry))
        })
    }

    /// Whether `declaration` declares a type of the script that was not
    /// refused (a type parameter of it is a type parameter of the subset).
    pub(super) fn declares(&self, declaration: Node) -> bool {
        self.of_declaration(declaration)
            .is_some_and(|script_type| !script_type.is_refused())
    }

    /// Marks each alias whose declaration names it again, itself or
    /// through other aliases of the script: an alias on a cycle of the
    /// graph of the aliases each declaration names (Tarjan's algorithm,
    /// iterative). An interface ends a cycle, as a reference to one is
    /// written by its name.
    fn mark_recursive_aliases(
        &mut self,
        ast: &Ast,
        checker: &mut Checker<'_>,
        modules: &ModuleSet,
    ) {
        let count = self.types.len();
        // What each declaration names of the script's types; of an alias
        // in its body, the aliases.
        let mut named_by: Vec<Vec<usize>> = vec![Vec::new(); count];
        let mut aliases_named_by: Vec<Vec<usize>> = vec![Vec::new(); count];
        // The class of the script each class extends (`inheritance`).
        let mut base_of: Vec<Option<usize>> = vec![None; count];
        for (index, script_type) in self.types.iter().enumerate() {
            if script_type.kind() == DeclarationKind::Class
                && let Some(slot) = base_of.get_mut(index)
            {
                *slot = class_base_expression(ast, script_type.declaration)
                    .map(|expression| {
                        modules.own_symbol(checker.get_symbol_at_location(expression, true))
                    })
                    .and_then(|symbol| self.by_symbol.get(&symbol).copied());
            }
            let mut named = Vec::new();
            // (Each declaration of a merged interface names types.)
            let mut pending: Vec<Node> = std::iter::once(script_type.declaration)
                .chain(script_type.parts.iter().copied())
                .collect();
            while let Some(node) = pending.pop() {
                if matches!(
                    node.kind(ast),
                    SyntaxKind::TypeReference | SyntaxKind::ExpressionWithTypeArguments
                ) {
                    let reference = if node.kind(ast) == SyntaxKind::TypeReference {
                        node.type_name(ast)
                    } else {
                        node.expression(ast)
                    };
                    let symbol =
                        modules.own_symbol(checker.get_symbol_at_location(reference, true));
                    if let Some(target) = self.by_symbol.get(&symbol).copied() {
                        named.push(target);
                    }
                }
                node.for_each_child(ast, |child| {
                    pending.push(child);
                    false
                });
            }
            if script_type.kind() == DeclarationKind::Alias
                && let Some(slot) = aliases_named_by.get_mut(index)
            {
                *slot = named
                    .iter()
                    .copied()
                    .filter(|target| {
                        self.types
                            .get(*target)
                            .is_some_and(|target| target.kind() == DeclarationKind::Alias)
                    })
                    .collect();
            }
            if let Some(slot) = named_by.get_mut(index) {
                *slot = named;
            }
        }
        for recursive in recursive_nodes(&aliases_named_by) {
            if let Some(Form::Alias { recursive, .. }) = self
                .types
                .get_mut(recursive)
                .map(|script_type| &mut script_type.form)
            {
                *recursive = true;
            }
        }
        // A declaration is built after those it names, so that one it names
        // that is refused is known as refused when it is met there; those
        // that name each other (a component), in the order of the source,
        // each at the others' stubs, but a class after its base, whose
        // entry it takes its constructor from (a cycle of bases is
        // refused, `inheritance`).
        self.build_order = components(&named_by)
            .into_iter()
            .map(|mut component| {
                component.sort_unstable();
                bases_first(&component, &base_of)
            })
            .collect();
    }

    pub(super) fn types(&self) -> &[ScriptType] {
        &self.types
    }

    /// The classes the script declares, in the order of the source.
    pub(super) fn classes(&self) -> impl Iterator<Item = &ScriptType> {
        self.types
            .iter()
            .filter(|script_type| script_type.kind() == DeclarationKind::Class)
    }

    fn build_order(&self) -> &[Vec<usize>] {
        &self.build_order
    }
}

/// The expression of the class `declaration`'s `extends` clause's first
/// type, in parentheses too (`extends (B)`), if it has one.
pub(super) fn class_base_expression(ast: &Ast, declaration: Node) -> Option<Node> {
    let clause = declaration
        .heritage_clauses(ast)
        .nodes(ast)
        .iter()
        .find(|clause| clause.token(ast) == SyntaxKind::ExtendsKeyword)?;
    let base = clause.types(ast).nodes(ast).first()?;
    Some(super::expressions::skip_parentheses(
        ast,
        base.expression(ast),
    ))
}

/// The declarations of `component`, in the order of the source, each
/// class after the chain of its bases in the component (`base_of`); the
/// classes of a cycle of bases in the order of the walk.
fn bases_first(component: &[usize], base_of: &[Option<usize>]) -> Vec<usize> {
    let members: rustc_hash::FxHashSet<usize> = component.iter().copied().collect();
    let mut placed = rustc_hash::FxHashSet::default();
    let mut order = Vec::with_capacity(component.len());
    for &start in component {
        let mut chain = Vec::new();
        let mut in_chain = rustc_hash::FxHashSet::default();
        let mut next = Some(start);
        while let Some(index) = next {
            if placed.contains(&index) || !members.contains(&index) || !in_chain.insert(index) {
                break;
            }
            chain.push(index);
            next = base_of.get(index).copied().flatten();
        }
        for index in chain.into_iter().rev() {
            if placed.insert(index) {
                order.push(index);
            }
        }
    }
    order
}

/// The strongly connected components of the graph `edges`, each after
/// every component it leads to (Tarjan's algorithm, iterative: a
/// component is complete when its root's visit ends, after the visits of
/// what it reaches).
fn components(edges: &[Vec<usize>]) -> Vec<Vec<usize>> {
    struct Frame {
        node: usize,
        next: usize,
    }
    let count = edges.len();
    let mut index_of: Vec<Option<usize>> = vec![None; count];
    let mut low: Vec<usize> = vec![0; count];
    let mut on_stack = vec![false; count];
    let mut stack: Vec<usize> = Vec::new();
    let mut next_index = 0usize;
    let mut components = Vec::new();
    for start in 0..count {
        if index_of.get(start).copied().flatten().is_some() {
            continue;
        }
        let mut frames = vec![Frame {
            node: start,
            next: 0,
        }];
        let visit = |node: usize,
                     index_of: &mut Vec<Option<usize>>,
                     low: &mut Vec<usize>,
                     on_stack: &mut Vec<bool>,
                     stack: &mut Vec<usize>,
                     next_index: &mut usize| {
            if let Some(slot) = index_of.get_mut(node) {
                *slot = Some(*next_index);
            }
            if let Some(slot) = low.get_mut(node) {
                *slot = *next_index;
            }
            *next_index = next_index.saturating_add(1);
            if let Some(slot) = on_stack.get_mut(node) {
                *slot = true;
            }
            stack.push(node);
        };
        visit(
            start,
            &mut index_of,
            &mut low,
            &mut on_stack,
            &mut stack,
            &mut next_index,
        );
        while let Some(frame) = frames.last_mut() {
            let node = frame.node;
            let successors = edges.get(node).map_or(&[][..], Vec::as_slice);
            if let Some(&successor) = successors.get(frame.next) {
                frame.next = frame.next.saturating_add(1);
                match index_of.get(successor).copied().flatten() {
                    None => {
                        visit(
                            successor,
                            &mut index_of,
                            &mut low,
                            &mut on_stack,
                            &mut stack,
                            &mut next_index,
                        );
                        frames.push(Frame {
                            node: successor,
                            next: 0,
                        });
                    }
                    Some(successor_index) if on_stack.get(successor).copied() == Some(true) => {
                        if let Some(slot) = low.get_mut(node) {
                            *slot = (*slot).min(successor_index);
                        }
                    }
                    Some(_) => {}
                }
                continue;
            }
            frames.pop();
            let node_low = low.get(node).copied().unwrap_or(0);
            if let Some(parent) = frames.last() {
                if let Some(slot) = low.get_mut(parent.node) {
                    *slot = (*slot).min(node_low);
                }
            }
            if index_of.get(node).copied().flatten() == Some(node_low) {
                let mut component = Vec::new();
                while let Some(member) = stack.pop() {
                    if let Some(slot) = on_stack.get_mut(member) {
                        *slot = false;
                    }
                    component.push(member);
                    if member == node {
                        break;
                    }
                }
                components.push(component);
            }
        }
    }
    components
}

/// The nodes of `edges` that are on a cycle: in a strongly connected
/// component of more than one node, or with an edge to themselves.
fn recursive_nodes(edges: &[Vec<usize>]) -> Vec<usize> {
    let mut recursive = Vec::new();
    for component in components(edges) {
        let cyclic = match component.as_slice() {
            [only] => edges
                .get(*only)
                .is_some_and(|successors| successors.contains(only)),
            _ => true,
        };
        if cyclic {
            recursive.extend(component);
        }
    }
    recursive
}

/// The position of each top-level statement of `modules` in the order
/// they run: a package's modules in their evaluation order.
fn top_level_positions(ast: &Ast, modules: &ModuleSet) -> FxHashMap<Node, usize> {
    modules
        .roots()
        .flat_map(|root| root.statements(ast).iter())
        .enumerate()
        .map(|(index, statement)| (statement, index))
        .collect()
}

/// The type declarations of the script `root`, each with the scope that
/// declares it (`None` at the top level; a block, or a `switch`'s first
/// case, whose start upstream's `lower_local_types` keys an arm's types
/// by), in the order of the source: its top level, the blocks of its
/// functions, and those of the closures and the nested functions in them
/// (INT-021), and a class of the top level with what its members hold
/// (INT-024; its static blocks, INT-066). A class elsewhere is lowered by
/// no issue yet, and the types it declares are refused with it.
fn type_declarations(ast: &Ast, root: Node) -> Vec<(Node, Option<Node>)> {
    let mut found = Vec::new();
    // A work list: a block nests as deep as the parser allows.
    let mut pending: Vec<(Node, Option<Node>)> = root
        .statements(ast)
        .iter()
        .rev()
        .map(|statement| (statement, None))
        .collect();
    let push_block = |pending: &mut Vec<(Node, Option<Node>)>, block: Node| {
        if block.is_nil() {
            return;
        }
        for statement in block.statements(ast).iter().rev() {
            pending.push((statement, Some(block)));
        }
    };
    // A function's parameters, popped in the order of the source before
    // what was pushed ahead of them (its body).
    let push_parameters =
        |pending: &mut Vec<(Node, Option<Node>)>, function: Node, scope: Option<Node>| {
            for parameter in function.parameters(ast).iter().rev() {
                pending.push((parameter, scope));
            }
        };
    while let Some((node, scope)) = pending.pop() {
        match node.kind(ast) {
            SyntaxKind::InterfaceDeclaration
            | SyntaxKind::TypeAliasDeclaration
            | SyntaxKind::EnumDeclaration => found.push((node, scope)),
            // A function of the top level, of a block or of a `case`
            // clause, not one that is the body of a statement (`if (c)
            // function f() {…}`), which the lowering refuses with the
            // types it declares.
            SyntaxKind::FunctionDeclaration => {
                let parent = node.parent(ast);
                if parent == root
                    || matches!(
                        parent.kind(ast),
                        SyntaxKind::Block | SyntaxKind::CaseClause | SyntaxKind::DefaultClause
                    )
                {
                    push_block(&mut pending, node.body(ast));
                    push_parameters(&mut pending, node, scope);
                }
            }
            // A closure's body: a block, or an arrow function's
            // expression, which holds its closures' blocks; before it, its
            // parameters' defaults, which hold closures too (INT-037).
            SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression => {
                pending.push((node.body(ast), scope));
                push_parameters(&mut pending, node, scope);
            }
            SyntaxKind::Block => push_block(&mut pending, node),
            SyntaxKind::SwitchStatement => {
                let cases = node.case_block(ast);
                if cases.is_some() {
                    let clauses = cases.clauses(ast).nodes(ast);
                    // The arms share one scope, which starts at the first
                    // case; a label is in it (popped before its clause's
                    // statements, in the order of the source).
                    let arms = clauses.first();
                    for clause in clauses.iter().rev() {
                        for inner in clause.statements(ast).iter().rev() {
                            pending.push((inner, arms));
                        }
                        if clause.kind(ast) == SyntaxKind::CaseClause {
                            pending.push((clause.expression(ast), arms));
                        }
                    }
                }
                // The discriminant is outside them (a closure in it
                // declares its types in the `switch`'s scope).
                pending.push((node.expression(ast), scope));
            }
            // A class of the top level (`classes`, INT-024), then what its
            // members hold, in the order of the source: a member's
            // parameters and body as a function's, a property's
            // initializer.
            SyntaxKind::ClassDeclaration if node.parent(ast) == root => {
                found.push((node, scope));
                for member in node.members(ast).iter().rev() {
                    match member.kind(ast) {
                        SyntaxKind::Constructor
                        | SyntaxKind::MethodDeclaration
                        | SyntaxKind::GetAccessor
                        | SyntaxKind::SetAccessor => {
                            push_block(&mut pending, member.body(ast));
                            push_parameters(&mut pending, member, scope);
                        }
                        SyntaxKind::PropertyDeclaration => {
                            if let Some(initializer) = present(member.initializer(ast)) {
                                pending.push((initializer, scope));
                            }
                        }
                        // A static block's (INT-066): a block of the top
                        // level's.
                        SyntaxKind::ClassStaticBlockDeclaration => {
                            pending.push((member.body(ast), scope));
                        }
                        _ => {}
                    }
                }
            }
            // An object literal's method or accessor (a class's are its
            // class's, above): a closure, after its computed name.
            SyntaxKind::MethodDeclaration | SyntaxKind::GetAccessor | SyntaxKind::SetAccessor => {
                push_block(&mut pending, node.body(ast));
                push_parameters(&mut pending, node, scope);
                pending.push((node.name(ast), scope));
            }
            // What declares types the lowering refuses with it, and what
            // holds no statement.
            SyntaxKind::ClassDeclaration
            | SyntaxKind::ClassExpression
            | SyntaxKind::ModuleDeclaration => {}
            _ if crate::prelude::is_type_node(ast, node) => {}
            // Any other statement or expression: what it holds, in the
            // order of the source (the first popped first).
            _ => {
                let mark = pending.len();
                node.for_each_child(ast, |child| {
                    pending.push((child, scope));
                    false
                });
                if let Some(children) = pending.get_mut(mark..) {
                    children.reverse();
                }
            }
        }
    }
    found
}

/// The types the entry `entry` writes: its members', its body and its type
/// parameters' bounds. (The interfaces a class implements and the class it
/// extends are names of its entry, no types.)
pub(super) fn types_named(entry: &TypeSymbol) -> Vec<&Type> {
    fn push_generics<'t>(generics: &'t GenericParameters, roots: &mut Vec<&'t Type>) {
        roots.extend(generics.constraints.values());
    }
    let mut roots: Vec<&Type> = Vec::new();
    match &entry.kind {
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
            push_generics(generics, &mut roots);
            // Its bases (CD-005) and every index signature (CD-013) name
            // declarations too: one that extends a refused interface is
            // refused after it (INT-026 validates a tree with refusals).
            roots.extend(extends);
            for method in methods.values().chain(call).chain(construct) {
                push_generics(&method.generics, &mut roots);
                roots.extend(method.params.iter().map(|param| &param.ty));
                roots.push(&method.ret);
                if let Some(predicate) = &method.predicate {
                    roots.push(&predicate.asserted_type);
                }
            }
            roots.extend(properties.values().map(|property| &property.ty));
            for index in submilli_front_end::stored_index_signatures(index, more_indexes) {
                roots.push(&index.key);
                roots.push(&index.value);
            }
        }
        TypeKind::Alias { generics, ty, .. } => {
            push_generics(generics, &mut roots);
            roots.push(ty);
        }
        // A class's members' types (`classes`).
        TypeKind::Class {
            generics,
            fields,
            methods,
            accessors,
            constructor,
            statics,
            static_fields,
            ..
        } => {
            push_generics(generics, &mut roots);
            roots.extend(fields.values().map(|field| &field.ty));
            roots.extend(static_fields.values().map(|field| &field.ty));
            for method in methods.values().chain(statics.values()) {
                push_generics(&method.generics, &mut roots);
                roots.extend(method.params.iter().map(|param| &param.ty));
                roots.push(&method.ret);
                if let Some(predicate) = &method.predicate {
                    roots.push(&predicate.asserted_type);
                }
            }
            for accessor in accessors {
                roots.push(match accessor {
                    submilli_front_end::AccessorSig::Getter { ret_ty, .. } => ret_ty,
                    submilli_front_end::AccessorSig::Setter { param, .. } => &param.ty,
                });
            }
            roots.extend(constructor.iter().map(|param| &param.ty));
        }
        TypeKind::NumberEnum { .. } | TypeKind::StringEnum { .. } => {}
    }
    roots
}

/// The script's types that the entry `entry` names, by their index:
/// what its members, its body and its type parameters' bounds refer to
/// ([`types_named`]): one that names a refused declaration is refused after
/// it. Iterative: a type nests as deep as its limits allow.
fn script_types_named(
    script: &ScriptTypes,
    script_type: &ScriptType,
    entry: &TypeSymbol,
) -> Vec<usize> {
    let mut named = Vec::new();
    // The interfaces a class implements and the class it extends, which
    // its declaration names: one whose base is refused is refused after it.
    if let TypeKind::Class {
        implements,
        extends,
        ..
    } = &entry.kind
    {
        named.extend(
            implements
                .iter()
                .chain(extends.as_ref().map(|extends| &extends.parent))
                .filter_map(|mangled| script.index_of_mangled(mangled)),
        );
    }
    let mut pending = types_named(entry);
    // (A class's static accessors are no part of its entry, I-2310.)
    for accessor in script_type
        .static_accessors()
        .into_iter()
        .flat_map(|accessors| accessors.values())
    {
        pending.extend(accessor.getter.iter().chain(&accessor.setter));
    }
    while let Some(ty) = pending.pop() {
        if let Type::InterfaceRef { mangled, .. }
        | Type::ClassRef { mangled, .. }
        | Type::Alias { mangled, .. }
        | Type::AliasRef { mangled, .. }
        | Type::NumberEnum { mangled, .. }
        | Type::StringEnum { mangled, .. } = ty
            && let Some(index) = script.index_of_mangled(mangled)
        {
            named.push(index);
        }
        submilli_front_end::type_size::for_each_child(ty, |child| pending.push(child));
    }
    named
}

/// Whether `ty` names a type whose mangled name is one of `names`.
/// Iterative: a type nests as deep as its limits allow.
fn names_one_of(ty: &Type, names: &rustc_hash::FxHashSet<&MangledName>) -> bool {
    let mut pending = vec![ty];
    while let Some(ty) = pending.pop() {
        if let Type::InterfaceRef { mangled, .. }
        | Type::ClassRef { mangled, .. }
        | Type::Alias { mangled, .. }
        | Type::AliasRef { mangled, .. }
        | Type::NumberEnum { mangled, .. }
        | Type::StringEnum { mangled, .. } = ty
            && names.contains(mangled)
        {
            return true;
        }
        submilli_front_end::type_size::for_each_child(ty, |child| pending.push(child));
    }
    false
}

/// A declaration of the script refused while its component is built.
struct Refusal<'s> {
    script_type: &'s ScriptType,
    index: usize,
    /// Whether an error is its root: its own, or one before its
    /// component's, or that of an alias it was left to.
    rooted: bool,
    /// The aliases (and interfaces, an inherited member's, I-206) of its
    /// component its failures were left to.
    left_to: Vec<SymbolId>,
    /// How many of its constructs were refused with no error of their own.
    rooted_elsewhere: usize,
    /// Whether its build stopped at a covered or rooted part alone, which
    /// the fixed program lowers (I-542): a use of it is a rooted use.
    past_alone: bool,
    /// Whether its build reported an error of its own.
    own: bool,
}

/// A declaration of a component refused with no error of its own, its
/// failures left to aliases of the component (`build_past_roots`).
struct LeftToRoots<'s> {
    script_type: &'s ScriptType,
    left_to: Vec<SymbolId>,
    /// How many of its constructs its first build refused with no error of
    /// their own.
    rooted_elsewhere: usize,
}

/// The position in `refused` of the first refusal with no error as its
/// root, after the refusals left to an alias with one are rooted (a
/// fixed point: one that was left to such an alias is rooted in turn).
/// An alias that was built has no error; one refused before the
/// component is never left a failure (`TypeDeclaration::Script`). An
/// empty slot is a member that was built again and stood.
fn first_without_root(refused: &[Option<Refusal<'_>>]) -> Option<usize> {
    let mut rooted: FxHashSet<SymbolId> = refused
        .iter()
        .flatten()
        .filter(|refusal| refusal.rooted)
        .map(|refusal| refusal.script_type.symbol)
        .collect();
    loop {
        let before = rooted.len();
        for refusal in refused.iter().flatten() {
            if !rooted.contains(&refusal.script_type.symbol)
                && refusal.left_to.iter().any(|alias| rooted.contains(alias))
            {
                rooted.insert(refusal.script_type.symbol);
            }
        }
        if rooted.len() == before {
            break;
        }
    }
    refused.iter().position(|slot| {
        slot.as_ref()
            .is_some_and(|refusal| !rooted.contains(&refusal.script_type.symbol))
    })
}

/// An internal failure of the lowering of the script's types.
fn internal(message: &str) -> CompilerFailure {
    CompilerFailure::Internal {
        stage: submilli_front_end::compiler_error::CompilerStage::Infer,
        span: None,
        message: format!("lowering: {message}"),
    }
}

/// The script's top-level functions that its top-level statements run,
/// each with the index of the first statement that does and that
/// statement: a script's function runs only where it is named (called, or
/// passed as a value), so those a statement names, and, through their
/// bodies, those they name. A name inside a type (`typeof f`) runs
/// nothing. TypeScript's enum is a `var` that its declaration initializes,
/// so a function run before that reads `undefined`. Each statement and
/// each function's body is read once (a work list).
fn functions_run_early(
    ast: &Ast,
    checker: &mut Checker<'_>,
    modules: &ModuleSet,
) -> FxHashMap<Node, (usize, Node)> {
    let mut reached: FxHashMap<Node, (usize, Node)> = FxHashMap::default();
    let statements: Vec<Node> = modules
        .roots()
        .flat_map(|root| root.statements(ast).iter())
        .collect();
    for (index, statement) in statements.into_iter().enumerate() {
        // A function runs where it is named; these run nothing.
        if matches!(
            statement.kind(ast),
            SyntaxKind::EnumDeclaration
                | SyntaxKind::FunctionDeclaration
                | SyntaxKind::InterfaceDeclaration
                | SyntaxKind::TypeAliasDeclaration
                | SyntaxKind::ImportDeclaration
        ) {
            continue;
        }
        // A class runs its static fields' initializers and static blocks
        // where it is declared; its constructor, methods and accessors run where they
        // are named, as a function does (INT-024).
        let mut pending = if statement.kind(ast) == SyntaxKind::ClassDeclaration {
            // (And its static blocks' bodies, which run there too:
            // INT-072's review, round 5.)
            statement
                .members(ast)
                .iter()
                .filter_map(|member| match member.kind(ast) {
                    SyntaxKind::PropertyDeclaration
                        if member.modifier_flags(ast).intersects(ModifierFlags::STATIC) =>
                    {
                        present(member.initializer(ast))
                    }
                    SyntaxKind::ClassStaticBlockDeclaration => present(member.body(ast)),
                    _ => None,
                })
                .collect()
        } else {
            vec![statement]
        };
        while let Some(node) = pending.pop() {
            if crate::prelude::is_type_node(ast, node) {
                continue;
            }
            // A top-level class named here may run any of its members from
            // here (`new C()`, `C.m()`, a value of it passed on): each is
            // reached, and what its body, parameters and initializers name
            // (INT-072, review round 2: a read of an enum's member in one).
            if node.kind(ast) == SyntaxKind::Identifier
                && let Some(class) = top_level_class(ast, checker, modules, node)
                && !reached.contains_key(&class)
            {
                reached.insert(class, (index, statement));
                for member in class.members(ast).iter() {
                    if reached.contains_key(&member) {
                        continue;
                    }
                    reached.insert(member, (index, statement));
                    pending.extend(present(member.body(ast)));
                    pending.extend(present(member.initializer(ast)));
                    if matches!(
                        member.kind(ast),
                        SyntaxKind::Constructor
                            | SyntaxKind::MethodDeclaration
                            | SyntaxKind::GetAccessor
                            | SyntaxKind::SetAccessor
                    ) {
                        pending.extend(member.parameters(ast).iter());
                    }
                }
                // (Its base's constructor, fields and the members it
                // inherits run with its own: the base's expression, which
                // names it; the clause is a type node the walk skips.)
                for clause in class.heritage_clauses(ast).nodes(ast).iter() {
                    for base in clause.types(ast).nodes(ast).iter() {
                        pending.extend(present(base.expression(ast)));
                    }
                }
            }
            if node.kind(ast) == SyntaxKind::Identifier
                && let Some(function) = top_level_function(ast, checker, modules, node)
                && !reached.contains_key(&function)
            {
                reached.insert(function, (index, statement));
                // Its body runs where it is named, after its parameters'
                // defaults (I-127, INT-037).
                if let Some(body) = present(function.body(ast)) {
                    pending.push(body);
                }
                for parameter in function.parameters(ast).iter() {
                    pending.push(parameter);
                }
            }
            node.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
        }
    }
    reached
}

/// The symbol of a module of `modules` that the identifier `node` names.
///
/// A member name (`b` of `a.b`) that the check gave no symbol names
/// nothing. Asking for it again would check every access below it, at each
/// link of a chain on a name that is not found.
fn named_top_level_symbol(
    ast: &Ast,
    checker: &mut Checker<'_>,
    modules: &ModuleSet,
    node: Node,
) -> Option<SymbolId> {
    let access = node.parent(ast);
    if access.kind(ast) == SyntaxKind::PropertyAccessExpression
        && access.name(ast) == node
        && checker.get_resolved_symbol_or_nil(access).is_nil()
    {
        return None;
    }
    let symbol = modules.own_symbol(checker.get_symbol_at_location(node, true));
    symbol.is_some().then_some(symbol)
}

/// The top-level class of a module of `modules` that the identifier
/// `node` names.
fn top_level_class(
    ast: &Ast,
    checker: &mut Checker<'_>,
    modules: &ModuleSet,
    node: Node,
) -> Option<Node> {
    let symbol = named_top_level_symbol(ast, checker, modules, node)?;
    checker
        .sym(symbol)
        .declarations
        .iter()
        .copied()
        .find(|declaration| {
            declaration.kind(ast) == SyntaxKind::ClassDeclaration
                && modules.is_root(declaration.parent(ast))
        })
}

/// The top-level function of a module of `modules` that the identifier
/// `node` names.
fn top_level_function(
    ast: &Ast,
    checker: &mut Checker<'_>,
    modules: &ModuleSet,
    node: Node,
) -> Option<Node> {
    let symbol = named_top_level_symbol(ast, checker, modules, node)?;
    // The implementation of an overloaded function, which its signatures
    // before it share a symbol with.
    checker
        .sym(symbol)
        .declarations
        .iter()
        .copied()
        .find(|declaration| {
            declaration.kind(ast) == SyntaxKind::FunctionDeclaration
                && modules.is_root(declaration.parent(ast))
                && declaration.body(ast).is_some()
        })
}

/// For each type parameter of the alias `declaration`, whether its body
/// names it: the `lifted` ones first, taken as named, then its own, each
/// named where a type reference in the body resolves to it.
fn alias_parameters_named(
    ast: &Ast,
    checker: &mut Checker<'_>,
    declaration: Node,
    lifted: usize,
) -> Vec<bool> {
    let parameters: Vec<SymbolId> = declaration
        .type_parameters(ast)
        .iter()
        .map(|parameter| checker.get_symbol_of_declaration(parameter))
        .collect();
    let mut named = vec![false; parameters.len()];
    let mut pending: Vec<Node> = present(declaration.type_(ast)).into_iter().collect();
    while let Some(node) = pending.pop() {
        if node.kind(ast) == SyntaxKind::TypeReference {
            let symbol = checker.get_symbol_at_location(node.type_name(ast), true);
            for (parameter, slot) in parameters.iter().zip(named.iter_mut()) {
                if *parameter == symbol {
                    *slot = true;
                }
            }
        }
        node.for_each_child(ast, |child| {
            pending.push(child);
            false
        });
    }
    let mut used = vec![true; lifted];
    used.extend(named);
    used
}

/// The names of the type parameters declared anywhere in `declaration`:
/// its own and its members'. A work list: a type nests as deep as the
/// parser allows.
fn declared_type_parameters(ast: &Ast, declaration: Node) -> Vec<String> {
    let mut names = Vec::new();
    let mut pending = vec![declaration];
    while let Some(node) = pending.pop() {
        if node.kind(ast) == SyntaxKind::TypeParameter {
            names.push(literal_text(node.name(ast).text(ast)));
        }
        node.for_each_child(ast, |child| {
            pending.push(child);
            false
        });
    }
    names
}

/// The name of the checker's type parameter `parameter`.
fn type_parameter_name(ast: &Ast, checker: &Checker<'_>, parameter: TypeId) -> Option<String> {
    let symbol = checker.ty(parameter).symbol;
    (!symbol.is_nil()).then(|| literal_text(ast.names.text(&checker.sym(symbol).name)))
}

/// The own members of an interface as its build collects them
/// (`build_interface`), of each of its declarations in the source's order.
#[derive(Default)]
struct OwnMembers {
    methods: BTreeMap<String, MethodSig>,
    call: Option<MethodSig>,
    properties: BTreeMap<String, PropertySig>,
    members: Vec<TypedInterfaceMember>,
    first_index: Option<Node>,
    /// The names of the members whose build stopped, asked past (a later
    /// declaration of one is its symbol's again).
    stopped: BTreeSet<String>,
    /// Whether a call signature's build stopped (a later one is its
    /// overload).
    stopped_call: bool,
}

impl Lowerer<'_, '_> {
    /// Builds the entry and the `TypedTypeDecl` of every type the script
    /// declares, in the order of the source; a declaration the lowering
    /// cannot express is refused at it, and the names it declares with
    /// it.
    pub(super) fn declare_types(&mut self) -> Result<(), CompilerFailure> {
        let Some(script) = self.library.script() else {
            return Ok(());
        };
        // Built in dependency order; declared in the order of the source.
        let mut declarations: Vec<Option<TypedTypeDecl>> = vec![None; script.types().len()];
        for component in script.build_order() {
            // A refusal within a component is known after all of it is
            // built: each member has its own errors whatever the others'
            // order, and one that names a refused member is refused after
            // (`spread_refusals`).
            let mut refused: Vec<Option<Refusal<'_>>> = Vec::new();
            for index in component {
                let Some(script_type) = script.types().get(*index) else {
                    continue;
                };
                if let Some(refusal) = self.build_member(script_type, *index, &mut declarations)? {
                    refused.push(Some(refusal));
                }
            }
            // A failure left to an alias of the component is that alias's
            // only where the alias has an error, its own or one it was
            // left to in turn; any other member is built again, without
            // leaving its failures, and reports its own (the failure may
            // be of the arguments it applies the alias at). One at a
            // time, in the component's order: its error may be the root
            // the others were left to.
            while let Some(position) = first_without_root(&refused) {
                let Some(again) = refused.get_mut(position).and_then(Option::take) else {
                    // A defence: the position is of a refusal.
                    return Err(internal("a refusal of a component was not found"));
                };
                // Its first build's refusals with no error of their own are
                // taken back; this build notes its own.
                self.take_back_rooted_elsewhere(again.rooted_elsewhere);
                let around = std::mem::replace(&mut self.leave_to_aliases, false);
                let built = self.build_member(again.script_type, again.index, &mut declarations);
                self.leave_to_aliases = around;
                // Refused again, with its own error or a root; else it stood.
                if let (Some(refusal), Some(slot)) = (built?, refused.get_mut(position)) {
                    *slot = Some(Refusal {
                        rooted: true,
                        ..refusal
                    });
                }
            }
            // (Those whose failures were left to the component's aliases
            // alone, no error of their own: built again past them below
            // where the aliases are roots. Not where an alias it was left
            // to has an error of its own: the failure is that error's, as
            // the base's one error of a component, `first_without_root`.)
            let owning: FxHashSet<SymbolId> = refused
                .iter()
                .flatten()
                .filter(|refusal| refusal.own)
                .map(|refusal| refusal.script_type.symbol)
                .collect();
            // (Nor is one alone that names such an alias or declaration: its
            // build may have stopped before it, at a rooted part, where the
            // fixed program is refused through it.)
            if !owning.is_empty() {
                for refusal in refused.iter_mut().flatten() {
                    if refusal.past_alone && self.names_any_of(refusal.script_type, &owning) {
                        refusal.past_alone = false;
                    }
                }
            }
            let left: Vec<LeftToRoots<'_>> = refused
                .iter()
                .flatten()
                .filter(|refusal| {
                    !refusal.own
                        && !refusal.past_alone
                        && !refusal.left_to.is_empty()
                        && !refusal.left_to.iter().any(|alias| owning.contains(alias))
                })
                .map(|refusal| LeftToRoots {
                    script_type: refusal.script_type,
                    left_to: refusal.left_to.clone(),
                    rooted_elsewhere: refusal.rooted_elsewhere,
                })
                .collect();
            for Refusal {
                script_type,
                past_alone,
                ..
            } in refused.into_iter().flatten()
            {
                if past_alone {
                    self.note_rooted_type(script_type);
                }
                script_type.state.set(State::Refused);
                self.note_refused_script_type(script_type);
                self.refuse_symbol(script_type.symbol);
                // The alias's type, which its build lowered, is kept as a
                // type of a refused declaration: its uses are no error of
                // their own. Only a type that is the alias's own: its
                // declared type may be another's (`type C = number`, an
                // array, another alias), whose uses are their own; and a
                // kept lowering is left to `forget_refused_types`, which
                // forgets one that names the alias.
                if script_type.kind() == DeclarationKind::Alias {
                    let declared = self.checker.get_declared_type_of_symbol(script_type.symbol);
                    let own = self
                        .checker
                        .ty(declared)
                        .alias
                        .as_ref()
                        .is_some_and(|alias| alias.symbol == script_type.symbol);
                    if own && !matches!(self.lowered_types.get(&declared), Some(Ok(_))) {
                        self.lowered_types
                            .insert(declared, Err(Outside::ScriptDeclaration));
                    }
                }
            }
            self.build_past_roots(left)?;
        }
        self.left_to_aliases.clear();
        self.unkept_outside.clear();
        self.spread_refusals(script);
        // A declaration refused after it was built, for one it names, is
        // no declaration of the tree, which comes back with its refusals
        // too (INT-026).
        self.typed_ast.types.extend(
            declarations
                .into_iter()
                .zip(script.types())
                .filter(|(_, script_type)| !script_type.is_refused())
                .filter_map(|(declaration, _)| declaration),
        );
        self.forget_refused_types(script);
        Ok(())
    }

    /// Builds `script_type`, the declaration of index `index`, into its
    /// entry and `declarations`; `None` when it is built, else how it was
    /// refused.
    fn build_member<'s>(
        &mut self,
        script_type: &'s ScriptType,
        index: usize,
        declarations: &mut [Option<TypedTypeDecl>],
    ) -> Result<Option<Refusal<'s>>, CompilerFailure> {
        self.left_to_aliases.clear();
        self.unkept_outside.clear();
        let errors_before = self.errors_reported();
        let rooted_before = self.rooted_elsewhere();
        let through_before = self.rooted_search.refused_through();
        let rooted_uses_before = self.rooted_search.rooted();
        let refusals_before = self.refusal_mark();
        match self.build_type(script_type) {
            Ok((entry, declaration)) => {
                // (The entry and the tree's declaration.)
                self.charge_bytes(
                    bytes_of_type(&entry)
                        .saturating_mul(2)
                        .saturating_add(bytes_of_declared(&entry.mangled_name)),
                );
                if self.checker.out_of_work() {
                    return Err(failure_of_budget(self.ast));
                }
                // A defence: each declaration is built once.
                if script_type.built.set(entry).is_err() {
                    return Err(internal("a type of the script was built twice"));
                }
                script_type.state.set(State::Built);
                if let Some(slot) = declarations.get_mut(index) {
                    *slot = declaration;
                }
                Ok(None)
            }
            Err(Stop::Refused) => {
                let left_to = std::mem::take(&mut self.left_to_aliases);
                // (One that left a failure to an alias of its component is
                // that alias's until it is a root, `build_past_roots`.)
                let past_alone = left_to.is_empty()
                    && self.is_built_past_alone(script_type, through_before, || {
                        self.rooted_search
                            .is_rooted_stop(rooted_uses_before, self.refusal_mark())
                    });
                Ok(Some(Refusal {
                    script_type,
                    index,
                    // Its own error, or the error of a declaration refused
                    // before its component (no failure left to an alias).
                    rooted: self.errors_reported() > errors_before || left_to.is_empty(),
                    left_to,
                    rooted_elsewhere: self.rooted_elsewhere().saturating_sub(rooted_before),
                    past_alone,
                    own: self.errors_reported() > errors_before,
                }))
            }
            // An error reported before the lowering covers it: that error
            // is its root (INT-026); what of it the build refuses for its
            // syntax is reported beside.
            Err(Stop::Covered) => {
                let left_to = std::mem::take(&mut self.left_to_aliases);
                let past_alone = left_to.is_empty()
                    && self.is_built_past_alone(script_type, through_before, || {
                        self.refusal_mark() == refusals_before
                    });
                self.report_in_covered_type(script_type, refusals_before)?;
                Ok(Some(Refusal {
                    script_type,
                    index,
                    rooted: true,
                    left_to,
                    rooted_elsewhere: self.rooted_elsewhere().saturating_sub(rooted_before),
                    past_alone,
                    own: self.errors_reported() > errors_before,
                }))
            }
            Err(Stop::Failed(failure)) => Err(failure),
        }
    }

    /// Whether a type reference written in `script_type`'s declarations
    /// (each of a merged interface's) names a declaration of `symbols`
    /// other than itself: a walk of the declarations' syntax, each node
    /// once.
    fn names_any_of(&mut self, script_type: &ScriptType, symbols: &FxHashSet<SymbolId>) -> bool {
        let ast = self.ast;
        let mut pending: Vec<Node> = std::iter::once(script_type.declaration)
            .chain(script_type.parts.iter().copied())
            .collect();
        while let Some(node) = pending.pop() {
            let name = match node.kind(ast) {
                SyntaxKind::TypeReference => Some(node.type_name(ast)),
                SyntaxKind::ExpressionWithTypeArguments => Some(node.expression(ast)),
                _ => None,
            };
            if let Some(name) = name {
                let symbol = self.symbol_at(name);
                if symbol != script_type.symbol && symbols.contains(&symbol) {
                    return true;
                }
            }
            node.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
        }
        false
    }

    /// Builds again each declaration of `left` (refused with no error of
    /// its own, its failures left to aliases of its component) once every
    /// declaration it left a failure to is a root (a refused alias of no
    /// type parameters, or one noted as refused for a covered or rooted
    /// stop alone, [`Self::is_root_declaration`]), without leaving its
    /// failures: its use of them is then a rooted use, past which it is
    /// built (I-542, `type A = { c: C; s: S }` beside a class `C` of a
    /// member of `A`'s type), noted as refused for such a stop alone where
    /// it is, so that the fixed program's refusals of its own are reported
    /// (a class's bodies walked, INT-110). A work list: each declaration
    /// waits for the declarations it left failures to, each built once.
    fn build_past_roots(&mut self, left: Vec<LeftToRoots<'_>>) -> Result<(), CompilerFailure> {
        if left.is_empty() {
            return Ok(());
        }
        let mut waiting: Vec<usize> = Vec::with_capacity(left.len());
        let mut waiting_on: FxHashMap<SymbolId, Vec<usize>> = FxHashMap::default();
        let mut ready = Vec::new();
        for (position, entry) in left.iter().enumerate() {
            let mut count = 0usize;
            // (An alias of the component is a root once noted as refused for
            // a covered or rooted stop alone: the base's rule of any refused
            // alias would take one refused through another for one.)
            for symbol in &entry.left_to {
                if !self.rooted_search.is_rooted_type_declaration(*symbol) {
                    count = count.saturating_add(1);
                    waiting_on.entry(*symbol).or_default().push(position);
                }
            }
            waiting.push(count);
            if count == 0 {
                ready.push(position);
            }
        }
        // (In the component's order among those ready at once.)
        ready.reverse();
        while let Some(position) = ready.pop() {
            let Some(entry) = left.get(position) else {
                continue;
            };
            self.take_back_rooted_elsewhere(entry.rooted_elsewhere);
            if !self.build_past_left(entry.script_type)?
                || !self.note_rooted_type(entry.script_type)
            {
                continue;
            }
            for waiter in waiting_on
                .remove(&entry.script_type.symbol)
                .unwrap_or_default()
            {
                if let Some(count) = waiting.get_mut(waiter) {
                    *count = count.saturating_sub(1);
                    if *count == 0 {
                        ready.push(waiter);
                    }
                }
            }
        }
        Ok(())
    }

    /// [`Self::build_past_roots`]'s build of `script_type`, refused: whether
    /// it stopped at a covered or rooted part alone. (A build that stands is
    /// a defence: it names a refused declaration, and stays refused.)
    fn build_past_left(&mut self, script_type: &ScriptType) -> Result<bool, CompilerFailure> {
        let around = std::mem::replace(&mut self.leave_to_aliases, false);
        let rooted_uses_before = self.rooted_search.rooted();
        let refusals_before = self.refusal_mark();
        let through_before = self.rooted_search.refused_through();
        let built = self.build_type(script_type);
        self.leave_to_aliases = around;
        self.left_to_aliases.clear();
        match built {
            Ok(_) => Ok(false),
            Err(Stop::Refused) => Ok(self.is_built_past_alone(script_type, through_before, || {
                self.rooted_search
                    .is_rooted_stop(rooted_uses_before, self.refusal_mark())
            })),
            Err(Stop::Covered) => {
                let alone = self.is_built_past_alone(script_type, through_before, || {
                    self.refusal_mark() == refusals_before
                });
                self.report_in_covered_type(script_type, refusals_before)?;
                Ok(alone)
            }
            Err(Stop::Failed(failure)) => Err(failure),
        }
    }

    /// Notes `script_type`, refused for a covered or rooted stop alone, or
    /// only through such declarations, as a root its uses are rooted at,
    /// unless it is an interface of a shape of no lowering whatever its
    /// parts are (a generic `toString`, `is_callable_interface`), which the
    /// fixed program refuses at each use for its own: whether it is noted.
    fn note_rooted_type(&mut self, script_type: &ScriptType) -> bool {
        if script_type.kind() == DeclarationKind::Interface
            && self.is_callable_interface(script_type.declaration)
        {
            return false;
        }
        self.rooted_search.note_type(script_type.symbol);
        true
    }

    /// Whether the refused declaration `symbol` is a root its uses are
    /// rooted at: a refused alias of the script of no type parameters, or
    /// a declaration refused for a covered or rooted stop alone, or only
    /// through such declarations (`RootedSearch::note_type`, I-542).
    pub(super) fn is_root_declaration(&self, symbol: SymbolId) -> bool {
        self.library
            .script()
            .and_then(|script| script.of_symbol(symbol))
            .is_some_and(|script_type| {
                script_type.is_refused()
                    && script_type.declaration.type_parameters(self.ast).is_empty()
                    && (script_type.kind() == DeclarationKind::Alias
                        || self
                            .rooted_search
                            .is_rooted_type_declaration(script_type.symbol))
            })
    }

    /// Whether the refused declaration `symbol` of the script declares type
    /// parameters and is refused for a covered or rooted stop alone, or
    /// only through such declarations (`RootedSearch::note_type`): the
    /// fixed program lowers it, so that an application of it is a rooted
    /// use, but for its arguments refused for themselves (I-551).
    pub(super) fn is_generic_root(&self, symbol: SymbolId) -> bool {
        self.rooted_search.is_rooted_type_declaration(symbol)
            && self
                .library
                .script()
                .and_then(|script| script.of_symbol(symbol))
                .is_some_and(|script_type| {
                    script_type.is_refused()
                        && !script_type.declaration.type_parameters(self.ast).is_empty()
                })
    }

    /// Whether the build of `script_type`, just refused, stopped at a part
    /// an error covers, or at one rooted at a refused alias, alone (I-542):
    /// of a class, one whose bodies are walked past the stop
    /// (`classes_past_stop`: no refusal of a covered member's own, no
    /// overloads); of another declaration, as `alone` says (no refusal of
    /// its own after the last rooted use, or reported at all past a cover),
    /// and no construct refused through a declaration refused otherwise
    /// since its build began (`through_before`, `RootedSearch`'s
    /// `refused_through`: a type naming one refused for its own, which the
    /// fixed program refuses it through).
    fn is_built_past_alone(
        &self,
        script_type: &ScriptType,
        through_before: usize,
        alone: impl FnOnce() -> bool,
    ) -> bool {
        if script_type.kind() == DeclarationKind::Class {
            return self
                .classes_past_stop
                .contains_key(&script_type.declaration);
        }
        script_type.kind() != DeclarationKind::Enum
            && self.rooted_search.refused_through() == through_before
            && alone()
    }

    /// What of the declarations of `script_type` (each of a merged
    /// interface's), whose build an error covers, `report_in_left_out_type`
    /// refuses for its syntax; not where the build reported a refusal of
    /// its own since `refusals_before`: the fixed program refuses the
    /// declaration there, so that it lowers none of its members' bodies,
    /// whose syntax the search would report (`yield` in a generator
    /// method, I-546).
    fn report_in_covered_type(
        &mut self,
        script_type: &ScriptType,
        refusals_before: usize,
    ) -> Result<(), CompilerFailure> {
        if self.refusal_mark() != refusals_before {
            return Ok(());
        }
        for declaration in
            std::iter::once(script_type.declaration).chain(script_type.parts.iter().copied())
        {
            self.report_in_left_out_type(declaration)?;
        }
        Ok(())
    }

    /// What of the type declaration `declaration`, left out as covered,
    /// `build_interface` refuses for its syntax: a member of a kind it does
    /// not take (a construct signature, an accessor) or of a computed name.
    fn report_in_left_out_type(&mut self, declaration: Node) -> Result<(), CompilerFailure> {
        let ast = self.ast;
        // A class's members, as the search of its statement left out finds
        // them (`class A<T, T>`, I-366).
        if declaration.kind(ast) == SyntaxKind::ClassDeclaration {
            // (Not of one whose bodies are walked past its stop, which
            // reports what the fixed program does there: this search refuses
            // their locals, whose reads the walk would take for stops,
            // INT-110.)
            if self.classes_past_stop.contains_key(&declaration) {
                return Ok(());
            }
            return match self.report_unlowered_in_class_members(declaration) {
                Ok(()) => Ok(()),
                Err(Stop::Failed(failure)) => Err(failure),
                // A defence: a report refuses nothing.
                Err(Stop::Refused | Stop::Covered) => {
                    Err(internal("the search of a class left out was refused"))
                }
            };
        }
        if declaration.kind(ast) != SyntaxKind::InterfaceDeclaration {
            return Ok(());
        }
        for member in declaration.members(ast).iter() {
            let reported = match member.kind(ast) {
                // (Of a computed name, refused for the name's type, as
                // `build_interface` refuses it: covered by an error in it,
                // I-488.)
                SyntaxKind::PropertySignature | SyntaxKind::MethodSignature => {
                    if self.declared_member_name(member).is_some()
                        || self.declares_index_signature(member)
                    {
                        continue;
                    }
                    self.report_once(member, |lowerer| lowerer.refuse_unnamed_member(member))
                }
                SyntaxKind::CallSignature | SyntaxKind::IndexSignature => continue,
                _ => self.report_unlowered(member, &super::kind_phrase(member.kind(ast))),
            };
            match reported {
                Ok(()) => {}
                Err(Stop::Failed(failure)) => return Err(failure),
                // A defence: a report refuses nothing.
                Err(Stop::Refused | Stop::Covered) => {
                    return Err(internal("the search of a type left out was refused"));
                }
            }
        }
        Ok(())
    }

    /// Marks each kept lowering of a type that names a refused declaration
    /// of the script as that declaration's (`Outside::ScriptDeclaration`),
    /// so that a later use of the type is no error of its own: a type
    /// lowered while a declaration that names it was built, before it was
    /// refused (those that name each other).
    fn forget_refused_types(&mut self, script: &ScriptTypes) {
        let mut refused: rustc_hash::FxHashSet<&MangledName> = script
            .types()
            .iter()
            .filter(|script_type| script_type.is_refused())
            .map(|script_type| &script_type.stub.mangled_name)
            .collect();
        if refused.is_empty() {
            return;
        }
        // An alias synthesized for a type that names one (`Required<R>` in the
        // interface `R` extends) is no type of the tree either (I-2128), nor
        // is one that refers to it.
        let dropped = self.reaching_synthesized(|alias| {
            alias
                .body
                .as_ref()
                .is_some_and(|body| names_one_of(body, &refused))
        });
        let mut dropped_names: Vec<MangledName> = Vec::with_capacity(dropped.len());
        for index in dropped {
            if let Some(alias) = self.synthesized.get_mut(index) {
                alias.body = None;
                alias.holds_no_generic = false;
                dropped_names.push(alias.mangled.clone());
            }
        }
        refused.extend(&dropped_names);
        for lowered in self.lowered_types.values_mut() {
            if let Ok(ty) = lowered
                && names_one_of(ty, &refused)
            {
                *lowered = Err(Outside::ScriptDeclaration);
            }
        }
    }

    /// Refuses each built declaration that names a refused one, directly
    /// or through other declarations, and each type that a member of a
    /// refused class declares (in a method's body, a field's
    /// initializer), with no error of its own (the refused one's is the
    /// root): no type of the tree comes from a class that is none, and
    /// which declarations stand does not depend on their order in the
    /// source (a declaration names a later one by its stub, before that
    /// one is decided). A work list over the declarations that name each
    /// one and the types in each class's range: each declaration is
    /// refused once, and each type looked up in one class's range, as the
    /// classes of the top level do not overlap.
    fn spread_refusals(&mut self, script: &ScriptTypes) {
        let ast = self.ast;
        let types = script.types();
        let mut named_by: Vec<Vec<usize>> = vec![Vec::new(); types.len()];
        for (index, script_type) in types.iter().enumerate() {
            let Some(entry) = script_type.built() else {
                continue;
            };
            for named in script_types_named(script, script_type, entry) {
                if let Some(slot) = named_by.get_mut(named) {
                    slot.push(index);
                }
            }
        }
        // The types that are no class, in the order of the source, by
        // their file and start, to find those a class's range holds (a
        // package's modules' offsets are each their file's).
        let mut by_start: Vec<((u32, i32), i32, usize)> = types
            .iter()
            .enumerate()
            .filter(|(_, script_type)| script_type.kind() != DeclarationKind::Class)
            .map(|(index, script_type)| {
                let declaration = script_type.declaration;
                (self.source_place(declaration), declaration.end(ast), index)
            })
            .collect();
        by_start.sort_unstable();
        let mut pending: Vec<usize> = types
            .iter()
            .enumerate()
            .filter(|(_, script_type)| script_type.is_refused())
            .map(|(index, _)| index)
            .collect();
        // Each declaration refused here, with the refused ones it is
        // refused through (every one: each refused declaration is taken
        // from `pending` once).
        let mut refused_through: FxHashMap<usize, Vec<usize>> = FxHashMap::default();
        while let Some(refused) = pending.pop() {
            let mut refusing: Vec<usize> =
                named_by.get(refused).map_or_else(Vec::new, Clone::clone);
            if let Some(class) = types.get(refused)
                && class.kind() == DeclarationKind::Class
            {
                let start = self.source_place(class.declaration);
                let end = class.declaration.end(ast);
                let first = by_start.partition_point(|(place, _, _)| *place < start);
                refusing.extend(
                    by_start
                        .get(first..)
                        .unwrap_or_default()
                        .iter()
                        .take_while(|(place, _, _)| place.0 == start.0 && place.1 < end)
                        .filter(|(_, type_end, _)| *type_end <= end)
                        .map(|(_, _, index)| *index),
                );
            }
            for naming in refusing {
                let Some(script_type) = types.get(naming) else {
                    continue;
                };
                if let Some(through) = refused_through.get_mut(&naming) {
                    through.push(refused);
                }
                if script_type.is_refused() {
                    continue;
                }
                refused_through.insert(naming, vec![refused]);
                script_type.state.set(State::Refused);
                self.note_refused_script_type(script_type);
                self.refuse_symbol(script_type.symbol);
                self.note_rooted_elsewhere();
                pending.push(naming);
            }
        }
        self.note_rooted_through(types, &refused_through);
    }

    /// Notes each declaration `refused_through` holds (refused by
    /// [`Self::spread_refusals`] through the refused ones it lists) as
    /// refused for a covered or rooted stop alone where every declaration
    /// it is refused through is (I-542): the fixed program lowers them
    /// all. The greatest such set, by a work list over those each one
    /// refuses: a declaration found otherwise takes back the ones refused
    /// through it, each once. A class so noted has its bodies walked as
    /// one refused at its own such stop (`classes_past_stop`, INT-110).
    fn note_rooted_through(
        &mut self,
        types: &[ScriptType],
        refused_through: &FxHashMap<usize, Vec<usize>>,
    ) {
        if refused_through.is_empty() {
            return;
        }
        let symbol_of = |index: usize| types.get(index).map(|script_type| script_type.symbol);
        let mut refusing: FxHashMap<usize, Vec<usize>> = FxHashMap::default();
        for (naming, through) in refused_through {
            for refused in through {
                refusing.entry(*refused).or_default().push(*naming);
            }
        }
        let mut taken_back: FxHashSet<usize> = FxHashSet::default();
        let mut pending: Vec<usize> = refused_through
            .iter()
            .filter(|(_, through)| {
                through.iter().any(|refused| {
                    !refused_through.contains_key(refused)
                        && !symbol_of(*refused).is_some_and(|symbol| {
                            self.rooted_search.is_rooted_type_declaration(symbol)
                        })
                })
            })
            .map(|(naming, _)| *naming)
            .collect();
        while let Some(index) = pending.pop() {
            if !taken_back.insert(index) {
                continue;
            }
            if let Some(dependents) = refusing.get(&index) {
                pending.extend(
                    dependents
                        .iter()
                        .filter(|dependent| refused_through.contains_key(dependent)),
                );
            }
        }
        let mut noted: Vec<usize> = refused_through
            .keys()
            .filter(|index| !taken_back.contains(index))
            .copied()
            .collect();
        // (In the order of the source, so that nothing depends on the map's.)
        noted.sort_unstable();
        for index in noted {
            let Some(script_type) = types.get(index) else {
                continue;
            };
            if !self.note_rooted_type(script_type) {
                continue;
            }
            if script_type.kind() == DeclarationKind::Class && script_type.built().is_some() {
                self.classes_past_stop
                    .entry(script_type.declaration)
                    .or_default();
            }
        }
    }

    /// The statement `statement`, a type declaration met by the walk of
    /// the script: nothing runs, as its declaration is built already (or
    /// refused, with its error, by [`declare_types`](Self::declare_types)).
    pub(super) fn lower_type_declaration(&mut self, statement: Node) -> Step<()> {
        let found = self
            .library
            .script()
            .is_some_and(|script| script.of_declaration(statement).is_some());
        // An enum's declaration has run from here on (`closures`). No
        // other declaration: an interface or an alias and a variable of
        // one name are one symbol, and the variable is still to come.
        if statement.kind(self.ast) == SyntaxKind::EnumDeclaration {
            let symbol = self.checker.get_symbol_of_declaration(statement);
            self.note_enum_declared(symbol);
            self.declared_enum_parts.insert(statement);
        }
        if found {
            Ok(())
        } else {
            // A defence: the walk of the script's types reaches every
            // statement the lowering does.
            Err(self.refuse_kind(statement))
        }
    }

    /// The entry and the declaration of `script_type`. One that renames a
    /// lifted parameter its own shadows writes that parameter by its new
    /// name wherever its members name it (through another of the
    /// function's types, as `interface I<T> { j: J }` names `J`'s lifted
    /// `T`), so it is built with types of its own: the memos of lowered
    /// types and of synthesized aliases are set aside while it is.
    fn build_type(
        &mut self,
        script_type: &ScriptType,
    ) -> Step<(TypeSymbol, Option<TypedTypeDecl>)> {
        let around = self.building.replace(script_type.symbol);
        let built = self.build_type_renaming(script_type);
        self.building = around;
        built
    }

    fn build_type_renaming(
        &mut self,
        script_type: &ScriptType,
    ) -> Step<(TypeSymbol, Option<TypedTypeDecl>)> {
        // A generic closure's type parameter is written by a name of its
        // own where the closure is (`generic_values`), and by the
        // declaration's in it.
        let renames = script_type
            .renamed_lifted(|parameter| !self.is_top_level_function_type_parameter(parameter));
        if renames.is_empty() {
            return self.build_type_in_order(script_type);
        }
        let types = std::mem::take(&mut self.lowered_types);
        let labels = std::mem::take(&mut self.lowered_labels);
        let synthesized = std::mem::take(&mut self.synthesized_by_type);
        let renamed = std::mem::replace(&mut self.renamed_type_parameters, renames);
        let built = self.build_type_in_order(script_type);
        self.take_types_back(types);
        self.lowered_labels = labels;
        self.synthesized_by_type = synthesized;
        self.renamed_type_parameters = renamed;
        built
    }

    /// A class's declaration holds its members' bodies, which the walk of
    /// the script lowers after its top level (`classes`): its entry alone
    /// is built here.
    fn build_type_in_order(
        &mut self,
        script_type: &ScriptType,
    ) -> Step<(TypeSymbol, Option<TypedTypeDecl>)> {
        let ast = self.ast;
        let declaration = script_type.declaration;
        // `const enum` is an enum (O-66); `export` is a module's
        // (INT-007). A type has no value to run, so `declare` before an
        // interface or an alias says nothing more (I-1495).
        // A class's decorator is refused as one (PRF-001), before its
        // flags.
        if script_type.kind() == DeclarationKind::Class {
            self.refuse_decorators(declaration)?;
        }
        self.refuse_default_export_of(declaration)?;
        let flags = declaration.modifier_flags(ast);
        // (`abstract` is a class's: `classes`, INT-063.) `export` is a
        // script's module form at its top level (`exports`).
        let exported = if self.modules.is_root(declaration.parent(ast)) {
            ModifierFlags::EXPORT
        } else {
            ModifierFlags::NONE
        };
        let allowed = exported
            | match script_type.kind() {
                DeclarationKind::Enum => ModifierFlags::CONST,
                DeclarationKind::Class => ModifierFlags::ABSTRACT,
                DeclarationKind::Interface | DeclarationKind::Alias => ModifierFlags::AMBIENT,
            };
        if !(flags & !allowed).is_empty() {
            return Err(self.refuse_modifiers_but(declaration, allowed));
        }
        match script_type.merged {
            Merged::No => {}
            // The class merged with an interface: the interface's error is
            // the root.
            Merged::ClassWithInterface if script_type.kind() == DeclarationKind::Class => {
                return Err(self.refused_elsewhere());
            }
            Merged::ClassWithInterface => {
                return Err(self.refuse_merged_with_class(script_type));
            }
            Merged::Other => {
                let construct = format!("the merged declarations of `{}`", script_type.name);
                return Err(self.refuse(declaration, &construct));
            }
        }
        // Each declaration names a start of the interface's type parameters
        // (the pin's TS2428 otherwise, which covers the refusal): its
        // members' types name them.
        let parameter_names = |declaration: Node| -> Vec<String> {
            declaration
                .type_parameters(ast)
                .iter()
                .map(|parameter| literal_text(parameter.name(ast).text(ast)))
                .collect()
        };
        let own_names = parameter_names(script_type.generic_declaration);
        for part in std::iter::once(&declaration).chain(&script_type.parts) {
            if *part != declaration {
                if !(part.modifier_flags(ast) & !allowed).is_empty() {
                    return Err(self.refuse_syntax_kind(*part));
                }
            }
            if !own_names.starts_with(&parameter_names(*part)) {
                let construct = format!("the merged declarations of `{}`", script_type.name);
                return Err(self.refuse(declaration, &construct));
            }
        }
        let built = match script_type.kind() {
            DeclarationKind::Interface => self.build_interface(script_type),
            DeclarationKind::Alias => self.build_alias(script_type),
            DeclarationKind::Enum => self.build_enum(script_type),
            DeclarationKind::Class => return Ok((self.build_class(script_type)?, None)),
        };
        built.map(|(entry, declaration)| (entry, Some(declaration)))
    }

    /// The refusal of the interface `script_type` merged with a class of
    /// its name, which row `interface-merging`'s error at the interface's
    /// name covers (O-73, `class_declaration_rules`). The class is refused
    /// with no error of its own (`build_type_in_order`).
    fn refuse_merged_with_class(&mut self, script_type: &ScriptType) -> Stop {
        let declaration = script_type.declaration;
        // (The row's error is at the first declaration of the interface the
        // module's own name has, exported or not, I-1046.)
        let own = declaration.local_symbol(self.ast);
        let mut names = vec![declaration.name(self.ast)];
        if own.is_some() {
            names.extend(
                self.checker
                    .sym(own)
                    .declarations
                    .iter()
                    .filter(|other| other.kind(self.ast) == SyntaxKind::InterfaceDeclaration)
                    .map(|other| other.name(self.ast)),
            );
        }
        for name in names {
            match self.is_reported_at_node(name) {
                // (Its members are to move into the class or to another
                // name: nothing in it is searched.)
                Ok(true) => return self.refused_elsewhere(),
                Ok(false) => {}
                Err(failure) => return Stop::Failed(failure),
            }
        }
        let construct = format!(
            "an interface merged with the class `{}`",
            script_type.name()
        );
        self.refuse_syntax(declaration, &construct)
    }

    /// The name of `script_type` as its declaration's `Ident`: its key, at
    /// the name the source writes.
    fn declared_ident(&self, script_type: &ScriptType) -> Ident {
        Ident {
            name: script_type.key.clone(),
            span: script_type.stub.declaration_span,
        }
    }

    /// The type parameters of `script_type` with their bounds: the ones
    /// it lifts, then its own, with the stop of its own bounds and defaults
    /// that an error covers or that are rooted at a refused alias, each left
    /// out (I-551).
    fn declared_generics(
        &mut self,
        script_type: &ScriptType,
    ) -> Step<(GenericParameters, Option<PastStop>)> {
        let mut generics = GenericParameters::default();
        let names = match &script_type.stub.kind {
            TypeKind::Interface { generics, .. } | TypeKind::Alias { generics, .. } => {
                generics.names.clone()
            }
            TypeKind::NumberEnum { .. } | TypeKind::StringEnum { .. } | TypeKind::Class { .. } => {
                Vec::new()
            }
        };
        // The lifted parameters under the names the stub gives them (one
        // that the declaration's own shadows is renamed), with their bounds
        // and defaults (CD-036).
        for (parameter, name) in script_type.lifted.iter().zip(names) {
            let constraint = self.checker.get_constraint_of_type_parameter(*parameter);
            let default = self.checker.get_default_from_type_parameter(*parameter);
            for (written, is_default) in [(constraint, false), (default, true)] {
                if written.is_nil() {
                    continue;
                }
                // A bound or a default of no lowering is the function's own
                // error, where its signature writes it.
                let lowered = match self.lower_type(written) {
                    Ok(Some(lowered)) => lowered,
                    Ok(None) => return Err(self.refused_elsewhere()),
                    Err(exceeded) => {
                        let span = self.span(script_type.declaration)?;
                        return Err(Stop::Failed(exceeded.into_failure(Some(span))));
                    }
                };
                let into = if is_default {
                    &mut generics.defaults
                } else {
                    &mut generics.constraints
                };
                into.insert(name.clone(), lowered);
            }
            generics.names.push(name);
        }
        let (own, mut past) = self.declared_type_parameters(script_type.generic_declaration)?;
        generics.names.extend(own.names);
        generics.constraints.extend(*own.constraints);
        generics.defaults.extend(*own.defaults);
        // A merged interface's type parameter takes the first constraint
        // any of its declarations writes (TypeScript's
        // `getConstraintDeclaration` over the parameter's declarations),
        // and the first default (`getResolvedTypeParameterDefault`'s
        // `getDefaultTypeNodeOfTypeParameter` over them), CD-036.
        let ast = self.ast;
        let mut written: Vec<(String, Node, Node, bool)> = Vec::new();
        let mut taken: rustc_hash::FxHashSet<(String, bool)> = rustc_hash::FxHashSet::default();
        for declaration in
            std::iter::once(script_type.declaration).chain(script_type.parts.iter().copied())
        {
            for parameter in declaration.type_parameters(ast).iter() {
                let name = self.type_parameter_name(parameter);
                for (node, is_default) in [
                    (present(parameter.constraint(ast)), false),
                    (present(parameter.default_type(ast)), true),
                ] {
                    let held = if is_default {
                        &generics.defaults
                    } else {
                        &generics.constraints
                    };
                    // (One of its first declaration, left out for its stop, is
                    // that stop's.)
                    if let Some(node) = node
                        && parameter.parent(ast) != script_type.generic_declaration
                        && !held.contains_key(&name)
                        && taken.insert((name.clone(), is_default))
                    {
                        written.push((name.clone(), parameter, node, is_default));
                    }
                }
            }
        }
        for (name, parameter, node, is_default) in written {
            let type_id = self.checker.get_type_from_type_node(node);
            let mark = self.part_mark();
            let lowered = match self.lower_annotated_type_at(type_id, parameter, Some(node)) {
                Ok(lowered) => lowered,
                Err(stop) => {
                    past = Some(self.past_stop(past, stop, mark)?);
                    continue;
                }
            };
            let into = if is_default {
                &mut generics.defaults
            } else {
                &mut generics.constraints
            };
            into.insert(name, lowered);
        }
        Ok((generics, past))
    }

    /// The own and inherited index signatures of the interface
    /// `script_type`, as the checker resolves them, each its own (CD-013),
    /// refused at `at` where a key or a value has no lowering.
    fn interface_index_signatures(
        &mut self,
        script_type: &ScriptType,
        at: Node,
    ) -> Step<(Option<IndexSignature>, Vec<IndexSignature>)> {
        let declared = self.checker.get_declared_type_of_symbol(script_type.symbol);
        let infos = self.checker.get_index_infos_of_type(declared);
        let lowered =
            self.lower_part_or_why(|lowerer, walk| lowerer.lower_index_signatures(&infos, 1, walk));
        match lowered {
            // (One written of a refused alias that decides it, beside a part
            // of its own the fixed program keeps, is refused, I-549.)
            Ok(Ok(_)) if self.is_index_signature_decided(&infos) => {
                let outside = Outside::Unexpressed(Cause::Unnamed);
                Err(self.refuse_index_signatures(&script_type.name, at, outside))
            }
            // An interface's `keyof` holds `number` beside a `string`
            // signature, wherever the signature comes from (one inherited
            // from `Record<string, V>`, a mapped type's, too): only a mapped
            // type's own `keyof` is its key. Stored again after (the order
            // `split_index_signatures` gives reads the flag), as the
            // interface's runtime test stores them.
            Ok(Ok((index, more_indexes))) => {
                let of_interface = |mut signature: IndexSignature| {
                    signature.string_keyof_includes_number = true;
                    signature
                };
                Ok(submilli_front_end::split_index_signatures(
                    index
                        .into_iter()
                        .chain(more_indexes)
                        .map(of_interface)
                        .collect(),
                ))
            }
            // A type the script declares, refused at its own declaration.
            Ok(Err(Outside::ScriptDeclaration)) => Err(self.refused_elsewhere()),
            // A key or value of no lowering, for a refused alias alone or not.
            Ok(Err(_)) if !infos.is_empty() && self.are_signatures_rooted(&infos) => {
                Err(self.refuse_rooted(at))
            }
            Ok(Err(outside)) => {
                // (A part of a row's own beside an `any`: `cause_of_type`.)
                let beside = matches!(outside, Outside::Unexpressed(Cause::Any))
                    .then(|| {
                        infos.iter().find_map(|info| {
                            let value = self.checker.index_info(*info).value_type;
                            self.part_with_a_cause(value)
                        })
                    })
                    .flatten();
                let outside = beside.map_or(outside, Outside::Unexpressed);
                Err(self.refuse_index_signatures(&script_type.name, at, outside))
            }
            Err(limit) => {
                let span = self.span(at)?;
                Err(Stop::Failed(limit.into_failure(Some(span))))
            }
        }
    }

    /// The refusal at `at` of the index signatures of the interface named
    /// `interface`, a key or a value of which has no lowering, as `outside`
    /// says.
    pub(super) fn refuse_index_signatures(
        &mut self,
        interface: &str,
        at: Node,
        outside: Outside,
    ) -> Stop {
        let construct = format!("the index signatures of the interface `{interface}`");
        match outside {
            Outside::Unexpressed(cause) if let Some(note) = cause.note() => {
                self.refuse_with_note(at, &construct, note.to_string())
            }
            _ => self.refuse(at, &construct),
        }
    }

    /// Whether the value one of the index signatures `infos` writes is a
    /// type a refused alias decides ([`Self::is_decided_by_refused_alias`]).
    fn is_index_signature_decided(&mut self, infos: &[IndexInfoId]) -> bool {
        let ast = self.ast;
        infos.iter().any(|info| {
            let declaration = self.checker.index_info(*info).declaration;
            declaration.is_some()
                && declaration.kind(ast) == SyntaxKind::IndexSignature
                && present(declaration.type_(ast))
                    .is_some_and(|written| self.is_decided_by_refused_alias(written))
        })
    }

    /// Whether each of the index signatures `infos` is one the script
    /// writes whose key lowers, and whose value does or is rooted at a
    /// refused alias.
    fn are_signatures_rooted(&mut self, infos: &[IndexInfoId]) -> bool {
        infos.iter().all(|info| {
            let info = self.checker.index_info(*info);
            let (key, value, declaration) = (info.key_type, info.value_type, info.declaration);
            let written = present(declaration).and_then(|at| present(at.type_(self.ast)));
            written.is_some_and(|written| {
                matches!(self.lowers(key), Ok(true))
                    && (matches!(self.lowers(value), Ok(true))
                        || self.is_rooted_at_refused_alias(written))
            })
        })
    }

    /// Whether the type the member `member` of the declaration `owner`
    /// writes is a member of `owner` (`I["k"]`, `this["k"]`) of a name
    /// `stopped` holds: a member whose build stopped, asked past (I-529,
    /// I-534), whose type it is; the fixed program lowers both, so it is no
    /// refusal of its own. (One that holds it beside parts of its own,
    /// `I["k"] | symbol`, is asked.)
    pub(super) fn reads_stopped_member(
        &mut self,
        member: Node,
        owner: Node,
        stopped: &dyn Fn(&str) -> bool,
    ) -> bool {
        let ast = self.ast;
        // (Of a member whose whole type its written type is, a property or
        // a getter: a method's or a signature's is its result, beside its
        // parameters, which are asked.)
        if !matches!(
            member.kind(ast),
            SyntaxKind::PropertyDeclaration
                | SyntaxKind::PropertySignature
                | SyntaxKind::GetAccessor
        ) {
            return false;
        }
        let Some(written) = present(member.type_(ast)) else {
            return false;
        };
        let owner_symbol = self.checker.get_symbol_of_declaration(owner);
        let node = super::alias_operators::skip_parenthesized_types(ast, written);
        if node.kind(ast) != SyntaxKind::IndexedAccessType {
            return false;
        }
        let object = super::alias_operators::skip_parenthesized_types(ast, node.object_type(ast));
        let index = super::alias_operators::skip_parenthesized_types(ast, node.index_type(ast));
        let of_owner = object.kind(ast) == SyntaxKind::ThisType
            || (object.kind(ast) == SyntaxKind::TypeReference
                && self.symbol_at(object.type_name(ast)) == owner_symbol);
        let key = (index.kind(ast) == SyntaxKind::LiteralType)
            .then(|| index.literal(ast))
            .filter(|literal| {
                matches!(
                    literal.kind(ast),
                    SyntaxKind::StringLiteral | SyntaxKind::NumericLiteral
                )
            })
            .map(|literal| literal.text(ast).to_string());
        of_owner && key.is_some_and(|key| stopped(&key))
    }

    /// The member `member` of the interface `script_type`, into `own`, or
    /// its refusal ([`Self::build_interface`]).
    fn build_interface_member(
        &mut self,
        script_type: &ScriptType,
        member: Node,
        own: &mut OwnMembers,
    ) -> Step<()> {
        let ast = self.ast;
        match member.kind(ast) {
            SyntaxKind::PropertySignature => {
                let Some(name) = self.declared_member_name(member) else {
                    if self.declares_index_signature(member) {
                        own.first_index.get_or_insert(member);
                        return Ok(());
                    }
                    return Err(self.refuse_unnamed_member(member));
                };
                // A property a later declaration declares again, of
                // the same type (the pin's TS2717 otherwise), is the
                // one property of the merged symbol.
                // (So is one whose first declaration stopped the build,
                // asked past it, `build_interface`: its type is that one's.)
                if own.properties.contains_key(&name) || own.stopped.contains(&name) {
                    return Ok(());
                }
                let symbol = self.checker.get_symbol_of_declaration(member);
                let declared = self.checker.get_type_of_symbol(symbol);
                let ty = self
                    .lower_annotated_type_at(declared, member, present(member.type_(ast)))
                    .inspect_err(|_| {
                        own.stopped.insert(name.clone());
                    })?;
                let optional = member.question_token(ast).is_some();
                let readonly = member
                    .modifier_flags(ast)
                    .intersects(ModifierFlags::READONLY);
                // An optional member's type is written without the
                // `undefined` the checker adds.
                let ty = if optional { without_undefined(ty) } else { ty };
                own.members.push(TypedInterfaceMember::Property {
                    name: Ident {
                        name: name.clone(),
                        span: self.span(member.name(ast))?,
                    },
                    ty: ty.clone(),
                    readonly,
                    optional,
                    doc: self.doc_of(member)?,
                });
                own.properties.insert(
                    name,
                    PropertySig {
                        ty,
                        readonly,
                        optional,
                        intrinsic: false,
                        doc: None,
                    },
                );
            }
            SyntaxKind::MethodSignature => {
                let Some(name) = self.declared_member_name(member) else {
                    if self.declares_index_signature(member) {
                        own.first_index.get_or_insert(member);
                        return Ok(());
                    }
                    return Err(self.refuse_unnamed_member(member));
                };
                if own.methods.contains_key(&name) || own.stopped.contains(&name) {
                    // TypeScript's overloads have no form in the
                    // contract (one signature a method).
                    let construct = format!(
                        "the overloads of `{name}` of the interface `{}`",
                        script_type.name
                    );
                    return Err(self.refuse(member, &construct));
                }
                let (sig, typed) = self
                    .interface_method(member, MemberKey::Named(&name))
                    .inspect_err(|_| {
                        own.stopped.insert(name.clone());
                    })?;
                own.methods.insert(name, sig);
                own.members.push(typed);
            }
            SyntaxKind::CallSignature => {
                if own.call.is_some() || own.stopped_call {
                    let construct = format!(
                        "the overloads of the call signature of the interface `{}`",
                        script_type.name
                    );
                    return Err(self.refuse(member, &construct));
                }
                let (sig, typed) = self
                    .interface_method(member, MemberKey::Call)
                    .inspect_err(|_| own.stopped_call = true)?;
                own.call = Some(sig);
                own.members.push(typed);
            }
            SyntaxKind::IndexSignature => {
                own.first_index.get_or_insert(member);
            }
            // A construct signature (CD-008's class values) and an
            // accessor, whatever their types.
            _ => return Err(self.refuse_syntax_kind(member)),
        }
        Ok(())
    }

    /// An interface: its members in the order of the source, each of the
    /// checker's type of the member in the declaration (of its own type
    /// parameters), its call signature (the entry's `call`, SUB-1524), and
    /// its index signature; dispatched through a vtable, as upstream's
    /// front end binds a user's interface.
    fn build_interface(&mut self, script_type: &ScriptType) -> Step<(TypeSymbol, TypedTypeDecl)> {
        let ast = self.ast;
        let declaration = script_type.declaration;
        // (A bound of its own an error covers, or one rooted at a refused
        // alias, stops the build past its members too, I-551.)
        let (generics, bounds) = self.declared_generics(script_type)?;
        // (A base an error covers, or one rooted at a refused alias, stops
        // the build past its members, I-540.)
        let (extends, heritage, bases) = self.interface_bases(script_type)?;
        let mut past = PastStop::either(bounds, bases);
        // Its own members, of each of its declarations in the source's
        // order (O-73).
        let members_of: Vec<Node> = std::iter::once(declaration)
            .chain(script_type.parts.iter().copied())
            .flat_map(|declaration| declaration.members(ast).iter())
            .collect();
        let mut own = OwnMembers::default();
        // A member an error covers, or one rooted at a refused alias,
        // stops the build, but after the other members are asked for
        // refusals of their own (I-529, I-534), as a function's header is
        // (D-617 (4)).
        for member in members_of {
            // (One typed by a stopped member's type is that member's.)
            if !own.stopped.is_empty() {
                let owner = member.parent(ast);
                let stopped = &own.stopped;
                if self.reads_stopped_member(member, owner, &|name| stopped.contains(name)) {
                    continue;
                }
            }
            let mark = self.part_mark();
            if let Err(stop) = self.build_interface_member(script_type, member, &mut own) {
                past = Some(self.past_stop(past, stop, mark)?);
            }
        }
        if let Some(past) = past {
            // (Its own index signatures are asked too.)
            if let Some(at) = own.first_index {
                let mark = self.part_mark();
                if let Err(stop) = self.interface_index_signatures(script_type, at) {
                    return Err(self.past_stop(Some(past), stop, mark)?.stop());
                }
            }
            return Err(past.stop());
        }
        let OwnMembers {
            mut methods,
            mut call,
            mut properties,
            members,
            first_index,
            stopped: _,
            stopped_call: _,
        } = own;
        // The members TypeScript's checker resolves beside the own ones
        // (`resolveObjectTypeMembers`, D-220): each base's properties
        // and methods of a name not present yet, its call signatures after
        // the own ones, and its index signatures of a key not present yet.
        if let Some(heritage) = heritage {
            self.inherit_members(
                script_type,
                heritage,
                &mut properties,
                &mut methods,
                &mut call,
            )?;
        }
        // The own and inherited index signatures, as the checker resolves
        // them, each its own (CD-013).
        let (index, more_indexes) = match first_index.or(heritage) {
            Some(at) => self.interface_index_signatures(script_type, at)?,
            None => (None, Vec::new()),
        };
        let property_names = properties.keys().cloned().collect();
        let entry = TypeSymbol {
            kind: TypeKind::Interface {
                extends: extends.clone(),
                generics: generics.clone(),
                methods,
                call,
                construct: None,
                properties,
                index: index.clone(),
                more_indexes: more_indexes.clone(),
                dispatch: Dispatch::VTable,
                doc: None,
            },
            ..script_type.stub.clone()
        };
        let parts =
            std::iter::once(script_type.declaration).chain(script_type.parts.iter().copied());
        let declaration = TypedTypeDecl::Interface(TypedInterfaceDecl {
            property_names,
            index,
            more_indexes,
            name: self.declared_ident(script_type),
            generics,
            extends,
            members,
            doc: self.merged_doc(parts)?,
        });
        Ok((entry, declaration))
    }

    /// The bases of the interface `script_type` (CD-005, D-220): the type
    /// each base of its `extends` clauses names, in their order, written
    /// as the source writes it (a reference to an interface or an alias,
    /// of the script or the global scope, with its type arguments in the
    /// interface's own type parameters), and the first clause, where its
    /// inherited members' failures are located. A class is no base CD-005
    /// holds: its members are inherited, and it is left out (INT-063,
    /// D-420). A base the checker does not resolve for the interface is
    /// none either (`resolveBaseTypesOfInterface`): one that names the
    /// interface itself, or an interface that extends it (TS2310, I-382).
    /// A base an error covers, or one rooted at a refused alias, is left
    /// out with its stop (I-540), past which the members are asked, as
    /// past a member so stopped.
    fn interface_bases(
        &mut self,
        script_type: &ScriptType,
    ) -> Step<(Vec<Type>, Option<Node>, Option<PastStop>)> {
        let ast = self.ast;
        let declared = self.checker.get_declared_type_of_symbol(script_type.symbol);
        let resolved = self.checker.get_base_types_shared(declared);
        let mut extends = Vec::new();
        let mut seen: std::collections::BTreeSet<Type> = std::collections::BTreeSet::new();
        let mut first = None;
        let mut past = None;
        // The bases of each of its declarations, in the source's order
        // (TypeScript's `resolveBaseTypesOfInterface`).
        let clauses: Vec<Node> = std::iter::once(script_type.declaration)
            .chain(script_type.parts.iter().copied())
            .flat_map(|declaration| declaration.heritage_clauses(ast).nodes(ast).iter())
            .collect();
        for clause in clauses {
            first.get_or_insert(clause);
            for base in clause.types(ast).nodes(ast).iter() {
                let base_type = self.checker.get_type_from_type_node(base);
                if !resolved.contains(&self.checker.get_reduced_type(base_type)) {
                    continue;
                }
                let mark = self.part_mark();
                let lowered = match self.lower_annotated_type_at(base_type, base, Some(base)) {
                    Ok(lowered) => lowered,
                    Err(stop) => {
                        past = Some(self.past_stop(past, stop, mark)?);
                        continue;
                    }
                };
                // A class is no base CD-005 holds (its row leaves it out,
                // D-220): its members are the interface's, as every base's
                // were before CD-005, and `extends` names none (D-420).
                // (A base two declarations name is one base: TypeScript
                // reads its members once.)
                if !matches!(lowered, Type::ClassRef { .. }) && seen.insert(lowered.clone()) {
                    extends.push(lowered);
                }
            }
        }
        Ok((extends, first, past))
    }

    /// Adds to `properties` and `methods` the members of the interface
    /// `script_type` that it inherits: each property of the checker's
    /// declared type of the interface that is none of its own, of the
    /// checker's type of it there (the bases' type arguments applied), a
    /// prelude's overloaded method with each of its signatures (D-1020),
    /// and the call signature (`call`) where the interface declares none. A
    /// call signature beside the own one is an overload set (row
    /// `overloads`), and a base's construct signature is refused as an own one is (row
    /// `construct-signatures`); a failure is located at the `extends`
    /// clause `heritage`.
    fn inherit_members(
        &mut self,
        script_type: &ScriptType,
        heritage: Node,
        properties: &mut BTreeMap<String, PropertySig>,
        methods: &mut BTreeMap<String, MethodSig>,
        call: &mut Option<MethodSig>,
    ) -> Step<()> {
        let declared = self.checker.get_declared_type_of_symbol(script_type.symbol);
        let symbols = self.checker.get_properties_of_type(declared);
        // The interface's type parameters, once for all its methods.
        let interface_names: FxHashSet<String> = match &script_type.stub.kind {
            TypeKind::Interface { generics, .. } => generics.names.iter().cloned().collect(),
            _ => FxHashSet::default(),
        };
        for symbol in symbols.iter().copied() {
            let mark = self.refusal_mark();
            let inherited = self.inherit_member(
                script_type,
                (&interface_names, heritage),
                symbol,
                properties,
                methods,
            );
            if let Err(Stop::Refused) = inherited
                && let Some(base) = self.unbuilt_base_declaring(symbol)
            {
                // The base, of the component being built, declares the
                // member as it is: its own build refuses it too, with its
                // error, which is this one's root (I-206); where it does
                // not, this interface is built again and reports its own
                // (`declare_types`).
                self.take_back_refusals(mark);
                self.left_to_aliases.push(base);
                return Err(self.refused_elsewhere());
            }
            inherited?;
        }
        // A construct signature is no member of the contract's interfaces
        // (row `construct-signatures`), inherited or own.
        if !self
            .checker
            .get_signatures_of_type(declared, SignatureKind::CONSTRUCT)
            .is_empty()
        {
            let construct = format!(
                "the construct signature that the interface `{}` inherits",
                script_type.name
            );
            return Err(self.refuse(heritage, &construct));
        }
        let calls = self
            .checker
            .get_signatures_of_type(declared, SignatureKind::CALL);
        match (&*calls, call.is_some()) {
            // None, or the own one alone.
            ([], _) | ([_], true) => {}
            ([signature], false) => {
                let sig = self.inherited_method(
                    script_type,
                    &interface_names,
                    heritage,
                    (*signature, "the call signature"),
                    false,
                )?;
                *call = Some(sig);
            }
            _ => {
                let construct = format!(
                    "the overloads of the call signature of the interface `{}`",
                    script_type.name
                );
                return Err(self.refuse(heritage, &construct));
            }
        }
        Ok(())
    }

    /// The member `symbol` that the interface `script_type` inherits (of
    /// `interface_names`, its type parameters' names), added to
    /// `properties` or `methods` (none where it is keyed by a symbol or is
    /// one of its own); a failure is located at the `extends` clause
    /// `heritage` ([`Self::inherit_members`]).
    fn inherit_member(
        &mut self,
        script_type: &ScriptType,
        (interface_names, heritage): (&FxHashSet<String>, Node),
        symbol: SymbolId,
        properties: &mut BTreeMap<String, PropertySig>,
        methods: &mut BTreeMap<String, MethodSig>,
    ) -> Step<()> {
        let (name, flags) = {
            let data = self.checker.sym(symbol);
            (data.name, data.flags)
        };
        // A member keyed by a symbol is no member a program names
        // (row `symbols`); the global scope's iteration protocol has
        // them.
        if name.is_internal() {
            return Ok(());
        }
        let name = literal_text(self.ast.names.text(&name));
        if properties.contains_key(&name) || methods.contains_key(&name) {
            return Ok(());
        }
        let member = self.checker.get_type_of_symbol(symbol);
        let optional = flags.intersects(SymbolFlags::OPTIONAL);
        if flags.intersects(SymbolFlags::METHOD) {
            let without = self.checker.get_non_nullable_type(member);
            let signatures = self
                .checker
                .get_signatures_of_type(without, SignatureKind::CALL);
            // A defence: a method has a signature. (Several, a prelude's
            // overloaded method's, `Array#filter`, each in its order: a
            // script declares none, row `overloads`.)
            let Some((first, rest)) = signatures.split_first() else {
                return Err(self.refuse_kind(heritage));
            };
            let member = format!("the method `{}`", crate::quoting::shortened(&name));
            let mut sig = self.inherited_method(
                script_type,
                interface_names,
                heritage,
                (*first, &member),
                optional,
            )?;
            for signature in rest {
                let overload = self.inherited_method(
                    script_type,
                    interface_names,
                    heritage,
                    (*signature, &member),
                    optional,
                )?;
                sig.overloads.push(MethodOverload {
                    generics: overload.generics,
                    params: overload.params,
                    ret: overload.ret,
                    predicate: overload.predicate,
                });
            }
            methods.insert(name, sig);
        } else {
            let ty = self.lower_annotated_type_at(member, heritage, None)?;
            // An optional member's type is written without the
            // `undefined` the checker adds.
            let ty = if optional { without_undefined(ty) } else { ty };
            properties.insert(
                name,
                PropertySig {
                    ty,
                    readonly: self.checker.is_readonly_symbol(symbol),
                    optional,
                    intrinsic: false,
                    doc: None,
                },
            );
        }
        Ok(())
    }

    /// The interface of the script that declares the inherited member
    /// `symbol` as it is (its own symbol, or one of the same type: no type
    /// argument the extending interface applies changes it),
    /// where that interface is of the component being built and is not
    /// built yet: a failure of the member is left to it, as one to an
    /// alias is (`leave_to_alias`). `None` otherwise, and while a
    /// declaration is built again to report its own failures.
    fn unbuilt_base_declaring(&mut self, symbol: SymbolId) -> Option<SymbolId> {
        if !self.leave_to_aliases {
            return None;
        }
        let ast = self.ast;
        let declaration = self.checker.sym(symbol).declarations.first().copied()?;
        // Its own symbol, or one the base's type arguments instantiate to
        // the same type (a member that names none of its type parameters).
        let own = self.checker.get_symbol_of_declaration(declaration);
        if own != symbol
            && self.checker.get_type_of_symbol(own) != self.checker.get_type_of_symbol(symbol)
        {
            return None;
        }
        let owner = declaration.parent(ast);
        if owner.kind(ast) != SyntaxKind::InterfaceDeclaration {
            return None;
        }
        let base = self.library.script()?.of_declaration(owner)?;
        (base.kind() == DeclarationKind::Interface
            && Some(base.symbol) != self.building
            && base.built().is_none()
            && !base.is_refused())
        .then_some(base.symbol)
    }

    /// The method of the checker's `signature`, inherited by the interface
    /// `script_type`: its type parameters (each renamed where the
    /// interface has one of its name), parameters and return type as the
    /// checker instantiates them for the interface. `member` names it in
    /// a refusal ("the method `flat`", "the call signature").
    fn inherited_method(
        &mut self,
        script_type: &ScriptType,
        interface_names: &FxHashSet<String>,
        heritage: Node,
        (signature, member): (SignatureId, &str),
        optional: bool,
    ) -> Step<MethodSig> {
        // (A `this` parameter is no parameter of the contract's method:
        // the one a base of the global scope has is `Array#flat`'s, which
        // the internal file writes for the prelude's method of no such
        // parameter, `flat<A, D>(depth?: D)`. A script's method with one
        // is refused where it is declared.)
        let (type_parameters, parameters) = {
            let data = self.checker.sig(signature);
            (data.type_parameters.clone(), data.parameters.clone())
        };
        // The method's own type parameters: each by its own name where the
        // interface has no type parameter of that name, else by a name no
        // type parameter of the script, no other written name and none of
        // the method's own has (`fresh_type_variable_name`), and so where
        // a type variable the lowering bound before has it: an `infer`
        // name is one type parameter for every instantiation of its
        // conditional, so it may be named outside the method first. One
        // bound inside the signature later avoids them (`inherited_names`).
        let mut own_names = Vec::with_capacity(type_parameters.len());
        for parameter in type_parameters.iter().copied() {
            let symbol = self.checker.ty(parameter).symbol;
            own_names.push(if symbol.is_nil() {
                "T".to_string()
            } else {
                literal_text(self.ast.names.text(&self.checker.sym(symbol).name))
            });
        }
        let method_names: FxHashSet<String> = own_names.iter().cloned().collect();
        let mut names = Vec::with_capacity(type_parameters.len());
        for own in &own_names {
            let name = if interface_names.contains(own) || self.generated_names.contains(own) {
                self.fresh_type_variable_name(own, &method_names)
            } else {
                own.clone()
            };
            names.push(name);
        }
        let renames: Vec<(TypeId, String)> = type_parameters
            .iter()
            .copied()
            .zip(names.iter().cloned())
            .collect();
        // A type parameter written by another name than its own: what is
        // lowered of the signature names it so, and so is lowered with
        // memos of its own (as `build_type_renaming` builds a declaration
        // that renames a lifted parameter), never reused where the
        // parameter has its own name, nor reusing a type lowered there.
        let renamed = renames
            .iter()
            .zip(&own_names)
            .any(|((_, name), own)| name != own);
        let memos = renamed.then(|| {
            (
                std::mem::take(&mut self.lowered_types),
                std::mem::take(&mut self.lowered_labels),
                std::mem::take(&mut self.synthesized_by_type),
            )
        });
        for (parameter, name) in &renames {
            self.renamed_type_parameters
                .insert(*parameter, name.clone());
        }
        // A mapped type's key or an `infer` name inside the signature
        // avoids the method's type parameters (`binder_name`).
        let outer_names =
            std::mem::replace(&mut self.inherited_names, names.iter().cloned().collect());
        let built = self
            .inherited_signature(heritage, &type_parameters, &names, &parameters, signature)
            .and_then(|built| {
                match self
                    .lower_part(|lowerer, walk| lowerer.lower_type_predicate(signature, 1, walk))
                {
                    Ok(predicate) => Ok((built, predicate)),
                    Err(limit) => {
                        let span = self.span(heritage)?;
                        Err(Stop::Failed(limit.into_failure(Some(span))))
                    }
                }
            });
        self.inherited_names = outer_names;
        for (parameter, _) in &renames {
            self.renamed_type_parameters.remove(parameter);
        }
        if let Some((types, labels, synthesized)) = memos {
            self.take_types_back(types);
            self.lowered_labels = labels;
            self.synthesized_by_type = synthesized;
        }
        let ((generics, params, ret), predicate) = built?;
        let predicate = match (predicate, self.signature_predicate(signature)) {
            (Some(predicate), _) => predicate,
            // The type it asserts is outside the subset.
            (
                None,
                SignaturePredicate::OfParameter {
                    asserted: Some(asserted),
                    ..
                }
                | SignaturePredicate::OfThis {
                    asserted: Some(asserted),
                    ..
                },
            ) => return Err(self.refuse_type(heritage, asserted)),
            // One that names no parameter (the pin's error, TS1225): the
            // base's method is refused where it is declared, the root.
            (None, SignaturePredicate::Malformed) => return Err(self.refused_elsewhere()),
            // A defence: every other predicate lowers.
            (None, _) => {
                let construct = format!(
                    "the predicate of {member} that the interface `{}` inherits",
                    script_type.name
                );
                return Err(self.refuse(heritage, &construct));
            }
        };
        Ok(MethodSig {
            abstract_member: false,
            private_name: false,
            overloads: Vec::new(),
            optional,
            generics,
            params,
            ret,
            predicate,
            inherited_from: None,
            reads_this: false,
            doc: None,
        })
    }

    /// The type parameters (named `names`), parameters and return type of
    /// an inherited method's `signature`, its type parameters renamed as
    /// [`Self::inherited_method`] renames them.
    fn inherited_signature(
        &mut self,
        heritage: Node,
        type_parameters: &[TypeId],
        names: &[String],
        parameters: &[SymbolId],
        signature: SignatureId,
    ) -> Step<(GenericParameters, Vec<Param>, Type)> {
        let ast = self.ast;
        let mut generics = GenericParameters::default();
        for (parameter, name) in type_parameters.iter().zip(names) {
            let constraint = self.checker.get_constraint_of_type_parameter(*parameter);
            if constraint.is_some() {
                let bound = self.lower_annotated_type_at(constraint, heritage, None)?;
                generics.constraints.insert(name.clone(), bound);
            }
            // (Its default, CD-036.)
            let default = self.checker.get_default_from_type_parameter(*parameter);
            if default.is_some() {
                let default = self.lower_annotated_type_at(default, heritage, None)?;
                generics.defaults.insert(name.clone(), default);
            }
            generics.names.push(name.clone());
        }
        let mut params = Vec::with_capacity(parameters.len());
        for parameter in parameters.iter().copied() {
            // (Not the symbol's first declaration, which is the type parameter of a
            // signature that names one as it names the parameter, `<x>(x: T): T`.)
            let declarations = &self.checker.sym(parameter).declarations;
            let declared = declarations
                .iter()
                .find(|declaration| declaration.kind(ast) == SyntaxKind::Parameter);
            let (optional, rest) = match declared {
                Some(declaration) => (
                    declaration.question_token(ast).is_some()
                        || declaration.initializer(ast).is_some(),
                    declaration.dot_dot_dot_token(ast).is_some(),
                ),
                None => (false, false),
            };
            let name = literal_text(self.ast.names.text(&self.checker.sym(parameter).name));
            let declared = self.checker.get_type_of_symbol(parameter);
            let declared = if rest {
                self.rest_base(declared)
            } else {
                declared
            };
            let ty = self.lower_annotated_type_at(declared, heritage, None)?;
            // An optional parameter's type is written without the
            // `undefined` the checker adds, as the contract's `optional`
            // says it.
            let ty = if optional { without_undefined(ty) } else { ty };
            params.push(Param {
                name,
                ty,
                default: None,
                optional,
                rest,
            });
        }
        let return_type = self.checker.get_return_type_of_signature(signature);
        let ret = self.lower_annotated_type_at(return_type, heritage, None)?;
        Ok((generics, params, ret))
    }

    /// The method or call signature `member` of an interface, `key`: its
    /// signature in the entry and its member in the declaration.
    fn interface_method(
        &mut self,
        member: Node,
        key: MemberKey<'_>,
    ) -> Step<(MethodSig, TypedInterfaceMember)> {
        let ast = self.ast;
        let signature = self.checker.get_signature_from_declaration(member);
        // (A `this` parameter is O-60's rejection, `receivers`: by its
        // name, as a closure's is, first or not; one not first is the
        // pin's TS2680 too, which covers it.)
        if let Some(parameter) = member
            .parameters(ast)
            .iter()
            .find(|parameter| crate::ast::is_this_parameter(ast, *parameter))
        {
            return Err(self.refuse_this_parameter(parameter));
        }
        // A bound or a parameter an error covers, or one rooted at a refused
        // alias, stops the signature after its other parameters and its
        // result are asked, as a class's method's (D-630 (2), I-542): one
        // refused through a declaration refused otherwise is the fixed
        // program's.
        let (generics, mut past) = self.declared_type_parameters(member)?;
        let mut params = Vec::new();
        let mut typed_params = Vec::new();
        for parameter in member.parameters(ast).iter() {
            let parameter_name = parameter.name(ast);
            // A pattern names no binding of a signature: the parameter is
            // its type's, named as a destructured parameter is
            // (`parameters`), so the engine's rules know it as one.
            let ident = if super::patterns::is_pattern(ast, parameter_name) {
                let span = self.span(parameter_name)?;
                self.temporary(super::patterns::PARAMETER_TEMPORARY, span)
            } else if parameter_name.kind(ast) == SyntaxKind::Identifier {
                self.ident(parameter_name)?
            } else {
                return Err(self.refuse_syntax_kind(parameter));
            };
            let optional =
                parameter.question_token(ast).is_some() || parameter.initializer(ast).is_some();
            let rest = parameter.dot_dot_dot_token(ast).is_some();
            let symbol = self.checker.get_symbol_of_declaration(parameter);
            // (A rest parameter's as a call packs it, `rest_base`.)
            let declared = self.slot_type(symbol);
            let mark = self.part_mark();
            let ty = match self.lower_annotated_type_at(
                declared,
                parameter,
                present(parameter.type_(ast)),
            ) {
                Ok(ty) => ty,
                Err(stop) => {
                    past = Some(self.past_stop(past, stop, mark)?);
                    continue;
                }
            };
            // An optional parameter's type is written without the
            // `undefined` the checker adds, as the contract's `optional`
            // says it.
            let ty = if optional { without_undefined(ty) } else { ty };
            params.push(Param {
                name: ident.name.clone(),
                ty: ty.clone(),
                default: None,
                optional,
                rest,
            });
            typed_params.push(TypedParam {
                name: ident,
                ty,
                boxed: false,
                rest,
                optional,
                default: None,
            });
        }
        let return_type = self.checker.get_return_type_of_signature(signature);
        let mark = self.part_mark();
        let ret =
            match self.lower_annotated_type_at(return_type, member, present(member.type_(ast))) {
                Ok(ret) => ret,
                Err(stop) => return Err(self.past_stop(past, stop, mark)?.stop()),
            };
        if let Some(past) = past {
            return Err(past.stop());
        }
        let predicate = match self
            .lower_part(|lowerer, walk| lowerer.lower_type_predicate(signature, 1, walk))
        {
            Ok(Some(predicate)) => predicate,
            // The type it asserts is outside the subset (or, a defence,
            // it names no parameter: the pin's error, TS1225).
            Ok(None) => {
                return Err(match self.asserted_type(signature) {
                    Some(asserted) => {
                        let at = present(member.type_(ast)).unwrap_or(member);
                        self.refuse_type(at, asserted)
                    }
                    None => self.refuse_kind(member),
                });
            }
            Err(limit) => {
                let span = self.span(member)?;
                return Err(Stop::Failed(limit.into_failure(Some(span))));
            }
        };
        let sig = MethodSig {
            abstract_member: false,
            private_name: false,
            overloads: Vec::new(),
            optional: member.question_token(ast).is_some(),
            generics: generics.clone(),
            params,
            ret: ret.clone(),
            predicate,
            inherited_from: None,
            reads_this: false,
            doc: None,
        };
        let typed = match key {
            MemberKey::Named(name) => TypedInterfaceMember::Method {
                name: Ident {
                    name: name.to_string(),
                    span: self.span(member.name(ast))?,
                },
                generics,
                params: typed_params,
                return_type: ret,
                doc: self.doc_of(member)?,
            },
            // The span is the member's, from its opening parenthesis.
            MemberKey::Call => TypedInterfaceMember::CallSignature {
                span: self.span(member)?,
                generics,
                params: typed_params,
                return_type: ret,
                doc: self.doc_of(member)?,
            },
            // A defence: a construct signature is refused before (row
            // `construct-signatures`).
            MemberKey::Construct => return Err(self.refuse_syntax_kind(member)),
        };
        Ok((sig, typed))
    }

    /// An alias: the type it names, written out, where its body names it
    /// again by a reference (`AliasRef`).
    fn build_alias(&mut self, script_type: &ScriptType) -> Step<(TypeSymbol, TypedTypeDecl)> {
        let ast = self.ast;
        let declaration = script_type.declaration;
        let (generics, bounds) = self.declared_generics(script_type)?;
        let symbol = script_type.symbol;
        let written = present(declaration.type_(ast));
        let at = written.unwrap_or(declaration);
        // (Of two aliases of one symbol, `export type A<T> = T; type A = {}`,
        // the pin's TS2300, the symbol's type is the first's: the other names
        // its own.)
        let first = self
            .checker
            .sym(symbol)
            .declarations
            .iter()
            .copied()
            .find(|other| other.kind(ast) == SyntaxKind::TypeAliasDeclaration);
        let declared = match written {
            Some(written) if first.is_some_and(|first| first != declaration) => {
                self.checker.get_type_from_type_node(written)
            }
            _ => self.checker.get_declared_type_of_symbol(symbol),
        };
        let own_mangled = script_type.stub.mangled_name.clone();
        let mark = self.part_mark();
        let ty = match self.lower_part_or_why(|lowerer, walk| {
            lowerer.lower_alias_body(declared, symbol, &own_mangled, walk)
        }) {
            Ok(Ok(ty)) => match bounds {
                // (Past a covered or rooted bound its body is asked too,
                // I-551.)
                Some(bounds) => return Err(bounds.stop()),
                None => ty,
            },
            Ok(Err(outside)) => {
                let stop = self.refuse_type_outside(at, declared, outside);
                return Err(match bounds {
                    Some(_) => self.past_stop(bounds, stop, mark)?.stop(),
                    None => stop,
                });
            }
            Err(limit) => {
                let span = self.span(at)?;
                return Err(Stop::Failed(limit.into_failure(Some(span))));
            }
        };
        let entry = TypeSymbol {
            kind: TypeKind::Alias {
                generics: generics.clone(),
                ty: ty.clone(),
                doc: None,
            },
            ..script_type.stub.clone()
        };
        let declaration = TypedTypeDecl::Alias(TypedTypeAliasDecl {
            name: self.declared_ident(script_type),
            generics,
            ty,
            doc: self.doc_of(script_type.declaration)?,
        });
        Ok((entry, declaration))
    }

    /// The type the alias `symbol` names, whose declared type is
    /// `declared`: its body without the alias's own label, lowered inside
    /// the alias, so that the body's references to it are back-edges.
    /// An alias of another alias (`type B = A`) names that alias's type,
    /// labelled.
    fn lower_alias_body(
        &mut self,
        declared: TypeId,
        symbol: SymbolId,
        own_mangled: &MangledName,
        walk: &mut Walk,
    ) -> Lowered {
        let own = self
            .checker
            .ty(declared)
            .alias
            .as_ref()
            .is_some_and(|alias| alias.symbol == symbol);
        // An alias that lifts its function's type parameters is never
        // labelled: its body is the type itself, its recursion the alias
        // synthesized for it (`named`).
        let lifted = self
            .library
            .script()
            .and_then(|script| script.of_symbol(symbol))
            .is_some_and(|script_type| script_type.lifted_count() > 0);
        if !own || lifted {
            return self.lower_type_within(declared, 1, walk);
        }
        // Lowered as any type of the alias is, so that the walk has the
        // alias and its type around the body (a union in it that holds
        // the alias's type is a back-edge, `structures`), and the alias's
        // own label taken off.
        Ok(match self.lower_type_within(declared, 1, walk)? {
            Type::Alias { mangled, ty, .. } if mangled == *own_mangled => *ty,
            body => body,
        })
    }

    /// An enum: its members with their values, of one kind.
    fn build_enum(&mut self, script_type: &ScriptType) -> Step<(TypeSymbol, TypedTypeDecl)> {
        let ast = self.ast;
        let name = self.declared_ident(script_type);
        // (Each declaration of a merged enum.)
        for declaration in
            std::iter::once(script_type.declaration).chain(script_type.parts.iter().copied())
        {
            self.check_enum_place(script_type, declaration)?;
        }
        let declaration = script_type.declaration;
        let parts = std::iter::once(declaration).chain(script_type.parts.iter().copied());
        let member_nodes: Vec<Node> = parts
            .clone()
            .flat_map(|declaration| declaration.members(ast).iter())
            .collect();
        let Form::Enum { values, .. } = &script_type.form else {
            // A defence: `build_type` builds an enum here only.
            return Err(self.refuse_kind(declaration));
        };
        let declaration = match values {
            EnumValues::Numbers(variants) => {
                let mut members = Vec::with_capacity(variants.len());
                for (node, (variant, value)) in member_nodes.iter().zip(variants) {
                    members.push(TypedNumberEnumMember {
                        name: Ident {
                            name: variant.clone(),
                            span: self.span(node.name(ast))?,
                        },
                        value: *value,
                        doc: self.doc_of(*node)?,
                    });
                }
                TypedTypeDecl::NumberEnum(TypedNumberEnumDecl {
                    name,
                    members,
                    doc: self.merged_doc(parts)?,
                })
            }
            EnumValues::Strings(variants) => {
                let mut members = Vec::with_capacity(variants.len());
                for (node, (variant, value)) in member_nodes.iter().zip(variants) {
                    members.push(TypedStringEnumMember {
                        name: Ident {
                            name: variant.clone(),
                            span: self.span(node.name(ast))?,
                        },
                        value: value.clone(),
                        doc: self.doc_of(*node)?,
                    });
                }
                TypedTypeDecl::StringEnum(TypedStringEnumDecl {
                    name,
                    members,
                    doc: self.merged_doc(parts)?,
                })
            }
            EnumValues::Mixed => {
                // Row `enum-forms` (O-66): a Cargo feature, off.
                let construct = format!(
                    "the enum `{}` of number and string members",
                    script_type.name
                );
                return Err(self.refuse(declaration, &construct));
            }
            EnumValues::Computed(member_name, member) => {
                let construct = format!(
                    "the enum member `{}.{member_name}` computed at run time",
                    script_type.name
                );
                let stop = self.refuse_computed_member(*member, &construct);
                if !matches!(stop, Stop::Covered) {
                    return Err(stop);
                }
                // (Once the error is fixed, the first after it no fix makes
                // constant is refused: `enum E { A = nope, B = g() }`.)
                let after = member_nodes.iter().skip_while(|node| *node != member);
                for later in after.skip(1) {
                    if self.is_computed_past_errors(*later)? {
                        let construct = format!(
                            "the enum member `{}.{}` computed at run time",
                            script_type.name,
                            self.source_text(later.name(ast))
                        );
                        return Err(self.refuse_syntax(*later, &construct));
                    }
                }
                return Err(stop);
            }
            EnumValues::Unnamed(member) => return Err(self.refuse_kind(*member)),
        };
        Ok((script_type.stub.clone(), declaration))
    }

    /// Refuses the enum member `member`, whose value is no constant, as
    /// `construct`: an error elsewhere that makes the types in it (`A =
    /// f(1)` of an `f(x)` of an implicit `any`) covers nothing where it is
    /// computed whatever those are ([`is_run_time_value`]), nor one in it
    /// (`[nope].length`), but at the value itself (I-551).
    fn refuse_computed_member(&mut self, member: Node, construct: &str) -> Stop {
        match self.is_computed_past_errors(member) {
            Ok(true) => self.refuse_syntax(member, construct),
            Ok(false) => self.refuse(member, construct),
            Err(stop) => stop,
        }
    }

    /// Whether, beside an error, the enum member `member` is computed at run
    /// time whatever is fixed ([`Self::refuse_computed_member`]).
    fn is_computed_past_errors(&mut self, member: Node) -> Step<bool> {
        if !self.has_errors() {
            return Ok(false);
        }
        if self.covering().is_at(self.span(member)?) {
            return Ok(false);
        }
        let (ast, files) = (self.ast, self.files);
        let (covering, checker) = self.covering_and_checker();
        let is_wrong = |node: Node| {
            let root = crate::ast::get_source_file_of_node(ast, node);
            let start = crate::prelude::get_token_pos_of_node(ast, node, root, false);
            files
                .span(root, start, node.end(ast).max(start))
                .is_ok_and(|span| covering.is_at(span))
        };
        Ok(is_run_time_value(ast, checker, member, &is_wrong))
    }

    /// Refuses the declaration `declaration` of the enum `script_type`
    /// (its first, or a part of a merged one) where it is the body of an
    /// `if`, a loop or a label: its object is initialized only where that
    /// body runs, and is `undefined` (or out of scope) elsewhere, which its
    /// members' values do not say. (One of a `case` clause is a `let` that
    /// a jump to a later clause reads before it is set: I-127, tested where
    /// its `switch` is of the shared form, `guarded`.)
    fn check_enum_place(&mut self, script_type: &ScriptType, declaration: Node) -> Step<()> {
        let ast = self.ast;
        if matches!(
            declaration.parent(ast).kind(ast),
            SyntaxKind::SourceFile
                | SyntaxKind::Block
                | SyntaxKind::CaseClause
                | SyntaxKind::DefaultClause
        ) {
            return Ok(());
        }
        // A label's is the labeled statement's error (the binder's TS1344
        // at the label, which covers it), reported where the statement is
        // lowered (`labels`).
        if declaration.parent(ast).kind(ast) == SyntaxKind::LabeledStatement {
            return Err(self.refused_elsewhere());
        }
        let construct = format!(
            "the enum `{}` declared as the body of a statement",
            script_type.name
        );
        Err(self.refuse(declaration, &construct))
    }

    /// Whether the interface's member `member`, of no name a property has,
    /// is an index signature to TypeScript: its computed name is a value of
    /// the type `string` or `number` (`[key]: T` of a `const key: string`),
    /// which `getIndexInfosOfSymbol` gathers with the written ones. (A
    /// name of `any` is an error's; one of a symbol is refused by it.)
    fn declares_index_signature(&mut self, member: Node) -> bool {
        let name = member.name(self.ast);
        if name.kind(self.ast) != SyntaxKind::ComputedPropertyName {
            return false;
        }
        let of_key = self
            .expression_facts(name.expression(self.ast))
            .is_some_and(|facts| {
                let flags = self.checker.ty(facts.ty).flags;
                !flags.intersects(
                    crate::prelude::TypeFlags::ANY | crate::prelude::TypeFlags::ES_SYMBOL_LIKE,
                )
            });
        of_key
            && self.checker.has_late_bindable_index_signature(member)
            && !self.writes_this_in_a_package(member)
    }

    /// Whether the member `member` of an interface of a package writes the
    /// `this` type, which the package's declaration has no form for
    /// ([`Cause::ThisOfPackage`]). The checker's index signature of such a
    /// member holds the interface in its place already.
    fn writes_this_in_a_package(&self, member: Node) -> bool {
        if self.modules.root_module().is_none() {
            return false;
        }
        let mut pending = vec![member];
        while let Some(at) = pending.pop() {
            if at.kind(self.ast) == SyntaxKind::ThisType {
                return true;
            }
            at.for_each_child(self.ast, |child| {
                pending.push(child);
                false
            });
        }
        false
    }

    /// The refusal of the interface's member `member` of no name a
    /// property has ([`Self::declared_member_name`]), a computed name of
    /// no literal type (a `unique symbol`'s, or the pin's TS1169): covered
    /// by an error in the name, or a read in it of a type an error made
    /// (`[nope]: number`, whose fix may give the member its name, I-488);
    /// else for its syntax, whatever else in the member holds an error
    /// (`[k]: Nope` of a `unique symbol` `k` stays refused once fixed).
    fn refuse_unnamed_member(&mut self, member: Node) -> Stop {
        let name = member.name(self.ast);
        if self.covering().has_errors() {
            match self.span(name) {
                Ok(span)
                    if self.covering().is_within(span)
                        || self.covering().is_tainted_within(span) =>
                {
                    return Stop::Covered;
                }
                Ok(_) => {}
                Err(stop) => return stop,
            }
            // (A method's private name is the pin's error at the method,
            // TS18016.)
            match self.is_reported_at(member) {
                Ok(true) => return Stop::Covered,
                Ok(false) => {}
                Err(stop) => return stop,
            }
        }
        let of_symbol = name.kind(self.ast) == SyntaxKind::ComputedPropertyName
            && self
                .expression_facts(name.expression(self.ast))
                .is_some_and(|facts| {
                    let flags = self.checker.ty(facts.ty).flags;
                    flags.intersects(crate::prelude::TypeFlags::ES_SYMBOL_LIKE)
                });
        let cause = if of_symbol {
            Cause::Symbol
        } else if self.writes_this_in_a_package(member) {
            Cause::ThisOfPackage
        } else {
            Cause::Unnamed
        };
        let construct = super::kind_phrase(member.kind(self.ast));
        self.refuse_syntax_for(member, &construct, cause)
    }

    /// The name the member `member` of an interface declares, as the
    /// checker names its symbol (an identifier, a string, a number in its
    /// canonical text, a computed literal name); `None` for a name the
    /// checker keeps internal (a unique symbol's, row `symbols`).
    pub(super) fn declared_member_name(&mut self, member: Node) -> Option<String> {
        let symbol = self.checker.get_symbol_of_declaration(member);
        if symbol.is_nil() {
            return None;
        }
        let name = self.checker.sym(symbol).name;
        (!name.is_internal()).then(|| literal_text(self.ast.names.text(&name)))
    }

    /// The failure `outside` of the type `t`, met while a declaration is
    /// built: where `t` is an application of an alias of the script that
    /// is not built yet (one of the component being built, not the one
    /// being built), the failure may be that alias's own, and is left to
    /// it (the failure of a declaration of the script), as one of the
    /// aliases it was left to; the alias's own build says whether it is
    /// (`declare_types`). Never while a declaration is built again to
    /// report its own failure.
    pub(super) fn leave_to_alias(&mut self, t: TypeId, outside: Outside) -> Outside {
        // (A variadic or a rest tuple and an overloaded function's type
        // are unexpressed too, their reason named.)
        if !matches!(
            outside,
            Outside::Unexpressed(_)
                | Outside::VariadicTuple
                | Outside::RestTuple
                | Outside::RestElementInstance
                | Outside::Overloads
        ) || !self.leave_to_aliases
        {
            return outside;
        }
        let Some(alias) = self.checker.ty(t).alias.as_ref().map(|alias| alias.symbol) else {
            return outside;
        };
        let left = self
            .library
            .script()
            .and_then(|script| script.of_symbol(alias))
            .is_some_and(|script_type| {
                script_type.kind() == DeclarationKind::Alias
                    && Some(script_type.symbol) != self.building
                    && script_type.built().is_none()
                    && !script_type.is_refused()
            });
        if !left {
            return outside;
        }
        self.left_to_aliases.push(alias);
        Outside::ScriptDeclaration
    }

    /// Whether `entry` is an alias the script declares in a function's
    /// block that lifts the function's type parameters. The checker keeps
    /// no argument for those in the alias's applications (its alias type
    /// arguments are the alias's own), so a type of it is the type it
    /// names at its instantiation, without the alias's label, and an
    /// application met inside itself refers to an alias synthesized for
    /// it (`named`).
    pub(super) fn is_lifted_alias(&self, entry: &TypeSymbol) -> bool {
        self.library
            .script()
            .and_then(|script| script.of_entry(entry))
            .is_some_and(|script_type| {
                script_type.kind() == DeclarationKind::Alias && script_type.lifted_count() > 0
            })
    }

    /// A zero-length span at the start of the script (of a package's root
    /// module), for a declaration that no source writes (a synthesized
    /// alias).
    pub(super) fn script_start(&self) -> Step<Span> {
        let Some(root) = self.modules.entry_root() else {
            return Err(Stop::Failed(internal("a lowering of no module")));
        };
        let span = self.span(root)?;
        Ok(Span {
            end: span.start,
            ..span
        })
    }
}

/// The type parameters written by names of their own where a type is lowered
/// (`renamed_type_parameters`), sorted: a synthesized alias that names one is
/// of the types written so.
pub(super) type WrittenNames = Vec<(TypeId, String)>;

/// An alias the lowering synthesizes for a utility type applied inside
/// its own argument's definition (`Partial<Tree>` in the `Tree` it maps,
/// SUB-2154): tsc accepts the program, and the application is met again
/// inside itself, which a recursive alias of the script expresses.
pub(super) struct Synthesized {
    /// Its key: the utility's name, `%u` and its number, which no name of
    /// the source and no key of a block's type spells.
    key: String,
    mangled: MangledName,
    /// Its type parameters, once its body is known: the type parameters
    /// its body names, in the order it first names them.
    generics: Option<Vec<String>>,
    body: Option<Type>,
    /// Whether its body, as it stands, was found to hold no generic function
    /// type (`may_hold_generic`).
    holds_no_generic: bool,
    /// What its body names that was not complete with it.
    open: Open,
}

/// What the body of a synthesized alias names beside itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Open {
    /// Nothing around it: it is the outermost of the types that hold each
    /// other that was lowered first.
    Closed,
    /// The alias of this index, of a type around it that it holds and that
    /// holds it.
    On(usize),
    /// An alias around it by a back-edge, or it is a utility type's
    /// application: its type is written out where it is not met inside
    /// itself.
    Elsewhere,
}

/// Where the aliases that a synthesized one waits for end ([`Open::On`]).
enum Waits {
    /// At the type being lowered at this index.
    At(usize),
    /// At this complete alias, the same for all the types that hold each
    /// other.
    Complete(usize),
    /// At one whose lowering stopped.
    Stopped,
    Elsewhere,
}

impl Lowerer<'_, '_> {
    /// The reference to the alias synthesized for `t`, a type of no name
    /// written before, where `t` is inside a type that it holds: of types
    /// that hold each other the outermost is written out and the others by
    /// name, whatever ways lead to them (an object of many methods that each
    /// return an object that holds it). With the index among the types being
    /// lowered of the one its body waits for, if any: what holds the
    /// reference is that place's.
    pub(super) fn known_synthesized(
        &mut self,
        t: TypeId,
        walk: &Walk,
    ) -> Option<(Type, Option<usize>)> {
        let index = self.synthesized_by_type.get(&t).copied()?;
        let edge = match self.waits_of(index, walk) {
            Waits::At(place) => Some(place),
            Waits::Complete(group) => self.groups_around(walk).contains(&group).then_some(None)?,
            Waits::Stopped | Waits::Elsewhere => return None,
        };
        Some((self.synthesized_at(index)?, edge))
    }

    /// The aliases that those of the types being lowered wait for
    /// ([`Self::group_of`]).
    pub(super) fn groups_around(&mut self, walk: &Walk) -> FxHashSet<usize> {
        walk.synthesized_around()
            .filter_map(|index| self.group_of(index, walk))
            .collect()
    }

    /// The complete alias that the synthesized alias `index` waits for, one
    /// for all the types that hold each other.
    pub(super) fn group_of(&mut self, index: usize, walk: &Walk) -> Option<usize> {
        match self.waits_of(index, walk) {
            Waits::Complete(group) => Some(group),
            Waits::At(_) | Waits::Stopped | Waits::Elsewhere => None,
        }
    }

    /// Where the aliases that the synthesized alias `index` waits for end.
    fn waits_of(&mut self, index: usize, walk: &Walk) -> Waits {
        let mut at = index;
        // (Each waits for one entered before it: no more steps than aliases.)
        for _ in 0..=self.synthesized.len() {
            let Some(alias) = self.synthesized.get(at) else {
                break;
            };
            if alias.body.is_none() {
                break;
            }
            match alias.open {
                Open::Elsewhere => return Waits::Elsewhere,
                Open::Closed => {
                    if at != index
                        && let Some(alias) = self.synthesized.get_mut(index)
                    {
                        alias.open = Open::On(at);
                    }
                    return Waits::Complete(at);
                }
                Open::On(outer) => {
                    if self.is_incomplete(outer)
                        && let Some(place) = walk.place_of_synthesized(outer)
                    {
                        return Waits::At(place);
                    }
                    at = outer;
                }
            }
        }
        Waits::Stopped
    }

    fn is_incomplete(&self, index: usize) -> bool {
        self.synthesized
            .get(index)
            .is_some_and(|alias| alias.body.is_none())
    }

    /// `body`, the lowered type of `t`, inside a type that `t` holds, whose
    /// alias is `around`: as the alias of `t`, made here where it has none.
    pub(super) fn name_synthesized(
        &mut self,
        t: TypeId,
        body: Type,
        around: usize,
        walk: &mut Walk,
    ) -> Lowered {
        self.self_reference(t, walk)?;
        self.note_open(t, Open::On(around));
        let body = self.complete_synthesized(t, body)?;
        let index = self.synthesized_by_type.get(&t).copied();
        Ok(index
            .and_then(|index| self.synthesized_at(index))
            .unwrap_or(body))
    }

    /// Forgets the synthesized alias `index` of `t`, whose lowering stopped,
    /// where it has no body: none is made for it now, and those made after it
    /// wait for it no more ([`Self::settle_synthesized`]).
    pub(super) fn forget_stopped_synthesized(&mut self, t: TypeId, index: usize) {
        if !self.is_incomplete(index) {
            return;
        }
        if self.synthesized_by_type.get(&t) == Some(&index) {
            self.synthesized_by_type.remove(&t);
        }
        self.unsettled.retain(|unsettled| *unsettled != index);
    }

    /// Forgets the alias synthesized for `t` where it waits for one whose
    /// lowering stopped: `t`, lowered again, has another.
    pub(super) fn drop_stopped_synthesized(&mut self, t: TypeId, walk: &Walk) {
        if let Some(index) = self.synthesized_by_type.get(&t).copied()
            && !self.is_incomplete(index)
            && matches!(self.waits_of(index, walk), Waits::Stopped)
        {
            self.synthesized_by_type.remove(&t);
        }
    }

    /// Notes what the body of the alias synthesized for `t`, about to be
    /// complete, waits for.
    pub(super) fn note_open(&mut self, t: TypeId, open: Open) {
        if let Some(index) = self.synthesized_by_type.get(&t).copied()
            && let Some(alias) = self.synthesized.get_mut(index)
            && alias.body.is_none()
        {
            alias.open = open;
        }
    }

    /// The reference to the alias synthesized for the application `t` of
    /// the utility type `entry`, met inside itself; created at the first
    /// such place. Its type arguments are its type parameters themselves
    /// (set when its body is known, [`complete_synthesized`]).
    pub(super) fn synthesized_reference(
        &mut self,
        t: TypeId,
        entry: &TypeSymbol,
        walk: &mut Walk,
    ) -> Option<Type> {
        // The source's name of the alias (a block's type's key without its
        // suffix, as upstream displays one).
        let shown = entry.name.split('%').next().unwrap_or(&entry.name);
        self.synthesized_reference_as(t, shown, walk)
    }

    /// The reference to the alias synthesized for `t`, a type of no name met
    /// inside itself (the type of a function that returns itself, of an
    /// object whose method returns it), which TypeScript writes `...` or
    /// `typeof f`: named for the function or the variable that has it.
    pub(super) fn self_reference(&mut self, t: TypeId, walk: &mut Walk) -> Lowered {
        let symbol = self.checker.ty(t).symbol;
        let shown = if symbol.is_nil() || self.checker.sym(symbol).name.is_internal() {
            "type".to_string()
        } else {
            literal_text(self.ast.names.text(&self.checker.sym(symbol).name))
        };
        self.synthesized_reference_as(t, &shown, walk)
            // (A defence: the reference names the alias just made.)
            .ok_or(NotLowered::Outside(Outside::Unexpressed(Cause::Unnamed)))
    }

    /// The body of the synthesized alias `mangled`, where it is known, and
    /// whether it was found to hold no generic function type.
    pub(super) fn synthesized_part(&self, mangled: &MangledName) -> Option<(&Type, bool)> {
        let alias = self
            .synthesized
            .get(*self.synthesized_names.get(mangled)?)?;
        alias
            .body
            .as_ref()
            .map(|body| (body, alias.holds_no_generic))
    }

    /// The synthesized aliases `all`, whose bodies name no others, were found to
    /// hold no generic function type.
    pub(super) fn note_no_generic(&mut self, all: &[MangledName]) {
        for mangled in all {
            if let Some(index) = self.synthesized_names.get(mangled)
                && let Some(alias) = self.synthesized.get_mut(*index)
            {
                alias.holds_no_generic = true;
            }
        }
    }

    /// Whether `ty` names an alias the lowering synthesized.
    pub(super) fn names_synthesized_alias(&self, ty: &Type) -> bool {
        if self.synthesized_names.is_empty() {
            return false;
        }
        let mut pending = vec![ty];
        while let Some(ty) = pending.pop() {
            if let Type::AliasRef { mangled, .. } = ty
                && self.synthesized_names.contains_key(mangled)
            {
                return true;
            }
            submilli_front_end::type_size::for_each_child(ty, |child| pending.push(child));
        }
        false
    }

    /// The reference to the alias synthesized for `t`, shown as `shown`.
    fn synthesized_reference_as(
        &mut self,
        t: TypeId,
        shown: &str,
        walk: &mut Walk,
    ) -> Option<Type> {
        let mut own = walk.synthesized_mut(t);
        let known = own.as_ref().and_then(|own| **own);
        let index = match known.or_else(|| self.synthesized_by_type.get(&t).copied()) {
            Some(index) => index,
            None => {
                let index = self.synthesized.len();
                let key = format!("{shown}%u{}", index.saturating_add(1));
                // (Named in the file of `script_start`, where it is
                // declared.)
                let mangled = self.modules.entry_symbol(&key);
                self.synthesized_names.insert(mangled.clone(), index);
                self.unsettled.push(index);
                self.synthesized.push(Synthesized {
                    key,
                    mangled,
                    generics: None,
                    body: None,
                    holds_no_generic: false,
                    open: Open::Elsewhere,
                });
                self.synthesized_by_type.insert(t, index);
                if let Some(own) = &mut own {
                    **own = Some(index);
                }
                index
            }
        };
        self.synthesized_at(index)
    }

    /// The reference to the synthesized alias `index`, which passes its type
    /// parameters.
    fn synthesized_at(&self, index: usize) -> Option<Type> {
        let package = submilli_front_end::Package(self.package_name().to_string());
        let synthesized = self.synthesized.get(index)?;
        Some(Type::alias_ref(
            package,
            synthesized.key.clone(),
            synthesized.mangled.clone(),
            synthesized
                .generics
                .iter()
                .flatten()
                .cloned()
                .map(Type::TypeVar)
                .collect(),
        ))
    }

    /// The memo of synthesized aliases, put aside while a generic
    /// signature's type parameters are written by the names `written` of its
    /// own: the aliases of no such name ([`Self::shared_synthesized`]) are
    /// left, and those made before in a signature of the same names are
    /// taken again, so that a type has one alias wherever it is written the
    /// same (a closure's own type and its result are compared, I-2125).
    pub(super) fn put_synthesized_aside(
        &mut self,
        written: &WrittenNames,
    ) -> FxHashMap<TypeId, usize> {
        let mut memo = self.shared_synthesized();
        if let Some(before) = self.synthesized_by_names.remove(written) {
            for (t, index) in before {
                memo.entry(t).or_insert(index);
            }
        }
        std::mem::replace(&mut self.synthesized_by_type, memo)
    }

    /// Takes back the memo `aside` ([`Self::put_synthesized_aside`]), with
    /// the aliases made meanwhile of no name of `written`, which keeps the
    /// others.
    pub(super) fn take_synthesized_back(
        &mut self,
        written: WrittenNames,
        aside: FxHashMap<TypeId, usize>,
    ) {
        let shared = self.shared_synthesized();
        let mut named = std::mem::replace(&mut self.synthesized_by_type, aside);
        named.retain(|t, index| {
            !shared.contains_key(t)
                && self
                    .synthesized
                    .get(*index)
                    .is_some_and(|alias| alias.body.is_some())
        });
        if !named.is_empty() {
            self.synthesized_by_names.insert(written, named);
        }
        for (t, index) in shared {
            self.synthesized_by_type.entry(t).or_insert(index);
        }
    }

    /// The synthesized aliases of the memo that name no type parameter of a
    /// signature inside the place or around it: those not complete, each of
    /// an application the place is inside, which names nothing the signature
    /// binds (its body is known at the end of it, out of the signature,
    /// I-779); where none is, the complete ones that name no type parameter
    /// (one that refers to an alias not complete may name that one's too).
    fn shared_synthesized(&self) -> FxHashMap<TypeId, usize> {
        let incomplete: FxHashMap<TypeId, usize> = self
            .synthesized_by_type
            .iter()
            .filter(|(_, index)| {
                self.synthesized
                    .get(**index)
                    .is_none_or(|alias| alias.body.is_none())
            })
            .map(|(t, index)| (*t, *index))
            .collect();
        if !incomplete.is_empty() {
            return incomplete;
        }
        self.synthesized_by_type
            .iter()
            .filter(|(_, index)| {
                self.synthesized
                    .get(**index)
                    .and_then(|alias| alias.generics.as_ref())
                    .is_some_and(Vec::is_empty)
            })
            .map(|(t, index)| (*t, *index))
            .collect()
    }

    /// `body`, the lowered type of the utility type's application `t`; if
    /// the application was met inside itself and its synthesized alias
    /// has no body yet, it is this one, whose references to the alias
    /// pass the type parameters the body names.
    pub(super) fn complete_synthesized(&mut self, t: TypeId, body: Type) -> Lowered {
        Ok(self.complete_synthesized_with(t, body, Vec::new())?.0)
    }

    /// [`complete_synthesized`](Self::complete_synthesized), with the
    /// application's label's arguments `args`, whose references to the
    /// alias pass its type parameters too.
    pub(super) fn complete_synthesized_with(
        &mut self,
        t: TypeId,
        body: Type,
        args: Vec<Type>,
    ) -> Result<(Type, Vec<Type>), NotLowered> {
        let Some(synthesized) = self
            .synthesized_by_type
            .get(&t)
            .and_then(|index| self.synthesized.get_mut(*index))
        else {
            return Ok((body, args));
        };
        if synthesized.body.is_some() {
            return Ok((body, args));
        }
        synthesized.generics = Some(type_variables(&body, &|_| None));
        synthesized.body = Some(body.clone());
        synthesized.holds_no_generic = false;
        self.settle_synthesized(body, args)
    }

    /// The type parameters `body` names, with those that the complete
    /// synthesized aliases it refers to take, where each stands: one that a
    /// generic function type of the body binds there is not its own.
    fn free_names(&self, body: &Type) -> Vec<String> {
        type_variables(body, &|mangled| {
            let index = self.synthesized_names.get(mangled)?;
            self.synthesized.get(*index)?.generics.as_deref()
        })
    }

    /// Settles the synthesized aliases that are complete, after one more
    /// was. Only those of `unsettled` are looked at: the ones made since every
    /// alias made was last complete. Each one's type parameters are those its
    /// body names and those of the aliases its body refers to (a fixed point:
    /// a reference made
    /// before an alias was complete passed none, and hid what it names),
    /// and every reference to one, in their bodies and in the application
    /// just completed (`body`, its label's `args`), passes its parameters.
    /// A type that holds a reference to an alias not yet complete is
    /// inside that alias's application, and is settled when it is.
    fn settle_synthesized(
        &mut self,
        body: Type,
        args: Vec<Type>,
    ) -> Result<(Type, Vec<Type>), NotLowered> {
        let unsettled = std::mem::take(&mut self.unsettled);
        let mut mentioned: Vec<usize> = Vec::new();
        let mut whole: Vec<usize> = Vec::new();
        for index in &unsettled {
            let Some(body) = self
                .synthesized
                .get(*index)
                .and_then(|alias| alias.body.as_ref())
            else {
                continue;
            };
            mentioned.extend(synthesized_named(body, &self.synthesized_names));
            whole.push(*index);
        }
        for ty in std::iter::once(&body).chain(&args) {
            mentioned.extend(synthesized_named(ty, &self.synthesized_names));
        }
        loop {
            let mut grown = false;
            for index in &whole {
                let Some(alias) = self.synthesized.get(*index) else {
                    continue;
                };
                let free = alias
                    .body
                    .as_ref()
                    .map(|body| self.free_names(body))
                    .unwrap_or_default();
                if let Some(generics) = self
                    .synthesized
                    .get_mut(*index)
                    .and_then(|alias| alias.generics.as_mut())
                {
                    for name in free {
                        if !generics.contains(&name) {
                            generics.push(name);
                            grown = true;
                        }
                    }
                }
            }
            if !grown {
                break;
            }
        }
        let arguments: FxHashMap<MangledName, Vec<Type>> = mentioned
            .iter()
            .filter_map(|index| {
                let alias = self.synthesized.get(*index)?;
                let generics = alias.generics.as_ref()?;
                Some((
                    alias.mangled.clone(),
                    generics.iter().cloned().map(Type::TypeVar).collect(),
                ))
            })
            .collect();
        for index in &whole {
            if let Some(alias) = self.synthesized.get_mut(*index)
                && let Some(stored) = alias.body.take()
            {
                alias.body = Some(with_arguments(&stored, &arguments, 0)?);
                alias.holds_no_generic = false;
            }
        }
        // (Each complete: none changes again.)
        if whole.len() < unsettled.len() {
            self.unsettled = unsettled;
        }
        let body = with_arguments(&body, &arguments, 0)?;
        let mut label = Vec::with_capacity(args.len());
        for arg in &args {
            label.push(with_arguments(arg, &arguments, 1)?);
        }
        Ok((body, label))
    }

    /// The synthesized aliases to declare, in the order they were made: those
    /// complete that refer to complete ones alone, through any others. An
    /// application or a type whose lowering stopped (outside the subset,
    /// where it was asked about on the side) gave its alias no body, and no
    /// type of the tree refers to it: a reference is written only inside the
    /// lowering that stopped, and no type that holds one is kept above it.
    /// An alias completed inside it may, which nothing of the tree refers to
    /// either.
    fn whole_synthesized(&self) -> Vec<&Synthesized> {
        let left_out = self.reaching_synthesized(|alias| alias.body.is_none());
        self.synthesized
            .iter()
            .enumerate()
            .filter(|(index, _)| !left_out.contains(index))
            .map(|(_, alias)| alias)
            .collect()
    }

    /// The synthesized aliases `of` takes, and those that refer to one,
    /// directly or through others.
    fn reaching_synthesized(&self, of: impl Fn(&Synthesized) -> bool) -> FxHashSet<usize> {
        let mut named_by: FxHashMap<usize, Vec<usize>> = FxHashMap::default();
        let mut reaching: FxHashSet<usize> = FxHashSet::default();
        let mut pending: Vec<usize> = Vec::new();
        for (index, alias) in self.synthesized.iter().enumerate() {
            if of(alias) {
                pending.push(index);
            }
            if let Some(body) = &alias.body {
                for named in synthesized_named(body, &self.synthesized_names) {
                    named_by.entry(named).or_default().push(index);
                }
            }
        }
        while let Some(index) = pending.pop() {
            if reaching.insert(index)
                && let Some(naming) = named_by.get(&index)
            {
                pending.extend(naming);
            }
        }
        reaching
    }

    /// The synthesized aliases as a package's declaration holds them in
    /// `runtime_types`, where a consumer finds the alias its types name
    /// (I-621), each at `span`.
    pub(super) fn synthesized_types(&self, span: Span) -> Vec<TypeSymbol> {
        self.whole_synthesized()
            .into_iter()
            .filter_map(|alias| {
                let (Some(generics), Some(body)) = (&alias.generics, &alias.body) else {
                    return None;
                };
                Some(TypeSymbol {
                    name: alias.key.clone(),
                    mangled_name: alias.mangled.clone(),
                    declaration_span: span,
                    kind: TypeKind::Alias {
                        generics: GenericParameters::unconstrained(generics.clone()),
                        ty: body.clone(),
                        doc: None,
                    },
                    type_only: false,
                })
            })
            .collect()
    }

    /// The synthesized aliases as declarations of the tree, in the order
    /// they were made.
    pub(super) fn declare_synthesized_aliases(&mut self) -> Step<()> {
        if self.synthesized.is_empty() {
            return Ok(());
        }
        let span = self.script_start()?;
        let declared: Vec<TypedTypeDecl> = self
            .whole_synthesized()
            .into_iter()
            .filter_map(|alias| {
                let (Some(generics), Some(body)) = (&alias.generics, &alias.body) else {
                    return None;
                };
                Some(TypedTypeDecl::Alias(TypedTypeAliasDecl {
                    name: Ident {
                        name: alias.key.clone(),
                        span,
                    },
                    generics: GenericParameters::unconstrained(generics.clone()),
                    ty: body.clone(),
                    doc: None,
                }))
            })
            .collect();
        self.typed_ast.types.extend(declared);
        Ok(())
    }
}

/// The type parameters `ty` names (`Type::TypeVar`), in the order it
/// first names them, with those that `taken` gives for an alias it refers
/// to, where the reference stands: not a mapped type's key, an `infer` name
/// or a function type's type parameter inside the type that binds it
/// (CD-004, the validator's scopes). Iterative: a type nests as deep as its
/// limits allow.
fn type_variables<'t>(
    ty: &'t Type,
    taken: &dyn Fn(&MangledName) -> Option<&'t [String]>,
) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let mut seen: FxHashSet<&str> = FxHashSet::default();
    let mut binders = super::validate::Binders::default();
    let mut pending = vec![(ty, 0)];
    while let Some((ty, scope)) = pending.pop() {
        let named = match ty {
            Type::TypeVar(name) => std::slice::from_ref(name),
            Type::AliasRef { mangled, .. } => taken(mangled).unwrap_or_default(),
            _ => &[],
        };
        for name in named {
            if !binders.binds(scope, name) && seen.insert(name.as_str()) {
                names.push(name.clone());
            }
        }
        let mut children = Vec::new();
        binders.push_children(ty, scope, &mut children);
        pending.extend(children.into_iter().rev());
    }
    names
}

/// `ty` with each reference to an alias of `arguments` passing that
/// alias's arguments. The
/// recursion is bounded by the contract's type depth, which every
/// lowered type is within.
fn with_arguments(
    ty: &Type,
    arguments: &FxHashMap<MangledName, Vec<Type>>,
    depth: u32,
) -> Result<Type, TypeTooLarge> {
    if let Type::AliasRef {
        mangled: target,
        package,
        name,
        ..
    } = ty
        && let Some(args) = arguments.get(target)
    {
        return Ok(Type::alias_ref(
            package.clone(),
            name.clone(),
            target.clone(),
            args.clone(),
        ));
    }
    // A defence: the body was lowered within the type depth.
    if depth > submilli_front_end::compiler_limits::MAX_TYPE_DEPTH {
        return Err(TypeTooLarge::Depth);
    }
    submilli_front_end::type_size::map_children(ty, |child| {
        with_arguments(child, arguments, depth.saturating_add(1))
    })
}

/// The synthesized aliases that `ty` refers to, by their index in
/// `index_of`. Iterative: a type nests as deep as its limits allow.
fn synthesized_named(ty: &Type, index_of: &FxHashMap<MangledName, usize>) -> Vec<usize> {
    let mut named = Vec::new();
    let mut pending = vec![ty];
    while let Some(ty) = pending.pop() {
        if let Type::AliasRef { mangled, .. } = ty
            && let Some(index) = index_of.get(mangled)
            && !named.contains(index)
        {
            named.push(*index);
        }
        submilli_front_end::type_size::for_each_child(ty, |child| pending.push(child));
    }
    named
}

#[cfg(test)]
#[allow(clippy::arithmetic_side_effects)]
mod tests {
    use super::recursive_nodes;

    fn sorted(mut nodes: Vec<usize>) -> Vec<usize> {
        nodes.sort_unstable();
        nodes
    }

    #[test]
    fn the_nodes_on_a_cycle_are_found() {
        // 0 names itself; 1 and 2 name each other; 3 names 1 but is on
        // no cycle; 4 names nothing.
        let edges = vec![vec![0], vec![2], vec![1, 4], vec![1], vec![]];
        assert_eq!(sorted(recursive_nodes(&edges)), [0, 1, 2]);
        assert_eq!(recursive_nodes(&[vec![], vec![0]]), Vec::<usize>::new());
        // A chain of 100,000 nodes that closes at its end is one cycle,
        // found without recursion.
        let count = 100_000;
        let chain: Vec<Vec<usize>> = (0..count).map(|i| vec![(i + 1) % count]).collect();
        assert_eq!(recursive_nodes(&chain).len(), count);
        let open: Vec<Vec<usize>> = (0..count)
            .map(|i| if i + 1 < count { vec![i + 1] } else { vec![] })
            .collect();
        assert!(recursive_nodes(&open).is_empty());
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn a_static_accessor_half_named_outside_its_class_is_no_accessor() {
        // A defence: `global_scope::check_well_formed` rejects such a
        // declaration before a scope is built (INT-133); a scope built
        // without it keeps the class's other accessors and drops this one.
        use super::super::static_names;
        use submilli_front_end::{
            AccessorSig, FileId, GenericParameters, Span, StaticAccessorSig, Type, TypeKind,
            TypeSymbol, Visibility, mangle,
        };
        let class = mangle::package_symbol("@acme/kit", "Box");
        let getter = |name: &str, function| StaticAccessorSig {
            accessor: AccessorSig::Getter {
                name: name.to_string(),
                ret_ty: Type::Number,
                private_name: false,
                abstract_member: false,
            },
            function,
            visibility: Visibility::Public,
            inherited_from: None,
            reads_this: false,
            doc: None,
        };
        let symbol = TypeSymbol {
            name: "Box".to_string(),
            mangled_name: class.clone(),
            declaration_span: Span::at(FileId(0)),
            kind: TypeKind::Class {
                abstract_class: false,
                generics: GenericParameters::default(),
                fields: std::collections::BTreeMap::new(),
                narrowing_checks: std::collections::BTreeMap::new(),
                methods: std::collections::BTreeMap::new(),
                method_visibility: std::collections::BTreeMap::new(),
                accessors: Vec::new(),
                constructor: Vec::new(),
                constructor_visibility: Visibility::Public,
                statics: std::collections::BTreeMap::new(),
                static_visibility: std::collections::BTreeMap::new(),
                static_fields: std::collections::BTreeMap::new(),
                static_accessors: vec![
                    getter("size", static_names::marked(&class, "size", &["<get>"])),
                    getter(
                        "count",
                        static_names::marked(
                            &mangle::package_symbol("@acme/kit", "Other"),
                            "count",
                            &["<get>"],
                        ),
                    ),
                ],
                extends: None,
                implements: Vec::new(),
                doc: None,
            },
            type_only: false,
        };
        let declared = super::declared_static_accessors([&symbol].into_iter());
        let accessors: Vec<&String> = declared.get(&class).unwrap().keys().collect();
        assert_eq!(accessors, ["size"]);
    }
}
