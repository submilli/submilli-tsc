//! A package's declaration and module surfaces (INT-007), as upstream's
//! package inference builds them (`infer_package_with_rules`,
//! `ModuleSymbols`, `export_value`, `export_type`).
//!
//! Each module's surface holds its top-level declarations, each value by
//! the function or global the tree binds it to and each type by the
//! script type the lowering built, under its declared name and marked
//! exported where an `export` of its own exports it; then each name the
//! module exports (`exports`' [`Exported`]) under its public name, marked
//! exported. A value the root module exports is the package's under
//! `<package>#<public>` of its first name, which is the wasm export its entry
//! gives, so that a value of several names is one binding to a consumer; any
//! other keeps its declaration's mangled name, and so does one the root
//! exports as a type alone (`type_only`, CD-103). A type is never rebranded,
//! and neither is another package's value, which has no entry: a consumer
//! imports either from the package its mangled name names (CD-041).
//!
//! The declaration holds the root module's exported values and types, the
//! types of every module by mangled name with a class's statics cleared
//! (`runtime_types`: they are its static API, not its layout), the
//! generic functions of the tree and the root's exports of one
//! (`runtime_generics`) and the shapes of its types. Every other module's
//! surface is the tree's `internal_modules` entry: its exported values and
//! types and the names it declares without exporting, and, of a build for
//! the package's tests, the function that evaluates a module the package's
//! load does not (`evaluations`). The declaration
//! passes the contract's type limits, as a declaration a consumer reads
//! must (`check_type_limits`).
//!
//! `runtime_types` also holds the types the lowering lifts out of a block
//! (`<Name>%<start>`), which upstream's holds only where its module
//! symbols do: TypeScript lets an exported signature name one (an
//! exported function returning a value of an interface of its body), and a
//! consumer finds a type by its mangled name there (D-716). A class
//! declared in a block is still `not-lowered`.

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

use rustc_hash::FxHashMap;
use submilli_front_end::compiler_error::{CompilerFailure, CompilerStage};
use submilli_front_end::doc_comment::DocComment;
use submilli_front_end::package_declaration::param_from_typed;
use submilli_front_end::type_size::TypeTooLarge;
use submilli_front_end::typed_ast::{InternalModuleExports, TypedInterfaceMember, TypedTypeDecl};
use submilli_front_end::{
    GlobalKind, MangledName, PackageDeclaration, TypeKind, TypeSymbol, ValueKind, ValueSymbol,
    mangle,
};

use super::exports::{Exported, Exports, Namespace};
use super::kept_memory::{bytes_of_type, bytes_of_value, failure_of_budget};
use super::script::{Binding, Lowerer, Step, present};
use crate::prelude::{ModifierFlags, Node, SymbolId, SyntaxKind};
use crate::sources::literal_text;

/// What a module of a package declares and exports, as upstream's
/// `ModuleSymbols`: each value and type by its name in the module, and
/// whether the module exports it.
pub(super) struct ModuleSurface {
    root: Node,
    values: BTreeMap<String, (bool, ValueSymbol)>,
    types: BTreeMap<String, (bool, TypeSymbol)>,
}

/// The types the value `value` is declared with: a function's overloads'
/// and its own signature's, a global's.
pub(super) fn value_types(value: &ValueSymbol) -> Vec<&submilli_front_end::Type> {
    match &value.kind {
        ValueKind::Function {
            overloads,
            generics,
            params,
            ret,
            type_predicate,
            doc: _,
        } => {
            let mut types: Vec<_> = generics.constraints.values().collect();
            types.extend(params.iter().map(|param| &param.ty));
            types.push(ret);
            types.extend(type_predicate.iter().map(|of| &of.asserted_type));
            for overload in overloads {
                types.extend(overload.generics.constraints.values());
                types.extend(overload.params.iter().map(|param| &param.ty));
                types.push(&overload.ret);
                types.extend(overload.predicate.iter().map(|of| &of.asserted_type));
            }
            types
        }
        ValueKind::Let { ty, doc: _ } | ValueKind::Const { ty, doc: _ } => vec![ty],
    }
}

impl ModuleSurface {
    /// The value it exports as `name`.
    pub(super) fn exported_value(&self, name: &str) -> Option<&ValueSymbol> {
        self.values
            .get(name)
            .filter(|(exported, _)| *exported)
            .map(|(_, value)| value)
    }

    /// The type it exports as `name`.
    pub(super) fn exported_type(&self, name: &str) -> Option<&TypeSymbol> {
        self.types
            .get(name)
            .filter(|(exported, _)| *exported)
            .map(|(_, symbol)| symbol)
    }

