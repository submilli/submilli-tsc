//! Closures (INT-021, D-281): arrow functions, function expressions and
//! the functions a block declares (nested functions), each the contract's
//! `Closure` of the checker's type of the function, with a parameter per
//! required name and the body lowered in a frame of its own. The capture
//! pass of the back end finds what a closure captures; the lowering
//! leaves `captured` and every `boxed` empty.
//!
//! A function expression has its receiver in `closure_this` (`unknown`:
//! nothing passes one until INT-039), and binds its own name in its body
//! (`closure_names`). So does a `const` whose initializer is the closure
//! that reads it (`const fact = (n) => … fact(n - 1)`): whenever the body
//! runs, the `const` holds that closure, which is what the name means
//! there.
//!
//! JavaScript creates a nested function when its block starts. Here its
//! binding is a `let` that opens the block, holding an empty placeholder
//! that nothing calls (`placeholder_closures`), and its closure is
//! assigned to it as soon as every local and enum of the block that the
//! function needs is declared: a closure of the contract captures a local
//! when it is created. It needs what it reads, and what the functions of
//! the block that it names need. The closures of a block's nested
//! functions are lowered before its statements, so a read of a local of
//! the block from one says what it waits for ([`Hoisting`]). Until its
//! closure is assigned, a use of the function's name is refused: the
//! binding does not hold the function yet (CD-014, INT-040).
//!
//! A closure reads a global declared after it by its name (the back end's
//! guard throws until the declaration has run). Any other use, from a
//! closure, of a local whose declaration comes later is refused until
//! INT-040 lowers it: the local's scope is its whole block only under
//! CD-014 (approved, D-287; the back end at the pin builds it since
//! INT-041, D-289), whose lowering is INT-040's.

use rustc_hash::FxHashMap;
use submilli_front_end::compiler_error::CompilerFailure;
use submilli_front_end::narrowing::ScopeId;
use submilli_front_end::typed_ast::{
    ClosureBody, GlobalKind, TypedExprKind, TypedGlobal, TypedParam, TypedStmtKind,
};
use submilli_front_end::{ExprId, GenericParameters, StmtId, Type, mangle};

use super::parameters::{Parameter, typed_param};
use super::script::{
    Binding, Lowerer, Step, Stop, binding_kind, parameter_is_lowerable, present, return_site,
};
use crate::ast::is_function_expression_or_arrow_function;
use crate::prelude::{ModifierFlags, Node, SymbolId, SyntaxKind, TypeId};
use crate::sources::text_of;

/// The state of the closures of one script's walk.
#[derive(Default)]
pub(super) struct ClosureState {
    /// How many closures the walk is in.
    depth: u32,
    /// The variables and enums whose declaration is not lowered yet: the
    /// globals, and the locals of the blocks around the node being
    /// lowered. A closure may read one.
    pending: FxHashMap<SymbolId, Pending>,
    /// The nested functions whose closures are being lowered, each when
    /// its block starts, innermost last.
    hoisting: Vec<Hoisting>,
    /// The nested functions whose closure is not assigned yet, each with
    /// the name of the local or enum it waits for, where that is declared.
    waiting: FxHashMap<SymbolId, Node>,
    /// For each local or enum a nested function waits for, the functions
    /// and the assignments of their closures, in the order of the
    /// functions' declarations.
    assigned_after: FxHashMap<SymbolId, Vec<(SymbolId, StmtId)>>,
    /// The variables a closure read before their declaration was lowered,
    /// each with the type it was read at.
    read_ahead: FxHashMap<SymbolId, Type>,
    /// The names the closures being lowered bind in their bodies beside
    /// their parameters, each with whether its body read it.
    own_names: FxHashMap<SymbolId, bool>,
}

/// What the syntax and the signature of a closure give before its body is
/// lowered.
struct ClosureHeader {
    params: Vec<Parameter>,
    ret: Type,
    /// The closure's own type.
    ty: Type,
}

/// A variable or an enum whose declaration is not lowered yet.
#[derive(Clone, Copy)]
struct Pending {
    place: PendingPlace,
    /// How many closures the walk was in where it is declared: a read
    /// from more is a closure's.
    closures: u32,
    form: PendingForm,
    /// Its name, where it is declared.
    name: Node,
}

#[derive(Clone, Copy)]
enum PendingPlace {
    /// Declared in the block of the scope `scope`, at `order` among its
    /// declarations.
    Local { scope: ScopeId, order: Order },
    /// Declared at the top level.
    Global,
}

/// The place of a declaration among its block's: its statement's among
/// the block's, then its declarator's among the statement's.
type Order = (usize, usize);

#[derive(Clone, Copy, PartialEq, Eq)]
enum PendingForm {
    /// A `let` or a `const`, and whether the lowering takes its
    /// declaration by its syntax. One it does not take is refused where
    /// it is declared, and a read of it is no error of its own.
    Variable { lowerable: bool },
    /// An enum that is no `const` one, which JavaScript initializes where
    /// it is declared.
    Enum,
}

/// What a variable is to a closure that uses it before its declaration
/// is lowered.
enum Ahead {
    /// A global, or a local the closure's assignment waits for.
    Bound(Binding),
    /// A variable whose declaration the lowering refuses.
    Refused,
    /// A local declared after the closure is created.
    LocalDeclaredLater(Pending),
}

/// A nested function whose closure is being lowered when its block starts.
struct Hoisting {
    /// The block's scope.
    scope: ScopeId,
    /// The last of the block's locals and enums that the closure reads.
    last: Option<Wait>,
    /// The nested functions of the block that the closure names.
    names: Vec<SymbolId>,
}

/// What a nested function waits for: the place of a local or an enum
/// among its block's declarations, and its symbol.
type Wait = (Order, SymbolId);

/// A nested function of a block being opened, its closure lowered.
struct Hoisted {
    symbol: SymbolId,
    declaration: Node,
    /// The place of its declaration among the block's statements.
    statement: usize,
    params: Vec<Parameter>,
    ret: Type,
    ty: Type,
    closure: HoistedClosure,
    last: Option<Wait>,
    names: Vec<SymbolId>,
}

enum HoistedClosure {
    /// The assignment of the closure to the function's binding.
    Assigned(StmtId),
    /// The closure is refused or covered: the placeholder that takes its
    /// statement's place.
    LeftOut(Option<StmtId>),
}

/// What [`Lowerer::declare_nested_function`] made of a nested function.
enum Declared {
    /// It is bound, with its header.
    Bound(ClosureHeader),
    /// It is refused or covered: the placeholder that takes its
    /// statement's place.
    LeftOut(Option<StmtId>),
}

/// What [`Lowerer::open_block`] found in a block: what stands where a
/// function declaration that was left out is, by the place of the
/// statement among the block's.
#[derive(Default)]
pub(super) struct OpenBlock {
    left_out: FxHashMap<usize, StmtId>,
}

