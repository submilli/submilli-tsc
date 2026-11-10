//! The lowering of a script (D-154): the walk's state ([`Lowerer`]), the
//! script's top level (its functions and globals), and what every node of
//! the walk shares: spans, names, the bindings a reference can name, the
//! bound on the typed tree's height, and how a construct outside the subset
//! stops the walk (an STC0025 error, D-157).

use rustc_hash::{FxHashMap, FxHashSet};
use submilli_tsc_contract::compiler_error::{CompilerFailure, CompilerStage};
use submilli_tsc_contract::compiler_limits::checked_closure_arity;
use submilli_tsc_contract::mangle;
use submilli_tsc_contract::typed_ast::{
    GlobalKind, TypedExpr, TypedExprKind, TypedFunction, TypedGlobal, TypedParam, TypedStmt,
    TypedStmtKind,
};
use submilli_tsc_contract::{
    Diagnostic, ExprId, GenericParameters, Ident, MangledName, Span, StmtId, Type, TypedAst,
};

use crate::ast::Ast;
use crate::frontend::diagnosticwriter::FileLike;
use crate::prelude::{
    Checker, Node, NodeFlags, SymbolId, SyntaxKind, TypeId, TypePredicateId, is_declaration,
};
use crate::scanner_util::{get_token_pos_of_node, is_white_space_like};
use crate::sources::{Files, text_of};

/// The back end's `tree_height::MAX_TYPED_HEIGHT`: `capture`, `desugar` and
/// `codegen` refuse a typed tree taller than this, as they walk it
/// recursively.
pub(super) const MAX_TYPED_HEIGHT: u32 = 1024;

/// Why a function's own type is outside the subset though its signature's
/// types are in it.
#[derive(Clone, Copy)]
pub(super) enum OwnType {
    /// It is no function type the subset has (an expando, a parameter that
    /// is not required, a predicate).
    Outside(TypeId),
    /// It is a level deeper than its deepest part, which is
    /// `MAX_RELATED_TYPE_DEPTH` deep.
    TooDeep,
}

/// Why the walk of a construct stopped.
pub(super) enum Stop {
    /// It is outside the subset; its STC0025 error is recorded. The walk
    /// goes on with the next statement, so every such construct is
    /// reported.
    Refused,
    /// An internal failure or a limit: the whole lowering stops.
    Failed(CompilerFailure),
}

impl From<CompilerFailure> for Stop {
    fn from(failure: CompilerFailure) -> Self {
        Stop::Failed(failure)
    }
}

pub(super) type Step<T> = Result<T, Stop>;

/// What a reference names.
#[derive(Clone, Debug)]
pub(super) enum Binding {
    /// A parameter or a function-local `let` or `const`, with its declared
    /// type.
    Local(Type),
    /// A top-level `let` or `const`, with its mangled name and declared
    /// type.
    Global(MangledName, Type),
    /// A top-level function, with its mangled name.
    Function(MangledName),
}

/// The state of the walk of one script.
pub(super) struct Lowerer<'l, 'a> {
    pub(super) ast: &'a Ast,
    pub(super) checker: &'l mut Checker<'a>,
    files: &'l Files<'l>,
    /// The script's file.
    pub(super) root: Node,
    package: &'l str,
    pub(super) typed_ast: TypedAst,
    refusals: Vec<Diagnostic>,
    /// The bindings by symbol: the script's functions and globals from the
    /// start, each local from its declaration on.
    bindings: FxHashMap<SymbolId, Binding>,
    /// The symbols a refused statement declares: a read of one is no new
    /// error, the declaration's is the root (no cascade).
    refused: FxHashSet<SymbolId>,
    /// The functions whose signature is in the subset but whose own type is
    /// not (an expando, a `void` parameter), by symbol: their declaration
    /// is refused at the name.
    refused_function_types: FxHashMap<SymbolId, OwnType>,
    /// The height of the typed tree at the node being lowered.
    depth: u32,
    /// Whether the walk is in a function's body (not at the top level).
    pub(super) in_function: bool,
    /// Each checker type lowered so far (`None`: outside the subset).
    pub(super) lowered_types: FxHashMap<TypeId, Option<Type>>,
    /// The type parts built or copied into the tree so far (D-160).
    pub(super) copied_type_parts: u64,
    /// The first token's start of each node start asked for.
    token_starts: PositionMemo,
}

