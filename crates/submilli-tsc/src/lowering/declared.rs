//! What a name of the global scope stands for (INT-014): the entry of a
//! package's declaration behind a checker symbol whose declaration the
//! global scope rendered (`global_scope`, its side table), and the
//! internal file's intrinsics.
//!
//! The checker resolved the name; the entry keeps what the checker cannot
//! carry and the back end needs: the mangled name, the declaring
//! interface and its dispatch, each parameter's contract type, default and
//! rest flag. Nothing here resolves a name again.
//!
//! What a use reads here is kept by what the checker's symbols share, not
//! by symbol: the checker makes a symbol of its own for every member of an
//! instantiated type and every property of a mapped type, each with the
//! declarations of the symbol it comes from. So a declaration's entry is
//! read once per declaration (its path is the names of the namespaces
//! around it, each as long as its author made it), and a list of more than
//! one declaration is walked once per list ([`DeclarationList`]): the reads
//! of a name that many declarations merge into cost its declarations once,
//! however many symbols the checker makes of it (a list the checker
//! builds anew for each use, as a property of a union type lists the
//! declarations of each member's, is walked at each, charged to the program's work).
//! A declaration's parameters are kept so too: what a call binds its arguments by ([`ParameterFacts`]) is
//! kept by parameter list, so a call costs its own arguments, not the
//! declaration's parameters and their types.

use std::hash::{Hash, Hasher};
use std::rc::Rc;

use rustc_hash::{FxHashMap, FxHashSet};
use submilli_front_end::typed_ast::Intrinsic;
use submilli_front_end::types::{EnumValue, LiteralF64};
use submilli_front_end::{
    MangledName, MemberKey, MethodSig, Param, PropertySig, Type, TypeKind, TypeSymbol, ValueSymbol,
    mangle,
};

use super::declarations::ScriptTypes;
use super::kept_memory::LOOKUP_STEPS;
use super::script::Lowerer;
use super::validate::Arity;
use crate::ast::get_source_file_of_node;
use crate::global_scope::{
    Entry, GLOBALS_INDEX, GlobalScope, INTERNAL_INDEX, LIBRARY_DIRECTORY, Meaning, Symbol, path_of,
};
use crate::prelude::{Declarations, Node, SymbolFlags, SymbolId, SyntaxKind};
use crate::program::{self, Program};
use crate::sources::{literal_text, text_of};

/// The rendered files of the global scope in the program.
pub(super) struct Library<'l> {
    scope: &'l GlobalScope<'l>,
    /// The index in the scope's files of each rendered file's syntax tree.
    files: FxHashMap<Node, usize>,
    /// The entry each declaration asked for renders (`None`: nothing of
    /// the global scope). Its path is the names of the namespaces around
    /// it, each as long as its author made it, so it is looked up once
    /// per declaration, not once per use and not once per symbol.
    entries: FxHashMap<Node, Option<Entry<'l>>>,
    /// The steps of the lookups by a mangled name since they were charged
    /// (`kept_memory`): every walk up a chain of classes takes one a class.
    steps: usize,
    /// How many entries were looked up by their path.
    entry_lookups: usize,
    /// The member each declaration asked for renders.
    declared_members: FxHashMap<Node, Option<InterfaceMember<'l>>>,
    /// What each list of more than one declaration stands for: what the
    /// first of its declarations that renders something renders.
    values: FxHashMap<DeclarationList, Option<&'l ValueSymbol>>,
    interfaces: FxHashMap<DeclarationList, Option<(&'l TypeSymbol, &'l str)>>,
    members: FxHashMap<DeclarationList, Option<InterfaceMember<'l>>>,
    /// How many declarations the walks of those lists read.
    listed_declarations: usize,
    parameters: FxHashMap<ParameterList<'l>, Rc<ParameterFacts>>,
    /// Whether each alias whose body was read is on a cycle of alias
    /// declarations ([`Lowerer::is_recursive_alias`]).
    recursive_aliases: FxHashMap<TypeEntry<'l>, bool>,
    /// How a value of each declared type asked about is kept (see
    /// [`Library::kept`]).
    kept: FxHashMap<DeclaredType<'l>, Kept<'l>>,
    /// The names of the members of each enum asked about.
    enum_members: FxHashMap<TypeEntry<'l>, FxHashSet<&'l str>>,
    /// For each alias of the scope whose application was labelled, whether
    /// its body names each of its type parameters (INT-016).
    parameters_named: FxHashMap<TypeEntry<'l>, Vec<bool>>,
    /// The values of the members of each enum whose member was read, by
    /// name (INT-016): a read looks its member up, not the list.
    enum_values: FxHashMap<TypeEntry<'l>, FxHashMap<&'l str, EnumValue>>,
    /// The types of the scope by mangled name, once one is asked for.
    types_by_mangled: Option<FxHashMap<&'l str, (&'l TypeSymbol, &'l str)>>,
    /// The values of the scope by mangled name, built on first use.
    values_by_mangled: Option<FxHashMap<&'l str, &'l ValueSymbol>>,
    /// The types the script declares (`declarations`, INT-016), read as
    /// the entries of the script's package.
    script: Option<&'l ScriptTypes>,
}

impl<'l> Library<'l> {
    /// Whether a package lists the function or method `symbol` as generic
    /// at run time (`PackageDeclaration::runtime_generics`).
    pub(super) fn is_runtime_generic(&self, symbol: &MangledName) -> bool {
        self.scope.is_runtime_generic(symbol)
    }

    /// The type `entry` of the scope as its package declares it
    /// (`GlobalScope::entry_as_declared`).
    pub(super) fn entry_as_declared(&self, entry: &TypeSymbol) -> TypeSymbol {
        self.scope.entry_as_declared(entry)
    }

    /// Whether the Wasm of the package that `symbol` is of has a function
    /// or a global of that name (`GlobalScope::is_runtime_symbol`).
    pub(super) fn is_runtime_symbol(&self, symbol: &MangledName) -> bool {
        self.scope.is_runtime_symbol(symbol)
    }

    /// The dispatch and the name of the function `symbol` of a virtual
    /// package (`GlobalScope::virtual_function`).
    pub(super) fn virtual_function(
        &self,
        symbol: &MangledName,
    ) -> Option<(&'l submilli_front_end::VirtualDispatch, &'l str)> {
        self.scope.virtual_function(symbol)
    }

    /// The rendered files of `scope` as `program` loaded them.
    pub(super) fn new(program: &Program, scope: &'l GlobalScope<'l>) -> Self {
        let files = scope
            .files()
            .iter()
            .enumerate()
            .map(|(index, file)| {
                let path = format!("{LIBRARY_DIRECTORY}/{}", file.name);
                (program::get_source_file(program, &path), index)
            })
            .filter(|(file, _)| file.is_some())
            .collect();
        Self::of(scope, files)
    }

    /// The same files, with nothing read of them.
    pub(super) fn unread(&self) -> Self {
        Self::of(self.scope, self.files.clone())
    }

    /// The rendered files `files` of `scope`, with nothing read of them.
    fn of(scope: &'l GlobalScope<'l>, files: FxHashMap<Node, usize>) -> Self {
        Self {
            scope,
            files,
            entries: FxHashMap::default(),
            steps: 0,
            entry_lookups: 0,
            declared_members: FxHashMap::default(),
            values: FxHashMap::default(),
            interfaces: FxHashMap::default(),
            members: FxHashMap::default(),
            listed_declarations: 0,
            parameters: FxHashMap::default(),
            recursive_aliases: FxHashMap::default(),
            kept: FxHashMap::default(),
            enum_members: FxHashMap::default(),
            enum_values: FxHashMap::default(),
            parameters_named: FxHashMap::default(),
            types_by_mangled: None,
            values_by_mangled: None,
            script: None,
        }
    }

    /// The library with the types the script declares, `script`.
    pub(super) fn with_script(self, script: &'l ScriptTypes) -> Self {
        Self {
            script: Some(script),
            ..self
        }
    }