    /// Leaves out the value it exports as `name`.
    pub(super) fn leave_out_value(&mut self, name: &str) {
        if let Some((exported, _)) = self.values.get_mut(name) {
            *exported = false;
        }
    }

    fn exported_values(&self) -> BTreeMap<String, ValueSymbol> {
        self.values
            .iter()
            .filter(|(_, (exported, _))| *exported)
            .map(|(name, (_, symbol))| (name.clone(), symbol.clone()))
            .collect()
    }

    fn exported_types(&self) -> BTreeMap<String, TypeSymbol> {
        self.types
            .iter()
            .filter(|(_, (exported, _))| *exported)
            .map(|(name, (_, symbol))| (name.clone(), symbol.clone()))
            .collect()
    }

    /// The module's entry of the tree's `internal_modules` (upstream's
    /// `internal_exports`).
    fn internal_exports(&self) -> InternalModuleExports {
        InternalModuleExports {
            values: self.exported_values(),
            types: self.exported_types(),
            unexported: self
                .values
                .iter()
                .map(|(name, (exported, _))| (name, *exported))
                .chain(
                    self.types
                        .iter()
                        .map(|(name, (exported, _))| (name, *exported)),
                )
                .filter(|(_, exported)| !exported)
                .map(|(name, _)| name.clone())
                .collect(),
        }
    }
}

/// The statics of each class of the tree, by the class's mangled name:
/// the values of `<class>#static#<name>` ([`mangle::static_member`]).
pub(super) type Statics<'v> = FxHashMap<&'v str, Vec<&'v ValueSymbol>>;

/// The statics of `values`, each under its class ([`Statics`]), read once
/// for the whole package. A module may be named `static` (its class `C` is
/// `mod:<package>#static#C`), so a value is put under the name before each
/// of its static segments: the class's is one of them, and a
/// lookup reads only a class's (linear in the names' length).
pub(super) fn statics_by_class(values: &BTreeMap<MangledName, ValueSymbol>) -> Statics<'_> {
    let mut statics: Statics<'_> = FxHashMap::default();
    for (mangled, value) in values {
        let mangled = mangled.as_str();
        for (at, _) in mangled.match_indices(STATIC_SEGMENT) {
            if let Some(class) = mangled.get(..at) {
                statics.entry(class).or_default().push(value);
            }
        }
    }
    statics
}

/// The segment [`mangle::static_member`] puts between a class and its
/// static's name (held by `tests/lowering_packages.rs`'s
/// `a_class_s_statics_are_its_modules_unexported_names_and_cleared_in_runtime_types`).
const STATIC_SEGMENT: &str = "#static#";

/// The value symbol of each function and global of the tree, by its mangled
/// name, as upstream's `add_typed_function` and `add_typed_global` record
/// it (no overloads: a `ValueKind::Function` has one signature, row
/// `overloads`).
pub(super) fn tree_values(
    typed_ast: &submilli_front_end::TypedAst,
) -> BTreeMap<MangledName, ValueSymbol> {
    let functions = typed_ast.functions.iter().map(|function| {
        (
            function.mangled_name.clone(),
            ValueSymbol {
                name: function.name.name.clone(),
                mangled_name: function.mangled_name.clone(),
                declaration_span: function.name.span,
                kind: ValueKind::Function {
                    overloads: Vec::new(),
                    generics: function.generics.clone(),
                    params: function.params.iter().map(param_from_typed).collect(),
                    ret: function.return_type.clone(),
                    type_predicate: function.type_predicate.clone(),
                    doc: function.doc.clone(),
                },
                type_only: false,
            },
        )
    });
    let globals = typed_ast.globals.iter().map(|global| {
        let kind = match global.kind {
            GlobalKind::Let => ValueKind::Let {
                ty: global.ty.clone(),
                doc: global.doc.clone(),
            },
            GlobalKind::Const => ValueKind::Const {
                ty: global.ty.clone(),
                doc: global.doc.clone(),
            },
        };
        (
            global.mangled_name.clone(),
            ValueSymbol {
                name: global.name.name.clone(),
                mangled_name: global.mangled_name.clone(),
                declaration_span: global.name.span,
                kind,
                type_only: false,
            },
        )
    });
    functions.chain(globals).collect()
}

