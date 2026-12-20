//! A write to a built-in namespace's member (the operator's O-151, D-410;
//! INT-054): a rule of the layer after the check (D-231), which only adds
//! its errors (STC0038) in `submilli` mode, each with its repair.
//!
//! Submilli's built-in namespace objects are read-only (row
//! `builtin-namespace-write`): `Math`, `Temporal` and `Temporal.Now` (the
//! global scope's namespaces, which the rendered global file declares as
//! `declare namespace`), `JSON` (the internal file's object of the
//! intrinsics) and `console` (the prelude's value). TypeScript accepts a
//! write to one's member where the lib declares it writable (`Math.floor
//! = f`, `console.log = f`); JavaScript replaces the property. The rule
//! rejects, where the receiver is the namespace object itself (named
//! through parentheses, commas, `!`, `satisfies` or a cast to its own
//! type, or through `const` aliases of it, `const m = Math`), or where the
//! checker types the receiver as the namespace's type, as written or
//! through what it names, a type parameter's base constraint or a union's
//! or intersection's member ("where the checker sees the namespace's
//! type", the row's words: a `let`, a parameter, a
//! conditional or an element that may hold `console`, and a program's own
//! value of that type, named in the message as such, D-433):
//!
//! - a write of a member the namespace declares: an assignment, a
//!   compound or logical assignment, `++` and `--`, a destructuring
//!   assignment's or a `for…in`/`for…of` loop's target (TypeScript's
//!   assignment targets), at the member;
//! - `Object.assign` whose target, its first argument, is such a value,
//!   at the namespace.
//!
//! What it does not own: what the pin rejects of the same writes, where it
//! adds nothing (a member no namespace declares, TS2339 and TS7053; a
//! `const` member, `Math.PI = 3`, and `JSON.parse`, TS2540; a `delete` of
//! a member, which no namespace declares optional, TS2790); a write the
//! pin rejects for its value's type is both the pin's error and the
//! rule's (`Math.floor++`, TS2356); a value the checker types otherwise (`(Math as any).x = 1`, whose `any`
//! is row `no-any`'s); a package's namespace binding (`import * as kit`),
//! whose members TypeScript keeps read-only (an import); and the lowering's
//! refusal of a namespace read as a value (CD-018, rejected for now,
//! D-411), which a write's error covers (`lowering::members`).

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

use crate::diagnostic::{Diagnostic, Stc};
use rustc_hash::{FxHashMap, FxHashSet};
use submilli_front_end::compiler_error::CompilerFailure;

use crate::ast::Ast;
use crate::ast::skip_parentheses;
use crate::global_scope::{GLOBALS_FILE, LIBRARY_DIRECTORY};
use crate::prelude::{Checker, Node, SymbolFlags, SymbolId, SyntaxKind, TypeFlags, TypeId};
use crate::program::{self, CheckerPool, Program};
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::{Files, literal_text, text_of};

