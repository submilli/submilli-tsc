//! The Submilli rules of what an import binds and what a script may
//! declare (INT-013; rows `namespace-import-members`, `script-export` and
//! the script mode of `ambient-declarations` of `docs/divergences.md`),
//! checked after the pin's check, which they only add to:
//!
//! - A namespace a program imports (`import * as L from "m"`, or
//!   `import L from "m"`, which binds the namespace too, row
//!   `default-import-namespace`) is no value: a member of it is only
//!   called (`L.f(…)`); `L` alone, `L.x` read or written, `new L.C()`
//!   and a static member of its class (`L.C.k(…)`) are STC0030, with
//!   upstream's messages (`infer/expr.rs`: `resolve_ident`,
//!   `infer_field_access`, `infer_call`). A namespace another module
//!   re-exports, imported by name, is one too; `L["m"]` is `L.m`. Types
//!   (`L.T`, `typeof L`, a class's `extends L.Base`) are not values and
//!   stay. An import that names a prelude namespace and binds nothing (row
//!   `prelude-import-noop`) is no namespace import, and one named as a
//!   prelude namespace (a named import of a class or enum too), or any
//!   import named `assert`, is STC0034, which upstream reads as the
//!   built-in (D-151); an import named as a value or type the prelude puts in scope
//!   (`console`, `Map`, `parseFloat`) is STC0035, upstream's duplicate
//!   declaration (D-152); a package module's
//!   export list that names one is STC0033 (upstream finds no such
//!   declaration of the module).
//! - A script has one module, so an export list (`export { main }`, with
//!   `from` or not; but `export {};`, which names nothing) or an
//!   `export * from` re-exports nothing: STC0031, upstream's
//!   `collect_exports` gate. `export` on a declaration stays, as upstream
//!   accepts it and ignores it in a script.
//! - A script declares nothing ambient: each `declare` is STC0032 (the
//!   operator's ruling O-86; a package compile accepts `declare` as the
//!   pin does).
//!
//! The command line checks files that import each other, as a package's
//! modules do, so the script rules are not its; it reports STC0030 and
//! STC0033 to STC0035 as it reports STC0027 (`command_line`).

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

use submilli_tsc_contract::compiler_error::CompilerFailure;
use submilli_tsc_contract::{Diagnostic, Severity};
use submilli_tsc_core::options::SubmilliScope;

use crate::ast::{Ast, is_expression_node, is_namespace_import, is_part_of_type_query};
use crate::checker::Checker;
use crate::checker::is_prelude_import_noop;
use crate::frontend::diagnosticwriter::FileLike;
use crate::modules::ModuleTable;
use crate::prelude::{Node, SignatureKind, SymbolFlags, SymbolId, SyntaxKind};
use crate::program::CheckerPool;
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::{Files, literal_text, text_of};

/// One finding of a rule: its file, its range in the program (from a
/// token's start), its message and its help.
pub(crate) struct Finding {
    pub(crate) root: Node,
    pub(crate) start: i32,
    pub(crate) end: i32,
    pub(crate) message: String,
    pub(crate) help: Vec<String>,
}

impl Finding {
    /// The contract's error of the finding, in the caller's file.
    fn diagnostic(&self, files: &Files<'_>) -> Result<Diagnostic, CompilerFailure> {
        Ok(Diagnostic {
            severity: Severity::Error,
            span: files.span(self.root, self.start, self.end)?,
            message: self.message.clone(),
            help: self.help.clone(),
            notes: Vec::new(),
        })
    }
}

/// What a compile is, for the rules that hold in one kind only.
#[derive(Clone, Copy)]
pub(crate) enum Compile<'t> {
    /// A script (an `infer*` script, `compile`'s, a package test): its
    /// rules are STC0031 and STC0032.
    Script,
    /// A package, whose modules `table` names: STC0033.
    Package(&'t ModuleTable),
}