    /// The types the script declares.
    pub(super) fn script(&self) -> Option<&'l ScriptTypes> {
        self.script
    }

    /// The syntax trees of the scope's rendered files, with each one's
    /// index.
    #[cfg(test)]
    pub(super) fn rendered_files(&self) -> Vec<(Node, usize)> {
        let mut files: Vec<(Node, usize)> = self
            .files
            .iter()
            .map(|(file, index)| (*file, *index))
            .collect();
        files.sort_by_key(|(_, index)| *index);
        files
    }

    /// The steps since the last such call, to charge.
    pub(super) fn take_steps(&mut self) -> usize {
        std::mem::take(&mut self.steps)
    }

    /// How many times a declaration's entry was looked up by its path
    /// ([`Lowerer::entry`]): once per declaration of the global scope
    /// that a use reaches.
    pub(super) fn entry_lookups(&self) -> usize {
        self.entry_lookups
    }

    /// How many declarations the walks of the lists of more than one
    /// read ([`Lowerer::rendered_by`]): each list's once.
    pub(super) fn listed_declarations(&self) -> usize {
        self.listed_declarations
    }

    /// Whether the rendered file of index `index` (`library_file`) declares
    /// a package's names, not the prelude's globals.
    pub(super) fn is_package_file(&self, index: usize) -> bool {
        self.scope.is_package_file(index)
    }

    /// Whether `declaration` is a package's type the scope declares in its
    /// internal file, by a reserved name (an enum in a namespace of one): one
    /// no key of the package's exports names as an identifier.
    pub(super) fn is_hidden_package_type(&self, ast: &crate::ast::Ast, declaration: Node) -> bool {
        path_of(ast, declaration).is_some_and(|(path, _)| {
            path.iter()
                .filter_map(|name| self.scope.hidden(name))
                .any(|hidden| hidden.package != mangle::PRELUDE_PACKAGE)
        })
    }

    /// The index, among the global scope's rendered files, of the file of
    /// `declaration`; `None` for a declaration of the script.
    pub(super) fn file_of(&self, ast: &crate::ast::Ast, declaration: Node) -> Option<usize> {
        self.files
            .get(&get_source_file_of_node(ast, declaration))
            .copied()
    }

    /// The package under test whose module `file`, a source file of the
    /// program, is: of a package test, one of its owner's modules the
    /// global scope rendered (`GlobalScope::test_module_owner`).
    pub(super) fn test_module_owner(&self, file: Node) -> Option<&'l str> {
        let index = *self.files.get(&file)?;
        let rendered = self.scope.files().get(index)?;
        self.scope.test_module_owner(&rendered.name)
    }

    /// The function that evaluates the module whose rendered file is
    /// `file`, one of the package under test's that its load does not
    /// evaluate (`evaluations`); `None` for any other file.
    pub(super) fn test_module_evaluation(&self, file: Node) -> Option<&'l MangledName> {
        let index = *self.files.get(&file)?;
        let rendered = self.scope.files().get(index)?;
        self.scope.test_module_evaluation(&rendered.name)
    }

    /// Whether `name` is a package of the compile.
    pub(super) fn is_package(&self, name: &str) -> bool {
        self.scope.submilli_scope().packages.contains(name)
    }

    /// Whether the import `declaration` is a forgiven import of prelude
    /// namespaces (row `prelude-import-noop`, O-110), which loads nothing.
    pub(super) fn is_prelude_import_noop(&self, ast: &crate::ast::Ast, declaration: Node) -> bool {
        crate::checker::is_prelude_import_noop(ast, declaration, self.scope.submilli_scope())
    }

    /// The type of the global scope whose mangled name is `mangled`, with
    /// its package: for a reference that a type of the tree holds (the
    /// contract names a type by its mangled name). The index is built
    /// once, from every entry of the scope; the entries of one mangled
    /// name are one declaration (`global_scope::check_well_formed`,
    /// I-081), and the first in the scope's order is kept.
    pub(super) fn type_by_mangled(
        &mut self,
        mangled: &MangledName,
    ) -> Option<(&'l TypeSymbol, &'l str)> {
        self.steps = self.steps.saturating_add(LOOKUP_STEPS);
        if let Some(script) = self.script
            && let Some(script_type) = script.of_mangled(mangled)
        {
            return Some((script_type.entry(), script.package()));
        }
        let scope = self.scope;
        let by_mangled = self.types_by_mangled.get_or_insert_with(|| {
            let mut index: FxHashMap<&'l str, (&'l TypeSymbol, &'l str)> = FxHashMap::default();
            for entry in scope.entries().values() {
                if let Symbol::Type(symbol) = entry.symbol {
                    index
                        .entry(symbol.mangled_name.as_str())
                        .or_insert((symbol, entry.package));
                }
            }
            index
        });
        by_mangled.get(mangled.as_str()).copied()
    }

    /// Every type of the global scope, with its package, in the scope's
    /// order.
    pub(super) fn types(&self) -> impl Iterator<Item = (&'l TypeSymbol, &'l str)> + 'l {
        let scope = self.scope;
        scope
            .entries()
            .values()
            .filter_map(|entry| match entry.symbol {
                Symbol::Type(symbol) => Some((symbol, entry.package)),
                Symbol::Value(_) | Symbol::Namespace(_) => None,
            })
    }

    /// The value of the global scope whose mangled name is `mangled` (a
    /// parameter's `DefaultValue::GlobalConst` names one, INT-037). The
    /// index is built once, from every entry of the scope; the entries of
    /// one mangled name are one declaration
    /// (`global_scope::check_well_formed`), and the first in the scope's
    /// order is kept.
    pub(super) fn value_by_mangled(&mut self, mangled: &MangledName) -> Option<&'l ValueSymbol> {
        let scope = self.scope;
        let by_mangled = self.values_by_mangled.get_or_insert_with(|| {
            let mut index: FxHashMap<&'l str, &'l ValueSymbol> = FxHashMap::default();
            for entry in scope.entries().values() {
                if let Symbol::Value(symbol) = entry.symbol {
                    index.entry(symbol.mangled_name.as_str()).or_insert(symbol);
                }
            }
            index
        });
        by_mangled.get(mangled.as_str()).copied()
    }

    /// How a value that a declaration types as `declared` is kept. The
    /// back end keeps it otherwise than the type TypeScript reads the
    /// declaration as where the declaration holds a refinement (`unknown`
    /// known to be a `number`, kept as the number) or a reference to an
    /// alias (kept as a reference of no shape, where TypeScript reads the
    /// alias's type), and names no type parameter: a read of such a value
    /// has the declaration's own form, so that the tree and the module
    /// agree on what the value is kept as.
    ///
    /// The type a refinement refines to is rendered for no checker, so
    /// nothing has looked at it (what a refinement refines is rendered,
    /// and refused where the read's type is lowered, before this is
    /// asked): the form is the declaration's only where
    /// every type it names is one the scope declares, of that kind and
    /// with as many type arguments (and an enum's member one of the
    /// enum's), as the renderer requires of a type it renders, and where
    /// it holds no type that is none of a value. Read once per
    /// declaration.
    pub(super) fn kept(&mut self, declared: &'l Type) -> Kept<'l> {
        let key = DeclaredType(declared);
        if let Some(kept) = self.kept.get(&key) {
            return kept.clone();
        }
        let kept = if is_refined_declaration(declared) {
            self.kept_form_of(declared)
        } else {
            Kept::AsChecked
        };
        self.kept.insert(key, kept.clone());
        kept
    }

    /// [`Self::kept`] of a declaration that holds a refinement or a
    /// reference to an alias. Iterative: a declaration's type is as deep
    /// as the type limits allow.
    fn kept_form_of(&mut self, declared: &'l Type) -> Kept<'l> {
        let mut pending = vec![declared];
        while let Some(ty) = pending.pop() {
            let named = match ty {
                Type::Error => return Kept::Error,
                // (A type parameter is ruled out before: a declaration
                // that names one is no refined declaration.)
                Type::KeyOf(_)
                | Type::IndexedAccess { .. }
                | Type::TypeVar(_)
                | Type::GenericParam { .. } => return Kept::Unwritten,
                Type::InterfaceRef { mangled, args, .. } => {
                    Some((mangled, Named::Interface(args.len())))
                }
                Type::ClassRef { mangled, args, .. } => Some((mangled, Named::Class(args.len()))),
                Type::AliasRef { mangled, args, .. } | Type::Alias { mangled, args, .. } => {
                    Some((mangled, Named::Alias(args.len())))
                }
                Type::NumberEnum {
                    mangled, member, ..
                } => Some((
                    mangled,
                    Named::NumberEnum(member.as_ref().map(|member| member.name.as_str())),
                )),
                Type::StringEnum {
                    mangled, member, ..
                } => Some((
                    mangled,
                    Named::StringEnum(member.as_ref().map(|member| member.name.as_str())),
                )),
                _ => None,
            };
            if let Some((mangled, named)) = named
                && let Some(unkept) = self.unkept(mangled, named)
            {
                return unkept;
            }
            submilli_front_end::type_size::for_each_child(ty, |child| pending.push(child));
        }
        Kept::AsDeclared(declared)
    }

    /// Why a form that names the type `mangled` as `named` is not the
    /// scope's, if it is not.
    fn unkept(&mut self, mangled: &'l MangledName, named: Named<'l>) -> Option<Kept<'l>> {
        let unsupplied = || {
            Some(
                quoted_names(mangled.as_str())
                    .map_or(Kept::Unwritten, |names| Kept::Unsupplied(Rc::new(names))),
            )
        };
        let Some((entry, _)) = self.type_by_mangled(mangled) else {
            return unsupplied();
        };
        let is_declared_so = match (named, &entry.kind) {
            (Named::Interface(arguments), TypeKind::Interface { generics, .. })
            | (Named::Class(arguments), TypeKind::Class { generics, .. })
            | (Named::Alias(arguments), TypeKind::Alias { generics, .. }) => {
                generics.len() == arguments
            }
            (Named::NumberEnum(member), TypeKind::NumberEnum { .. })
            | (Named::StringEnum(member), TypeKind::StringEnum { .. }) => {
                member.is_none_or(|member| self.enum_members(entry).contains(member))
            }
            // A declaration of another kind, which no declaration reaching
            // here names: a caller's that does is rejected before the scope
            // is built (`global_scope::check_well_formed`, I-120).
            _ => return Some(Kept::Unwritten),
        };
        if is_declared_so { None } else { unsupplied() }
    }

    /// Which of the aliases that `start`'s body leads to, itself among
    /// them, are on a cycle of alias declarations (Tarjan's strongly
    /// connected components, on a stack of its own: the aliases of a
    /// scope are as many as their author wrote, and may name one another
    /// in a chain as long). Each alias's body is read once, whichever
    /// alias is asked about first.
    fn read_alias_cycles(&mut self, start: &'l TypeSymbol) {
        struct Visit<'l> {
            alias: &'l TypeSymbol,
            named: std::vec::IntoIter<&'l TypeSymbol>,
            /// When the alias was met, and the earliest-met alias still
            /// being visited that it leads back to.
            met: usize,
            earliest: usize,
            names_itself: bool,
        }
        // The aliases met and not yet known: those being visited, and
        // those whose cycle is not closed yet.
        let mut met: FxHashMap<TypeEntry<'l>, usize> = FxHashMap::default();
        let mut open: Vec<&'l TypeSymbol> = Vec::new();
        let mut visits: Vec<Visit<'l>> = Vec::new();
        let mut pending = Some(start);
        loop {
            if let Some(alias) = pending.take() {
                let order = met.len();
                met.insert(TypeEntry(alias), order);
                open.push(alias);
                visits.push(Visit {
                    alias,
                    named: self.aliases_named_by(alias).into_iter(),
                    met: order,
                    earliest: order,
                    names_itself: false,
                });
            }
            let Some(visit) = visits.last_mut() else {
                return;
            };
            if let Some(named) = visit.named.next() {
                let key = TypeEntry(named);
                if self.recursive_aliases.contains_key(&key) {
                    // Known: its cycle, if it has one, is closed.
                } else if let Some(order) = met.get(&key) {
                    visit.earliest = visit.earliest.min(*order);
                    visit.names_itself |= std::ptr::eq(named, visit.alias);
                } else {
                    pending = Some(named);
                }
                continue;
            }
            let Some(done) = visits.pop() else {
                return;
            };
            if let Some(around) = visits.last_mut() {
                around.earliest = around.earliest.min(done.earliest);
            }
            if done.earliest != done.met {
                continue;
            }
            // The aliases met since this one, which lead back to it, are
            // its cycle.
            let mut cycle = Vec::new();
            while let Some(alias) = open.pop() {
                cycle.push(alias);
                if std::ptr::eq(alias, done.alias) {
                    break;
                }
            }
            let recursive = cycle.len() > 1 || done.names_itself;
            for alias in cycle {
                self.recursive_aliases.insert(TypeEntry(alias), recursive);
            }
        }
    }

    /// The aliases of the scope that the body of the alias `entry` names
    /// (none for a type that is no alias). Iterative: a declaration's
    /// type is as deep as the type limits allow.
    fn aliases_named_by(&mut self, entry: &'l TypeSymbol) -> Vec<&'l TypeSymbol> {
        let TypeKind::Alias { ty, .. } = &entry.kind else {
            return Vec::new();
        };
        let mut named = Vec::new();
        let mut pending = vec![ty];
        while let Some(ty) = pending.pop() {
            if let Type::AliasRef { mangled, .. } | Type::Alias { mangled, .. } = ty
                && let Some((alias, _)) = self.type_by_mangled(mangled)
                && matches!(alias.kind, TypeKind::Alias { .. })
            {
                named.push(alias);
            }
            submilli_front_end::type_size::for_each_child(ty, |child| pending.push(child));
        }
        named
    }

    /// The names of the members of the enum `entry`, read once.
    fn enum_members(&mut self, entry: &'l TypeSymbol) -> &FxHashSet<&'l str> {
        self.enum_members
            .entry(TypeEntry(entry))
            .or_insert_with(|| match &entry.kind {
                TypeKind::NumberEnum { variants, .. } => {
                    variants.iter().map(|(name, _)| name.as_str()).collect()
                }
                TypeKind::StringEnum { variants, .. } => {
                    variants.iter().map(|(name, _)| name.as_str()).collect()
                }
                TypeKind::Interface { .. } | TypeKind::Alias { .. } | TypeKind::Class { .. } => {
                    FxHashSet::default()
                }
            })
    }

    /// For each type parameter of the alias `entry` of the global scope,
    /// whether its body names it; read once per alias.
    fn global_parameters_named(&mut self, entry: &'l TypeSymbol) -> Vec<bool> {
        self.parameters_named
            .entry(TypeEntry(entry))
            .or_insert_with(|| {
                let TypeKind::Alias { generics, ty, .. } = &entry.kind else {
                    return Vec::new();
                };
                let mut named: FxHashSet<&str> = FxHashSet::default();
                let mut pending = vec![ty];
                while let Some(ty) = pending.pop() {
                    if let Type::TypeVar(name) = ty {
                        named.insert(name.as_str());
                    }
                    submilli_front_end::type_size::for_each_child(ty, |child| pending.push(child));
                }
                generics
                    .iter()
                    .map(|name| named.contains(name.as_str()))
                    .collect()
            })
            .clone()
    }

    /// The value of the member `name` of the enum `entry`; `None` for a
    /// name it has no member of, and for a type that is no enum. Its
    /// members are read once per enum.
    pub(super) fn enum_value(&mut self, entry: &'l TypeSymbol, name: &str) -> Option<EnumValue> {
        self.enum_values
            .entry(TypeEntry(entry))
            .or_insert_with(|| match &entry.kind {
                TypeKind::NumberEnum { variants, .. } => variants
                    .iter()
                    .map(|(name, value)| (name.as_str(), EnumValue::Number(LiteralF64(*value))))
                    .collect(),
                TypeKind::StringEnum { variants, .. } => variants
                    .iter()
                    .map(|(name, value)| (name.as_str(), EnumValue::String(value.clone())))
                    .collect(),
                TypeKind::Interface { .. } | TypeKind::Alias { .. } | TypeKind::Class { .. } => {
                    FxHashMap::default()
                }
            })
            .get(name)
            .cloned()
    }

    /// The mangled name of the type that the internal file's name
    /// `placeholder` stands for: a type no supplied package declares
    /// (I-048).
    pub(super) fn unsupplied(&self, placeholder: &str) -> Option<&'l str> {
        self.scope.unsupplied(placeholder)
    }

    /// The mangled name of the circular alias that the internal file's
    /// name `placeholder` stands for.
    pub(super) fn circular(&self, placeholder: &str) -> Option<&'l str> {
        self.scope.circular(placeholder)
    }

    /// The prelude's value `name`, when the prelude declares one.
    pub(super) fn prelude_value(&self, name: &str) -> Option<&'l ValueSymbol> {
        let path = [name.to_string()];
        match self
            .scope
            .entries()
            .at(GLOBALS_INDEX, &path, Meaning::Value)?
            .symbol
        {
            Symbol::Value(symbol) => Some(symbol),
            Symbol::Type(_) | Symbol::Namespace(_) => None,
        }
    }

    /// The prelude's type `name`, when the prelude declares one.
    pub(super) fn prelude_type(&self, name: &str) -> Option<&'l TypeSymbol> {
        let path = [name.to_string()];
        match self
            .scope
            .entries()
            .at(GLOBALS_INDEX, &path, Meaning::Type)?
            .symbol
        {
            Symbol::Type(symbol) => Some(symbol),
            Symbol::Value(_) | Symbol::Namespace(_) => None,
        }
    }
}