impl Lowerer<'_, '_> {
    /// The surface of the package's module `root`, which exports
    /// `exported` (see the module documentation), with `values` the tree's
    /// ([`tree_values`]) and `statics` their statics by class
    /// ([`statics_by_class`]).
    pub(super) fn surface_of(
        &mut self,
        root: Node,
        exported: &[Exported],
        values: &BTreeMap<MangledName, ValueSymbol>,
        statics: &Statics<'_>,
    ) -> ModuleSurface {
        let ast = self.ast;
        let mut surface = ModuleSurface {
            root,
            values: BTreeMap::new(),
            types: BTreeMap::new(),
        };
        let statements: Vec<Node> = root.statements(ast).iter().collect();
        for statement in statements {
            let flags = statement.modifier_flags(ast);
            let own_export = flags.intersects(ModifierFlags::EXPORT)
                && !flags.intersects(ModifierFlags::DEFAULT);
            // A class's statics are names the module declares, unexported
            // (`C.s`, upstream's: each its function's or global's name).
            if statement.kind(ast) == SyntaxKind::ClassDeclaration {
                let symbol = self.checker.get_symbol_of_declaration(statement);
                if let Some(class) = self.script_type(symbol) {
                    let own = statics.get(class.mangled_name.as_str());
                    for value in own.into_iter().flatten() {
                        surface
                            .values
                            .entry(value.name.clone())
                            .or_insert_with(|| (false, (*value).clone()));
                    }
                }
            }
            for (symbol, name, namespace) in self.declared_names(statement) {
                match namespace {
                    Namespace::Value => {
                        if let Some(mut value) = self.value_of(symbol, values) {
                            value.name.clone_from(&name);
                            let slot = surface.values.entry(name).or_insert((false, value));
                            slot.0 |= own_export;
                        }
                    }
                    Namespace::Type => {
                        if let Some(declared) = self.script_type(symbol) {
                            let slot = surface
                                .types
                                .entry(name)
                                .or_insert_with(|| (false, declared.clone()));
                            slot.0 |= own_export;
                        }
                    }
                }
            }
        }
        let is_root = self
            .modules
            .of_root(root)
            .is_some_and(super::module_set::Module::is_package_root);
        let public_names = if is_root {
            self.public_names(exported)
        } else {
            FxHashMap::default()
        };
        for name in exported {
            match name.namespace {
                Namespace::Value => {
                    let mut value = if let Some(mut own) = self.value_of(name.symbol, values) {
                        if let Some(public) = public_names.get(&name.symbol) {
                            own.mangled_name = public.clone();
                        }
                        own
                    } else if let Some(global) = self.global_value(name.symbol) {
                        let mut global = global.clone();
                        // Another package's value keeps its own name (CD-041):
                        // a consumer reads that package's binding.
                        global.declaration_span = name.at;
                        global
                    } else {
                        continue;
                    };
                    value.name.clone_from(&name.public);
                    // (TypeScript reports a use of its value, TS1362; CD-103.)
                    value.type_only = name.what == Exports::TypeOnly;
                    surface.values.insert(name.public.clone(), (true, value));
                }
                Namespace::Type => {
                    // Another package's type keeps its own name (I-055): a
                    // type is never rebranded.
                    let Some(mut declared) = self.script_type(name.symbol).cloned().or_else(|| {
                        self.global_type(name.symbol).map(|mut declared| {
                            declared.declaration_span = name.at;
                            declared
                        })
                    }) else {
                        continue;
                    };
                    declared.name.clone_from(&name.public);
                    // A class or an enum a `type` export names gives a
                    // consumer its type alone (CD-039): TypeScript reports a
                    // use of its value (TS1362).
                    declared.type_only = name.what == Exports::TypeOnly
                        && matches!(
                            declared.kind,
                            TypeKind::Class { .. }
                                | TypeKind::NumberEnum { .. }
                                | TypeKind::StringEnum { .. }
                        );
                    surface.types.insert(name.public.clone(), (true, declared));
                }
            }
        }
        self.charge_surface(&surface);
        surface
    }

    /// The copies of its values and types that `surface` holds, and those that
    /// the package's declaration and the tree are given of them.
    fn charge_surface(&self, surface: &ModuleSurface) {
        for (is_exported, value) in surface.values.values() {
            let copies = usize::from(*is_exported).saturating_add(1);
            self.charge_bytes(bytes_of_value(value).saturating_mul(copies));
        }
        for (is_exported, symbol) in surface.types.values() {
            let copies = usize::from(*is_exported).saturating_add(1);
            self.charge_bytes(bytes_of_type(symbol).saturating_mul(copies));
        }
    }

    /// The mangled name that a consumer imports each value of `exported`, the
    /// root module's exports, by: `<package>#<public>` of the first name that
    /// exports the value, one name whatever others do, as they are one
    /// binding (I-1318). A value that each export gives as a type alone has
    /// none, as no entry exports it.
    fn public_names(&self, exported: &[Exported]) -> FxHashMap<SymbolId, MangledName> {
        let mut names = FxHashMap::default();
        for name in exported {
            if name.namespace == Namespace::Value && name.what == Exports::TypeAndValue {
                names
                    .entry(name.symbol)
                    .or_insert_with(|| mangle::package_symbol(self.package_name(), &name.public));
            }
        }
        names
    }