/// The STC0038 errors of the caller's sources, in the caller's order and
/// by position in each.
///
/// # Errors
///
/// An internal failure when a finding's range is outside its file.
pub(crate) fn check(
    program: &Program,
    pool: &mut CheckerPool<'_>,
    files: &Files<'_>,
) -> Result<Vec<Diagnostic>, CompilerFailure> {
    let ast = program.ast();
    let checker = pool.checker();
    checker.begin_query();
    let globals_file =
        program::get_source_file(program, &format!("{LIBRARY_DIRECTORY}/{GLOBALS_FILE}"));
    // (Defences, each `None` never in `submilli` mode, whose program has
    // the rendered global file, the intrinsics' `JSON`, the prelude's
    // `console` and `Object`: a missing one makes no namespace.)
    let globals_file = (!globals_file.is_nil()).then_some(globals_file);
    let json = global_value(checker, "JSON");
    let console = global_value(checker, "console");
    let object_assign = global_value(checker, "Object").and_then(|object| {
        let object = checker.get_type_of_symbol(object);
        let assign = checker.get_property_of_type_exported(object, "assign");
        (!assign.is_nil()).then_some(assign)
    });
    let json_type = json.map(|json| checker.get_type_of_symbol(json));
    let console_type = console.map(|console| checker.get_type_of_symbol(console));
    let mut rules = Rules {
        checker,
        ast,
        globals_file,
        json,
        console,
        json_type,
        console_type,
        object_assign,
        resolved: FxHashMap::default(),
        typed: FxHashMap::default(),
    };
    let mut diagnostics = Vec::new();
    for root in files.roots() {
        let mut found: Vec<(i32, i32, Finding)> = Vec::new();
        // An explicit stack: a source nests as deep as the parser allows.
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
            if let Some((at, finding)) = rules.finding(node) {
                found.push((
                    get_token_pos_of_node(ast, at, root, false),
                    at.end(ast),
                    finding,
                ));
            }
        }
        found.sort_by_key(|(start, end, _)| (*start, *end));
        for (start, end, finding) in found {
            let (message, help) = finding.message();
            diagnostics.push(
                Diagnostic::stc(
                    Stc::BuiltinNamespaceWrite,
                    files.span(root, start, end)?,
                    message,
                )
                .with_note(help),
            );
        }
    }
    Ok(diagnostics)
}

/// The global value `name` of the program (`Object`), where it has one.
pub(crate) fn global_value(checker: &mut Checker<'_>, name: &str) -> Option<SymbolId> {
    let symbol = checker.get_global_symbol_exported(name, SymbolFlags::VALUE, None);
    (!symbol.is_nil()).then_some(symbol)
}

/// A built-in namespace object.
#[derive(Clone)]
enum Namespace {
    /// A `declare namespace` of the global file, by its dotted names.
    Global(String),
    /// The intrinsics' object.
    Json,
    /// The prelude's `console`, whose members are its own enumerable
    /// properties.
    Console,
}

impl Namespace {
    /// Its name as the program writes it.
    fn name(&self) -> &str {
        match self {
            Self::Global(name) => name,
            Self::Json => "JSON",
            Self::Console => "console",
        }
    }
}

/// A write the rule rejects.
enum Finding {
    /// A write of the member `member` (its access after the namespace's
    /// name, `.floor` or `[0]`, where the access names it by an identifier
    /// or a literal) of the namespace `namespace`, reached `through`.
    Write {
        namespace: Namespace,
        member: Option<String>,
        through: Through,
    },
    /// `Object.assign` onto the namespace `namespace`, reached `through`.
    Assign {
        namespace: Namespace,
        through: Through,
    },
}

/// How a write's receiver reaches the namespace.
enum Through {
    /// The namespace itself or a `const` alias of it.
    Itself,
    /// A value the checker types as the namespace's, which may hold it
    /// (its name where it is one as written).
    Type(Option<String>),
}