/// A memo of source positions by position: one owner, never borrowed
/// across a call, so the borrow cannot fail (a failed one recomputes).
#[derive(Default)]
struct PositionMemo(std::cell::RefCell<FxHashMap<i32, i32>>);

impl PositionMemo {
    fn get(&self, key: i32) -> Option<i32> {
        self.0.try_borrow().ok()?.get(&key).copied()
    }

    fn insert(&self, key: i32, position: i32) {
        if let Ok(mut memo) = self.0.try_borrow_mut() {
            memo.insert(key, position);
        }
    }
}

/// The typed AST of the script `root`, or the STC0025 errors of what it
/// cannot express.
///
/// # Errors
///
/// An internal failure, or a limit for a tree taller than the back end's
/// or a type past its limits.
pub(super) fn lower_script<'a>(
    ast: &'a Ast,
    checker: &mut Checker<'a>,
    files: &Files<'_>,
    root: Node,
    package: &str,
) -> Result<Result<TypedAst, Vec<Diagnostic>>, CompilerFailure> {
    lower_script_counting(ast, checker, files, root, package).map(|(lowered, _)| lowered)
}

/// [`lower_script`], with the type parts its copies charged
/// (`MAX_COPIED_TYPE_PARTS`).
pub(super) fn lower_script_counting<'a>(
    ast: &'a Ast,
    checker: &mut Checker<'a>,
    files: &Files<'_>,
    root: Node,
    package: &str,
) -> Result<(Result<TypedAst, Vec<Diagnostic>>, u64), CompilerFailure> {
    let mut lowerer = Lowerer {
        ast,
        checker,
        files,
        root,
        package,
        typed_ast: TypedAst::with_package(package),
        refusals: Vec::new(),
        bindings: FxHashMap::default(),
        refused: FxHashSet::default(),
        refused_function_types: FxHashMap::default(),
        depth: 0,
        in_function: false,
        lowered_types: FxHashMap::default(),
        copied_type_parts: 0,
        token_starts: PositionMemo::default(),
    };
    lowerer.declare_functions()?;
    // The top-level statements but the functions first, in order, so that
    // a function's body, lowered after them, can read every global
    // wherever it is declared (the script's scope is one).
    let statements = root.statements(ast);
    let (functions, others): (Vec<Node>, Vec<Node>) = statements
        .iter()
        .partition(|statement| statement.kind(ast) == SyntaxKind::FunctionDeclaration);
    for statement in others {
        lowerer.go_on(|lowerer| {
            let lowered = lowerer.lower_top_level(statement);
            if matches!(lowered, Err(Stop::Refused)) {
                lowerer.refuse_declarations(statement);
            }
            lowered
        })?;
    }
    for function in functions {
        lowerer.go_on(|lowerer| {
            let lowered = lowerer.lower_function(function)?;
            lowerer.typed_ast.functions.push(lowered);
            Ok(())
        })?;
    }
    let parts = lowerer.copied_type_parts;
    if lowerer.refusals.is_empty() {
        Ok((Ok(lowerer.typed_ast), parts))
    } else {
        let mut refusals = lowerer.refusals;
        refusals.sort_by_key(|diagnostic| (diagnostic.span.start, diagnostic.span.end));
        Ok((Err(refusals), parts))
    }
}