/// A symbol's list of more than one declaration as the key of what is
/// kept about it: the list itself, not its content. The checker gives a
/// symbol it makes from another (a member of an instantiated type, a
/// property of a mapped type) the other's list, shared, so every such
/// symbol has the one key. Two keys are one when they are the same list,
/// which the key holds, so nothing else takes its place for as long as
/// the key lives; the checker copies a shared list before it writes to it.
struct DeclarationList(Declarations);

impl PartialEq for DeclarationList {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq::<[Node]>(&*self.0, &*other.0)
    }
}

impl Eq for DeclarationList {}

impl Hash for DeclarationList {
    fn hash<H: Hasher>(&self, state: &mut H) {
        std::ptr::hash::<[Node], H>(&*self.0, state);
    }
}

/// The declarations of a symbol.
enum Declared {
    None,
    One(Node),
    Many(DeclarationList),
}

/// What declares a type a checker symbol names.
#[derive(Clone, Copy)]
pub(super) enum TypeDeclaration<'l> {
    /// A declaration of the global scope: its entry and its package.
    Declared(&'l TypeSymbol, &'l str),
    /// The read-only view of a prelude collection, by the collection's
    /// name (`ReadonlyMap` of `Map`), which the internal file declares as
    /// an interface of its own.
    View(&'static str),
    /// A declaration of the script.
    Script,
    /// A declaration of the rendered files that no entry stands behind (a
    /// placeholder of a type no supplied package declares, a type the
    /// checker alone needs), or no declaration.
    Unrendered,
}