impl Finding {
    /// The error's message and its help, the repair.
    fn message(&self) -> (String, String) {
        match self {
            Self::Write {
                namespace,
                member,
                through: Through::Itself,
            } => {
                let copies = copies_nothing(namespace);
                let namespace = namespace.name();
                let (written, repair) = match member {
                    Some(member) => (
                        format!("`{namespace}{member}` is written"),
                        format!(
                            "declare a function or an object of the program's own and use it where `{namespace}{member}` was"
                        ),
                    ),
                    None => (
                        format!("a member of `{namespace}` is written"),
                        format!(
                            "declare an object of the program's own and use it where `{namespace}` was"
                        ),
                    ),
                };
                (
                    format!(
                        "{written}, but Submilli's built-in namespace `{namespace}` is read-only"
                    ),
                    format!("{repair}{copies}"),
                )
            }
            Self::Write {
                namespace,
                member,
                through: Through::Type(value),
            } => {
                let namespace = namespace.name();
                let (written, subject) = match (value, member) {
                    (Some(value), Some(member)) => (
                        format!("`{value}{member}` is written"),
                        format!("`{value}`"),
                    ),
                    (Some(value), None) => (
                        format!("a member of `{value}` is written"),
                        format!("`{value}`"),
                    ),
                    (None, _) => (
                        "a member of a value is written".to_string(),
                        "the value".to_string(),
                    ),
                };
                (
                    format!(
                        "{written}, and {subject} has the type of Submilli's built-in namespace `{namespace}`, which is read-only"
                    ),
                    type_repair(namespace),
                )
            }
            Self::Assign {
                namespace,
                through: Through::Itself,
            } => {
                let copies = copies_nothing(namespace);
                let namespace = namespace.name();
                (
                    format!(
                        "`Object.assign` writes members of `{namespace}`, but Submilli's built-in namespace `{namespace}` is read-only"
                    ),
                    format!(
                        "assign onto an object of the program's own instead, such as `Object.assign({{}}, …)`{copies}"
                    ),
                )
            }
            Self::Assign {
                namespace,
                through: Through::Type(value),
            } => {
                let namespace = namespace.name();
                let target = value
                    .as_ref()
                    .map_or_else(|| "a value".to_string(), |value| format!("`{value}`"));
                (
                    format!(
                        "`Object.assign` writes members of {target}, which has the type of Submilli's built-in namespace `{namespace}`, which is read-only"
                    ),
                    type_repair(namespace),
                )
            }
        }
    }
}

/// The repair of a write through a value of the namespace `namespace`'s
/// type, which may hold the namespace or an object of the program's own.
fn type_repair(namespace: &str) -> String {
    format!(
        "where it holds `{namespace}`, declare a function or an object of the program's own and use it instead; where it holds an object of the program's own, give the object a type of its own rather than `{namespace}`'s"
    )
}

/// The help's clause on copying the namespace `namespace` by a spread,
/// which copies nothing of a namespace's object (its members are not
/// enumerable); `console`'s members are, so it has none.
fn copies_nothing(namespace: &Namespace) -> String {
    let namespace = match namespace {
        Namespace::Console => return String::new(),
        Namespace::Global(_) | Namespace::Json => namespace.name(),
    };
    format!(
        " (`{{ ...{namespace} }}` copies nothing, as a built-in namespace's members are not enumerable)"
    )
}

/// The rule over one program's check.
struct Rules<'c, 'a, 's> {
    checker: &'c mut Checker<'a>,
    ast: &'s Ast,
    /// The rendered file of the global declarations, whose `declare
    /// namespace`s are the global scope's.
    globals_file: Option<Node>,
    /// The global values `JSON` and `console`, and their types.
    json: Option<SymbolId>,
    console: Option<SymbolId>,
    json_type: Option<TypeId>,
    console_type: Option<TypeId>,
    /// The global `Object`'s `assign`, which writes its target.
    object_assign: Option<SymbolId>,
    /// The built-in namespace each symbol a receiver resolved to names,
    /// itself or through `const` aliases ([`Self::namespace_of_symbol`]),
    /// each resolved once.
    resolved: FxHashMap<SymbolId, Option<Namespace>>,
    /// The built-in namespace each receiver's type is or may hold
    /// ([`Self::namespace_of_type`]), each asked once.
    typed: FxHashMap<TypeId, Option<Namespace>>,
}