impl Lowerer<'_, '_> {
    /// Every top-level function is in scope everywhere in the script,
    /// whatever its place. A function whose signature the subset cannot
    /// express still binds its name, so a read or call of it is no new
    /// error (its declaration's is the root); its STC0025 error comes when
    /// it is lowered.
    fn declare_functions(&mut self) -> Result<(), CompilerFailure> {
        let ast = self.ast;
        for statement in self.root.statements(ast).iter() {
            if statement.kind(ast) != SyntaxKind::FunctionDeclaration {
                continue;
            }
            let name = statement.name(ast);
            if name.is_nil() {
                continue;
            }
            let symbol = self.checker.get_symbol_of_declaration(statement);
            let mangled = mangle::package_symbol(self.package, &text_of(name.text(ast)));
            self.bindings.insert(symbol, Binding::Function(mangled));
            if !self.signature_is_lowerable(statement)? {
                self.refused.insert(symbol);
                continue;
            }
            // The function's own type, which its reads have, outside the
            // subset though its signature's types are in it.
            let own = self.checker.get_type_of_symbol(symbol);
            if let Some(refusal) = self.own_type_refusal(statement, own) {
                self.refused.insert(symbol);
                self.refused_function_types.insert(symbol, refusal);
            }
        }
        Ok(())
    }

    /// Whether the signature of the function `declaration` is in the
    /// subset, deciding nothing else and reporting nothing: its types are
    /// lowered (and kept) here, and a type limit fails at its annotation.
    fn signature_is_lowerable(&mut self, declaration: Node) -> Result<bool, CompilerFailure> {
        let ast = self.ast;
        let parameters = declaration.parameters(ast);
        if !self.header_is_lowerable(declaration)
            || checked_closure_arity(parameters.len()).is_err()
            || !parameters
                .iter()
                .all(|parameter| parameter_is_lowerable(ast, parameter))
        {
            return Ok(false);
        }
        let mut lowerable = true;
        for parameter in parameters.iter() {
            let symbol = self.checker.get_symbol_of_declaration(parameter);
            let declared = self.checker.get_type_of_symbol(symbol);
            lowerable &= self.signature_type(declared, parameter, present(parameter.type_(ast)))?;
        }
        let signature = self.checker.get_signature_from_declaration(declaration);
        let return_type = self.checker.get_return_type_of_signature(signature);
        lowerable &=
            self.signature_type(return_type, declaration, return_site(ast, declaration))?;
        Ok(lowerable)
    }

    /// Why `own`, the type of the function `declaration` whose signature is
    /// in the subset, is not a function type the subset has, if it is not:
    /// it has a property (an expando, `f.x = 1`), a parameter that is not
    /// required (a `void` one) or a type predicate, or it is deeper than
    /// the checker relates (one level more than its deepest part, read from
    /// the parts lowered for the signature). Decided from its shape, never
    /// by lowering it: its size is met where it is read.
    fn own_type_refusal(&mut self, declaration: Node, own: TypeId) -> Option<OwnType> {
        let ast = self.ast;
        let signature = self.checker.get_signature_from_declaration(declaration);
        let required = usize::try_from(self.checker.get_min_argument_count(signature)).ok();
        let parameters = declaration.parameters(ast);
        if !self.checker.get_properties_of_type(own).is_empty()
            || required != Some(parameters.len())
            || self.checker.get_type_predicate_of_signature(signature) != TypePredicateId::NIL
        {
            return Some(OwnType::Outside(own));
        }
        let mut parts: Vec<TypeId> = parameters
            .iter()
            .map(|parameter| {
                let symbol = self.checker.get_symbol_of_declaration(parameter);
                self.checker.get_type_of_symbol(symbol)
            })
            .collect();
        parts.push(self.checker.get_return_type_of_signature(signature));
        let deepest = parts
            .iter()
            .filter_map(|part| super::types::lowered_depth(self.lowered_types.get(part)))
            .max()
            .unwrap_or(0);
        (deepest >= super::types::MAX_RELATED_TYPE_DEPTH).then_some(OwnType::TooDeep)
    }

    /// Whether `t`, a type of a signature written at `annotation` of
    /// `node`, is in the subset; its type limit fails there.
    fn signature_type(
        &mut self,
        t: TypeId,
        node: Node,
        annotation: Option<Node>,
    ) -> Result<bool, CompilerFailure> {
        match self.lower_type(t) {
            Ok(lowered) => Ok(lowered.is_some()),
            Err(exceeded) => {
                let at = annotation.unwrap_or(node);
                let span = self
                    .files
                    .span(self.root, self.token_start(at), at.end(self.ast))?;
                Err(exceeded.into_failure(Some(span)))
            }
        }
    }