/// An entry of a type of the global scope's declarations as the key of
/// what is kept about it: the entry itself, not its content.
#[derive(Clone, Copy)]
pub(super) struct TypeEntry<'l>(pub(super) &'l TypeSymbol);

impl PartialEq for TypeEntry<'_> {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.0, other.0)
    }
}

impl Eq for TypeEntry<'_> {}

impl Hash for TypeEntry<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        std::ptr::hash(self.0, state);
    }
}

/// A type of the global scope's declarations as the key of what is kept
/// about it: the type in its place, not its content.
#[derive(Clone, Copy)]
struct DeclaredType<'l>(&'l Type);

impl PartialEq for DeclaredType<'_> {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.0, other.0)
    }
}

impl Eq for DeclaredType<'_> {}

impl Hash for DeclaredType<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        std::ptr::hash(self.0, state);
    }
}

/// How a value of a declared type is kept ([`Library::kept`]).
#[derive(Clone)]
pub(super) enum Kept<'l> {
    /// As the type TypeScript reads the declaration as.
    AsChecked,
    /// As the declaration writes it, with each refinement as the type it
    /// refines to.
    AsDeclared(&'l Type),
    /// The declaration's form names a type that no supplied package
    /// declares so (I-048): the type's own name and its package's, as a
    /// refusal quotes them.
    Unsupplied(Rc<(String, String)>),
    /// The form holds the error type.
    Error,
    /// The form holds a type operator, or names a declaration of another
    /// kind than the scope's: a type the lowering writes for no value.
    Unwritten,
}

/// How a declaration's type names a type of the scope.
#[derive(Clone, Copy)]
enum Named<'l> {
    /// An interface, a class or an alias, with so many type arguments.
    Interface(usize),
    Class(usize),
    Alias(usize),
    /// An enum, or its member of this name.
    NumberEnum(Option<&'l str>),
    StringEnum(Option<&'l str>),
}

/// The methods of an instance of `kind`: an interface's, or a class's
/// (the prelude's collections, `RegExp`, the `Temporal` types, `TextEncoder`
/// and `TextDecoder` are classes since SUB-489 and SUB-2580..2582).
pub(super) fn instance_methods(
    kind: &TypeKind,
) -> Option<&std::collections::BTreeMap<String, submilli_front_end::MethodSig>> {
    match kind {
        TypeKind::Interface { methods, .. } | TypeKind::Class { methods, .. } => Some(methods),
        TypeKind::Alias { .. } | TypeKind::NumberEnum { .. } | TypeKind::StringEnum { .. } => None,
    }
}

/// The names a refusal quotes of the type `mangled`: its own (the names
/// of its namespaces before it) and its package's, each as the source
/// writes it (`mangle` escapes a segment) and shortened: a declaration's
/// names are as long as the declaration wrote.
pub(super) fn quoted_names(mangled: &str) -> Option<(String, String)> {
    let (package, own) = mangled.split_once(mangle::SEP)?;
    let shown = crate::quoting::shortened_name;
    Some((shown(own), shown(package)))
}

/// Whether `ty` holds a refinement (`Type::Refined`) or a reference to an
/// alias (`Type::AliasRef`) and names no type parameter. Iterative: a
/// declaration's type is as deep as the type limits allow.
fn is_refined_declaration(ty: &Type) -> bool {
    let mut refined = false;
    let mut pending = vec![ty];
    while let Some(ty) = pending.pop() {
        match ty {
            Type::Refined { .. } | Type::AliasRef { .. } => refined = true,
            Type::TypeVar(_) | Type::GenericParam { .. } => return false,
            _ => {}
        }
        submilli_front_end::type_size::for_each_child(ty, |child| pending.push(child));
    }
    refined
}

/// The prelude's array interface, which the internal file declares
/// members of too.
const ARRAY: &str = "Array";

/// The name of the prelude's interface of every function.
const FUNCTION: &str = "Function";

/// A parameter list of the global scope's declarations as the key of
/// what is kept about it: the list itself, not its content. Two keys are
/// one when they are the same list of the same declaration, which the
/// borrow keeps in its place for as long as the key lives.
#[derive(Clone, Copy)]
struct ParameterList<'l>(&'l [Param]);

impl PartialEq for ParameterList<'_> {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.0, other.0)
    }
}

impl Eq for ParameterList<'_> {}

impl Hash for ParameterList<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        std::ptr::hash(self.0, state);
    }
}