impl OpenBlock {
    /// The statement that takes the place of the function declared at
    /// `statement`, if one does: the placeholder of one left out.
    pub(super) fn in_place_of(&self, statement: usize) -> Option<StmtId> {
        self.left_out.get(&statement).copied()
    }
}

/// The nested functions that stop waiting when a local or an enum is
/// declared, with the assignments of their closures
/// ([`Lowerer::release_waiting`]).
pub(super) struct Released {
    declared: SymbolId,
    /// Each function with the assignment of its closure. (Two
    /// declarations of one function, the pin's error, are two closures
    /// of one symbol.)
    functions: Vec<(SymbolId, StmtId)>,
}

impl Released {
    /// The assignments of the closures, in the order of the functions'
    /// declarations.
    pub(super) fn assignments(&self) -> impl Iterator<Item = StmtId> + '_ {
        self.functions.iter().map(|(_, assignment)| *assignment)
    }
}

/// What each of `functions`, the nested functions of one block, waits
/// for: the last local or enum of the block that it reads, or that a
/// function of the block it names waits for. Each function and each name
/// is visited once: the functions that read the last declarations first,
/// each handing what it waits for to the functions that name it.
fn settle_waits(functions: &[Hoisted]) -> Vec<Option<Wait>> {
    let index: FxHashMap<SymbolId, usize> = functions
        .iter()
        .enumerate()
        .map(|(position, function)| (function.symbol, position))
        .collect();
    let mut named_by: Vec<Vec<usize>> = vec![Vec::new(); functions.len()];
    for (position, function) in functions.iter().enumerate() {
        for name in &function.names {
            if let Some(names) = index.get(name).and_then(|named| named_by.get_mut(*named)) {
                names.push(position);
            }
        }
    }
    let mut starts: Vec<(Wait, usize)> = functions
        .iter()
        .enumerate()
        .filter_map(|(position, function)| Some((function.last?, position)))
        .collect();
    starts.sort_by(|(left, _), (right, _)| right.0.cmp(&left.0));
    let mut waits: Vec<Option<Wait>> = vec![None; functions.len()];
    for (wait, start) in starts {
        let mut reached = vec![start];
        while let Some(position) = reached.pop() {
            let Some(slot) = waits.get_mut(position) else {
                continue;
            };
            if slot.is_some() {
                continue;
            }
            *slot = Some(wait);
            if let Some(names) = named_by.get(position) {
                reached.extend(names.iter().copied());
            }
        }
    }
    waits
}

impl Lowerer<'_, '_> {
    // ------------------------------------------------------------------
    // Arrow functions and function expressions
    // ------------------------------------------------------------------

    /// The arrow function or function expression `node`: its `Closure`,
    /// of the checker's type of it.
    pub(super) fn lower_closure_expression(&mut self, node: Node) -> Step<(ExprId, Type)> {
        let ast = self.ast;
        let header = self.closure_header(node)?;
        let ty = header.ty.clone();
        // The name the closure binds in its body: a function expression's
        // own, always; else the local `const` it initializes, where its
        // body reads it.
        let own_name = (node.kind(ast) == SyntaxKind::FunctionExpression)
            .then(|| present(node.name(ast)))
            .flatten();
        let bound = match own_name {
            Some(name) => Some((self.checker.get_symbol_of_declaration(node), name, true)),
            None => self
                .initialized_const(node, &ty)
                .map(|(symbol, name)| (symbol, name, false)),
        };
        let (kind, name_used) = self.lower_closure(node, header, bound.map(|bound| bound.0))?;
        let span = self.span(node)?;
        let id = self.push_expr(kind, span, ty.clone())?;
        if node.kind(ast) == SyntaxKind::FunctionExpression {
            self.keep_closure_this(id, Type::Unknown);
        }
        if let Some((_, name, always)) = bound
            && (always || name_used)
        {
            let name = self.ident(name)?;
            self.keep_closure_name(id, name);
        }
        Ok((id, ty))
    }

    /// The local `const` whose initializer is the closure `node` (in
    /// parentheses or not), declared with the closure's own type `ty`: its
    /// symbol and its name. Whenever the closure's body runs, such a
    /// `const` holds this closure, so a read of it there is a read of the
    /// closure's own name. A `let` may hold another closure by then, a
    /// `const` of another type is read at that type, and a global is read
    /// as a global.
    fn initialized_const(&mut self, node: Node, ty: &Type) -> Option<(SymbolId, Node)> {
        let ast = self.ast;
        let mut declaration = node.parent(ast);
        while declaration.kind(ast) == SyntaxKind::ParenthesizedExpression {
            declaration = declaration.parent(ast);
        }
        // (An expression whose parent is a declaration of a `const`
        // list is its initializer.)
        let list = declaration.parent(ast);
        if binding_kind(ast, list) != Some(GlobalKind::Const)
            || list.parent(ast).parent(ast) == self.root
        {
            return None;
        }
        let name = declaration.name(ast);
        // A defence: a pattern's declaration is refused before its
        // initializer is lowered.
        if name.kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        let symbol = self.checker.get_symbol_of_declaration(declaration);
        self.is_declared_as(symbol, ty).then_some((symbol, name))
    }

    /// Whether the variable `symbol` is declared with the type `ty`, as
    /// TypeScript reads it: an alias's label is the type it names.
    fn is_declared_as(&mut self, symbol: SymbolId, ty: &Type) -> bool {
        let declared = self.checker.get_type_of_symbol(symbol);
        matches!(self.lower_type(declared), Ok(Some(lowered)) if lowered.without_aliases() == ty)
    }