    /// The value symbol of the declaration `symbol`: of the function or
    /// global the tree binds it to.
    pub(super) fn value_of(
        &self,
        symbol: crate::prelude::SymbolId,
        values: &BTreeMap<MangledName, ValueSymbol>,
    ) -> Option<ValueSymbol> {
        let mangled = match self.binding(symbol)? {
            Binding::Function(mangled) | Binding::Global(mangled, _) => mangled,
            Binding::Local(..) => return None,
        };
        values.get(mangled).cloned()
    }

    /// Who exports what the module `root` exports, as a refusal names it:
    /// the package (its root module), or one of its modules, whose exports
    /// the package's tests read (`internal_modules`, D-725 (6)).
    fn exporter_of(&self, root: Node) -> String {
        match self
            .modules
            .of_root(root)
            .and_then(|module| module.path.as_ref())
        {
            Some((path, false)) => format!("the package's module `{}`", path.as_str()),
            _ => "a package".to_string(),
        }
    }

    /// The STC0025 error of each interface a package exports whose class
    /// base has a private or protected member (I-322): the declaration
    /// holds an interface's members and no class base (CD-005), so a
    /// consumer would read the member as a public property, which
    /// TypeScript rejects outside the class, and lose the nominal check a
    /// non-public member gives. A planned refusal: the declaration would
    /// hold the class as a base, which the operator rejected for now
    /// (CD-044, D-771: owner EXT-001); a base of
    /// public members alone is its members, as TypeScript reads them.
    /// Each interface is read once for the whole package
    /// (`surface_interfaces`), however many of its modules export it.
    pub(super) fn refuse_exported_class_bases(
        &mut self,
        root: Node,
        exported: &[Exported],
    ) -> Step<()> {
        let exporter = self.exporter_of(root);
        let ast = self.ast;
        let mut refused: Vec<(Node, String, String)> = Vec::new();
        for name in exported {
            // (Another package's interface was checked where it was
            // written: a declaration holds none over a hidden member.)
            if name.namespace != Namespace::Type
                || !self
                    .checker
                    .sym(name.symbol)
                    .flags
                    .intersects(crate::prelude::SymbolFlags::INTERFACE)
                || self.export_origin(name.symbol) != super::exports::Origin::Own
                || !self.surface_interfaces.insert(name.symbol)
            {
                continue;
            }
            let declared = self.checker.get_declared_type_of_symbol(name.symbol);
            let properties = self.checker.get_properties_of_type(declared);
            let hidden = properties.iter().copied().find_map(|property| {
                self.checker
                    .sym(property)
                    .declarations
                    .iter()
                    .find(|declaration| {
                        declaration
                            .modifier_flags(ast)
                            .intersects(ModifierFlags::PRIVATE | ModifierFlags::PROTECTED)
                            || declaration.name(ast).kind(ast) == SyntaxKind::PrivateIdentifier
                    })
                    .map(|declaration| self.hidden_member_name(property, *declaration))
            });
            let Some(member) = hidden else {
                continue;
            };
            if let Some(declaration) = self.checker.sym(name.symbol).declarations.first() {
                refused.push((*declaration, name.public.clone(), member));
            }
        }
        for (declaration, interface, member) in refused {
            let stop = self.refuse_with_note(
                declaration,
                &format!(
                    "the interface `{interface}`, which {exporter} exports, over a class's non-public member `{member}`"
                ),
                "a package's declaration holds an interface's members and no class base (the \
                 operator's decision on CD-044, owner EXT-001), so a consumer would read the member \
                 as a public one: export an interface of public members, or the class itself"
                    .to_string(),
            );
            if let super::script::Stop::Failed(failure) = stop {
                return Err(super::script::Stop::Failed(failure));
            }
        }
        Ok(())
    }

    /// The non-public member `member`, declared by `declaration`, as a
    /// message names it. The symbol of a `#` name or of a symbol's key
    /// (`[Symbol.iterator]`) has a name of the checker's own, so such a
    /// member is named as its declaration writes it; but another package's
    /// is declared by the global scope, whose one `#private` stands for
    /// every `#` name of the class: `#…`.
    fn hidden_member_name(&self, member: SymbolId, declaration: Node) -> String {
        let ast = self.ast;
        let name = declaration.name(ast);
        let is_private_name = name.kind(ast) == SyntaxKind::PrivateIdentifier;
        let symbol_name = &self.checker.sym(member).name;
        if is_private_name && !self.is_script_declaration(declaration) {
            "#…".to_string()
        } else if is_private_name || symbol_name.is_internal() {
            self.source_text(name)
        } else {
            literal_text(ast.names.text(symbol_name))
        }
    }