/// What a call reads of its callee's parameters before it reads its own
/// arguments (`calls`, upstream's `bind_param_call_args`), each a walk of
/// the parameters and of their types.
#[derive(Clone)]
pub(super) struct ParameterFacts {
    /// How many parameters come before the rest parameter: all of them
    /// where there is none.
    pub(super) fixed: usize,
    pub(super) rest: RestParameter,
    /// The fewest arguments a call passes (upstream's
    /// `required_parameter_count`): a trailing parameter that is
    /// omittable, or whose type accepts `void`, may be left out.
    pub(super) required: usize,
    /// For each parameter, whether an argument left out of a parameter of
    /// no default is `undefined` (upstream's `synthesize_default_arg`):
    /// the parameter is optional, or its type accepts `void`.
    pub(super) undefined_when_omitted: Vec<bool>,
    /// For each parameter, whether a value of its declared type sits in
    /// the back end's erased slot at a method's boundary
    /// ([`needs_box`]).
    pub(super) boxed: Vec<bool>,
    /// Whether any parameter is boxed.
    pub(super) boxes: bool,
    /// For each parameter, whether its declared type is a type parameter
    /// or a form over one, which sits in the erased slot
    /// (`Type::lowers_to_erased_slot`): what a method of a generic
    /// interface boxes (upstream's `infer_generic_method_call`).
    pub(super) erased: Vec<bool>,
    /// Whether any parameter is erased.
    pub(super) erases: bool,
}

/// The rest parameter of a parameter list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum RestParameter {
    None,
    /// The last parameter, of an array type whose elements a call packs
    /// (an alias of one too, which upstream's `rest_element` does not
    /// peel: the alias names the array).
    Packed,
    /// The last parameter, of a tuple's type: the written arguments a
    /// call packs into a tuple (INT-044).
    Tuple,
    /// The last parameter, of a type parameter's type (`...xs: T` of a
    /// `T extends unknown[]`): a call packs what the type the call
    /// instantiates it with holds, an array or a tuple (INT-050).
    Generic,
    /// One a call cannot pack: a declaration that misplaces its rest
    /// parameter, or gives it a type that is neither an array, a tuple
    /// nor a type parameter, is read by the checker as an array
    /// parameter, which is no rest to pack.
    Unpacked,
}

impl ParameterFacts {
    /// What the validator checks a call of `params` by: one that passes
    /// `type_arguments` type arguments and, of a type guard or an
    /// assertion (`predicate`), carries its predicate.
    pub(super) fn arity(&self, params: &[Param], type_arguments: usize, predicate: bool) -> Arity {
        Arity {
            params: params.len(),
            packs_rest: matches!(
                self.rest,
                RestParameter::Packed | RestParameter::Tuple | RestParameter::Generic
            ),
            type_arguments,
            predicate,
            defaults_to_array: params.last().is_some_and(|param| {
                param.default == Some(submilli_front_end::DefaultValue::EmptyArray)
            }),
        }
    }

    /// The facts of `params`, each read once.
    pub(super) fn of(params: &[Param]) -> Self {
        let fixed = params.iter().take_while(|param| !param.rest).count();
        let rest = match params.get(fixed) {
            None => RestParameter::None,
            Some(rest) => {
                let last = fixed.saturating_add(1) == params.len();
                match rest.ty.peel() {
                    Type::Array(_) if last => RestParameter::Packed,
                    Type::Tuple(_) if last => RestParameter::Tuple,
                    _ if last && super::calls::is_generic_rest(&rest.ty) => RestParameter::Generic,
                    // A union's or an intersection's, packed by the member
                    // or the part a call's arguments are of (I-250).
                    _ if last && super::calls::is_member_rest(&rest.ty) => RestParameter::Packed,
                    _ => RestParameter::Unpacked,
                }
            }
        };
        let accepts_void: Vec<bool> = params.iter().map(|param| param.ty.carries_void()).collect();
        let required = params
            .iter()
            .zip(&accepts_void)
            .rposition(|(param, accepts_void)| {
                !param.rest && !param.is_omittable() && !accepts_void
            })
            .map_or(0, |index| index.saturating_add(1));
        let undefined_when_omitted = params
            .iter()
            .zip(&accepts_void)
            .map(|(param, accepts_void)| param.optional || *accepts_void)
            .collect();
        let boxed: Vec<bool> = params.iter().map(|param| needs_box(&param.ty)).collect();
        let erased: Vec<bool> = params
            .iter()
            .map(|param| param.ty.lowers_to_erased_slot())
            .collect();
        Self {
            fixed,
            rest,
            required,
            undefined_when_omitted,
            boxes: boxed.contains(&true),
            boxed,
            erases: erased.contains(&true),
            erased,
        }
    }
}

/// Whether a value of the declared type `ty` sits in the back end's erased
/// slot at the boundary of a method of an interface of no type parameter
/// (upstream's `needs_box`, `infer_method_call`): a type parameter,
/// `unknown`, or a union. (A type parameter there is the method's own: a
/// generic method is boxed by this rule too, `calls::method_call`.)
pub(super) fn needs_box(ty: &Type) -> bool {
    matches!(ty.peel(), Type::TypeVar(_) | Type::Unknown | Type::Union(_))
}

/// Whether the declared result `ret` of a method of a generic interface,
/// or of one with type parameters of its own, comes back in the erased
/// slot and is cast to the call's type (upstream's
/// `return_erases_to_object_slot`): a type parameter or a type computed
/// from one, `unknown`, or a union that is no primitive's own slot (a
/// union of numbers is a number's, one of booleans a boolean's:
/// `Type::is_boxed_union`; a cast of such a result reads a slot it is not
/// in, INT-036).
pub(super) fn result_is_erased(ret: &Type) -> bool {
    ret.lowers_to_erased_slot() || matches!(ret.peel(), Type::Unknown) || ret.is_boxed_union()
}

/// Whether the declared result `ret` of a generic function, the script's
/// or a package's, comes back in the erased slot and is cast to the
/// call's type ([`result_is_erased`]); and a refinement of such a type
/// (`T & {}`, which upstream's front end never writes in a signature):
/// the value is the original's.
pub(super) fn generic_result_is_erased(ret: &Type) -> bool {
    let mut ret = ret.without_aliases();
    while let Type::Refined { original, .. } = ret {
        ret = original.without_aliases();
    }
    result_is_erased(ret)
}

/// A member of an interface of the global scope.
#[derive(Clone, Copy)]
pub(super) struct InterfaceMember<'l> {
    /// The interface that declares it.
    pub(super) owner: &'l TypeSymbol,
    pub(super) kind: MemberKind<'l>,
}

#[derive(Clone, Copy)]
pub(super) enum MemberKind<'l> {
    /// A method by its name, or the call signature (upstream's
    /// `MemberKey`: no name stands for a signature).
    Method(MemberKey<'l>, &'l MethodSig),
    Property(&'l PropertySig),
}