impl Rules<'_, '_, '_> {
    /// The finding at `node`, with the node it is at.
    fn finding(&mut self, node: Node) -> Option<(Node, Finding)> {
        let ast = self.ast;
        match node.kind(ast) {
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
                if crate::ast::is_assignment_target(ast, node) =>
            {
                let (_, namespace, through) = self.namespace_of(node.expression(ast))?;
                // A member the namespace does not declare is the pin's error
                // (TS2339, TS7053), and one TypeScript keeps read-only too
                // (TS2540).
                let (members, generic) = self.written_members(node)?;
                // The pin reports a readonly member of a key it checks
                // (TS2540); it checks none of a type parameter's key, whose
                // write TypeScript accepts whatever its members are.
                if !generic
                    && members
                        .iter()
                        .any(|member| self.checker.is_readonly_symbol_exported(*member))
                {
                    return None;
                }
                let member = member_name(ast, node);
                Some((
                    node,
                    Finding::Write {
                        namespace,
                        member,
                        through,
                    },
                ))
            }
            SyntaxKind::CallExpression if self.is_object_assign(node.expression(ast)) => {
                let target = node.arguments(ast).iter().next()?;
                if target.kind(ast) == SyntaxKind::SpreadElement {
                    return None;
                }
                // (At the namespace itself, where the lowering's refusal
                // of it as a value is: `Object.assign((0, JSON), {})`.)
                let (at, namespace, through) = self.namespace_of(target)?;
                Some((at, Finding::Assign { namespace, through }))
            }
            _ => None,
        }
    }

    /// The members the written access `node` writes ([`written_members`]).
    fn written_members(&mut self, node: Node) -> Option<(Vec<SymbolId>, bool)> {
        written_members(self.checker, self.ast, node, Missing::Stops)
    }

    /// The symbol the checker resolved the expression `node` to
    /// ([`resolved_symbol`]).
    fn symbol_of(&mut self, node: Node) -> Option<SymbolId> {
        resolved_symbol(self.checker, node)
    }

    /// Whether `callee` is the global `Object`'s `assign`: the member
    /// itself (by its name or a literal key, through what names a value,
    /// [`Self::named_operand`]), or a value the checker types as that
    /// method's own type (`const a = Object.assign`, a `let`, a parameter
    /// of `typeof Object.assign`), whose symbol is the member.
    fn is_object_assign(&mut self, callee: Node) -> bool {
        // A defence: the prelude declares `Object` and its `assign`.
        let Some(assign) = self.object_assign else {
            return false;
        };
        let callee = self.named_operand(callee);
        if self.symbol_of(callee) == Some(assign) {
            return true;
        }
        let ty = self
            .checker
            .typed_facts()
            .expression(callee)
            .map(|facts| facts.ty);
        // (A defence: a recorded callee has a type.)
        ty.is_some_and(|ty| !ty.is_nil() && self.checker.ty(ty).symbol == assign)
    }

    /// The built-in namespace object the expression `receiver` is or may
    /// be (`Math`, `Temporal.Now`, `JSON`, `console`), with the node that
    /// names it and how: the namespace itself, through parentheses, a
    /// comma's right operand, `!`, `satisfies` and a cast to its own type
    /// ([`Self::named_operand`]) or through `const` aliases of it (`const m
    /// = Math`); or a value the checker types as the namespace's
    /// (`Through::Type`: a parameter of `typeof Math` or `Console`, a
    /// `let`, an element, which may hold it; "where the checker sees the
    /// namespace's type", the row's words, D-433). `None` for any other.
    fn namespace_of(&mut self, receiver: Node) -> Option<(Node, Namespace, Through)> {
        let ast = self.ast;
        let at = self.named_operand(receiver);
        if let Some(symbol) = self.symbol_of(at)
            && let Some(name) = self.namespace_of_symbol(symbol)
        {
            return Some((at, name, Through::Itself));
        }
        // The type of the receiver as written and of each expression it
        // names (`c!` of a `Console | undefined` is `Console`; a defence: the
        // checker records each, with a type).
        let mut step = Some(receiver);
        let mut name = None;
        // Down the source: bounded by its size.
        while let Some(node) = step {
            let ty = self
                .checker
                .typed_facts()
                .expression(node)
                .map(|facts| facts.ty);
            if let Some(ty) = ty
                && let Some(found) = self.namespace_of_type(ty)
            {
                name = Some(found);
                break;
            }
            step = self.named_step(node);
        }
        let name = name?;
        // The value is named in the message only by a name as written.
        let value = (at.kind(ast) == SyntaxKind::Identifier).then(|| text_of(at.text(ast)));
        Some((at, name, Through::Type(value)))
    }

    /// The built-in namespace `symbol` is, or is a `const` alias of (its
    /// declaration's initializer, through what names a value, as
    /// [`Self::namespace_of`] reads it): its name. Each symbol of a chain
    /// of aliases is resolved once ([`Rules::resolved`]): the walk is
    /// bounded by the program's declarations.
    fn namespace_of_symbol(&mut self, symbol: SymbolId) -> Option<Namespace> {
        let ast = self.ast;
        // The chain of aliases up to a symbol resolved before or a built-in
        // or no alias.
        let mut chain: Vec<SymbolId> = Vec::new();
        // The symbols of the chain, which a cycle of aliases meets again (a
        // `const a: typeof Math = a`, the pin's error).
        let mut on_chain: FxHashSet<SymbolId> = FxHashSet::default();
        let mut at = symbol;
        let found = loop {
            if let Some(found) = self.resolved.get(&at) {
                break found.clone();
            }
            if !on_chain.insert(at) {
                break None;
            }
            chain.push(at);
            if Some(at) == self.json {
                break Some(Namespace::Json);
            }
            if Some(at) == self.console {
                break Some(Namespace::Console);
            }
            if let Some(name) = self.global_namespace_name(at) {
                break Some(Namespace::Global(name));
            }
            let declaration = self.checker.sym(at).value_declaration;
            if declaration.is_nil()
                || declaration.kind(ast) != SyntaxKind::VariableDeclaration
                || !crate::ast::is_var_const(ast, declaration)
                || declaration.initializer(ast).is_nil()
            {
                break None;
            }
            let initializer = self.named_operand(declaration.initializer(ast));
            match self.symbol_of(initializer) {
                Some(next) => at = next,
                None => break None,
            }
        };
        for resolved in chain {
            self.resolved.insert(resolved, found.clone());
        }
        found
    }

    /// The expression `node` names, as a member's receiver names it: through
    /// parentheses, a comma's right operand, `!`, `satisfies` and a cast
    /// whose checker type is its operand's. Bounded by the source's size.
    fn named_operand(&mut self, node: Node) -> Node {
        let mut at = node;
        while let Some(next) = self.named_step(at) {
            at = next;
        }
        at
    }

    /// The expression `node` names in one step of [`Self::named_operand`]
    /// (`call_like::named_step`), or `None` where it is no wrapper.
    fn named_step(&mut self, node: Node) -> Option<Node> {
        crate::call_like::named_step(self.checker, self.ast, node).map(|step| step.named())
    }

    /// The built-in namespace whose type `ty` is or may hold: the type of
    /// a namespace object, or a type parameter whose base constraint, or
    /// a union or an intersection a member of which, is one (`T extends
    /// Console`, `Console | { log: … }`). Each type is asked once.
    fn namespace_of_type(&mut self, ty: TypeId) -> Option<Namespace> {
        if let Some(found) = self.typed.get(&ty) {
            return found.clone();
        }
        let found = self.namespace_in_type(ty);
        self.typed.insert(ty, found.clone());
        found
    }

    /// [`Self::namespace_of_type`], unmemoized.
    fn namespace_in_type(&mut self, ty: TypeId) -> Option<Namespace> {
        let mut pending = vec![ty];
        let mut seen: FxHashSet<TypeId> = FxHashSet::default();
        // Bounded by the types the program has, each asked once.
        while let Some(ty) = pending.pop() {
            if ty.is_nil() || !seen.insert(ty) {
                continue;
            }
            if Some(ty) == self.json_type {
                return Some(Namespace::Json);
            }
            if Some(ty) == self.console_type {
                return Some(Namespace::Console);
            }
            let symbol = self.checker.ty(ty).symbol;
            if let Some(name) = self.global_namespace_name(symbol) {
                return Some(Namespace::Global(name));
            }
            let flags = self.checker.ty(ty).flags;
            if flags.intersects(TypeFlags::UNION_OR_INTERSECTION) {
                pending.extend(self.checker.ty(ty).types().iter().copied());
            } else if flags.intersects(TypeFlags::TYPE_PARAMETER) {
                self.checker.begin_query();
                pending.push(self.checker.get_base_constraint_of_type_exported(ty));
            }
        }
        None
    }

    /// The dotted name of `symbol` where it is a namespace the global
    /// file declares (`Temporal.Now`): a value of a namespace whose
    /// declarations are all in that file; `None` for any other.
    fn global_namespace_name(&self, symbol: SymbolId) -> Option<String> {
        let ast = self.ast;
        let globals_file = self.globals_file?;
        if symbol.is_nil() {
            return None;
        }
        let mut names = Vec::new();
        let mut at = symbol;
        // Up the namespaces around it: bounded by the file's nesting,
        // which the global scope's limits bound.
        while !at.is_nil() {
            let entry = self.checker.sym(at);
            if !entry.flags.intersects(SymbolFlags::VALUE_MODULE) {
                break;
            }
            let declared_there = !entry.declarations.is_empty()
                && entry.declarations.iter().all(|declaration| {
                    declaration.kind(ast) == SyntaxKind::ModuleDeclaration
                        && crate::ast::get_source_file_of_node(ast, *declaration) == globals_file
                });
            if !declared_there {
                break;
            }
            names.push(text_of(ast.names.text(&entry.name)));
            at = entry.parent;
        }
        if names.is_empty() {
            return None;
        }
        names.reverse();
        Some(names.join("."))
    }
}

