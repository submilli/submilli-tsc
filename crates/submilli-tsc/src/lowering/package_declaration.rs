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
//! `<package>#<public>`, which is the wasm export its entry gives; any
//! other keeps its declaration's mangled name. A type is never rebranded.
//!
//! The declaration holds the root module's exported values and types, the
//! types of every module by mangled name with a class's statics cleared
//! (`runtime_types`: they are its static API, not its layout), the
//! generic functions of the tree and the root's exports of one
//! (`runtime_generics`) and the shapes of its types. Every other module's
//! surface is the tree's `internal_modules` entry: its exported values and
//! types and the names it declares without exporting. The declaration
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

use super::exports::{Exported, Namespace};
use super::script::{Binding, Lowerer, Step, present};
use crate::prelude::{ModifierFlags, Node, SyntaxKind};
use crate::sources::text_of;

/// What a module of a package declares and exports, as upstream's
/// `ModuleSymbols`: each value and type by its name in the module, and
/// whether the module exports it.
pub(super) struct ModuleSurface {
    root: Node,
    values: BTreeMap<String, (bool, ValueSymbol)>,
    types: BTreeMap<String, (bool, TypeSymbol)>,
}

impl ModuleSurface {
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
/// for the whole package. A static's own name may hold the segment (`static
/// "a#static#b"` of `C` is `C#static#a#static#b`), so a value is put under
/// the name before each of its segments: the class's is one of them, and a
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
        for name in exported {
            match name.namespace {
                Namespace::Value => {
                    let Some(mut value) = self.value_of(name.symbol, values) else {
                        continue;
                    };
                    value.name.clone_from(&name.public);
                    if is_root {
                        value.mangled_name =
                            mangle::package_symbol(self.package_name(), &name.public);
                    }
                    surface.values.insert(name.public.clone(), (true, value));
                }
                Namespace::Type => {
                    let Some(declared) = self.script_type(name.symbol) else {
                        continue;
                    };
                    let mut declared = declared.clone();
                    declared.name.clone_from(&name.public);
                    surface.types.insert(name.public.clone(), (true, declared));
                }
            }
        }
        surface
    }

    /// The value symbol of the declaration `symbol`: of the function or
    /// global the tree binds it to.
    fn value_of(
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

    /// The STC0025 errors of the forms of the surface of `exported` that a
    /// package's declaration cannot hold yet ([`Self::surface_forms`]):
    /// each default of a type parameter (row `generic-defaults`: the
    /// contract's `GenericParameters` holds no default, so a consumer
    /// would infer what TypeScript fills with it; CD-036 proposes the
    /// form), and each predicate of `this` (`isLeaf(): this is Leaf`: the
    /// tree writes such a function with no predicate, D-357, so a
    /// consumer's checker would not narrow its receiver after a call where
    /// TypeScript does; CD-037 proposes the form). Planned refusals
    /// (INT-128, once the operator approves them).
    pub(super) fn refuse_exported_surface_forms(
        &mut self,
        root: Node,
        exported: &[Exported],
    ) -> Step<()> {
        let exporter = self.exporter_of(root);
        for form in self.surface_forms(exported) {
            let stop = match form {
                SurfaceForm::Default {
                    default,
                    parameter,
                    place,
                } => self.refuse_with_note(
                    default,
                    &format!(
                        "the default of the type parameter `{parameter}` of `{place}`, which {exporter} exports"
                    ),
                    "a package's declaration holds no type parameter's default (row \
                     `generic-defaults`; CD-036 proposes one, which INT-128 builds once it \
                     is approved), so a consumer could not fill it as TypeScript does: \
                     write the type argument at each use, or do not export the declaration \
                     (a module's exports are in the package's declaration, for its tests)"
                        .to_string(),
                ),
                SurfaceForm::ThisPredicate { predicate, place } => self.refuse_with_note(
                    predicate,
                    &format!("the predicate of `this` in `{place}`, which {exporter} exports"),
                    "a package's declaration holds no predicate of `this` (CD-037 proposes one, \
                     which INT-128 builds once it is approved), so \
                     a consumer's checker would not narrow the receiver after a call as TypeScript \
                     does: return a predicate of a parameter (`isLeaf(n: Node): n is Leaf`), or do \
                     not export the declaration (a module's exports are in the package's \
                     declaration, for its tests)"
                        .to_string(),
                ),
            };
            if let super::script::Stop::Failed(failure) = stop {
                return Err(super::script::Stop::Failed(failure));
            }
        }
        Ok(())
    }

    /// The defaults of type parameters and the predicates of `this` of the
    /// surface of `exported`: of each declaration an export names, and of
    /// each top-level declaration of the package that one of them names
    /// in turn (a type, a base, a value), as a consumer reads them through
    /// the declaration. A declaration's syntax is read but a function
    /// body whose return type is written (which shapes none of it), a
    /// constructor's, a setter's and a static block; a body of an
    /// inferred return type is read, its names too (which may name more
    /// than the type holds: a fail-safe reading). Each declaration is
    /// read once for the whole package (`surface_read`), in the order of
    /// `exported`.
    fn surface_forms(&mut self, exported: &[Exported]) -> Vec<SurfaceForm> {
        let ast = self.ast;
        let mut forms = Vec::new();
        let mut declarations: Vec<Node> = Vec::new();
        for name in exported {
            let symbol = self.resolved_alias(name.symbol);
            if self.surface_symbols.insert(symbol) {
                declarations.extend(self.checker.sym(symbol).declarations.iter().copied());
            }
        }
        declarations.reverse();
        while let Some(declaration) = declarations.pop() {
            if !self.surface_read.insert(declaration) {
                continue;
            }
            let mut pending = vec![declaration];
            while let Some(node) = pending.pop() {
                match node.kind(ast) {
                    SyntaxKind::TypeParameter => {
                        let default = node.default_type(ast);
                        if default.is_some() {
                            forms.push(SurfaceForm::Default {
                                default,
                                parameter: text_of(node.name(ast).text(ast)),
                                place: self.surface_place(node),
                            });
                        }
                    }
                    SyntaxKind::TypePredicate
                        if node.parameter_name(ast).kind(ast) == SyntaxKind::ThisType =>
                    {
                        forms.push(SurfaceForm::ThisPredicate {
                            predicate: node,
                            place: self.surface_place(node),
                        });
                    }
                    SyntaxKind::Identifier => {
                        let symbol = self.symbol_at(node);
                        if symbol.is_some() {
                            let symbol = self.resolved_alias(symbol);
                            // (Each symbol's declarations taken once: an
                            // interface of many declarations named in each.)
                            if !self.surface_symbols.insert(symbol) {
                                continue;
                            }
                            let named = self.checker.sym(symbol).declarations.clone();
                            for named in named {
                                if self.is_top_level_declaration(named) {
                                    declarations.push(named);
                                }
                            }
                        }
                    }
                    SyntaxKind::Block if !shapes_the_surface(ast, node) => continue,
                    SyntaxKind::ClassStaticBlockDeclaration => continue,
                    _ => {}
                }
                // (The initializer of a declaration whose type is written
                // gives no type of it: a variable's, a property's, a
                // parameter's default value.)
                let unread = written_initializer(ast, node);
                node.for_each_child(ast, |child| {
                    if Some(child) != unread {
                        pending.push(child);
                    }
                    false
                });
            }
        }
        forms
    }

    /// Whether `declaration` is a top-level declaration of a module of the
    /// package (a variable's, of a top-level statement).
    fn is_top_level_declaration(&self, declaration: Node) -> bool {
        let ast = self.ast;
        let statement = if declaration.kind(ast) == SyntaxKind::VariableDeclaration {
            declaration.parent(ast).parent(ast)
        } else {
            declaration
        };
        statement.is_some() && self.modules.is_root(statement.parent(ast))
    }

    /// The place of `node` a refusal names: the names of the declarations
    /// it is in, from the top level (`Shape.isRound`, `f` of `const f = <T
    /// = string>() => …`).
    fn surface_place(&self, node: Node) -> String {
        let ast = self.ast;
        let mut names: Vec<String> = Vec::new();
        let mut at = node.parent(ast);
        while at.is_some() && !self.modules.is_root(at) {
            if matches!(
                at.kind(ast),
                SyntaxKind::FunctionDeclaration
                    | SyntaxKind::ClassDeclaration
                    | SyntaxKind::InterfaceDeclaration
                    | SyntaxKind::TypeAliasDeclaration
                    | SyntaxKind::MethodDeclaration
                    | SyntaxKind::MethodSignature
                    | SyntaxKind::PropertyDeclaration
                    | SyntaxKind::PropertySignature
                    | SyntaxKind::GetAccessor
                    | SyntaxKind::VariableDeclaration
                    | SyntaxKind::ModuleDeclaration
            ) && at.name(ast).is_some()
            {
                names.push(self.source_text(at.name(ast)));
            }
            at = at.parent(ast);
        }
        names.reverse();
        names.join(".")
    }

    /// The STC0025 error of each interface a package exports whose class
    /// base has a private or protected member (I-322): the declaration
    /// holds an interface's members and no class base (CD-005), so a
    /// consumer would read the member as a public property, which
    /// TypeScript rejects outside the class, and lose the nominal check a
    /// non-public member gives. A planned refusal (INT-128); a base of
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
            if name.namespace != Namespace::Type
                || !self
                    .checker
                    .sym(name.symbol)
                    .flags
                    .intersects(crate::prelude::SymbolFlags::INTERFACE)
                || !self.surface_interfaces.insert(name.symbol)
            {
                continue;
            }
            let declared = self.checker.get_declared_type_of_symbol(name.symbol);
            let properties = self.checker.get_properties_of_type(declared);
            let hidden = properties.iter().copied().find_map(|property| {
                let declarations = &self.checker.sym(property).declarations;
                declarations
                    .iter()
                    .any(|declaration| {
                        declaration
                            .modifier_flags(ast)
                            .intersects(ModifierFlags::PRIVATE | ModifierFlags::PROTECTED)
                            || declaration.name(ast).kind(ast) == SyntaxKind::PrivateIdentifier
                    })
                    .then(|| text_of(ast.names.text(&self.checker.sym(property).name)))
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
                "a package's declaration holds an interface's members and no class base yet (CD-005; \
                 owner INT-128), so a consumer would read the member as a public one: export an \
                 interface of public members, or the class itself"
                    .to_string(),
            );
            if let super::script::Stop::Failed(failure) = stop {
                return Err(super::script::Stop::Failed(failure));
            }
        }
        Ok(())
    }

    /// The STC0025 error of each static accessor of a class a package
    /// exports, its own or inherited (`static get size()`): the tree writes
    /// its halves as static functions of the class (D-425), which the
    /// contract's class declaration has no form for (CD-038 proposes one),
    /// so a consumer's checker would not find the property. A planned
    /// refusal (INT-128, once the operator approves it). Each class is
    /// read once for the whole package (`surface_classes`), however many of
    /// its modules export it.
    pub(super) fn refuse_exported_static_accessors(
        &mut self,
        root: Node,
        exported: &[Exported],
    ) -> Step<()> {
        let exporter = self.exporter_of(root);
        let ast = self.ast;
        let mut refused: Vec<(Node, String, String)> = Vec::new();
        for name in exported {
            if name.namespace != Namespace::Type
                || !self
                    .checker
                    .sym(name.symbol)
                    .flags
                    .intersects(crate::prelude::SymbolFlags::CLASS)
                || !self.surface_classes.insert(name.symbol)
            {
                continue;
            }
            let constructor = self.checker.get_type_of_symbol(name.symbol);
            let properties = self.checker.get_properties_of_type(constructor);
            let accessor = properties.iter().copied().find_map(|property| {
                let symbol = self.checker.sym(property);
                symbol
                    .declarations
                    .iter()
                    .copied()
                    .find(|declaration| {
                        matches!(
                            declaration.kind(ast),
                            SyntaxKind::GetAccessor | SyntaxKind::SetAccessor
                        )
                    })
                    .map(|declaration| (declaration, text_of(ast.names.text(&symbol.name))))
            });
            let Some((accessor, property)) = accessor else {
                continue;
            };
            // At the accessor where the class declares it, at the class's
            // name where it inherits it.
            let declarations = &self.checker.sym(name.symbol).declarations;
            let at = if declarations.contains(&accessor.parent(ast)) {
                Some(accessor)
            } else {
                declarations
                    .first()
                    .map(|declaration| present(declaration.name(ast)).unwrap_or(*declaration))
            };
            if let Some(at) = at {
                refused.push((at, name.public.clone(), property));
            }
        }
        for (declaration, class, accessor) in refused {
            let stop = self.refuse_with_note(
                declaration,
                &format!("the static accessor `{class}.{accessor}` of a class {exporter} exports"),
                "a package's declaration holds a class's static methods and fields and no \
                 static accessor (CD-038 proposes one, which INT-128 builds once it is \
                 approved), so a consumer would not find the property: export a static \
                 method or field in its place, or do not export the class (a module's \
                 exports are in the package's declaration, for its tests)"
                    .to_string(),
            );
            if let super::script::Stop::Failed(failure) = stop {
                return Err(super::script::Stop::Failed(failure));
            }
        }
        Ok(())
    }

    /// The STC0025 error of each class the package's root module exports
    /// (`exported`) that inherits a static from a class of the package the
    /// root does not export (`class D extends C`, `C` of another module):
    /// the declaration holds `C` in `runtime_types`, its layout without its
    /// statics (upstream's), so a consumer would not find `D.s`, which
    /// TypeScript reads. A planned refusal (INT-128, with I-357's
    /// statics); at the class's name, the first such static. A static
    /// accessor is [`Self::refuse_exported_static_accessors`]'.
    pub(super) fn refuse_exported_hidden_statics(&mut self, exported: &[Exported]) -> Step<()> {
        let ast = self.ast;
        let shown: BTreeSet<crate::prelude::SymbolId> = exported
            .iter()
            .filter(|name| name.namespace == Namespace::Type)
            .map(|name| name.symbol)
            .collect::<Vec<_>>()
            .into_iter()
            .map(|symbol| self.resolved_alias(symbol))
            .collect();
        let mut refused: Vec<(Node, String, String, String)> = Vec::new();
        let mut seen: BTreeSet<crate::prelude::SymbolId> = BTreeSet::new();
        for name in exported {
            let class = self.resolved_alias(name.symbol);
            if name.namespace != Namespace::Type
                || !self
                    .checker
                    .sym(class)
                    .flags
                    .intersects(crate::prelude::SymbolFlags::CLASS)
                || !seen.insert(class)
            {
                continue;
            }
            let constructor = self.checker.get_type_of_symbol(class);
            let properties = self.checker.get_properties_of_type(constructor);
            let mut hidden: Option<(crate::prelude::SymbolId, String)> = None;
            for property in properties {
                let Some(declaration) = self.checker.sym(property).declarations.first().copied()
                else {
                    continue;
                };
                let holder = declaration.parent(ast);
                if matches!(
                    declaration.kind(ast),
                    SyntaxKind::GetAccessor | SyntaxKind::SetAccessor
                ) || !matches!(
                    holder.kind(ast),
                    SyntaxKind::ClassDeclaration | SyntaxKind::ClassExpression
                ) || !self
                    .modules
                    .is_root(crate::ast::get_source_file_of_node(ast, holder))
                {
                    continue;
                }
                let owner = self.checker.get_symbol_of_declaration(holder);
                if owner != class && !shown.contains(&owner) {
                    let name = text_of(ast.names.text(&self.checker.sym(property).name));
                    hidden = Some((owner, name));
                    break;
                }
            }
            let Some((owner, property)) = hidden else {
                continue;
            };
            let Some(at) = self
                .checker
                .sym(class)
                .declarations
                .first()
                .map(|declaration| present(declaration.name(ast)).unwrap_or(*declaration))
            else {
                continue;
            };
            let base = text_of(ast.names.text(&self.checker.sym(owner).name));
            refused.push((at, name.public.clone(), base, property));
        }
        for (at, class, base, property) in refused {
            let stop = self.refuse_with_note(
                at,
                &format!(
                    "the static `{base}.{property}` that `{class}`, a class a package exports, inherits from a class it does not export"
                ),
                format!(
                    "a package's declaration holds a class it does not export without its statics, \
                     so a consumer would not find `{class}.{property}` (owner INT-128, with I-357's \
                     statics): export `{base}` from the package too, or declare the static on `{class}`"
                ),
            );
            if let super::script::Stop::Failed(failure) = stop {
                return Err(super::script::Stop::Failed(failure));
            }
        }
        Ok(())
    }

    /// The STC0025 error of each export of the package's root module that
    /// the runtime calls itself: a `finalizer`, whose argument's check the
    /// tree's `finalizer_argument` records, and the `run` of a
    /// `@functions/<name>` package, whose host invocation `function_invoke`
    /// plans (upstream's `record_finalizer_argument` and
    /// `record_function_invoke`). A planned refusal (INT-128).
    pub(super) fn refuse_runtime_exports(&mut self, exported: &[Exported]) -> Step<()> {
        let functions = self.package_name().starts_with(FUNCTIONS_PACKAGE_PREFIX);
        let mut refused: Vec<(Node, String)> = Vec::new();
        for name in exported {
            let called = name.namespace == Namespace::Value
                && (name.public == "finalizer" || (functions && name.public == "run"));
            if !called {
                continue;
            }
            if let Some(declaration) = self.checker.sym(name.symbol).declarations.first() {
                refused.push((*declaration, name.public.clone()));
            }
        }
        for (declaration, public) in refused {
            let (construct, note) = if public == "finalizer" {
                (
                    "a package's `finalizer` export".to_string(),
                    "the runtime calls a package's `finalizer` with the value it stored, which the \
                     tree checks by its `finalizer_argument`; the lowering writes that check from \
                     INT-128 on"
                        .to_string(),
                )
            } else {
                (
                    "the `run` export of a `@functions/` package".to_string(),
                    "the host invokes a `@functions/` package's `run` with JSON arguments, which \
                     the tree checks by its `function_invoke` plan; the lowering writes that plan \
                     from INT-128 on"
                        .to_string(),
                )
            };
            let stop = self.refuse_with_note(declaration, &construct, note);
            if let super::script::Stop::Failed(failure) = stop {
                return Err(super::script::Stop::Failed(failure));
            }
        }
        Ok(())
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
        for surface in &mut surfaces {
            for (_, symbol) in surface.types.values_mut() {
                self.document(symbol, &documented);
                widen_optional_parameters(symbol);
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
                self.typed_ast
                    .internal_modules
                    .insert(path, surface.internal_exports());
            }
        }
        if let Some(script) = self.library.script() {
            for script_type in script.types() {
                if let Some(built) = script_type.built() {
                    let mut symbol = runtime_type(built);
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

/// A form of a package's surface its declaration cannot hold yet
/// ([`Lowerer::surface_forms`]), with the place a refusal names.
enum SurfaceForm {
    /// The default `default` of the type parameter `parameter`.
    Default {
        default: Node,
        parameter: String,
        place: String,
    },
    /// The predicate of `this` `predicate`.
    ThisPredicate { predicate: Node, place: String },
}

/// The initializer of `node` where it is a variable, a property or a
/// parameter whose type is written (`const v: number = f()`, `x: T = d`),
/// which shapes none of the declaration's surface.
fn written_initializer(ast: &crate::ast::Ast, node: Node) -> Option<Node> {
    if !matches!(
        node.kind(ast),
        SyntaxKind::VariableDeclaration | SyntaxKind::PropertyDeclaration | SyntaxKind::Parameter
    ) || node.type_(ast).is_nil()
    {
        return None;
    }
    let initializer = node.initializer(ast);
    initializer.is_some().then_some(initializer)
}

/// Whether the block `block` may shape a declaration's surface: any block
/// but the body of a function whose return type is written, of a
/// constructor or of a setter, whose statements give no type of it.
fn shapes_the_surface(ast: &crate::ast::Ast, block: Node) -> bool {
    let parent = block.parent(ast);
    match parent.kind(ast) {
        SyntaxKind::Constructor | SyntaxKind::SetAccessor => false,
        SyntaxKind::FunctionDeclaration
        | SyntaxKind::FunctionExpression
        | SyntaxKind::ArrowFunction
        | SyntaxKind::MethodDeclaration
        | SyntaxKind::GetAccessor => parent.type_(ast).is_nil(),
        _ => true,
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

/// The prefix of a package the host invokes by its `run` (upstream's
/// `functions::FUNCTIONS_MODULE_PREFIX`, the interpreter's, which the
/// contract crate does not export).
const FUNCTIONS_PACKAGE_PREFIX: &str = "@functions/";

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