impl<'l> Lowerer<'l, '_> {
    /// Whether `declaration` is the script's (no library file holds it).
    pub(super) fn is_script_declaration(&self, declaration: Node) -> bool {
        self.library_file(declaration).is_none()
    }

    /// The index, among the global scope's rendered files, of the file of
    /// `declaration`; `None` for a declaration of the script.
    pub(super) fn library_file(&self, declaration: Node) -> Option<usize> {
        self.library.file_of(self.ast, declaration)
    }

    /// The value `symbol` names, without the import that names it: itself
    /// where it is a value beside an alias of a type of the name.
    fn imported(&mut self, symbol: SymbolId) -> SymbolId {
        let flags = self.checker.sym(symbol).flags;
        if flags.intersects(SymbolFlags::ALIAS) && !flags.intersects(SymbolFlags::VALUE) {
            self.checker.resolve_alias(symbol)
        } else {
            symbol
        }
    }

    /// The declarations of `symbol`: none, the one, or their list.
    fn declared_by(&self, symbol: SymbolId) -> Declared {
        let declarations = &self.checker.sym(symbol).declarations;
        match &**declarations {
            [] => Declared::None,
            [declaration] => Declared::One(*declaration),
            _ => Declared::Many(DeclarationList(declarations.clone())),
        }
    }

    /// What `symbol` stands for: what the first of its declarations that
    /// renders something renders, by `of`, which reads one declaration.
    /// A symbol of one declaration costs that declaration's read, which
    /// is kept by declaration. A list of more is walked once per list,
    /// kept in `kept`, whatever number of symbols share it: the lists
    /// that symbols share are the program's own declarations, walked once
    /// each (a list the checker builds anew for each use, a property of a
    /// union type, is walked at each).
    fn rendered_by<T: Copy>(
        &mut self,
        symbol: SymbolId,
        kept: for<'a> fn(&'a mut Library<'l>) -> &'a mut FxHashMap<DeclarationList, Option<T>>,
        of: fn(&mut Self, Node) -> Option<T>,
    ) -> Option<T> {
        let list = match self.declared_by(symbol) {
            Declared::None => return None,
            Declared::One(declaration) => return of(self, declaration),
            Declared::Many(list) => list,
        };
        if let Some(rendered) = kept(&mut self.library).get(&list) {
            return *rendered;
        }
        let mut rendered = None;
        for declaration in list.0.iter() {
            self.library.listed_declarations = self.library.listed_declarations.saturating_add(1);
            rendered = of(self, *declaration);
            if rendered.is_some() {
                break;
            }
        }
        kept(&mut self.library).insert(list, rendered);
        rendered
    }

    /// The entry that `declaration` renders; `None` for a declaration of
    /// the script, and for a node that declares no named entry. Read once
    /// per declaration.
    fn entry(&mut self, declaration: Node) -> Option<Entry<'l>> {
        let file = self.library_file(declaration)?;
        if let Some(entry) = self.library.entries.get(&declaration) {
            return *entry;
        }
        let entry = match path_of(self.ast, declaration) {
            Some((path, meaning)) => {
                self.library.entry_lookups = self.library.entry_lookups.saturating_add(1);
                self.library
                    .scope
                    .entries()
                    .at(file, &path, meaning)
                    .copied()
            }
            None => None,
        };
        self.library.entries.insert(declaration, entry);
        entry
    }

    /// The value (a function, a `let` or a `const`) of a package or of one
    /// of its namespaces that `symbol` is, from its rendered declaration.
    pub(super) fn declared_value(&mut self, symbol: SymbolId) -> Option<&'l ValueSymbol> {
        let symbol = self.imported(symbol);
        self.rendered_by(symbol, |library| &mut library.values, Self::rendered_value)
    }

    /// The value that `declaration`, a variable or a function of a
    /// rendered file, renders.
    pub(super) fn rendered_value(&mut self, declaration: Node) -> Option<&'l ValueSymbol> {
        match self.entry(declaration)?.symbol {
            Symbol::Value(value) => Some(value),
            Symbol::Type(_) | Symbol::Namespace(_) => None,
        }
    }

    /// The type of the global scope that `declaration` renders, with the
    /// package that declares it. Its readers take an interface's members
    /// from it and nothing from a type of another kind.
    pub(super) fn declared_type(&mut self, declaration: Node) -> Option<(&'l TypeSymbol, &'l str)> {
        let entry = self.entry(declaration)?;
        match entry.symbol {
            Symbol::Type(symbol) => Some((symbol, entry.package)),
            Symbol::Value(_) | Symbol::Namespace(_) => None,
        }
    }

    /// The type of the global scope that the type symbol `symbol` names,
    /// with its package.
    fn rendered_type(&mut self, symbol: SymbolId) -> Option<(&'l TypeSymbol, &'l str)> {
        self.rendered_by(
            symbol,
            |library| &mut library.interfaces,
            Self::declared_type,
        )
    }

    /// What declares the type that `symbol` names (see
    /// [`TypeDeclaration`]).
    pub(super) fn type_declaration(&mut self, symbol: SymbolId) -> TypeDeclaration<'l> {
        // A type of the script: its entry, unless its declaration was
        // refused (its error is the root of every use).
        if let Some(script) = self.library.script
            && let Some(script_type) = script.of_symbol(symbol)
        {
            return if script_type.is_refused() {
                TypeDeclaration::Script
            } else {
                TypeDeclaration::Declared(script_type.entry(), script.package())
            };
        }
        if let Some((entry, package)) = self.rendered_type(symbol) {
            return TypeDeclaration::Declared(entry, package);
        }
        let ast = self.ast;
        let Some(declaration) = self.checker.sym(symbol).declarations.first().copied() else {
            return TypeDeclaration::Unrendered;
        };
        match self.library_file(declaration) {
            None => {
                // A class expression's instance, or a class's declared
                // below the top level (row `nested-classes`), which the
                // walk refuses: refused at its place at the end if a
                // construct is rooted at a refused declaration and no walk
                // reached it (I-465; the declaration's, INT-095's round 12).
                if matches!(
                    declaration.kind(ast),
                    SyntaxKind::ClassExpression | SyntaxKind::ClassDeclaration
                ) && self.class_expressions_seen.insert(declaration)
                {
                    self.class_expressions_met.push(declaration);
                }
                TypeDeclaration::Script
            }
            Some(INTERNAL_INDEX) if declaration.kind(ast) == SyntaxKind::InterfaceDeclaration => {
                let name = declaration.name(ast);
                let view = (name.kind(ast) == SyntaxKind::Identifier)
                    .then(|| crate::global_scope::viewed_collection(name.text(ast)))
                    .flatten();
                view.map_or(TypeDeclaration::Unrendered, TypeDeclaration::View)
            }
            Some(_) => TypeDeclaration::Unrendered,
        }
    }

    /// Whether the alias `entry` is recursive: its body names it, or
    /// names an alias whose body leads back to it (`GX<A>` of a `GY<A[]>`
    /// that is of a `GX<B[]>`). Upstream writes a reference to an alias
    /// (`AliasRef`) where a body names an alias being written out around
    /// it, so the declarations say which aliases are recursive. Read once
    /// per alias.
    pub(super) fn is_recursive_alias(&mut self, entry: &'l TypeSymbol) -> bool {
        if let Some(script_type) = self
            .library
            .script
            .and_then(|script| script.of_entry(entry))
        {
            return script_type.is_recursive_alias();
        }
        let key = TypeEntry(entry);
        if let Some(recursive) = self.library.recursive_aliases.get(&key) {
            return *recursive;
        }
        self.library.read_alias_cycles(entry);
        self.library
            .recursive_aliases
            .get(&key)
            .copied()
            .unwrap_or(false)
    }

    /// The method or property of an interface of the global scope that
    /// the member `symbol` is.
    pub(super) fn interface_member(&mut self, symbol: SymbolId) -> Option<InterfaceMember<'l>> {
        self.rendered_by(
            symbol,
            |library| &mut library.members,
            Self::declared_member,
        )
    }

    /// Whether the member `symbol` is declared by more than one interface
    /// of the global scope: the property the checker makes for a union of
    /// types that each have it (`length` of `string | string[]`), whose
    /// value is a member of whichever type the value is at run time. Its
    /// declarations of one interface (merged declarations) are one owner.
    pub(super) fn is_member_of_several_interfaces(&mut self, symbol: SymbolId) -> bool {
        let Declared::Many(list) = self.declared_by(symbol) else {
            return false;
        };
        let mut owner: Option<&'l TypeSymbol> = None;
        for declaration in list.0.iter() {
            let Some(member) = self.declared_member(*declaration) else {
                continue;
            };
            match owner {
                None => owner = Some(member.owner),
                Some(first) if first.mangled_name == member.owner.mangled_name => {}
                Some(_) => return true,
            }
        }
        false
    }

    /// The member that `declaration`, a method, property or call signature
    /// of a rendered interface, renders; read once per declaration.
    pub(super) fn declared_member(&mut self, declaration: Node) -> Option<InterfaceMember<'l>> {
        if self.library_file(declaration).is_none() {
            return self.script_member(declaration);
        }
        if let Some(member) = self.library.declared_members.get(&declaration) {
            return *member;
        }
        let member = self.rendered_member(declaration);
        self.library.declared_members.insert(declaration, member);
        member
    }

    fn rendered_member(&mut self, declaration: Node) -> Option<InterfaceMember<'l>> {
        let ast = self.ast;
        // The interface that holds the member: its entry is found by its
        // name, once per declaration ([`entry`](Self::entry)), not once
        // per member. A member of a read-only view of a prelude
        // collection (`readonly T[]`, `ReadonlyMap<K, V>`, which the
        // internal file declares as interfaces of their own) is the
        // collection's member, as the back end dispatches it (upstream's
        // `interface_routing` reads through `readonly`).
        let holder = declaration.parent(ast);
        let owner = match self.declared_type(holder) {
            Some((owner, _)) if matches!(owner.kind, TypeKind::Interface { .. }) => owner,
            Some(_) | None => self.viewed_collection(holder)?,
        };
        let TypeKind::Interface {
            methods,
            properties,
            call,
            construct,
            ..
        } = &owner.kind
        else {
            return None;
        };
        let kind = match declaration.kind(ast) {
            SyntaxKind::CallSignature => MemberKind::Method(MemberKey::Call, call.as_ref()?),
            SyntaxKind::ConstructSignature => {
                MemberKind::Method(MemberKey::Construct, construct.as_ref()?)
            }
            SyntaxKind::MethodSignature => {
                let (name, sig) = methods.get_key_value(&member_name(ast, declaration)?)?;
                MemberKind::Method(MemberKey::Named(name), sig)
            }
            SyntaxKind::PropertySignature => {
                MemberKind::Property(properties.get(&member_name(ast, declaration)?)?)
            }
            _ => return None,
        };
        Some(InterfaceMember { owner, kind })
    }

    /// The member of a class, of the script or of the global scope, that
    /// the member `symbol` is (`classes`, INT-024): its first declaration
    /// is a field, a parameter property, an accessor or a method of a
    /// class whose entry holds it.
    pub(super) fn class_member(
        &mut self,
        symbol: SymbolId,
    ) -> Option<super::classes::ClassMember<'l>> {
        let ast = self.ast;
        // (An accessor behind the instance's own property: that property.)
        let symbol =
            crate::class_rules::own_data_property(self.checker, ast, symbol).unwrap_or(symbol);
        let name = self.member_symbol_name(symbol);
        let Some((declaration, holder)) = self.class_member_declaration(symbol) else {
            let (declaration, owner) = self.rendered_class_interface_member(symbol)?;
            return super::classes::ClassMember::of(owner, &name, declaration.kind(ast), false);
        };
        let is_static = declaration
            .modifier_flags(ast)
            .intersects(crate::prelude::ModifierFlags::STATIC);
        let owner = if self.library_file(holder).is_none() {
            let script_type = self.library.script?.of_declaration(holder)?;
            let owner = script_type.built()?;
            // A static accessor's property (an auto-accessor's too), which
            // the class's entry has no place for (`classes`).
            if is_static
                && (matches!(
                    declaration.kind(ast),
                    SyntaxKind::GetAccessor | SyntaxKind::SetAccessor
                ) || super::auto_accessors::is_auto_accessor(ast, declaration))
            {
                let (name, accessor) = script_type.static_accessor(&name)?;
                return Some(super::classes::ClassMember::new(
                    owner,
                    super::classes::ClassMemberKind::StaticAccessor(name, accessor),
                ));
            }
            owner
        } else {
            let (owner, _) = self.declared_type(holder)?;
            // A static accessor's property of a package's class: each half
            // its function (CD-038).
            if is_static
                && matches!(
                    declaration.kind(ast),
                    SyntaxKind::GetAccessor | SyntaxKind::SetAccessor
                )
            {
                let (name, accessor) = self
                    .library
                    .script?
                    .declared_static_accessor(&owner.mangled_name, &name)?;
                return Some(super::classes::ClassMember::new(
                    owner,
                    super::classes::ClassMemberKind::StaticAccessor(name, accessor),
                ));
            }
            owner
        };
        super::classes::ClassMember::of(owner, &name, declaration.kind(ast), is_static)
    }

    /// Whether the member `symbol` is a member of a class of the script
    /// that was refused (after its entry was built too, for a declaration
    /// it names, `declarations`): its uses are rooted at that refusal.
    ///
    /// A member an interface merged with such a class declares is one too
    /// (I-459): the class's instance has it, and the class's refusal is its
    /// root.
    pub(super) fn is_member_of_refused_class(&self, symbol: SymbolId) -> bool {
        let Some(script) = self.library.script else {
            return false;
        };
        if let Some((_, holder)) = self.class_member_declaration(symbol) {
            return script
                .of_declaration(holder)
                .is_some_and(|script_type| script_type.is_refused());
        }
        let ast = self.ast;
        let Some(declaration) = self.checker.sym(symbol).declarations.first().copied() else {
            return false;
        };
        let holder = declaration.parent(ast);
        if !matches!(
            declaration.kind(ast),
            SyntaxKind::PropertySignature
                | SyntaxKind::MethodSignature
                | SyntaxKind::GetAccessor
                | SyntaxKind::SetAccessor
        ) || holder.kind(ast) != SyntaxKind::InterfaceDeclaration
        {
            return false;
        }
        // (The member's parent is the merged symbol of both, whose
        // declarations hold the class's in either order.)
        let merged = self.checker.sym(symbol).parent;
        if merged.is_nil() {
            return false;
        }
        self.checker
            .sym(merged)
            .declarations
            .iter()
            .filter(|declaration| declaration.kind(ast) == SyntaxKind::ClassDeclaration)
            .filter_map(|class| script.of_declaration(*class))
            .any(|script_type| script_type.is_refused())
    }

    /// The first declaration of the member `symbol` of a class of the
    /// global scope that the global file renders as TypeScript's library
    /// does, an interface beside the value of its name (`interface RegExp`
    /// beside `declare var RegExp: RegExpConstructor`, `render`'s
    /// `class_interface`), and that class: a property or a method of an
    /// interface whose entry is a class, or of the internal file's
    /// read-only view of a collection that is a class (`ReadonlyMap`
    /// beside the class `Map`, SUB-489), whose member is the class's.
    fn rendered_class_interface_member(
        &mut self,
        symbol: SymbolId,
    ) -> Option<(Node, &'l TypeSymbol)> {
        let ast = self.ast;
        let declaration = self.checker.sym(symbol).declarations.first().copied()?;
        if !matches!(
            declaration.kind(ast),
            SyntaxKind::PropertySignature
                | SyntaxKind::MethodSignature
                | SyntaxKind::GetAccessor
                | SyntaxKind::SetAccessor
        ) {
            return None;
        }
        let holder = declaration.parent(ast);
        if holder.kind(ast) != SyntaxKind::InterfaceDeclaration
            || self.library_file(holder).is_none()
        {
            return None;
        }
        let owner = match self.declared_type(holder) {
            Some((owner, _)) if matches!(owner.kind, TypeKind::Class { .. }) => owner,
            Some(_) | None => self.viewed_collection(holder)?,
        };
        matches!(owner.kind, TypeKind::Class { .. }).then_some((declaration, owner))
    }

    /// The first declaration of the member `symbol` of a class and the
    /// class declaration that holds it: a field, a parameter property, an
    /// accessor or a method.
    pub(super) fn class_member_declaration(&self, symbol: SymbolId) -> Option<(Node, Node)> {
        let ast = self.ast;
        // (Past a type parameter of the class of the member's name, which its
        // symbol declares first: `class C<data> { data: data; }`.)
        let declaration = self
            .checker
            .sym(symbol)
            .declarations
            .iter()
            .copied()
            .find(|declaration| declaration.kind(ast) != SyntaxKind::TypeParameter)?;
        let holder = match declaration.kind(ast) {
            SyntaxKind::Parameter => {
                let constructor = declaration.parent(ast);
                if constructor.kind(ast) != SyntaxKind::Constructor {
                    return None;
                }
                constructor.parent(ast)
            }
            SyntaxKind::PropertyDeclaration
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::GetAccessor
            | SyntaxKind::SetAccessor => declaration.parent(ast),
            _ => return None,
        };
        if holder.kind(ast) != SyntaxKind::ClassDeclaration {
            return None;
        }
        Some((declaration, holder))
    }

    /// For each type parameter of the alias `entry`, whether its body
    /// names it; `None` where that is not known.
    pub(super) fn parameters_named(&mut self, entry: &'l TypeSymbol) -> Option<Vec<bool>> {
        match self
            .library
            .script
            .and_then(|script| script.of_entry(entry))
        {
            Some(script_type) => script_type.parameters_named().map(<[bool]>::to_vec),
            None => Some(self.library.global_parameters_named(entry)),
        }
    }

    /// The member that `declaration`, a method, property or call
    /// signature of an interface the script declares, is in the
    /// interface's built entry.
    fn script_member(&mut self, declaration: Node) -> Option<InterfaceMember<'l>> {
        let ast = self.ast;
        let owner = self
            .library
            .script?
            .of_declaration(declaration.parent(ast))?
            .built()?;
        let TypeKind::Interface {
            methods,
            properties,
            call,
            construct,
            ..
        } = &owner.kind
        else {
            return None;
        };
        let kind = match declaration.kind(ast) {
            SyntaxKind::CallSignature => MemberKind::Method(MemberKey::Call, call.as_ref()?),
            SyntaxKind::ConstructSignature => {
                MemberKind::Method(MemberKey::Construct, construct.as_ref()?)
            }
            SyntaxKind::MethodSignature => {
                let (name, sig) =
                    methods.get_key_value(&self.declared_member_name(declaration)?)?;
                MemberKind::Method(MemberKey::Named(name), sig)
            }
            SyntaxKind::PropertySignature => {
                MemberKind::Property(properties.get(&self.declared_member_name(declaration)?)?)
            }
            _ => return None,
        };
        Some(InterfaceMember { owner, kind })
    }

    /// The prelude's collection whose read-only view the interface
    /// `holder` of the internal file is, or, for the internal file's own
    /// declaration of `Array`, the prelude's `Array`, which it merges
    /// with: the member it adds there (`flat`, as TypeScript's library
    /// declares it, `global_scope::internal`) is the prelude's method of
    /// that name, whatever value it is read from (an array, or an
    /// interface that extends one, INT-036).
    fn viewed_collection(&mut self, holder: Node) -> Option<&'l TypeSymbol> {
        let ast = self.ast;
        if self.library_file(holder)? != INTERNAL_INDEX
            || holder.kind(ast) != SyntaxKind::InterfaceDeclaration
        {
            return None;
        }
        // A member of the internal file's `Function` is the prelude's
        // (`length`, INT-053).
        if let Some(entry) = self.function_interface(holder) {
            return Some(entry);
        }
        let name = holder.name(ast);
        if name.kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        let collection = match crate::global_scope::viewed_collection(name.text(ast)) {
            Some(collection) => collection,
            None if literal_text(name.text(ast)) == ARRAY => ARRAY,
            None => return None,
        };
        self.library.prelude_type(collection)
    }

    /// The prelude's `Function` where `holder`, an interface of the
    /// internal file, is its `Function`, which stands in its place
    /// (`global_scope::internal`), and the prelude declares one (since
    /// SUB-2202); `None` otherwise.
    fn function_interface(&mut self, holder: Node) -> Option<&'l TypeSymbol> {
        let name = holder.name(self.ast);
        if name.kind(self.ast) != SyntaxKind::Identifier
            || literal_text(name.text(self.ast)) != FUNCTION
        {
            return None;
        }
        self.library
            .type_by_mangled(&submilli_front_end::mangle::prelude(FUNCTION))
            .map(|(entry, _)| entry)
            .filter(|entry| matches!(entry.kind, TypeKind::Interface { .. }))
    }

    /// What a call binds its arguments by, of the parameters `params` of a
    /// declaration of the global scope; read once per declaration.
    pub(super) fn parameter_facts(&mut self, params: &'l [Param]) -> Rc<ParameterFacts> {
        Rc::clone(
            self.library
                .parameters
                .entry(ParameterList(params))
                .or_insert_with(|| Rc::new(ParameterFacts::of(params))),
        )
    }

    /// The intrinsic that `symbol` is: `assert`, or a member of `JSON`,
    /// which the internal file declares (`global_scope::internal`).
    pub(super) fn intrinsic(&self, symbol: SymbolId) -> Option<Intrinsic> {
        let ast = self.ast;
        let declaration = *self.checker.sym(symbol).declarations.first()?;
        if self.library_file(declaration)? != INTERNAL_INDEX {
            return None;
        }
        let name = declaration.name(ast);
        // A defence: the internal file names each declaration by an
        // identifier.
        if name.is_nil() || name.kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        match declaration.kind(ast) {
            SyntaxKind::FunctionDeclaration => Intrinsic::from_name(name.text(ast)),
            SyntaxKind::PropertySignature => {
                // `declare const JSON: { … }`: the type literal's variable.
                // (A defence: the internal file declares no other `parse`
                // or `stringify`.)
                let literal = declaration.parent(ast);
                let variable = literal.parent(ast);
                let of_json = literal.kind(ast) == SyntaxKind::TypeLiteral
                    && variable.kind(ast) == SyntaxKind::VariableDeclaration
                    && variable.name(ast).kind(ast) == SyntaxKind::Identifier
                    && variable.name(ast).text(ast) == "JSON";
                match name.text(ast) {
                    "parse" if of_json => Some(Intrinsic::JsonParse),
                    "stringify" if of_json => Some(Intrinsic::JsonStringify),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// Whether `symbol` is a built-in namespace object, of row
    /// `builtin-namespace-write` (O-151): a namespace the rendered global
    /// file declares (`Math`, `Temporal.Now`) or the intrinsics' `JSON`; no
    /// package's namespace.
    pub(super) fn is_builtin_namespace(&mut self, symbol: SymbolId) -> bool {
        // A defence: a namespace object the caller asks about has its
        // declaration.
        let Some(declaration) = self.checker.sym(symbol).declarations.first().copied() else {
            return false;
        };
        self.is_namespace_object(symbol)
            && matches!(
                self.library_file(declaration),
                Some(GLOBALS_INDEX | INTERNAL_INDEX)
            )
    }

    /// Whether `symbol` (an import of one too) is a namespace's object
    /// (`Math`, `Temporal.Now`, `console`, a package's `import * as kit`:
    /// a namespace or a module the checker instantiates as a value) or the
    /// intrinsics' object (`JSON`, the internal file's `declare const
    /// JSON`), which the runtime's typed AST has no value of (CD-018,
    /// rejected for now, D-411).
    pub(super) fn is_namespace_object(&mut self, symbol: SymbolId) -> bool {
        let ast = self.ast;
        let symbol = self.imported(symbol);
        if self
            .checker
            .sym(symbol)
            .flags
            .intersects(SymbolFlags::VALUE_MODULE)
        {
            return true;
        }
        let Some(declaration) = self.checker.sym(symbol).declarations.first().copied() else {
            return false;
        };
        self.library_file(declaration) == Some(INTERNAL_INDEX)
            && declaration.kind(ast) == SyntaxKind::VariableDeclaration
            && declaration.name(ast).kind(ast) == SyntaxKind::Identifier
            && declaration.name(ast).text(ast) == "JSON"
    }
}

/// The name a rendered member declares: an identifier, or the string a
/// name no identifier spells is written as (`global_scope::names`).
fn member_name(ast: &crate::ast::Ast, declaration: Node) -> Option<String> {
    let name = declaration.name(ast);
    match name.kind(ast) {
        SyntaxKind::Identifier => Some(literal_text(name.text(ast))),
        SyntaxKind::StringLiteral => Some(literal_text(name.text(ast))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::quoted_names;
    use submilli_front_end::mangle;

    #[test]
    fn a_mangled_names_segments_are_quoted_as_the_source_writes_them() {
        let names = |mangled: &mangle::MangledName| quoted_names(mangled.as_str());
        let quoted = |own: &str, package: &str| Some((own.to_string(), package.to_string()));
        let kit = |name: &str| mangle::package_symbol("@acme/a#b", name);
        assert_eq!(names(&kit("Box")), quoted("Box", "@acme/a#b"));
        // A name of a namespace, and one that holds the separator.
        assert_eq!(
            names(&mangle::extend(&kit("ns"), "x#y%z")),
            quoted("ns.x#y%z", "@acme/a#b")
        );
        assert_eq!(quoted_names("bare"), None);
    }
}