    /// Whether the function `declaration` has a name, a body, and no
    /// modifier, `*` or type parameter. (The `*` is a defence: a generator
    /// does not check without the iterator types the prelude lacks.)
    fn header_is_lowerable(&self, declaration: Node) -> bool {
        let ast = self.ast;
        // A defence: a function declaration has a name at the top level.
        declaration.name(ast).is_some()
            && declaration.body(ast).is_some()
            && declaration.modifiers(ast).nodes(ast).is_empty()
            && declaration.asterisk_token(ast).is_nil()
            && declaration.type_parameters(ast).is_empty()
    }

    /// Runs `step`; a refused construct lets the walk go on.
    fn go_on(&mut self, step: impl FnOnce(&mut Self) -> Step<()>) -> Result<(), CompilerFailure> {
        match step(self) {
            Ok(()) | Err(Stop::Refused) => Ok(()),
            Err(Stop::Failed(failure)) => Err(failure),
        }
    }

    /// One statement of the script's top level, but a function.
    fn lower_top_level(&mut self, statement: Node) -> Step<()> {
        let ast = self.ast;
        match statement.kind(ast) {
            SyntaxKind::VariableStatement => self.lower_globals(statement),
            _ => {
                for lowered in self.lower_statement(statement)? {
                    self.typed_ast.top_level_statements.push(lowered);
                }
                Ok(())
            }
        }
    }

    /// A top-level function declaration.
    fn lower_function(&mut self, declaration: Node) -> Step<TypedFunction> {
        let ast = self.ast;
        let name = declaration.name(ast);
        let body = declaration.body(ast);
        if !self.header_is_lowerable(declaration) {
            return Err(self.refuse_kind(declaration));
        }
        self.refuse_documented(declaration)?;
        self.refuse_arity(declaration)?;
        let symbol = self.checker.get_symbol_of_declaration(declaration);
        match self.refused_function_types.get(&symbol).copied() {
            Some(OwnType::Outside(own)) => return Err(self.refuse_type(name, own)),
            Some(OwnType::TooDeep) => return Err(self.refuse(name, &super::types::too_deep())),
            None => {}
        }
        let Some(Binding::Function(mangled)) = self.bindings.get(&symbol).cloned() else {
            return Err(self.refuse_kind(declaration));
        };
        let signature = self.checker.get_signature_from_declaration(declaration);
        let mut params = Vec::new();
        for parameter in declaration.parameters(ast).iter() {
            params.push(self.lower_parameter(parameter)?);
        }
        let return_type = self.checker.get_return_type_of_signature(signature);
        let return_type =
            self.lower_annotated_type_at(return_type, declaration, return_site(ast, declaration))?;
        // Kept by the function.
        let at = self.span(declaration)?;
        self.charge_copy(&return_type, at)?;
        self.in_function = true;
        // The body is a level of the typed tree too.
        self.enter(body)?;
        let lowered_body = self.lower_block(body);
        self.leave();
        self.in_function = false;
        let body = lowered_body?;
        Ok(TypedFunction {
            name: self.ident(name)?,
            mangled_name: mangled,
            generics: GenericParameters::default(),
            params,
            return_type,
            type_predicate: None,
            body,
            doc: None,
            span: self.span(declaration)?,
        })
    }

    /// A function of more parameters than the closure ABI has slots
    /// (`MAX_CLOSURE_ARITY`, which the back end's calls and closures
    /// assume): the ABI's error, over its parameters' names.
    fn refuse_arity(&mut self, declaration: Node) -> Step<()> {
        let ast = self.ast;
        let parameters = declaration.parameters(ast);
        let Err(error) = checked_closure_arity(parameters.len()) else {
            return Ok(());
        };
        let (Some(first), Some(last)) = (parameters.iter().next(), parameters.iter().last()) else {
            return Ok(());
        };
        let start = self.token_start(first.name(ast));
        let span = self.files.span(self.root, start, last.name(ast).end(ast))?;
        self.refusals.push(Diagnostic {
            severity: submilli_tsc_contract::Severity::Error,
            span,
            message: error.to_string(),
            help: vec!["group arguments into an object or a rest parameter".to_string()],
            notes: Vec::new(),
        });
        Err(Stop::Refused)
    }