    /// What the function `node` (an arrow function, a function expression
    /// or a nested function) is before its body: its parameters, each a
    /// required name, with their types, its result's type and its own
    /// type, a plain function type. A form the lowering does not take is
    /// refused at it: `async` (its modifier), a generator (its `*`), type
    /// parameters (INT-038), a parameter that is no required name
    /// (INT-037; a pattern INT-022, `this` INT-039), a predicate of
    /// `this` (INT-039).
    fn closure_header(&mut self, node: Node) -> Step<ClosureHeader> {
        let ast = self.ast;
        let is_declaration = node.kind(ast) == SyntaxKind::FunctionDeclaration;
        if let Some(modifier) = node.modifiers(ast).nodes(ast).iter().next() {
            return Err(self.refuse_syntax_kind(modifier));
        }
        if let Some(asterisk) = present(node.asterisk_token(ast)) {
            return Err(self.refuse_syntax_kind(asterisk));
        }
        if !node.type_parameters(ast).is_empty() {
            let construct = if is_declaration {
                "a generic nested function"
            } else {
                "a generic function expression"
            };
            return Err(self.refuse_syntax(node, construct));
        }
        // A nested function with no body is an overload's signature. (A
        // defence, the name: a function declaration of a block that has
        // none carries `export default`, a modifier, refused above.)
        if node.body(ast).is_nil() || (is_declaration && node.name(ast).is_nil()) {
            return Err(self.refuse_syntax_kind(node));
        }
        if is_declaration {
            self.refuse_documented(node)?;
        }
        let parameters = node.parameters(ast);
        let count = parameters.len();
        let mut params = Vec::with_capacity(count);
        for (index, parameter) in parameters.iter().enumerate() {
            let last = index.saturating_add(1) == count;
            params.push(self.lower_parameter_header(parameter, last)?);
        }
        let signature = self.checker.get_signature_from_declaration(node);
        let result = self.checker.get_return_type_of_signature(signature);
        let site = if is_declaration {
            return_site(ast, node)
        } else {
            present(node.type_(ast))
        };
        let ret = self.lower_annotated_type_at(result, node, site)?;
        // The function's own type, which its reads have: the checker's, a
        // function type of these parameters' slots (`parameters`) and this
        // result, with the predicate of a type guard or an assertion, and
        // nothing else (the validator holds the closure to it). One that
        // is more (a property, a predicate of `this`) is refused as a
        // top-level function's is.
        let at = if is_declaration { node.name(ast) } else { node };
        let own = self.closure_type(node);
        self.function_predicate(node, signature, site, (at, own))?;
        let ty = match self.lower_type(own) {
            // (A type with a property has no function type in the subset:
            // `lower_type` gives none for it.)
            Ok(Some(lowered)) => lowered,
            Ok(_) => return Err(self.refuse_type(at, own)),
            Err(exceeded) => {
                let span = self.span(at)?;
                return Err(Stop::Failed(exceeded.into_failure(Some(span))));
            }
        };
        Ok(ClosureHeader { params, ret, ty })
    }

    /// The checker's type of the function `node`: its symbol's, which is
    /// the type the checker gives an arrow function or a function
    /// expression too (`checkFunctionExpressionOrObjectLiteralMethod`).
    fn closure_type(&mut self, node: Node) -> TypeId {
        let symbol = self.checker.get_symbol_of_declaration(node);
        self.checker.get_type_of_symbol(symbol)
    }

    /// The `Closure` of the function `node` of the header `header`, at
    /// the current level, its body a level below: in a frame of its own,
    /// where `return` ends the closure and no loop around it is one to
    /// `break`. `own` is the symbol the closure binds as its own name in
    /// its body, if it has one; whether the body read it comes back with
    /// the closure.
    fn lower_closure(
        &mut self,
        node: Node,
        header: ClosureHeader,
        own: Option<SymbolId>,
    ) -> Step<(TypedExprKind, bool)> {
        // The parameters' scope, around the body's.
        self.enter_scope();
        let in_function = std::mem::replace(&mut self.in_function, true);
        let loops = std::mem::replace(&mut self.loops, 0);
        let state = &mut self.closure_state;
        state.depth = state.depth.saturating_add(1);
        // (Nothing binds the name before, and nothing reads it after the
        // body but what is declared after: a function expression's name
        // is its own, and a `const` is bound again by its declaration.)
        if let Some(symbol) = own {
            self.closure_state.own_names.insert(symbol, false);
            self.bind_local(symbol, header.ty.clone());
        }
        let lowered = self.lower_closure_parts(node, &header);
        let name_used = own
            .and_then(|symbol| self.closure_state.own_names.remove(&symbol))
            .unwrap_or(false);
        let state = &mut self.closure_state;
        state.depth = state.depth.saturating_sub(1);
        self.loops = loops;
        self.in_function = in_function;
        self.leave_scope();
        let (params, body) = lowered?;
        let closure = TypedExprKind::Closure {
            generics: GenericParameters::default(),
            runtime_generics: self.enclosing_type_parameters(),
            params,
            return_type: header.ret,
            body,
            captured: Vec::new(),
        };
        Ok((closure, name_used))
    }

    /// The parameters and the body of the closure of `node`, in its
    /// frame.
    fn lower_closure_parts(
        &mut self,
        node: Node,
        header: &ClosureHeader,
    ) -> Step<(Vec<TypedParam>, ClosureBody)> {
        let ast = self.ast;
        let params = self.bind_parameters(&header.params)?;
        let body = node.body(ast);
        let body = if body.kind(ast) == SyntaxKind::Block {
            ClosureBody::Block(self.lower_function_body(&header.params, body)?)
        } else {
            self.lower_expression_body(&header.params, body)?
        };
        Ok((params, body))
    }

    /// The expression body `body` of a closure of the parameters `params`,
    /// bound: itself; where a parameter is defaulted, the block that opens
    /// with the parameters' initializations and returns it (upstream's
    /// form), each a level of the tree.
    fn lower_expression_body(&mut self, params: &[Parameter], body: Node) -> Step<ClosureBody> {
        let prologue = self.below(body, 1, |lowerer| lowerer.lower_parameter_prologue(params))?;
        if prologue.is_empty() {
            return Ok(ClosureBody::Expr(self.lower_expression(body)?.0));
        }
        let span = self.span(body)?;
        // The `return` is a level below the block, its value one below it.
        let returned = self.below(body, 2, |lowerer| {
            let (value, _) = lowerer.lower_expression(body)?;
            lowerer.push_stmt(TypedStmtKind::Return(Some(value)), span)
        })?;
        // (The block is a level above its statements, each entered below
        // it: its own level meets no bound they do not.)
        let wrapped = self.wrap_in_prologue(prologue, returned, body)?;
        Ok(ClosureBody::Block(wrapped))
    }