/// The STC0030, STC0034 and STC0035 errors of the caller's sources, then, for a
/// script, its STC0031 and STC0032 errors, or, for a package, its modules'
/// STC0033 errors: the namespace members' first, by file and position, then
/// each file's other errors by rule and position.
///
/// # Errors
///
/// An internal failure when a finding's range is outside its file.
pub(crate) fn check(
    pool: &mut CheckerPool<'_>,
    files: &Files<'_>,
    scope: &SubmilliScope,
    compile: Compile<'_>,
) -> Result<Vec<Diagnostic>, CompilerFailure> {
    let ast = files.ast();
    let roots: Vec<Node> = files.roots().collect();
    let namespaces = namespace_members(pool, ast, &roots, scope);
    let mut found = namespaces.members;
    found.extend(namespaces.shadows);
    found.extend(namespaces.collisions);
    for root in &roots {
        match compile {
            Compile::Script => found.extend(script_rules(ast, *root)),
            Compile::Package(table) => {
                if let Some(module) = table.module(FileLike::Source(*root).file_name(ast)) {
                    found.extend(forgiven_exports(ast, *root, module.as_str(), scope));
                }
            }
        }
    }
    found
        .iter()
        .map(|finding| finding.diagnostic(files))
        .collect()
}

// ---- namespace-import-members ------------------------------------------

/// The import bindings of `root` that may name a namespace: each local name
/// of its top-level import declarations (a default, namespace or named
/// import; but a forgiven prelude import's), with its alias declaration
/// and, for a default or namespace import, the import's specifier (literal
/// text).
fn import_bindings(
    ast: &Ast,
    root: Node,
    scope: &SubmilliScope,
) -> BTreeMap<String, (Node, Option<String>)> {
    let mut found = BTreeMap::new();
    for statement in root.statements(ast).iter() {
        if statement.kind(ast) != SyntaxKind::ImportDeclaration
            || is_prelude_import_noop(ast, statement, scope)
        {
            continue;
        }
        let clause = statement.import_clause(ast);
        if clause.is_nil() {
            continue;
        }
        let specifier = || literal_text(statement.module_specifier(ast).text(ast));
        let mut add = |declaration: Node, specifier: Option<String>| {
            found
                .entry(text_of(declaration.name(ast).text(ast)))
                .or_insert((declaration, specifier));
        };
        if clause.name(ast).is_some() {
            add(clause, Some(specifier()));
        }
        let bindings = clause.named_bindings(ast);
        if bindings.is_nil() {
            continue;
        }
        if is_namespace_import(ast, bindings) {
            add(bindings, Some(specifier()));
        } else {
            for element in bindings.elements(ast).iter() {
                add(element, None);
            }
        }
    }
    found
}

/// Whether `symbol` is an external module: a source file's, or an ambient
/// module's of a string name.
fn is_external_module(checker: &Checker<'_>, ast: &Ast, symbol: SymbolId) -> bool {
    let data = checker.sym(symbol);
    data.flags.intersects(SymbolFlags::VALUE_MODULE)
        && data
            .declarations
            .iter()
            .any(|declaration| match declaration.kind(ast) {
                SyntaxKind::SourceFile => true,
                SyntaxKind::ModuleDeclaration => {
                    declaration.name(ast).kind(ast) == SyntaxKind::StringLiteral
                }
                _ => false,
            })
}

/// The findings of the namespaces of a compile's files.
pub(crate) struct NamespaceFindings {
    /// STC0030: a namespace's member read as a value.
    pub(crate) members: Vec<Finding>,
    /// STC0034: an import of a module, class or enum named as a prelude
    /// namespace, or an import named as an intrinsic call (`assert`).
    /// Upstream reads such a name as the built-in's wherever a member
    /// follows it, or a call (`infer_call`, `infer_field_access`:
    /// `shadows_namespace` looks at no namespace import, the intrinsic
    /// dispatch at no import), where the pin reads the import, which
    /// shadows the global: one program would mean two things (D-151).
    pub(crate) shadows: Vec<Finding>,
    /// STC0035: an import named as a value or type the prelude puts in
    /// scope, which upstream's `bind_named_import` and
    /// `bind_namespace_import` refuse as a duplicate declaration, where the
    /// pin's import shadows the global.
    pub(crate) collisions: Vec<Finding>,
}

/// One import binding of a file that binds something: its local name, its
/// alias declaration, the specifier of a default or namespace import, and
/// its alias's symbol and resolved target.
struct Resolved<'b> {
    name: &'b str,
    declaration: Node,
    specifier: Option<&'b str>,
    alias: SymbolId,
    target: SymbolId,
}