    /// A parameter: a name and a type, nothing optional, defaulted, rest
    /// or destructured. It is a local of its function from here on.
    fn lower_parameter(&mut self, parameter: Node) -> Step<TypedParam> {
        let ast = self.ast;
        let name = parameter.name(ast);
        if !parameter_is_lowerable(ast, parameter) {
            return Err(self.refuse_kind(parameter));
        }
        let symbol = self.checker.get_symbol_of_declaration(parameter);
        let declared = self.checker.get_type_of_symbol(symbol);
        let ty =
            self.lower_annotated_type_at(declared, parameter, present(parameter.type_(ast)))?;
        let name = self.ident(name)?;
        // Kept three times: the parameter, its authored type and its binding.
        for _ in 0..3 {
            self.charge_copy(&ty, name.span)?;
        }
        self.typed_ast.authored_parameter_types.insert(
            (name.span.file.0, name.span.start, name.span.end),
            ty.clone(),
        );
        self.bindings.insert(symbol, Binding::Local(ty.clone()));
        Ok(TypedParam {
            name,
            optional: false,
            ty,
            boxed: false,
            rest: false,
            default: None,
        })
    }

    /// A top-level `let` or `const` statement: each declarator a global, its
    /// initializer an `AssignGlobal` of the top-level statements.
    fn lower_globals(&mut self, statement: Node) -> Step<()> {
        let ast = self.ast;
        let list = statement.declaration_list(ast);
        let kind = binding_kind(ast, list).ok_or_else(|| self.refuse_kind(statement))?;
        if !statement.modifiers(ast).nodes(ast).is_empty() {
            return Err(self.refuse_kind(statement));
        }
        self.refuse_documented(statement)?;
        for declaration in list.declarations(ast).nodes(ast).iter() {
            // The `AssignGlobal` is a level of the typed tree.
            self.enter(declaration)?;
            let lowered = self.lower_declarator(declaration);
            self.leave();
            let (name, symbol, ty, value) = lowered?;
            let span = self.span(declaration)?;
            // Kept by the global and its binding (the `AssignGlobal`'s copy
            // is the statement's).
            self.charge_copy(&ty, span)?;
            self.charge_copy(&ty, span)?;
            let mangled = mangle::package_symbol(self.package, &name.name);
            if kind == GlobalKind::Let {
                self.typed_ast
                    .rebindable_globals
                    .insert(mangled.clone(), name.name.clone());
            }
            self.typed_ast.globals.push(TypedGlobal {
                name: name.clone(),
                mangled_name: mangled.clone(),
                ty: ty.clone(),
                kind,
                doc: None,
                span,
            });
            let assignment = self.push_stmt(
                TypedStmtKind::AssignGlobal {
                    ident: name,
                    mangled: mangled.clone(),
                    target_ty: ty.clone(),
                    value,
                },
                span,
            )?;
            self.typed_ast.top_level_statements.push(assignment);
            self.bindings.insert(symbol, Binding::Global(mangled, ty));
        }
        Ok(())
    }