/// The member the access `node` writes, as its access after the
/// namespace's name: a property access's name (`.floor`), or an element
/// access's string or number literal key (`.abs` where it is an
/// identifier's name, else `["a b"]`, `[0]`: a defence, as the global
/// scope's namespaces declare members of identifiers' names, and a member
/// they do not declare is the pin's error, where the rule adds none);
/// `None` for any other key (`Math[k]`, whose name the key's value is).
fn member_name(ast: &Ast, node: Node) -> Option<String> {
    if node.kind(ast) == SyntaxKind::PropertyAccessExpression {
        // (A defence: a private name, `Math.#x`, resolves no member, so the
        // rule returns before it.)
        let name = node.name(ast);
        return (name.kind(ast) == SyntaxKind::Identifier)
            .then(|| format!(".{}", text_of(name.text(ast))));
    }
    let key = skip_parentheses(ast, node.argument_expression(ast));
    match key.kind(ast) {
        SyntaxKind::NumericLiteral => Some(format!("[{}]", text_of(key.text(ast)))),
        SyntaxKind::StringLiteral | SyntaxKind::NoSubstitutionTemplateLiteral => {
            let name = literal_text(key.text(ast));
            let identifier =
                name.chars().next().is_some_and(|first| {
                    first.is_ascii_alphabetic() || first == '_' || first == '$'
                }) && name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$');
            Some(if identifier {
                format!(".{name}")
            } else {
                format!("[{name:?}]")
            })
        }
        _ => None,
    }
}