    /// The package's declaration and the tree's `internal_modules` and
    /// `package_root_module` (see the module documentation); `None` for a
    /// script.
    ///
    /// # Errors
    ///
    /// A limit for a declaration past the contract's type limits.
    pub(super) fn package_declaration(
        &mut self,
    ) -> Result<Option<PackageDeclaration>, CompilerFailure> {
        let Some(root_module) = self.modules.root_module().cloned() else {
            return Ok(None);
        };
        let mut declaration = PackageDeclaration::with_package(self.package_name());
        let mut surfaces = std::mem::take(&mut self.surfaces);
        let documented = self.documented_types();
        // The owners of the statics a class lists as its own, documented
        // (`inherited_statics`).
        let mut owners: BTreeMap<MangledName, TypeSymbol> = BTreeMap::new();
        for owner in self.listed_owners() {
            let script_type = self
                .library
                .script()
                .and_then(|script| script.of_mangled(&owner))
                .and_then(super::declarations::ScriptType::built);
            let symbol = match script_type {
                Some(built) => {
                    let mut symbol = built.clone();
                    self.document(&mut symbol, &documented);
                    widen_optional_parameters(&mut symbol);
                    symbol
                }
                None => match self.library.type_by_mangled(&owner) {
                    Some((symbol, _)) => symbol.clone(),
                    None => continue,
                },
            };
            owners.insert(owner, symbol);
        }
        // (The names the tree's exports give, by which a listed static
        // that another function or global holds is reached.)
        let exported: BTreeSet<MangledName> = self
            .typed_ast
            .exports
            .iter()
            .map(|entry| entry.public_name.clone())
            .collect();
        // (Another package's type stays as that package declares it,
        // CD-041.)
        let package = self.package_name().to_string();
        let is_own = |symbol: &TypeSymbol| {
            mangle::package_of(&symbol.mangled_name).as_deref() == Some(package.as_str())
        };
        for surface in &mut surfaces {
            for (_, symbol) in surface.types.values_mut() {
                if !is_own(symbol) {
                    continue;
                }
                self.document(symbol, &documented);
                widen_optional_parameters(symbol);
                self.list_inherited_statics(symbol, &owners, &exported);
                if self.is_listing(symbol) {
                    self.charge_bytes(bytes_of_type(symbol).saturating_mul(2));
                }
                if self.checker.out_of_work() {
                    return Err(failure_of_budget(self.ast));
                }
            }
        }
        for surface in &surfaces {
            let Some((path, is_root)) = self
                .modules
                .of_root(surface.root)
                .and_then(|module| module.path.clone())
            else {
                continue;
            };
            if is_root {
                declaration.values = surface.exported_values();
                declaration.types = surface.exported_types();
            } else {
                let mut exports = surface.internal_exports();
                if let Some(evaluation) = self.evaluations.get(&surface.root) {
                    super::evaluations::add_evaluation(evaluation.clone(), &mut exports);
                }
                self.typed_ast.internal_modules.insert(path, exports);
            }
        }
        if let Some(script) = self.library.script() {
            for script_type in script.types() {
                if let Some(built) = script_type.built() {
                    let mut symbol = runtime_type(built);
                    self.charge_bytes(bytes_of_type(&symbol));
                    self.document(&mut symbol, &documented);
                    widen_optional_parameters(&mut symbol);
                    declaration
                        .runtime_types
                        .insert(built.mangled_name.to_string(), symbol);
                }
            }
        }
        // The aliases the lowering synthesizes, which its types name.
        let span = match self.script_start() {
            Ok(span) => span,
            Err(super::script::Stop::Failed(failure)) => return Err(failure),
            Err(_) => {
                return Err(CompilerFailure::Internal {
                    stage: CompilerStage::Infer,
                    span: None,
                    message: "lowering: a package of no module".to_string(),
                });
            }
        };
        for symbol in self.synthesized_types(span) {
            declaration
                .runtime_types
                .insert(symbol.mangled_name.to_string(), symbol);
        }
        // An interface's inherited members carry their bases' docs.
        let inherited = self.inherited_member_docs(&declaration.runtime_types);
        let modules = self.typed_ast.internal_modules.values_mut();
        for symbol in declaration
            .types
            .values_mut()
            .chain(declaration.runtime_types.values_mut())
            .chain(modules.flat_map(|module| module.types.values_mut()))
        {
            inherit_member_docs(symbol, &inherited);
        }
        // A type the root exports under another name is named by it there
        // too, as upstream's (`export { Local as Renamed }`).
        for exported in declaration.types.values() {
            if let Some(symbol) = declaration
                .runtime_types
                .get_mut(exported.mangled_name.as_str())
            {
                symbol.name.clone_from(&exported.name);
            }
        }
        for function in &self.typed_ast.functions {
            if !function.generics.is_empty() {
                declaration
                    .runtime_generics
                    .insert(function.mangled_name.clone());
            }
        }
        let generic_exports: Vec<MangledName> = self
            .typed_ast
            .exports
            .iter()
            .filter(|entry| declaration.runtime_generics.contains(&entry.target))
            .map(|entry| entry.public_name.clone())
            .collect();
        declaration.runtime_generics.extend(generic_exports);
        self.typed_ast.package_root_module = Some(root_module);
        declaration.check_type_limits().map_err(|exceeded| {
            if exceeded == TypeTooLarge::Allocation {
                return CompilerFailure::Internal {
                    stage: CompilerStage::Infer,
                    span: None,
                    message: format!(
                        "could not validate the declaration of package `{}`: {exceeded}",
                        declaration.package_name
                    ),
                };
            }
            CompilerFailure::Limit {
                stage: CompilerStage::Infer,
                span: None,
                message: format!(
                    "the package `{}` declares a type beyond a compiler limit: {exceeded}",
                    declaration.package_name
                ),
                help: vec!["split the type into named parts of fewer members".into()],
            }
        })?;
        declaration.refresh_shapes();
        Ok(Some(declaration))
    }
}