    /// A declarator of a `let` or `const`: an identifier, an initializer,
    /// maybe an annotation. Gives its name, symbol, declared type and the
    /// lowered initializer.
    pub(super) fn lower_declarator(
        &mut self,
        declaration: Node,
    ) -> Step<(Ident, SymbolId, Type, ExprId)> {
        let ast = self.ast;
        let name = declaration.name(ast);
        let initializer = declaration.initializer(ast);
        if name.kind(ast) != SyntaxKind::Identifier
            || initializer.is_nil()
            // A defence: `!` with an initializer is the pin's error (TS1263).
            || declaration.exclamation_token(ast).is_some()
        {
            return Err(self.refuse_kind(declaration));
        }
        let symbol = self.checker.get_symbol_of_declaration(declaration);
        let declared = self.checker.get_type_of_symbol(symbol);
        // In source order: an annotation, then the initializer. Without one
        // the declared type comes from the initializer and is located there,
        // after it, so a name a refused declaration declares is no new error.
        let (ty, value) = match present(declaration.type_(ast)) {
            Some(annotation) => {
                let ty = self.lower_annotated_type_at(declared, declaration, Some(annotation))?;
                (ty, self.lower_expression(initializer)?.0)
            }
            None => {
                let (value, _) = self.lower_expression(initializer)?;
                let ty = self.lower_annotated_type_at(declared, declaration, Some(initializer))?;
                (ty, value)
            }
        };
        Ok((self.ident(name)?, symbol, ty, value))
    }

    /// Registers the local `symbol` with its declared type.
    pub(super) fn bind_local(&mut self, symbol: SymbolId, ty: Type) {
        self.bindings.insert(symbol, Binding::Local(ty));
    }

    /// What the reference resolved to `symbol` names, if the subset can
    /// name it.
    pub(super) fn binding(&self, symbol: SymbolId) -> Option<&Binding> {
        self.bindings.get(&symbol)
    }

    /// Whether `symbol` is declared by a refused statement.
    pub(super) fn is_refused(&self, symbol: SymbolId) -> bool {
        self.refused.contains(&symbol)
    }

    /// Notes the names the refused `statement` declares: each declarator of
    /// a `let`, `const` or `var`, each binding of an import, or the
    /// declaration's own name.
    pub(super) fn refuse_declarations(&mut self, statement: Node) {
        let ast = self.ast;
        let declarations: Vec<Node> = match statement.kind(ast) {
            SyntaxKind::VariableStatement => statement
                .declaration_list(ast)
                .declarations(ast)
                .nodes(ast)
                .iter()
                .collect(),
            SyntaxKind::ImportDeclaration => import_bindings(ast, statement),
            _ => vec![statement],
        };
        for declaration in declarations {
            if is_declaration(ast, declaration) && !declaration.name(ast).is_nil() {
                let symbol = self.checker.get_symbol_of_declaration(declaration);
                if symbol.is_some() {
                    self.refused.insert(symbol);
                }
            }
        }
    }

    // ------------------------------------------------------------------
    // Nodes, spans and names
    // ------------------------------------------------------------------

    /// The start of `node`'s first token. Memoized by the node's start:
    /// the nodes of a left-deep chain share it, and each would rescan the
    /// trivia before it.
    pub(super) fn token_start(&self, node: Node) -> i32 {
        let pos = node.pos(self.ast);
        if let Some(start) = self.token_starts.get(pos) {
            return start;
        }
        let start = get_token_pos_of_node(self.ast, node, self.root, false);
        self.token_starts.insert(pos, start);
        start
    }

    /// The contract's span of `node`, from its first token to its end.
    pub(super) fn span(&self, node: Node) -> Step<Span> {
        Ok(self
            .files
            .span(self.root, self.token_start(node), node.end(self.ast))?)
    }

    /// The identifier `node` as the contract's `Ident`.
    pub(super) fn ident(&self, node: Node) -> Step<Ident> {
        Ok(Ident {
            name: text_of(node.text(self.ast)),
            span: self.span(node)?,
        })
    }

    pub(super) fn push_expr(&mut self, kind: TypedExprKind, span: Span, ty: Type) -> Step<ExprId> {
        // The tree's `runtime_type_tests` hold a test for the type of every
        // expression, which the back end reads where it tests a value.
        self.charge_copy(&ty, span)?;
        self.record_runtime_type_test(&ty)?;
        self.typed_ast
            .try_push_expr(TypedExpr { kind, span, ty })
            .map_err(|error| Stop::Failed(error.into_compiler_failure(CompilerStage::Infer)))
    }