    /// The type parameters a closure created here may use: those of the
    /// top-level function whose body holds it (`runtime_generics`, as
    /// upstream lists every one in scope), by name.
    fn enclosing_type_parameters(&self) -> Vec<String> {
        let ast = self.ast;
        let mut names: Vec<String> = self
            .current_function
            .map(|function| {
                function
                    .type_parameters(ast)
                    .iter()
                    .map(|parameter| text_of(parameter.name(ast).text(ast)))
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names.dedup();
        names
    }

    // ------------------------------------------------------------------
    // Variables and enums used before their declaration
    // ------------------------------------------------------------------

    /// Notes the locals and enums the block `block` declares, before any
    /// statement of it is lowered: a closure may read one that is declared
    /// later.
    fn note_pending_locals(&mut self, block: Node) -> Result<(), CompilerFailure> {
        let scope = self.current_scope();
        self.note_pending(block, |order| PendingPlace::Local { scope, order })
    }

    /// Notes the globals and enums the script declares, before any
    /// statement of it is lowered: a closure of the top level may read one
    /// that is declared later (a function's body is lowered after every
    /// global).
    pub(super) fn note_pending_globals(&mut self) -> Result<(), CompilerFailure> {
        self.note_pending(self.root, |_| PendingPlace::Global)
    }

    /// Notes the variables that the `let` and `const` statements of
    /// `holder` (a block, or the script) declare, and its enums, each at
    /// the place `place` gives its order among the declarations. A
    /// `const enum` has no variable: its members are read anywhere. (A
    /// symbol is its declaration's alone, so one noted is never read once
    /// its block is left.)
    fn note_pending(
        &mut self,
        holder: Node,
        place: impl Fn(Order) -> PendingPlace,
    ) -> Result<(), CompilerFailure> {
        let ast = self.ast;
        let closures = self.closure_state.depth;
        for (statement, node) in holder.statements(ast).iter().enumerate() {
            match node.kind(ast) {
                SyntaxKind::EnumDeclaration => {
                    let symbol = self.checker.get_symbol_of_declaration(node);
                    if !node.modifier_flags(ast).intersects(ModifierFlags::CONST) {
                        self.closure_state.pending.insert(
                            symbol,
                            Pending {
                                place: place((statement, 0)),
                                closures,
                                form: PendingForm::Enum,
                                name: node.name(ast),
                            },
                        );
                    }
                }
                SyntaxKind::VariableStatement => {
                    let lowerable = self.variables_are_lowerable(node)?;
                    self.note_variables(node, closures, lowerable, |declarator| {
                        place((statement, declarator))
                    });
                }
                // A `let`, `const` or `var` that is a statement's body is
                // refused where it is, or with its statement, with its
                // names: a closure's read before it is that error's too
                // (the pin's for a `let` or `const`: TS1156, a label's
                // TS1344, `with`'s TS1101 and TS2410; the lowering's own
                // for a `var`). A work list: `if (a) if (b) … const x =
                // 1;`. (A `for`, `for-in` or `for-of` is a scope of its
                // own: a `let` or `const` that is its body is noted to no
                // effect, no read of this block names it, the pin's
                // TS2304; a `var` there is the function's name.)
                _ => {
                    let mut bodies = vec![node];
                    while let Some(next) = bodies.pop() {
                        match next.kind(ast) {
                            SyntaxKind::IfStatement => {
                                bodies.push(next.then_statement(ast));
                                bodies.extend(present(next.else_statement(ast)));
                            }
                            SyntaxKind::WhileStatement
                            | SyntaxKind::DoStatement
                            | SyntaxKind::ForStatement
                            | SyntaxKind::ForInStatement
                            | SyntaxKind::ForOfStatement
                            | SyntaxKind::LabeledStatement
                            | SyntaxKind::WithStatement => bodies.push(next.statement(ast)),
                            // (The place decides nothing: `ahead` reads
                            // it for a declaration the lowering takes.)
                            SyntaxKind::VariableStatement => {
                                self.note_variables(next, closures, false, |_| {
                                    place((statement, 0))
                                });
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// Notes the names the `let` or `const` statement `statement`
    /// declares as pending, declared where the walk is in `closures`
    /// closures, each at the place `place` gives its declarator;
    /// `lowerable` is whether the lowering takes the statement by its
    /// syntax.
    fn note_variables(
        &mut self,
        statement: Node,
        closures: u32,
        lowerable: bool,
        place: impl Fn(usize) -> PendingPlace,
    ) {
        let ast = self.ast;
        let declarators = statement.declaration_list(ast).declarations(ast).nodes(ast);
        for (declarator, declaration) in declarators.iter().enumerate() {
            // A work list: a pattern nests as deep as the parser allows.
            let mut pending = vec![declaration];
            while let Some(declaration) = pending.pop() {
                let name = declaration.name(ast);
                // An omitted element of a pattern (`[, a]`).
                if name.is_nil() {
                    continue;
                }
                if matches!(
                    name.kind(ast),
                    SyntaxKind::ObjectBindingPattern | SyntaxKind::ArrayBindingPattern
                ) {
                    pending.extend(name.elements(ast).iter());
                    continue;
                }
                let symbol = self.checker.get_symbol_of_declaration(declaration);
                let lowerable = lowerable
                    && declaration.kind(ast) == SyntaxKind::VariableDeclaration
                    && declaration.initializer(ast).is_some();
                self.closure_state.pending.insert(
                    symbol,
                    Pending {
                        place: place(declarator),
                        closures,
                        form: PendingForm::Variable { lowerable },
                        name,
                    },
                );
            }
        }
    }

    /// Whether the `let` or `const` statement `statement` is one
    /// `lower_locals` and `lower_globals` take by its syntax: no `var` or
    /// `using`, no documentation comment. (A modifier is `export`, whose
    /// reads name the export's symbol, or the pin's or the profile's
    /// error.)
    fn variables_are_lowerable(&self, statement: Node) -> Result<bool, CompilerFailure> {
        let ast = self.ast;
        Ok(binding_kind(ast, statement.declaration_list(ast)).is_some()
            && !self.is_documented(statement)?)
    }

    /// The binding of the variable `symbol`, used at `node` before its
    /// declaration is lowered, when a closure uses it there ([`Ahead`]);
    /// what has no binding is refused, a closure's use of a local declared
    /// after it with a note of the repair that fits the use. A use in the
    /// frame that declares the variable is the pin's error (TS2448), no
    /// closure's.
    pub(super) fn forward_binding(
        &mut self,
        node: Node,
        symbol: SymbolId,
    ) -> Step<Option<Binding>> {
        match self.ahead(symbol) {
            Ok(None) => Ok(None),
            Ok(Some(Ahead::Bound(binding))) => Ok(Some(binding)),
            // The declaration's own error is the root.
            Ok(Some(Ahead::Refused)) => Err(self.refused_elsewhere()),
            Ok(Some(Ahead::LocalDeclaredLater(pending))) => {
                let name = text_of(node.text(self.ast));
                let construct =
                    format!("a use of `{name}` in a closure created before its declaration");
                let note = self.declared_later_note(node, &name, pending.name);
                Err(self.refuse_with_note(node, &construct, note))
            }
            Err(exceeded) => {
                let span = self.span(node)?;
                Err(Stop::Failed(exceeded.into_failure(Some(span))))
            }
        }
    }

    /// The note of a closure's use `node` of the local `name`, declared
    /// at `declared` after the closure is created: the repair that fits
    /// where the use and the declaration are.
    fn declared_later_note(&self, node: Node, name: &str, declared: Node) -> String {
        let ast = self.ast;
        let is_closure = |node: Node| is_function_expression_or_arrow_function(ast, node);
        let initializer = Self::initializer_declaring(ast, declared);
        // The use is in the local's own initializer (a use after it is
        // none of a local declared later).
        if let Some(initializer) = initializer
            && initializer.pos(ast) <= node.pos(ast)
        {
            let own = (initializer.kind(ast) == SyntaxKind::FunctionExpression)
                .then(|| present(initializer.name(ast)))
                .flatten();
            let repair = match own {
                Some(own) => format!(
                    "call the function by its own name, `{}`",
                    text_of(own.text(ast))
                ),
                // A `let` may be assigned again, which a function
                // declaration cannot be.
                None if is_closure(initializer) && self.is_let(declared) => format!(
                    "if `{name}` is never assigned again, write it as a function declaration, which can use its own name; otherwise declare `{name}` with a first value before this statement, and assign this closure to it after"
                ),
                None if is_closure(initializer) => {
                    format!("write `{name}` as a function declaration, which can use its own name")
                }
                None => format!(
                    "declare `{name}` with `let` and a first value before this statement, and assign it here"
                ),
            };
            return format!(
                "`{name}` is declared by the statement that creates this closure, and a closure can use only what is declared before it is created; {repair}"
            );
        }
        // The function the use is in: a function declaration (of a block
        // inside the local's), or a closure written as an expression. (A
        // defence, both tests of a node: a use read ahead is in one.)
        let mut around = node.parent(ast);
        while around.is_some()
            && !is_closure(around)
            && around.kind(ast) != SyntaxKind::FunctionDeclaration
        {
            around = around.parent(ast);
        }
        if around.is_some() && around.kind(ast) == SyntaxKind::FunctionDeclaration {
            return format!(
                "`{name}` is declared after the block that declares this function starts; declare `{name}` before that block"
            );
        }
        if initializer.is_some_and(is_closure) {
            return format!(
                "`{name}` is declared after this closure is created; write both as function declarations, which can use each other"
            );
        }
        format!(
            "`{name}` is declared after this closure is created; declare `{name}` before the closure, or write the closure as a function declaration, which is created once `{name}` is declared"
        )
    }

    /// What the variable `symbol` is to a closure that uses it before its
    /// declaration is lowered; `None` for any other symbol or place. A
    /// global is read by its name: the back end's guard throws until its
    /// declaration has run. A local of the block whose nested functions'
    /// closures are being lowered is one of that block's scope, of its
    /// declared type, and the function waits for its declaration
    /// ([`Hoisting`]). Any other closure's use of a local declared after
    /// it is refused until INT-040 lowers it under CD-014 (approved,
    /// D-287; at the pin since INT-041), the local's scope its whole
    /// block.
    fn ahead(&mut self, symbol: SymbolId) -> Result<Option<Ahead>, super::types::TypeLimit> {
        let Some(pending) = self.closure_state.pending.get(&symbol).copied() else {
            return Ok(None);
        };
        let PendingForm::Variable { lowerable } = pending.form else {
            return Ok(None);
        };
        if !self.is_read_ahead(symbol) {
            return Ok(None);
        }
        // A declaration the lowering refuses, where it is: for its syntax,
        // or for its type.
        if !lowerable {
            return Ok(Some(Ahead::Refused));
        }
        let declared = self.checker.get_type_of_symbol(symbol);
        let Some(ty) = self.lower_type(declared)? else {
            return Ok(Some(Ahead::Refused));
        };
        let binding = match pending.place {
            PendingPlace::Local { scope, order } if self.wait_for(scope, (order, symbol)) => {
                Binding::Local(ty.clone(), scope)
            }
            PendingPlace::Local { .. } => return Ok(Some(Ahead::LocalDeclaredLater(pending))),
            PendingPlace::Global => {
                let name = text_of(pending.name.text(self.ast));
                Binding::Global(
                    mangle::package_symbol(self.package_name(), &name),
                    ty.clone(),
                )
            }
        };
        self.closure_state.read_ahead.insert(symbol, ty);
        Ok(Some(Ahead::Bound(binding)))
    }

    /// What `symbol` names, for a question about the binding (its type,
    /// its place in a narrowed path): its binding, or the one a closure
    /// reads before its declaration is lowered; none where there is none,
    /// which the read itself reports.
    pub(super) fn bound(&mut self, symbol: SymbolId) -> Option<Binding> {
        if let Some(binding) = self.binding(symbol) {
            return Some(binding.clone());
        }
        match self.ahead(symbol) {
            Ok(Some(Ahead::Bound(binding))) => Some(binding),
            _ => None,
        }
    }

    /// Whether `symbol` is a variable of the script that a closure reads
    /// here before its declaration is lowered ([`Self::forward_binding`]).
    pub(super) fn is_read_ahead(&self, symbol: SymbolId) -> bool {
        let state = &self.closure_state;
        state.pending.get(&symbol).is_some_and(|pending| {
            matches!(pending.form, PendingForm::Variable { .. }) && state.depth > pending.closures
        })
    }

    /// Makes the nested function whose closure is being lowered when the
    /// block of the scope `scope` starts, if one is, wait for `wait`, a
    /// local or an enum of that block: whether one does.
    fn wait_for(&mut self, scope: ScopeId, wait: Wait) -> bool {
        let hoisting = &mut self.closure_state.hoisting;
        // (One function is being lowered per scope.)
        match hoisting.iter_mut().find(|hoisting| hoisting.scope == scope) {
            Some(hoisting) => {
                hoisting.last = hoisting.last.max(Some(wait));
                true
            }
            None => false,
        }
    }

    /// Notes that the declaration of the enum `symbol` is lowered: a
    /// closure created from here on reads it after its declaration.
    pub(super) fn note_enum_declared(&mut self, symbol: SymbolId) {
        self.closure_state.pending.remove(&symbol);
    }

    /// A read `node` of the member `member` of the script's enum `symbol`
    /// from a closure created before the enum's declaration has
    /// run (I-127). JavaScript's enum is a variable that its declaration
    /// initializes, so a call of the closure before then fails, and the
    /// member's value alone does not say what the program does there. A
    /// nested function of the enum's block waits for the enum's
    /// declaration, as for a local's ([`Hoisting`]); any other closure's
    /// read is refused. A read in the frame that declares the enum is not
    /// a closure's (the pin reports it, TS2450), and a `const enum` is
    /// never pending.
    pub(super) fn read_enum_ahead(
        &mut self,
        node: Node,
        symbol: SymbolId,
        member: &str,
    ) -> Step<()> {
        let Some(pending) = self.closure_state.pending.get(&symbol).copied() else {
            return Ok(());
        };
        if self.closure_state.depth <= pending.closures {
            return Ok(());
        }
        if let PendingPlace::Local { scope, order } = pending.place
            && self.wait_for(scope, (order, symbol))
        {
            return Ok(());
        }
        let name = text_of(pending.name.text(self.ast));
        let construct = format!(
            "the enum member `{name}.{member}` read in a closure before the enum is declared"
        );
        let note = format!(
            "the closure is created before `{name}` is declared, and a call of it before then fails in JavaScript; declare `{name}` before the closure, or make it a `const enum`"
        );
        Err(self.refuse_with_note(node, &construct, note))
    }

    /// Notes a use `node` of the name `symbol`, which names `binding`:
    /// of the name a closure being lowered binds in its body (read as the
    /// closure's own name); of a nested function of a block being opened
    /// (the function whose closure is being lowered waits with it); or of
    /// a nested function whose closure is not assigned yet, which is
    /// refused: its binding holds the function only once every local it
    /// needs is declared (CD-014, INT-040).
    pub(super) fn note_use_of(
        &mut self,
        node: Node,
        symbol: SymbolId,
        binding: &Binding,
    ) -> Step<()> {
        let state = &mut self.closure_state;
        if let Some(used) = state.own_names.get_mut(&symbol) {
            *used = true;
        }
        // A name of the scope of a block whose nested functions are being
        // lowered: one of those functions (its locals are declared after;
        // any other name of the scope is none `settle_waits` knows).
        if let Binding::Local(_, scope) = binding
            && let Some(hoisting) = state
                .hoisting
                .iter_mut()
                .find(|hoisting| hoisting.scope == *scope)
        {
            hoisting.names.push(symbol);
        }
        let Some(declared) = state.waiting.get(&symbol).copied() else {
            return Ok(());
        };
        let ast = self.ast;
        let name = text_of(node.text(ast));
        let local = text_of(declared.text(ast));
        let construct = format!("a use of `{name}` before `{local}`, which it needs, is declared");
        // The repair that fits where the use is: in the local's own
        // initializer (a closure that is its value, or any other value),
        // or before its statement.
        let initializer = Self::initializer_declaring(ast, declared)
            .filter(|initializer| initializer.pos(ast) <= node.pos(ast));
        let repair = match initializer {
            // A `let` may be assigned again, which a function declaration
            // cannot be.
            Some(initializer)
                if is_function_expression_or_arrow_function(ast, initializer)
                    && self.is_let(declared) =>
            {
                format!(
                    "this closure is the value of `{local}`; if `{local}` is never assigned again, write it as a function declaration, which is created with `{name}`; otherwise declare `{local}` with a first value, and assign this closure to it in a statement after"
                )
            }
            Some(initializer) if is_function_expression_or_arrow_function(ast, initializer) => {
                format!(
                    "this closure is the value of `{local}`; write `{local}` as a function declaration, which is created with `{name}`"
                )
            }
            Some(_) => format!("this statement declares `{local}`; use `{name}` after it"),
            None => format!(
                "use `{name}` after the declaration of `{local}`, or declare `{local}` first"
            ),
        };
        let note = format!(
            "the function `{name}` reads `{local}`, itself or through a function it names, so it is created once `{local}` is declared; {repair}"
        );
        Err(self.refuse_with_note(node, &construct, note))
    }

    /// Whether the name `declared` is a `let`'s.
    fn is_let(&self, declared: Node) -> bool {
        let ast = self.ast;
        binding_kind(ast, declared.parent(ast).parent(ast)) == Some(GlobalKind::Let)
    }

    /// The initializer, without its parentheses, of the variable declared
    /// at the name `declared`; none for an enum's name, or a variable of
    /// no value.
    fn initializer_declaring(ast: &crate::ast::Ast, declared: Node) -> Option<Node> {
        let declaration = declared.parent(ast);
        // (A defence, the kind: no field of an enum's declaration is
        // read that it does not have.)
        (declaration.kind(ast) == SyntaxKind::VariableDeclaration)
            .then(|| present(declaration.initializer(ast)))
            .flatten()
            .map(|initializer| super::expressions::skip_parentheses(ast, initializer))
    }

    /// The nested functions that waited for the local or enum `declared`,
    /// which is declared now: each is no longer waiting, and the
    /// assignment of its closure stands here.
    pub(super) fn release_waiting(&mut self, declared: SymbolId) -> Released {
        let state = &mut self.closure_state;
        let functions = state.assigned_after.remove(&declared).unwrap_or_default();
        for (function, _) in &functions {
            state.waiting.remove(function);
        }
        Released {
            declared,
            functions,
        }
    }

    /// The statement that declares the local of `released` is refused
    /// after all: the assignments stand after its placeholder instead
    /// ([`Self::release_declared_by`]). (The functions' names stay as
    /// they are: nothing is lowered before then.)
    pub(super) fn assign_after_placeholder(&mut self, released: Released) {
        self.closure_state
            .assigned_after
            .insert(released.declared, released.functions);
    }

    /// The assignments of the closures of the nested functions that
    /// still wait for what the statement `statement` declares, lowered or
    /// refused: each local of a `let` or `const`, or an enum.
    pub(super) fn release_declared_by(&mut self, statement: Node) -> Vec<StmtId> {
        let ast = self.ast;
        let mut assignments = Vec::new();
        match statement.kind(ast) {
            SyntaxKind::EnumDeclaration => {
                let symbol = self.checker.get_symbol_of_declaration(statement);
                assignments.extend(self.release_waiting(symbol).assignments());
            }
            SyntaxKind::VariableStatement => {
                let declarations = statement.declaration_list(ast).declarations(ast);
                // (Nothing waits for a pattern's names: each is refused
                // where it is read.)
                for declaration in declarations.nodes(ast).iter() {
                    let symbol = self.checker.get_symbol_of_declaration(declaration);
                    assignments.extend(self.release_waiting(symbol).assignments());
                }
            }
            _ => {}
        }
        assignments
    }

    /// The declarations that take the place of the refused or covered
    /// `let` or `const` statement `statement` beside its placeholder: of
    /// each local of it that a nested function of the block reads (its
    /// closure, lowered before, is assigned after this statement), the
    /// local, holding a placeholder, so that the closure's read names a
    /// local of the tree.
    pub(super) fn declare_read_ahead(&mut self, statement: Node) -> Step<Vec<StmtId>> {
        let ast = self.ast;
        let mut declared = Vec::new();
        // (The second test is a shortcut: nothing was read ahead.)
        if statement.kind(ast) != SyntaxKind::VariableStatement
            || self.closure_state.read_ahead.is_empty()
        {
            return Ok(declared);
        }
        let list = statement.declaration_list(ast);
        let Some(kind) = binding_kind(ast, list) else {
            return Ok(declared);
        };
        for declaration in list.declarations(ast).nodes(ast).iter() {
            let name = declaration.name(ast);
            // (None is a pattern's: its declaration has no symbol.)
            let symbol = self.checker.get_symbol_of_declaration(declaration);
            let Some(ty) = self.closure_state.read_ahead.get(&symbol).cloned() else {
                continue;
            };
            let span = self.span(declaration)?;
            // A defence: the closure that read the local is deeper.
            self.enter(declaration)?;
            let value = self.expression_placeholder(declaration);
            self.leave();
            let (value, _) = value?;
            let name = self.ident(name)?;
            let local = match kind {
                GlobalKind::Let => TypedStmtKind::Let {
                    name,
                    ty,
                    value,
                    boxed: false,
                    doc: None,
                },
                GlobalKind::Const => TypedStmtKind::Const {
                    name,
                    ty,
                    value,
                    doc: None,
                },
            };
            declared.push(self.push_stmt(local, span)?);
        }
        Ok(declared)
    }

    /// The global that takes the place of each variable of the refused
    /// or covered top-level `let` or `const` statement `statement` that a
    /// closure read before ([`Self::declare_read_ahead`], of a global):
    /// the global, assigned a placeholder.
    pub(super) fn declare_globals_read_ahead(&mut self, statement: Node) -> Step<()> {
        let ast = self.ast;
        // (The second test is a shortcut: nothing was read ahead.)
        if statement.kind(ast) != SyntaxKind::VariableStatement
            || self.closure_state.read_ahead.is_empty()
        {
            return Ok(());
        }
        let list = statement.declaration_list(ast);
        let Some(kind) = binding_kind(ast, list) else {
            return Ok(());
        };
        for declaration in list.declarations(ast).nodes(ast).iter() {
            let name_node = declaration.name(ast);
            // (None is a pattern's: its declaration has no symbol.)
            let symbol = self.checker.get_symbol_of_declaration(declaration);
            let Some(ty) = self.closure_state.read_ahead.get(&symbol).cloned() else {
                continue;
            };
            let name = self.ident(name_node)?;
            let mangled = mangle::package_symbol(self.package_name(), &name.name);
            // A defence: a second declaration of a name is a symbol of its
            // own, which no read resolves to; the first is the tree's.
            if !self.declare_global_name(&mangled, name_node)? {
                continue;
            }
            let span = self.span(declaration)?;
            // (A defence, the bound: an assignment of the top level is
            // not deep.)
            let (value, _) = self.below(declaration, 1, |lowerer| {
                lowerer.expression_placeholder(declaration)
            })?;
            self.collect_shapes(&ty);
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
                    mangled,
                    target_ty: ty,
                    value,
                },
                span,
            )?;
            self.typed_ast.top_level_statements.push(assignment);
        }
        Ok(())
    }

    // ------------------------------------------------------------------
    // The search under a placeholder (INT-026)
    // ------------------------------------------------------------------

    /// Reports what in the function `node` (an arrow function, a function
    /// expression or a nested function), which no walk reaches, the walk
    /// would refuse for its syntax: its header, then its parameters'
    /// defaults and its body, a level down, searched with no walk (its
    /// parameters bind nothing).
    pub(super) fn report_unlowered_in_closure(&mut self, node: Node) -> Step<()> {
        let ast = self.ast;
        self.report_unlowered_in_closure_header(node)?;
        let body = node.body(ast);
        if body.is_nil() {
            return Ok(());
        }
        // The search of a function inside a function is bounded as the
        // walk of one is.
        self.enter(node)?;
        let walks = std::mem::replace(&mut self.search_walks, false);
        // Its parameters' defaults, then its body (INT-037).
        let searched = self.report_unlowered_in_defaults(node).and_then(|()| {
            if body.kind(ast) == SyntaxKind::Block {
                self.report_unlowered_in(body)
            } else {
                self.report_unlowered_under(body)
            }
        });
        self.search_walks = walks;
        self.leave();
        searched
    }

    /// Reports what the parameters' defaults of the function `node` hold
    /// that the walk would refuse for its syntax (INT-037), each searched
    /// as an expression under a placeholder.
    pub(super) fn report_unlowered_in_defaults(&mut self, node: Node) -> Step<()> {
        let ast = self.ast;
        for parameter in node.parameters(ast).iter() {
            if !parameter_is_lowerable(ast, parameter) {
                continue;
            }
            if let Some(initializer) = present(parameter.initializer(ast)) {
                self.report_unlowered_under(initializer)?;
            }
        }
        Ok(())
    }

    /// The header of `node` in [`Self::report_unlowered_in_closure`]: what
    /// [`Self::closure_header`] refuses for its syntax, the first of the
    /// function's own, or each parameter that is no required name.
    fn report_unlowered_in_closure_header(&mut self, node: Node) -> Step<()> {
        let ast = self.ast;
        let is_declaration = node.kind(ast) == SyntaxKind::FunctionDeclaration;
        if let Some(modifier) = node.modifiers(ast).nodes(ast).iter().next() {
            return self.report_unlowered(modifier, &super::kind_phrase(modifier.kind(ast)));
        }
        if let Some(asterisk) = present(node.asterisk_token(ast)) {
            return self.report_unlowered(asterisk, &super::kind_phrase(asterisk.kind(ast)));
        }
        if !node.type_parameters(ast).is_empty() {
            let construct = if is_declaration {
                "a generic nested function"
            } else {
                "a generic function expression"
            };
            return self.report_unlowered(node, construct);
        }
        // (A defence, the name: as in `closure_header`.)
        if node.body(ast).is_nil() || (is_declaration && node.name(ast).is_nil()) {
            return self.report_unlowered(node, &super::kind_phrase(node.kind(ast)));
        }
        if is_declaration && self.is_documented(node)? {
            return self.report_unlowered(node, "a documentation comment");
        }
        for parameter in node.parameters(ast).iter() {
            if !parameter_is_lowerable(ast, parameter) {
                self.report_unlowered(parameter, &super::kind_phrase(parameter.kind(ast)))?;
            }
        }
        Ok(())
    }

    // ------------------------------------------------------------------
    // Nested functions
    // ------------------------------------------------------------------

    /// Opens the block `block`: notes its locals and enums, and lowers the
    /// functions it declares. Each one's binding, holding a placeholder,
    /// and the closures that wait for nothing go to `statements`, the
    /// block's first; the others are assigned where what they wait for is
    /// declared ([`Self::release_waiting`]), and their names are refused
    /// until then.
    pub(super) fn open_block(
        &mut self,
        block: Node,
        statements: &mut Vec<StmtId>,
    ) -> Step<OpenBlock> {
        let ast = self.ast;
        self.note_pending_locals(block)?;
        let mut open = OpenBlock::default();
        // Every function's name first: any of them may name any other.
        let mut bound = Vec::new();
        for (statement, declaration) in block.statements(ast).iter().enumerate() {
            if declaration.kind(ast) != SyntaxKind::FunctionDeclaration {
                continue;
            }
            match self.declare_nested_function(declaration)? {
                Declared::Bound(header) => {
                    let symbol = self.checker.get_symbol_of_declaration(declaration);
                    bound.push((statement, declaration, symbol, header));
                }
                Declared::LeftOut(placeholder) => {
                    open.left_out
                        .extend(placeholder.map(|placeholder| (statement, placeholder)));
                }
            }
        }
        // (A shortcut: a block of no function.)
        if bound.is_empty() {
            return Ok(open);
        }
        let hoisted = bound
            .into_iter()
            .map(|(statement, declaration, symbol, header)| {
                self.hoist_nested_function(statement, declaration, symbol, header)
            })
            .collect::<Step<Vec<Hoisted>>>()?;
        let waits = settle_waits(&hoisted);
        let mut bindings = Vec::with_capacity(hoisted.len());
        let mut assignments = Vec::new();
        for (function, wait) in hoisted.into_iter().zip(waits) {
            bindings.push(self.nested_function_binding(&function)?);
            let assignment = match function.closure {
                HoistedClosure::Assigned(assignment) => assignment,
                HoistedClosure::LeftOut(placeholder) => {
                    open.left_out
                        .extend(placeholder.map(|placeholder| (function.statement, placeholder)));
                    continue;
                }
            };
            let waited = wait.and_then(|(_, declared)| {
                Some((declared, self.closure_state.pending.get(&declared)?.name))
            });
            match waited {
                Some((declared, name)) => {
                    let state = &mut self.closure_state;
                    state.waiting.insert(function.symbol, name);
                    state
                        .assigned_after
                        .entry(declared)
                        .or_default()
                        .push((function.symbol, assignment));
                }
                None => assignments.push(assignment),
            }
        }
        statements.extend(bindings);
        statements.extend(assignments);
        Ok(open)
    }

    /// Binds the nested function `declaration` in its block's scope, or,
    /// where the lowering refuses it (reported here, once), makes the
    /// placeholder that takes its statement's place; its reads are then
    /// that error's.
    fn declare_nested_function(&mut self, declaration: Node) -> Step<Declared> {
        // (The header keeps nothing, so this is the placeholder's mark.)
        let mark = self.kept_mark();
        let symbol = self.checker.get_symbol_of_declaration(declaration);
        // The implementation after an overload's signatures, each refused
        // where it is: no error of its own, as at the top level.
        let header = if self.is_refused(symbol) && declaration.body(self.ast).is_some() {
            Err(self.refused_elsewhere())
        } else {
            self.closure_header(declaration)
        };
        match header {
            Ok(header) => {
                self.bind_local(symbol, header.ty.clone());
                Ok(Declared::Bound(header))
            }
            Err(stop @ (Stop::Refused | Stop::Covered)) => {
                self.refuse_declarations(declaration);
                if matches!(stop, Stop::Covered) {
                    self.report_unlowered_in(declaration)?;
                }
                Ok(Declared::LeftOut(
                    self.statement_placeholder(declaration, mark)?,
                ))
            }
            Err(failure) => Err(failure),
        }
    }

    /// The nested function `declaration` (`symbol`, declared by the
    /// statement `statement` of its block) with its closure lowered, the
    /// last local or enum of the block that the closure reads and the
    /// functions of the block that it names.
    fn hoist_nested_function(
        &mut self,
        statement: usize,
        declaration: Node,
        symbol: SymbolId,
        header: ClosureHeader,
    ) -> Step<Hoisted> {
        let (params, ret, ty) = (header.params.clone(), header.ret.clone(), header.ty.clone());
        self.closure_state.hoisting.push(Hoisting {
            scope: self.current_scope(),
            last: None,
            names: Vec::new(),
        });
        let mark = self.kept_mark();
        let assigned = self.assign_nested_function(declaration, header);
        let hoisting = self.closure_state.hoisting.pop();
        let closure = match assigned {
            Ok(assignment) => HoistedClosure::Assigned(assignment),
            // A defence: a closure whose header is taken lowers (each
            // statement of its body takes its own refusal); one that did
            // not would be left out, as a statement is.
            Err(Stop::Refused | Stop::Covered) => {
                HoistedClosure::LeftOut(self.statement_placeholder(declaration, mark)?)
            }
            Err(failure) => return Err(failure),
        };
        let (last, names) = hoisting.map_or((None, Vec::new()), |hoisting| {
            (hoisting.last, hoisting.names)
        });
        Ok(Hoisted {
            symbol,
            declaration,
            statement,
            params,
            ret,
            ty,
            closure,
            last,
            names,
        })
    }

    /// The assignment of the closure of the nested function `declaration`
    /// to its binding, at the level of its block's statements.
    fn assign_nested_function(&mut self, declaration: Node, header: ClosureHeader) -> Step<StmtId> {
        let ast = self.ast;
        let name = self.ident(declaration.name(ast))?;
        let span = self.span(declaration)?;
        let ty = header.ty.clone();
        // The assignment is a level of the tree, its closure one below.
        let closure = self.below(declaration, 2, |lowerer| {
            let (kind, _) = lowerer.lower_closure(declaration, header, None)?;
            lowerer.push_expr(kind, span, ty.clone())
        })?;
        self.keep_nested_function_name(closure, name.clone());
        self.push_stmt(
            TypedStmtKind::AssignLocal {
                ident: name,
                target_ty: ty,
                value: closure,
                boxed: false,
                narrowed_shadow_ty: None,
            },
            span,
        )
    }

    /// The binding of the nested function `function`: a `let` at its name
    /// that holds a placeholder closure of its signature, of an empty
    /// body, until its closure is assigned (`placeholder_closures`).
    /// Nothing calls the placeholder: a use of the name before the
    /// assignment is refused ([`Self::note_use_of`]).
    fn nested_function_binding(&mut self, function: &Hoisted) -> Step<StmtId> {
        let ast = self.ast;
        let name_node = function.declaration.name(ast);
        let name = self.ident(name_node)?;
        let span = name.span;
        let mut params = Vec::with_capacity(function.params.len());
        for param in &function.params {
            params.push(typed_param(self.ident(param.node.name(ast))?, param));
        }
        // The `let`, its closure and the closure's body are each a level
        // of the tree. (A defence, both bounds: the assignment of the
        // function's closure, lowered before, is as deep.)
        let body = self.below(name_node, 3, |lowerer| {
            lowerer.push_stmt(TypedStmtKind::Block(Vec::new()), span)
        })?;
        let closure = TypedExprKind::Closure {
            generics: GenericParameters::default(),
            runtime_generics: self.enclosing_type_parameters(),
            params,
            return_type: function.ret.clone(),
            body: ClosureBody::Block(body),
            captured: Vec::new(),
        };
        let ty = function.ty.clone();
        let placeholder = self.below(name_node, 2, |lowerer| {
            lowerer.push_expr(closure, span, ty.clone())
        })?;
        self.keep_placeholder_closure(placeholder);
        self.push_stmt(
            TypedStmtKind::Let {
                name,
                ty,
                value: placeholder,
                boxed: false,
                doc: None,
            },
            span,
        )
    }
}