impl Lowerer<'_, '_> {
    /// The type declarations and the functions of the tree, each by its
    /// mangled name (its index), whose docs ([`Self::document`]) the
    /// declaration's types carry.
    fn documented_types(&self) -> Documented {
        Documented {
            types: self
                .typed_ast
                .types
                .iter()
                .enumerate()
                .map(|(at, declaration)| {
                    (
                        super::validate::declared_name(self.modules, declaration),
                        at,
                    )
                })
                .collect(),
            functions: self
                .typed_ast
                .functions
                .iter()
                .enumerate()
                .map(|(at, function)| (function.mangled_name.clone(), at))
                .collect(),
        }
    }

    /// `symbol` with the docs its declaration of the tree has (`docs`,
    /// INT-118), as upstream's front end gives a type of a package's
    /// declaration: the type's, and each member's that a member of its
    /// kind carries (an interface's property and method, its call and
    /// construct signatures; a class's field, method, static method and
    /// static field).
    fn document(&self, symbol: &mut TypeSymbol, documented: &Documented) {
        let Some(declaration) = documented
            .types
            .get(&symbol.mangled_name)
            .and_then(|at| self.typed_ast.types.get(*at))
        else {
            return;
        };
        // A static method's doc is its function's.
        let static_docs: Vec<(String, Option<DocComment>)> = match &symbol.kind {
            TypeKind::Class { statics, .. } => statics
                .keys()
                .map(|name| {
                    let function = self.static_method_function(symbol, name);
                    let doc = documented
                        .functions
                        .get(&function)
                        .and_then(|at| self.typed_ast.functions.get(*at))
                        .and_then(|function| function.doc.clone());
                    (name.clone(), doc)
                })
                .collect(),
            _ => Vec::new(),
        };
        match (&mut symbol.kind, declaration) {
            (
                TypeKind::Interface {
                    methods,
                    call,
                    construct,
                    properties,
                    doc,
                    ..
                },
                TypedTypeDecl::Interface(declared),
            ) => {
                doc.clone_from(&declared.doc);
                for member in &declared.members {
                    match member {
                        TypedInterfaceMember::Method { name, doc, .. } => {
                            if let Some(sig) = methods.get_mut(&name.name) {
                                sig.doc.clone_from(doc);
                            }
                        }
                        TypedInterfaceMember::Property { name, doc, .. } => {
                            if let Some(sig) = properties.get_mut(&name.name) {
                                sig.doc.clone_from(doc);
                            }
                        }
                        TypedInterfaceMember::CallSignature { doc, .. } => {
                            if let Some(sig) = call {
                                sig.doc.clone_from(doc);
                            }
                        }
                        TypedInterfaceMember::ConstructSignature { doc, .. } => {
                            if let Some(sig) = construct {
                                sig.doc.clone_from(doc);
                            }
                        }
                    }
                }
            }
            (
                TypeKind::Class {
                    fields,
                    methods,
                    statics,
                    static_fields,
                    doc,
                    ..
                },
                TypedTypeDecl::Class(declared),
            ) => {
                doc.clone_from(&declared.doc);
                for field in &declared.fields {
                    if let Some(sig) = fields.get_mut(&field.name.name) {
                        sig.doc.clone_from(&field.doc);
                    }
                }
                for method in &declared.methods {
                    if let Some(sig) = methods.get_mut(&method.name.name) {
                        sig.doc.clone_from(&method.doc);
                    }
                }
                for (name, declared) in &declared.static_fields {
                    if let Some(sig) = static_fields.get_mut(name) {
                        sig.doc.clone_from(&declared.doc);
                    }
                }
                for (name, doc) in static_docs {
                    if let Some(sig) = statics.get_mut(&name) {
                        sig.doc = doc;
                    }
                }
            }
            (TypeKind::NumberEnum { doc, .. }, TypedTypeDecl::NumberEnum(declared)) => {
                doc.clone_from(&declared.doc);
            }
            (TypeKind::StringEnum { doc, .. }, TypedTypeDecl::StringEnum(declared)) => {
                doc.clone_from(&declared.doc);
            }
            (TypeKind::Alias { doc, .. }, TypedTypeDecl::Alias(declared)) => {
                doc.clone_from(&declared.doc);
            }
            _ => {}
        }
    }
}