    pub(super) fn push_stmt(&mut self, kind: TypedStmtKind, span: Span) -> Step<StmtId> {
        match &kind {
            TypedStmtKind::Let { ty, .. }
            | TypedStmtKind::Const { ty, .. }
            | TypedStmtKind::AssignLocal { target_ty: ty, .. }
            | TypedStmtKind::AssignGlobal { target_ty: ty, .. } => self.charge_copy(ty, span)?,
            _ => {}
        }
        self.typed_ast
            .try_push_stmt(TypedStmt { kind, span })
            .map_err(|error| Stop::Failed(error.into_compiler_failure(CompilerStage::Infer)))
    }

    /// One more level of the typed tree at `node`: past `MAX_TYPED_HEIGHT`,
    /// the limit the back end's `tree_height::check_typed` reports, at the
    /// start of `node`. It also bounds the walk's recursion, which takes a
    /// level per node of the typed tree.
    pub(super) fn enter(&mut self, node: Node) -> Step<()> {
        if self.depth >= MAX_TYPED_HEIGHT {
            let span = self.span(node)?;
            return Err(Stop::Failed(CompilerFailure::Limit {
                stage: CompilerStage::Infer,
                span: Some(Span {
                    end: span.start,
                    ..span
                }),
                message: format!(
                    "lowered expression nesting exceeds the compiler limit of {MAX_TYPED_HEIGHT} levels"
                ),
                help: vec![
                    "split long operator chains, template literals or spreads into intermediate declarations"
                        .into(),
                ],
            }));
        }
        self.depth = self.depth.saturating_add(1);
        Ok(())
    }

    pub(super) fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    // ------------------------------------------------------------------
    // Refusals (STC0025, D-157)
    // ------------------------------------------------------------------

    /// Records the STC0025 error of `construct` at `node` and stops its
    /// walk.
    pub(super) fn refuse(&mut self, node: Node, construct: &str) -> Stop {
        match super::not_lowered(self.files, self.root, node, construct) {
            Ok(diagnostic) => {
                self.refusals.push(diagnostic);
                Stop::Refused
            }
            Err(failure) => Stop::Failed(failure),
        }
    }

    /// [`refuse`](Self::refuse) with a `note`, at the construct, of the facts
    /// behind it.
    pub(super) fn refuse_with_note(&mut self, node: Node, construct: &str, note: String) -> Stop {
        match super::not_lowered(self.files, self.root, node, construct) {
            Ok(mut diagnostic) => {
                diagnostic.notes.push((diagnostic.span, note));
                self.refusals.push(diagnostic);
                Stop::Refused
            }
            Err(failure) => Stop::Failed(failure),
        }
    }

    /// [`refuse`](Self::refuse) naming `node`'s syntax kind.
    pub(super) fn refuse_kind(&mut self, node: Node) -> Stop {
        let construct = super::kind_phrase(node.kind(self.ast));
        self.refuse(node, &construct)
    }

    /// [`refuse`](Self::refuse) naming the checker's type `t`.
    pub(super) fn refuse_type(&mut self, node: Node, t: TypeId) -> Stop {
        let construct = format!("the type `{}`", self.checker.type_to_string(t));
        self.refuse(node, &construct)
    }

    /// Stops at a declaration with a documentation comment (`/** … */`,
    /// not `/**/`) among the comments before it: the contract carries it as
    /// the declaration's `doc`, which the lowering does not fill yet
    /// (INT-006). A `/**` inside another comment is none.
    pub(super) fn refuse_documented(&mut self, declaration: Node) -> Step<()> {
        let ast = self.ast;
        let text = FileLike::Source(self.root).text(ast);
        let pos = declaration.pos(ast);
        let leading = usize::try_from(pos)
            .ok()
            .zip(usize::try_from(self.token_start(declaration)).ok())
            .and_then(|(pos, start)| text.get(pos..start))
            // The pin's scanner skips a hashbang at the start as trivia.
            .map(|trivia| {
                if pos == 0 {
                    skip_hashbang(trivia)
                } else {
                    trivia
                }
            });
        match leading {
            Some(trivia) if has_doc_comment(trivia) => {
                Err(self.refuse(declaration, "a documentation comment"))
            }
            Some(_) => Ok(()),
            None => Err(Stop::Failed(CompilerFailure::Internal {
                stage: CompilerStage::Infer,
                span: None,
                message: "lowering: a declaration's leading trivia is outside its file's text"
                    .to_string(),
            })),
        }
    }
}