/// What [`written_members`] does where a part of the key is no literal or
/// a literal names no property of the receiver.
#[derive(Clone, Copy)]
pub(crate) enum Missing {
    /// No members: a namespace's write by it is the pin's TS7053.
    Stops,
    /// The part is left out: the receiver's index signature may take it
    /// (`o[k]` of a `k: "m" | "x"`, or of a `k: "m" | number`, and an `o`
    /// of a method `m` and an index signature writes `m` where `k` is
    /// `"m"`); a type parameter among a union's parts is read through its
    /// base constraint.
    Skipped,
}

/// The members the written access `node` writes: the symbol the checker
/// resolved it to, or, of an element access by a key of a union of
/// literal types (`Math[k]` of a `k: "floor" | "ceil"`, which resolves
/// no single symbol), the receiver's property each literal names; where
/// a part is no literal or names none, by `missing`.
pub(crate) fn written_members(
    checker: &mut Checker<'_>,
    ast: &Ast,
    node: Node,
    missing: Missing,
) -> Option<(Vec<SymbolId>, bool)> {
    if let Some(member) = resolved_symbol(checker, node) {
        return Some((vec![member], false));
    }
    if node.kind(ast) != SyntaxKind::ElementAccessExpression {
        return None;
    }
    let facts = checker.typed_facts();
    // (A defence: the checker records an element access's key and
    // receiver, each with a type.)
    let key = facts.expression(node.argument_expression(ast))?.ty;
    let receiver = facts.expression(node.expression(ast))?.ty;
    keyed_members(checker, receiver, key, missing)
}