/// The STC0030, STC0034 and STC0035 findings of `roots` (see the module
/// documentation), each rule's in the order of `roots` and by position in
/// each. A binding is a namespace when its alias resolves to a module: a
/// namespace or default import, or a named import of a namespace another
/// module re-exports.
pub(crate) fn namespace_members(
    pool: &mut CheckerPool<'_>,
    ast: &Ast,
    roots: &[Node],
    scope: &SubmilliScope,
) -> NamespaceFindings {
    let checker = pool.checker();
    let mut findings = NamespaceFindings {
        members: Vec::new(),
        shadows: Vec::new(),
        collisions: Vec::new(),
    };
    for root in roots {
        let bindings = import_bindings(ast, *root, scope);
        // Each binding's alias resolved once; an unresolved one binds nothing
        // (the pin's TS2307 or TS2305).
        let resolved: Vec<Resolved<'_>> = bindings
            .iter()
            .filter_map(|(name, (declaration, specifier))| {
                let alias = checker.get_symbol_of_declaration(*declaration);
                let target = checker.resolve_alias(alias);
                (target != checker.unknown_symbol).then_some(Resolved {
                    name,
                    declaration: *declaration,
                    specifier: specifier.as_deref(),
                    alias,
                    target,
                })
            })
            .collect();
        let namespaces: Vec<&Resolved<'_>> = resolved
            .iter()
            .filter(|binding| is_external_module(checker, ast, binding.target))
            .collect();
        let mut collisions = prelude_collisions(checker, ast, *root, &resolved, scope);
        collisions.sort_by_key(|finding| finding.start);
        findings.collisions.extend(collisions);
        let mut shadows = prelude_namespace_shadows(checker, ast, *root, &resolved, scope);
        shadows.sort_by_key(|finding| finding.start);
        findings.shadows.extend(shadows);
        if namespaces.is_empty() {
            continue;
        }
        let mut members = member_misuses(checker, ast, *root, &namespaces);
        members.sort_by_key(|finding| finding.start);
        findings.members.extend(members);
    }
    findings
}