/// `trivia`, the start of a file, past a hashbang line (`#!…`) when it has
/// one (the pin reads one only at the very start).
fn skip_hashbang(trivia: &str) -> &str {
    match trivia.strip_prefix("#!") {
        Some(line) => line
            .find(['\n', '\r', '\u{2028}', '\u{2029}'])
            .map_or("", |end| line.get(end..).unwrap_or("")),
        None => trivia,
    }
}

/// Where the return type of the function `declaration` is located: its
/// annotation, or its name when the type is inferred.
fn return_site(ast: &Ast, declaration: Node) -> Option<Node> {
    present(declaration.type_(ast)).or_else(|| present(declaration.name(ast)))
}

/// The declarations of the names the import `statement` binds: its default
/// name, its namespace, or each of its named imports.
fn import_bindings(ast: &Ast, statement: Node) -> Vec<Node> {
    let mut bindings = Vec::new();
    let Some(clause) = present(statement.import_clause(ast)) else {
        return bindings;
    };
    if clause.name(ast).is_some() {
        bindings.push(clause);
    }
    match present(clause.named_bindings(ast)) {
        Some(named) if named.kind(ast) == SyntaxKind::NamespaceImport => bindings.push(named),
        Some(named) => bindings.extend(named.elements(ast).iter()),
        None => {}
    }
    bindings
}

/// Whether the trivia `trivia` (whitespace and comments) holds a
/// documentation comment.
fn has_doc_comment(trivia: &str) -> bool {
    let mut rest = trivia;
    loop {
        // The pin's whitespace, which holds the byte-order mark.
        rest = rest.trim_start_matches(is_white_space_like);
        if let Some(after) = rest.strip_prefix("//") {
            rest = after
                .find(['\n', '\r', '\u{2028}', '\u{2029}'])
                .map_or("", |end| after.get(end..).unwrap_or(""));
        } else if let Some(after) = rest.strip_prefix("/*") {
            if after.starts_with('*') && !after.starts_with("*/") {
                return true;
            }
            rest = after
                .find("*/")
                .map_or("", |end| after.get(end.saturating_add(2)..).unwrap_or(""));
        } else {
            return false;
        }
    }
}

/// `node`, a child the pin's accessor gives nil when absent, as an option.
pub(super) fn present(node: Node) -> Option<Node> {
    (!node.is_nil()).then_some(node)
}

/// Whether `parameter` is a name and a type: nothing optional, defaulted,
/// rest, destructured or modified, and no `this`.
fn parameter_is_lowerable(ast: &Ast, parameter: Node) -> bool {
    let name = parameter.name(ast);
    name.kind(ast) == SyntaxKind::Identifier
        && parameter.question_token(ast).is_nil()
        && parameter.initializer(ast).is_nil()
        && parameter.dot_dot_dot_token(ast).is_nil()
        // A defence: a parameter property is the pin's error outside a
        // constructor (TS2369).
        && parameter.modifiers(ast).nodes(ast).is_empty()
        && name.text(ast) != "this"
}

/// Whether the declaration list `list` is a `let` (`Let`) or `const`
/// (`Const`); `None` for `var`, `using` and `await using`.
pub(super) fn binding_kind(ast: &Ast, list: Node) -> Option<GlobalKind> {
    let flags = list.flags(ast) & NodeFlags::BLOCK_SCOPED;
    if flags == NodeFlags::LET {
        Some(GlobalKind::Let)
    } else if flags == NodeFlags::CONST {
        Some(GlobalKind::Const)
    } else {
        None
    }
}