/// The members of `receiver` a key of type `key` names, of
/// [`written_members`]: each literal of a union of literal types, a type
/// parameter's read through its base constraint (`k: K` of a `K extends
/// "floor" | "ceil"`, the second of the pair `true`); where a part is no
/// literal or names none, by `missing`.
pub(crate) fn keyed_members(
    checker: &mut Checker<'_>,
    receiver: TypeId,
    key: TypeId,
    missing: Missing,
) -> Option<(Vec<SymbolId>, bool)> {
    checker.begin_query();
    let generic = checker.ty(key).flags.intersects(TypeFlags::TYPE_PARAMETER);
    let key = if generic {
        let constraint = checker.get_base_constraint_of_type_exported(key);
        if constraint.is_nil() {
            return None;
        }
        constraint
    } else {
        key
    };
    let data = checker.ty(key);
    let mut parts = if data.flags.intersects(TypeFlags::UNION) {
        data.types().to_vec()
    } else {
        vec![key]
    };
    if matches!(missing, Missing::Skipped) {
        parts = constrained_parts(checker, parts);
    }
    checker.begin_query();
    let apparent = checker.get_apparent_type_exported(receiver);
    let mut members = Vec::with_capacity(parts.len());
    for part in parts {
        if !checker
            .ty(part)
            .flags
            .intersects(TypeFlags::STRING_LITERAL | TypeFlags::NUMBER_LITERAL)
        {
            match missing {
                Missing::Stops => return None,
                Missing::Skipped => continue,
            }
        }
        let name = checker.get_property_name_from_type_exported(part);
        let member = checker.get_property_of_type_exported(apparent, &name);
        if member.is_nil() {
            match missing {
                Missing::Stops => return None,
                Missing::Skipped => continue,
            }
        }
        members.push(member);
    }
    Some((members, generic))
}

/// The parts of a union key `parts` with each type parameter among them
/// read through its base constraint, a union's members each a part (`k:
/// K | "f"` of a `K extends "m"` names `m` and `f`): a base constraint
/// holds no type parameter, so one pass reads them all.
fn constrained_parts(checker: &mut Checker<'_>, parts: Vec<TypeId>) -> Vec<TypeId> {
    if !parts
        .iter()
        .any(|&part| checker.ty(part).flags.intersects(TypeFlags::TYPE_PARAMETER))
    {
        return parts;
    }
    let mut read = Vec::with_capacity(parts.len());
    for part in parts {
        if !checker.ty(part).flags.intersects(TypeFlags::TYPE_PARAMETER) {
            read.push(part);
            continue;
        }
        checker.begin_query();
        let constraint = checker.get_base_constraint_of_type_exported(part);
        if constraint.is_nil() {
            continue;
        }
        let data = checker.ty(constraint);
        if data.flags.intersects(TypeFlags::UNION) {
            read.extend_from_slice(data.types());
        } else {
            read.push(constraint);
        }
    }
    read
}

/// The symbol the checker resolved the expression `node` to: of a
/// reference to an exported declaration, the declaration's (the
/// recorded symbol is its local one, as `checkIdentifier` reads it
/// through `getExportSymbolOfValueSymbolIfExported`; INT-025, I-197).
pub(crate) fn resolved_symbol(checker: &mut Checker<'_>, node: Node) -> Option<SymbolId> {
    checker
        .typed_facts()
        .expression(node)
        .and_then(|facts| facts.symbol)
        .filter(|symbol| !symbol.is_nil())
        .map(|symbol| checker.get_export_symbol_of_value_symbol_if_exported(symbol))
}