/// The docs of an interface's members, own or inherited, by the
/// interface's mangled name ([`Lowerer::inherited_member_docs`]): of its
/// properties and of its methods, each by name.
type MemberDocs = FxHashMap<String, (BTreeMap<String, DocComment>, BTreeMap<String, DocComment>)>;

/// `symbol`, an interface, with each member of no doc of its own given the
/// doc `inherited` holds for it (its base's).
fn inherit_member_docs(symbol: &mut TypeSymbol, inherited: &MemberDocs) {
    let Some((properties_docs, methods_docs)) = inherited.get(symbol.mangled_name.as_str()) else {
        return;
    };
    let TypeKind::Interface {
        methods,
        properties,
        ..
    } = &mut symbol.kind
    else {
        return;
    };
    for (name, sig) in properties.iter_mut() {
        if sig.doc.is_none() {
            sig.doc = properties_docs.get(name).cloned();
        }
    }
    for (name, sig) in methods.iter_mut() {
        if sig.doc.is_none() {
            sig.doc = methods_docs.get(name).cloned();
        }
    }
}

/// An interface whose members' docs [`Lowerer::member_docs_of`] is
/// resolving: its own docs, its bases, and the next base to read.
struct DocsFrame {
    mangled: MangledName,
    properties: BTreeMap<String, DocComment>,
    methods: BTreeMap<String, DocComment>,
    bases: Vec<MangledName>,
    next: usize,
}

impl Lowerer<'_, '_> {
    /// The docs of each interface of `runtime_types`' members, its own
    /// first, then each base's in `extends` order where none is found yet
    /// (as TypeScript resolves an inherited member, `addInheritedMembers`),
    /// a base of the package read from `runtime_types`, of another package
    /// from its declaration. Each interface is read once.
    fn inherited_member_docs(
        &mut self,
        runtime_types: &BTreeMap<String, TypeSymbol>,
    ) -> MemberDocs {
        let mut resolved: MemberDocs = FxHashMap::default();
        for symbol in runtime_types.values() {
            self.member_docs_of(&symbol.mangled_name, runtime_types, &mut resolved);
        }
        resolved
    }

    /// The docs of the members of the interface `start` and of each base
    /// it reaches, into `resolved` ([`Self::inherited_member_docs`]): depth
    /// first on an explicit stack, each interface once, its bases resolved
    /// before it; a base of a cycle being resolved (which TypeScript
    /// rejects, TS2310) gives nothing.
    fn member_docs_of(
        &mut self,
        start: &MangledName,
        runtime_types: &BTreeMap<String, TypeSymbol>,
        resolved: &mut MemberDocs,
    ) {
        if resolved.contains_key(start.as_str()) {
            return;
        }
        let mut active: BTreeSet<MangledName> = BTreeSet::new();
        let mut stack: Vec<DocsFrame> = Vec::new();
        if let Some(frame) = self.docs_frame(start, runtime_types) {
            active.insert(start.clone());
            stack.push(frame);
        }
        while let Some(top) = stack.last_mut() {
            if let Some(base) = top.bases.get(top.next).cloned() {
                top.next = top.next.saturating_add(1);
                if resolved.contains_key(base.as_str()) || active.contains(&base) {
                    continue;
                }
                if let Some(frame) = self.docs_frame(&base, runtime_types) {
                    active.insert(base);
                    stack.push(frame);
                }
                continue;
            }
            let Some(mut done) = stack.pop() else {
                break;
            };
            for base in &done.bases {
                let Some((base_properties, base_methods)) = resolved.get(base.as_str()) else {
                    continue;
                };
                for (name, doc) in base_properties {
                    done.properties
                        .entry(name.clone())
                        .or_insert_with(|| doc.clone());
                }
                for (name, doc) in base_methods {
                    done.methods
                        .entry(name.clone())
                        .or_insert_with(|| doc.clone());
                }
            }
            resolved.insert(done.mangled.to_string(), (done.properties, done.methods));
        }
    }