/// The STC0035 findings of `root`'s `bindings`: an import named as a value
/// or type the prelude puts in scope (upstream's `bind_named_import`,
/// `bind_named_relative_import` and `bind_namespace_import` refuse it as a
/// duplicate declaration, D-152).
fn prelude_collisions(
    checker: &Checker<'_>,
    ast: &Ast,
    root: Node,
    bindings: &[Resolved<'_>],
    scope: &SubmilliScope,
) -> Vec<Finding> {
    let mut found = Vec::new();
    for binding in bindings {
        let name = binding.name;
        let flags = checker.sym(binding.target).flags;
        let message = if binding.specifier.is_some() {
            scope.prelude_values.contains(name).then(|| {
                    format!(
                        "duplicate declaration of `{name}` (namespace import collides with an existing binding)"
                    )
                })
        } else if flags.intersects(SymbolFlags::CLASS | SymbolFlags::ENUM)
            && scope.prelude_types.contains(name)
        {
            // A declaration holds a class or an enum as a type upstream.
            Some(format!(
                "duplicate declaration of type `{name}` (import collides with an existing type)"
            ))
        } else if flags.intersects(SymbolFlags::VALUE) && scope.prelude_values.contains(name) {
            Some(format!(
                "duplicate declaration of `{name}` (import collides with an existing binding)"
            ))
        } else if flags.intersects(SymbolFlags::TYPE) && scope.prelude_types.contains(name) {
            Some(format!(
                "duplicate declaration of type `{name}` (import collides with an existing type)"
            ))
        } else {
            None
        };
        if let Some(message) = message {
            let local = binding.declaration.name(ast);
            found.push(Finding {
                root,
                start: get_token_pos_of_node(ast, local, root, false),
                end: local.end(ast),
                message,
                help: vec![format!(
                    "`{name}` is built in and every module sees it; bind the import to another name"
                )],
            });
        }
    }
    found
}

/// Upstream's intrinsic calls (`Intrinsic::from_name`), which its
/// `infer_call` dispatches before any import, as only a local shadows them.
const INTRINSIC_CALLS: [&str; 1] = ["assert"];

/// The global `undefined`, which upstream's `names_global_undefined` reads
/// unless a local or a `top_symbols` entry shadows it.
const GLOBAL_UNDEFINED: &str = "undefined";

/// The type names upstream's `resolve_annotation` resolves before its
/// types table (the primitives, keywords no import can bind, `Array` and
/// `Uint8Array`, which the prelude's types hold, and `ReadonlyArray`).
const BUILT_IN_TYPE_NAMES: [&str; 1] = ["ReadonlyArray"];

/// The STC0034 findings of `root`'s `bindings`: an import named as a
/// prelude namespace whose target is a value upstream keeps out of its
/// `top_symbols` (a module, a class, an enum: no function or variable, which
/// its `shadows_namespace` sees) or as `undefined`, a callable import named
/// as an intrinsic call, a value import of no type named as a prelude class,
/// and a type import named as a built-in type upstream resolves first.
/// Upstream reads such a name as the built-in's wherever a member follows
/// it, or a call (D-151).
fn prelude_namespace_shadows(
    checker: &mut Checker<'_>,
    ast: &Ast,
    root: Node,
    bindings: &[Resolved<'_>],
    scope: &SubmilliScope,
) -> Vec<Finding> {
    let callable: Vec<bool> = bindings
        .iter()
        .map(|binding| {
            INTRINSIC_CALLS.contains(&binding.name) && {
                let flags = checker.sym(binding.target).flags;
                flags.intersects(SymbolFlags::FUNCTION)
                    || flags.intersects(SymbolFlags::VARIABLE) && {
                        let ty = checker.get_type_of_symbol(binding.target);
                        !checker
                            .get_signatures_of_type(ty, SignatureKind::CALL)
                            .is_empty()
                    }
            }
        })
        .collect();
    let finding = |binding: &Resolved<'_>, message: String| {
        let name = binding.name;
        let local = binding.declaration.name(ast);
        Finding {
            root,
            start: get_token_pos_of_node(ast, local, root, false),
            end: local.end(ast),
            message,
            help: vec![format!(
                "`{name}` is built in and every module sees it; bind the import to another name"
            )],
        }
    };
    let namespace_shadows = bindings
        .iter()
        .filter(|binding| {
            let flags = checker.sym(binding.target).flags;
            let shadows = flags.intersects(SymbolFlags::VALUE)
                && !flags.intersects(SymbolFlags::FUNCTION | SymbolFlags::VARIABLE);
            // A name the prelude also holds as a value collides (STC0035),
            // as upstream refuses that binding first.
            let built_in =
                scope.prelude_namespaces.contains(binding.name) || binding.name == GLOBAL_UNDEFINED;
            shadows && built_in && !scope.prelude_values.contains(binding.name)
        })
        .map(|binding| {
            let name = binding.name;
            let message = if binding.specifier.is_some() {
                format!("the namespace import `{name}` hides the built-in `{name}`")
            } else {
                format!("the import `{name}` hides the built-in `{name}`")
            };
            finding(binding, message)
        });
    // Only a callable binding (a function, or a variable of a function's
    // type) is called both ways; the pin rejects a call of anything else.
    let call_shadows = bindings
        .iter()
        .zip(callable)
        .filter(|(_, callable)| *callable)
        .map(|(binding, _)| binding)
        .map(|binding| {
            let name = binding.name;
            finding(
                binding,
                format!("the import `{name}` hides the built-in `{name}`"),
            )
        });
    // A value of no type meaning named as a prelude class: upstream's `new`
    // and `instanceof` read the class (`infer_new`, `infer_instanceof` look
    // the name up as a type first), the pin the value. One of a type meaning
    // too collides as a type (STC0035).
    let class_shadows = bindings
        .iter()
        .filter(|binding| {
            let flags = checker.sym(binding.target).flags;
            flags.intersects(SymbolFlags::VALUE)
                && !flags.intersects(SymbolFlags::TYPE)
                && scope.prelude_classes.contains(binding.name)
                && !scope.prelude_values.contains(binding.name)
        })
        .map(|binding| {
            let name = binding.name;
            let message = if binding.specifier.is_some() {
                format!("the namespace import `{name}` hides the built-in `{name}`")
            } else {
                format!("the import `{name}` hides the built-in `{name}`")
            };
            finding(binding, message)
        });
    // A type named as one upstream's `resolve_annotation` reads before its
    // types table (`ReadonlyArray`, as `readonly T[]`), whatever the import
    // binds.
    let type_shadows = bindings
        .iter()
        .filter(|binding| {
            checker
                .sym(binding.target)
                .flags
                .intersects(SymbolFlags::TYPE)
                && BUILT_IN_TYPE_NAMES.contains(&binding.name)
        })
        .map(|binding| {
            let name = binding.name;
            finding(
                binding,
                format!("the import `{name}` hides the built-in `{name}`"),
            )
        });
    namespace_shadows
        .chain(call_shadows)
        .chain(class_shadows)
        .chain(type_shadows)
        .collect()
}

/// The STC0030 findings of `root`: each reference to one of `namespaces`
/// that reads it, or one of its members, as a value ([`misuse`]).
fn member_misuses(
    checker: &mut Checker<'_>,
    ast: &Ast,
    root: Node,
    namespaces: &[&Resolved<'_>],
) -> Vec<Finding> {
    let names: BTreeSet<&str> = namespaces.iter().map(|binding| binding.name).collect();
    let specifiers: BTreeMap<SymbolId, Option<&str>> = namespaces
        .iter()
        .map(|binding| (binding.alias, binding.specifier))
        .collect();
    let mut found = Vec::new();
    // An explicit stack: a source nests as deep as the parser allows.
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        node.for_each_child(ast, |child| {
            stack.push(child);
            false
        });
        if node.kind(ast) != SyntaxKind::Identifier
            || !names.contains(text_of(node.text(ast)).as_str())
        {
            continue;
        }
        let parent = node.parent(ast);
        let symbol = if parent.kind(ast) == SyntaxKind::ShorthandPropertyAssignment
            && parent.name(ast) == node
        {
            checker.get_shorthand_assignment_value_symbol(parent)
        } else if is_value_reference(ast, node) {
            checker.get_symbol_at_location(node, true)
        } else {
            continue;
        };
        let Some(specifier) = specifiers.get(&symbol).copied() else {
            continue;
        };
        let mut is_class = |name: Node| {
            let member = checker.get_symbol_at_location(name, true);
            // A member the module does not export has no symbol (the pin's
            // TS2339).
            if member.is_nil() {
                return false;
            }
            let member = if checker.sym(member).flags.intersects(SymbolFlags::ALIAS) {
                checker.resolve_alias(member)
            } else {
                member
            };
            checker.sym(member).flags.intersects(SymbolFlags::CLASS)
        };
        if let Some(finding) = misuse(ast, root, node, specifier, &mut is_class) {
            found.push(finding);
        }
    }
    found
}

/// Whether the identifier `node` reads a value: an expression, but no name
/// of a property access, no part of a type query (`typeof L`), no class's
/// heritage (`extends L.Base`) and no right of `instanceof` (`x instanceof
/// L.C`), which upstream reads as types.
fn is_value_reference(ast: &Ast, node: Node) -> bool {
    let parent = node.parent(ast);
    if parent.kind(ast) == SyntaxKind::PropertyAccessExpression && parent.name(ast) == node {
        return false;
    }
    if !is_expression_node(ast, node) || is_part_of_type_query(ast, node) {
        return false;
    }
    // Upstream's type annotations drop parentheses
    // (`parse_grouped_type_annotation`).
    let mut chain = node;
    let mut ancestor = parent;
    while matches!(
        ancestor.kind(ast),
        SyntaxKind::PropertyAccessExpression | SyntaxKind::ParenthesizedExpression
    ) {
        chain = ancestor;
        ancestor = ancestor.parent(ast);
    }
    let heritage = ancestor.kind(ast) == SyntaxKind::ExpressionWithTypeArguments
        && ancestor.parent(ast).kind(ast) == SyntaxKind::HeritageClause;
    // Upstream's parser reads the right of `instanceof` as a type annotation
    // (`ExprKind::InstanceOf { value, ty }`).
    let instanceof = ancestor.kind(ast) == SyntaxKind::BinaryExpression
        && ancestor.operator_token(ast).kind(ast) == SyntaxKind::InstanceOfKeyword
        && ancestor.right(ast) == chain;
    !(heritage || instanceof)
}

/// A member access `access` of `receiver`, as upstream reads one: a
/// property access (`L.m`), or an element access of a string literal or a
/// template of no substitution (`L["m"]`, ``L[`m`]``,
/// `string_key_callee_as_field`, `infer_index_access`), with no
/// `?.`: the member's name, and its node.
fn member_of(ast: &Ast, access: Node, receiver: Node) -> Option<(String, Node)> {
    match access.kind(ast) {
        SyntaxKind::PropertyAccessExpression
            if access.expression(ast) == receiver && access.question_dot_token(ast).is_nil() =>
        {
            let name = access.name(ast);
            Some((text_of(name.text(ast)), name))
        }
        SyntaxKind::ElementAccessExpression
            if access.expression(ast) == receiver && access.question_dot_token(ast).is_nil() =>
        {
            // Upstream's parser reads a template of no substitution as a
            // string (`ExprKind::String`).
            let key = access.argument_expression(ast);
            matches!(
                key.kind(ast),
                SyntaxKind::StringLiteral | SyntaxKind::NoSubstitutionTemplateLiteral
            )
            .then(|| (literal_text(key.text(ast)), key))
        }
        _ => None,
    }
}

/// The misuse the reference `namespace` (an identifier naming a namespace)
/// makes, if any (upstream's `infer_call`, `infer_field_access`,
/// `infer_optional_chain` and `resolve_ident`): none for a plain call of a
/// member (`L.f(…)`, `L["f"](…)`); a static member of a class member
/// (`L.C.k(…)`, `is_class` telling a class) at the static's name; any
/// other use of a member at the member access, but an optional call of one
/// (`L.f?.()`), whose chain reads `L` itself; any other use at the
/// namespace's name. `module` is the specifier of the namespace's import,
/// which the static's help names (a placeholder for a re-exported one).
fn misuse(
    ast: &Ast,
    root: Node,
    namespace: Node,
    module: Option<&str>,
    is_class: &mut impl FnMut(Node) -> bool,
) -> Option<Finding> {
    let name = text_of(namespace.text(ast));
    let start = |node: Node| get_token_pos_of_node(ast, node, root, false);
    let bare = || Finding {
        root,
        start: start(namespace),
        end: namespace.end(ast),
        message: format!("namespace `{name}` cannot be used as a value"),
        help: vec![NAMESPACE_HELP.to_string()],
    };
    let access = namespace.parent(ast);
    let Some((member_text, member_name)) = member_of(ast, access, namespace) else {
        return Some(bare());
    };
    let outer = access.parent(ast);
    if outer.kind(ast) == SyntaxKind::CallExpression && outer.expression(ast) == access {
        return outer.question_dot_token(ast).is_some().then(bare);
    }
    if access.kind(ast) == SyntaxKind::PropertyAccessExpression
        && let Some((static_text, static_name)) = member_of(ast, outer, access)
        && is_plain_call_of(ast, outer.parent(ast), outer)
        && is_class(member_name)
    {
        return Some(Finding {
            root,
            start: start(static_name),
            end: static_name.end(ast),
            message: "static members are not accessible through a namespace import".to_string(),
            help: vec![format!(
                "import the class directly: `import {{ {member_text} }} from \"{}\"; {member_text}.{static_text}(…)`",
                module.unwrap_or("<pkg>")
            )],
        });
    }
    Some(Finding {
        root,
        start: start(namespace),
        end: access.end(ast),
        message: format!("namespace member `{name}.{member_text}` is only valid in call position"),
        help: vec![format!(
            "to bind it as a value, use `import {{ {member_text} }} from \"<pkg>\";`"
        )],
    })
}

/// Upstream's help of a namespace used as a value (`resolve_ident`), its
/// placeholders kept.
const NAMESPACE_HELP: &str = "access a member via `<name>.<export>(…)`, or use a named import: `import { <export> } from \"<pkg>\";`";

/// Whether `call` is a call (no `?.`) of `callee`.
fn is_plain_call_of(ast: &Ast, call: Node, callee: Node) -> bool {
    call.kind(ast) == SyntaxKind::CallExpression
        && call.expression(ast) == callee
        && call.question_dot_token(ast).is_nil()
}

// ---- prelude-import-noop: a forgiven import is no export ----------------

/// The STC0033 findings of the package module `root`, whose module is
/// `module`: each name of its top-level export lists (no `from`) that a
/// forgiven prelude import binds, which upstream's
/// `resolve_package_export_statements` does not find among the module's
/// declarations, as the import binds nothing (row `prelude-import-noop`).
pub(crate) fn forgiven_exports(
    ast: &Ast,
    root: Node,
    module: &str,
    scope: &SubmilliScope,
) -> Vec<Finding> {
    let mut forgiven = BTreeSet::new();
    for statement in root.statements(ast).iter() {
        if statement.kind(ast) != SyntaxKind::ImportDeclaration
            || !is_prelude_import_noop(ast, statement, scope)
        {
            continue;
        }
        let clause = statement.import_clause(ast);
        if clause.name(ast).is_some() {
            forgiven.insert(text_of(clause.name(ast).text(ast)));
        }
        let bindings = clause.named_bindings(ast);
        if bindings.is_some() && is_namespace_import(ast, bindings) {
            forgiven.insert(text_of(bindings.name(ast).text(ast)));
        } else if bindings.is_some() {
            for element in bindings.elements(ast).iter() {
                forgiven.insert(text_of(element.name(ast).text(ast)));
            }
        }
    }
    let mut found = Vec::new();
    if forgiven.is_empty() {
        return found;
    }
    for statement in root.statements(ast).iter() {
        if statement.kind(ast) != SyntaxKind::ExportDeclaration
            || statement.module_specifier(ast).is_some()
        {
            continue;
        }
        let clause = statement.export_clause(ast);
        if clause.is_nil() || clause.kind(ast) != SyntaxKind::NamedExports {
            continue;
        }
        for element in clause.elements(ast).iter() {
            let property = element.property_name(ast);
            let local = if property.is_some() {
                property
            } else {
                element.name(ast)
            };
            let name = text_of(local.text(ast));
            if forgiven.contains(&name) {
                found.push(Finding {
                    root,
                    start: get_token_pos_of_node(ast, local, root, false),
                    end: local.end(ast),
                    message: format!("module `{module}` does not export `{name}`"),
                    help: vec![format!(
                        "`{name}` is built in: every module sees it without an import, which binds nothing to export; remove it from the export list"
                    )],
                });
            }
        }
    }
    found
}

// ---- script-export and ambient-declarations ----------------------------

/// The STC0031 and STC0032 findings of the script `root`, by position.
fn script_rules(ast: &Ast, root: Node) -> Vec<Finding> {
    let mut found = Vec::new();
    for statement in root.statements(ast).iter() {
        if statement.kind(ast) != SyntaxKind::ExportDeclaration {
            continue;
        }
        let clause = statement.export_clause(ast);
        // `export {};` re-exports nothing; upstream's parser rejects an
        // empty list in any source (I-060). `export * from`, which upstream's
        // parser rejects too, re-exports a module from a script, which has
        // no importer.
        let named = clause.is_some() && clause.kind(ast) == SyntaxKind::NamedExports;
        let re_exports = if named {
            !clause.elements(ast).is_empty() || statement.module_specifier(ast).is_some()
        } else {
            statement.module_specifier(ast).is_some()
        };
        if re_exports {
            found.push(Finding {
                root,
                start: get_token_pos_of_node(ast, statement, root, false),
                end: statement.end(ast),
                message: "`export { … }` re-exports are only valid in multi-file packages"
                    .to_string(),
                help: vec![
                    "this package has a single module; mark the declaration itself (`export function`, `export const`, …) instead"
                        .to_string(),
                ],
            });
        }
    }
    // An explicit stack: a source nests as deep as the parser allows.
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        node.for_each_child(ast, |child| {
            stack.push(child);
            false
        });
        if node.kind(ast) == SyntaxKind::DeclareKeyword {
            found.push(Finding {
                root,
                start: get_token_pos_of_node(ast, node, root, false),
                end: node.end(ast),
                message: "`declare` is not allowed in a script".to_string(),
                help: vec![
                    "`declare` describes what something else provides, and nothing provides a script's: give the declaration its value without `declare`, or remove an ambient block (`declare global`, `declare module`)"
                        .to_string(),
                ],
            });
        }
    }
    found.sort_by_key(|finding| finding.start);
    found
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests;