    /// The frame of the interface `mangled`, of the package
    /// (`runtime_types`) or of another's declaration: its members' own
    /// docs and its bases; none for any other type.
    fn docs_frame(
        &mut self,
        mangled: &MangledName,
        runtime_types: &BTreeMap<String, TypeSymbol>,
    ) -> Option<DocsFrame> {
        let symbol = match runtime_types.get(mangled.as_str()) {
            Some(symbol) => Some(symbol),
            None => self
                .library
                .type_by_mangled(mangled)
                .map(|(symbol, _)| symbol),
        };
        let Some(TypeKind::Interface {
            extends,
            methods,
            properties,
            ..
        }) = symbol.map(|symbol| &symbol.kind)
        else {
            return None;
        };
        let properties = properties
            .iter()
            .filter_map(|(name, sig)| Some((name.clone(), sig.doc.clone()?)))
            .collect();
        let methods = methods
            .iter()
            .filter_map(|(name, sig)| Some((name.clone(), sig.doc.clone()?)))
            .collect();
        let bases = extends
            .iter()
            .filter_map(|base| match base {
                submilli_front_end::Type::InterfaceRef { mangled, .. }
                | submilli_front_end::Type::AliasRef { mangled, .. } => Some(mangled.clone()),
                _ => None,
            })
            .collect();
        Some(DocsFrame {
            mangled: mangled.clone(),
            properties,
            methods,
            bases,
            next: 0,
        })
    }
}

/// `symbol` with each optional parameter of its methods, constructor,
/// statics and signatures (`b?: T`, `b: T = d`) of `T | undefined`, as the
/// tree's functions take it and as upstream's front end declares it: a
/// consumer that leaves the argument out passes `undefined`. A class's or
/// an interface's entry holds the parameter at TypeScript's declared type,
/// which a script's own calls read. So is each optional static field of a
/// class (`static s?: T = v`), whose global the tree defines, and a
/// consumer imports, at `T | undefined` (its `FieldSig` stays optional:
/// TypeScript's read of it is the same type).
fn widen_optional_parameters(symbol: &mut TypeSymbol) {
    fn widen(params: &mut [submilli_front_end::Param]) {
        for param in params
            .iter_mut()
            .filter(|param| param.optional && !param.rest)
        {
            let ty = std::mem::replace(&mut param.ty, submilli_front_end::Type::Undefined);
            param.ty = submilli_front_end::ObjectField::widen_optional(true, ty);
        }
    }
    fn widen_method(sig: &mut submilli_front_end::MethodSig) {
        widen(&mut sig.params);
        for overload in &mut sig.overloads {
            widen(&mut overload.params);
        }
    }
    match &mut symbol.kind {
        TypeKind::Class {
            methods,
            constructor,
            statics,
            static_fields,
            ..
        } => {
            methods.values_mut().for_each(widen_method);
            statics.values_mut().for_each(widen_method);
            widen(constructor);
            for field in static_fields.values_mut().filter(|field| field.optional) {
                let ty = std::mem::replace(&mut field.ty, submilli_front_end::Type::Undefined);
                field.ty = submilli_front_end::ObjectField::widen_optional(true, ty);
            }
        }
        TypeKind::Interface {
            methods,
            call,
            construct,
            ..
        } => {
            methods.values_mut().for_each(widen_method);
            call.iter_mut()
                .chain(construct.iter_mut())
                .for_each(widen_method);
        }
        _ => {}
    }
}

/// The tree's type declarations and functions by mangled name, each its
/// index ([`Lowerer::documented_types`]).
struct Documented {
    types: FxHashMap<MangledName, usize>,
    functions: FxHashMap<MangledName, usize>,
}

/// `symbol` as `runtime_types` holds it: a class without its statics,
/// which are its static API, not its instance layout (upstream's).
fn runtime_type(symbol: &TypeSymbol) -> TypeSymbol {
    let mut symbol = symbol.clone();
    if let TypeKind::Class {
        statics,
        static_fields,
        ..
    } = &mut symbol.kind
    {
        statics.clear();
        static_fields.clear();
    }
    symbol
}
