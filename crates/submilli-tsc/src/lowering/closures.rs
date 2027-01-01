//! Closures (INT-021, D-281): arrow functions, function expressions, the
//! functions a block declares (nested functions) and an object literal's
//! methods (INT-039), each the contract's
//! `Closure` of the checker's type of the function, with a parameter per
//! required name and the body lowered in a frame of its own. The capture
//! pass of the back end finds what a closure captures; the lowering
//! leaves `captured` and every `boxed` empty.
//!
//! A function expression and an object literal's method have a receiver
//! of their own in `closure_this` (`unknown`: nothing reads it, as O-60
//! rejects `this` outside a class, `receivers`). A function expression
//! binds its own name in its body (`closure_names`), and so does a `const`
//! whose initializer is the closure that reads it (`const fact = (n) => …
//! fact(n - 1)`): whenever the body runs, the `const` holds that closure,
//! which is what the name means there. A method binds no name.
//!
//! A closure uses a variable declared after it is created by its name: a
//! global (the back end's guard throws until its declaration has run), or
//! a local of a block around the closure, whose scope is its whole block,
//! with a cell from the block's start (CD-014, approved by D-287, built
//! upstream since INT-041; INT-040, D-312). A read or a write of the
//! local before its declaration has run throws `ReferenceError`, as in
//! JavaScript.
//!
//! JavaScript creates a nested function when its block starts. Here its
//! binding is a `let` that opens the block, holding an empty placeholder
//! that nothing calls (`placeholder_closures`), and its closure is
//! assigned to it right after the block's bindings, before any other
//! statement of the block runs: it may use any local of the block
//! (CD-014). The one thing it waits for is an enum of its block that it
//! reads, or that a function of the block it names reads: the contract
//! has no variable for an enum (EXT-001), so the function is created once
//! the enum's declaration has run. The closures of a block's nested
//! functions are lowered before its statements, so a read of an enum of
//! the block from one says what it waits for ([`Hoisting`]). Until its
//! closure is assigned, a use of a waiting function's name is refused:
//! the binding does not hold the function yet.

use rustc_hash::{FxHashMap, FxHashSet};
use submilli_front_end::compiler_error::CompilerFailure;
use submilli_front_end::narrowing::ScopeId;
use submilli_front_end::typed_ast::{
    ClosureBody, GlobalKind, TypedExprKind, TypedGlobal, TypedParam, TypedStmtKind,
};
use submilli_front_end::{ExprId, GenericParameters, StmtId, Type, mangle};

use super::parameters::{HeaderParameters, Parameter, PastStop, typed_param};
use super::script::{
    Binding, Lowerer, Step, Stop, binding_kind, parameter_is_lowerable, present, return_site,
};
use crate::ast::is_function_expression_or_arrow_function;
use crate::prelude::{ModifierFlags, Node, SymbolId, SyntaxKind, TypeId};
use crate::sources::literal_text;

/// The construct an object literal's method with no body is: the checker's
/// grammar error (TS1005, `checkGrammarMethod`, which reports a method's
/// first grammar error only) where it is reported within it, which covers
/// it; one reported elsewhere is refused so (INT-039).
const BODILESS_METHOD: &str = "a method of an object literal with no body";

/// Whether `node` is an object literal's method with no body, which the
/// parser accepts and the checker's grammar check reports (TS1005).
fn is_bodiless_literal_method(ast: &crate::ast::Ast, node: Node) -> bool {
    node.body(ast).is_nil() && crate::ast::is_object_literal_method(ast, node)
}

/// Whether `modifier` of the function `node` is one the language gives
/// neither an object literal's method nor a function declared in a block
/// (all but `async`: `public`, `export`, `declare`, a decorator, TS1042,
/// TS1184, TS1206), which only the pin's error at it lets through.
fn is_misplaced_modifier(ast: &crate::ast::Ast, node: Node, modifier: Node) -> bool {
    (crate::ast::is_object_literal_method(ast, node)
        || node.kind(ast) == SyntaxKind::FunctionDeclaration)
        && modifier.kind(ast) != SyntaxKind::AsyncKeyword
}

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
    /// the name of the enum it waits for, where that is declared.
    waiting: FxHashMap<SymbolId, Node>,
    /// For each enum a nested function waits for, the functions and the
    /// assignments of their closures, in the order of the functions'
    /// declarations.
    assigned_after: FxHashMap<SymbolId, Vec<(SymbolId, StmtId)>>,
    /// The variables a closure used before their declaration was lowered,
    /// each with the type it was read at.
    read_ahead: FxHashMap<SymbolId, Type>,
    /// The names the closures being lowered bind in their bodies beside
    /// their parameters, each with whether its body read it.
    own_names: FxHashMap<SymbolId, bool>,
    /// The names of the type parameters of the generic closures whose
    /// bodies are being lowered (INT-038), which a closure created inside
    /// one lists among the type parameters in scope.
    generic_names: Vec<String>,
    /// Of each type parameter those closures name, the name it had before
    /// the outermost of them named it (`renamed_type_parameters`, none for
    /// its source name): a closure that shares its contextual signature's
    /// type parameters with the function whose body holds it (`const b:
    /// typeof id = (y) => …` in `id`, `assignContextualParameterTypes`)
    /// names them afresh, and the function's own keep their names in scope
    /// around it.
    named_before: FxHashMap<TypeId, Option<String>>,
    /// The type parameters `named_before` holds, in the order the closures
    /// entered them: a closure's own are removed when it is left.
    named_log: Vec<TypeId>,
    /// The blocks inside a statement whose `var`s the walk of a block
    /// around them noted (`note_pending`): each is walked so once, so the
    /// walks of nested blocks are linear in the script.
    scanned_blocks: FxHashSet<Node>,
}

/// What the syntax and the signature of a closure give before its body is
/// lowered.
struct ClosureHeader {
    params: Vec<Parameter>,
    ret: Type,
    /// The closure's own type.
    ty: Type,
    /// Its own type parameters (a generic closure's, INT-038): the
    /// checker's, and their names and bounds as its type writes them.
    own: OwnTypeParameters,
    /// The part an error covers, or one rooted at a refused alias, that
    /// stops the closure once its body is walked for refusals of its own
    /// (D-617 (4), I-529, I-534): `params` are then those lowered, and
    /// `ret` and `ty` the error's.
    past: Option<PastStop>,
    /// The parameters that part stopped (`parameters`'
    /// `set_aside_parameters`).
    stopped: Vec<Node>,
}

/// The type parameters of a generic closure: the checker's type
/// parameters of its signature, declared by it or taken from its
/// contextual signature (`assignContextualParameterTypes`), and the
/// names and bounds its own type writes them by (`generic_values`). None
/// for a plain closure.
#[derive(Clone, Default)]
struct OwnTypeParameters {
    parameters: Vec<TypeId>,
    generics: GenericParameters,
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
    /// Declared in the block of the scope.
    Local(ScopeId),
    /// Declared at the top level.
    Global,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PendingForm {
    /// A `let` or a `const`, and whether the lowering takes its
    /// declaration by its syntax. One it does not take is refused where
    /// it is declared, and a read of it is no error of its own.
    Variable { lowerable: bool },
    /// An enum that is no `const` one, which JavaScript initializes where
    /// it is declared, the statement `statement` of its block.
    Enum { statement: usize },
}

/// What a variable is to a closure that uses it before its declaration
/// is lowered.
enum Ahead {
    /// A global, or a local of a block around the closure (CD-014).
    Bound(Binding),
    /// A variable whose declaration the lowering refuses.
    Refused,
}

/// A nested function whose closure is being lowered when its block starts.
struct Hoisting {
    /// The block's scope.
    scope: ScopeId,
    /// The last of the block's enums that the closure reads.
    last: Option<Wait>,
    /// The nested functions of the block that the closure names.
    names: Vec<SymbolId>,
}

/// What a nested function waits for: the place of an enum among its
/// block's statements, and its symbol.
type Wait = (usize, SymbolId);

/// A nested function of a block being opened, its closure lowered.
struct Hoisted {
    symbol: SymbolId,
    declaration: Node,
    /// The place of its declaration among the block's statements.
    statement: usize,
    /// Whether a covered or rooted part stopped its header: it has no
    /// binding (`ClosureHeader::past`).
    stopped: bool,
    params: Vec<Parameter>,
    ret: Type,
    ty: Type,
    own: OwnTypeParameters,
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

/// What each of `functions`, the nested functions of one block, waits
/// for: the last enum of the block that it reads, or that a function of
/// the block it names waits for. Each function and each name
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

    /// The arrow function, function expression or object literal's method
    /// `node`: its `Closure`, of the checker's type of it.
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
        // (An object literal's method binds no name in its body.)
        let bound = match own_name {
            Some(name) => Some((self.checker.get_symbol_of_declaration(node), name, true)),
            None if node.kind(ast) == SyntaxKind::MethodDeclaration => None,
            None => self
                .initialized_const(node, &ty)
                .map(|(symbol, name)| (symbol, name, false)),
        };
        let past = header.past;
        let stops = self.rooted_search.rooted();
        let lowered = self.lower_closure(node, header, bound.map(|bound| bound.0));
        // One whose header a covered or rooted part stopped, its body
        // walked for refusals of their own, is that stop's, whatever its
        // body's walk met (a read of a parameter set aside is the stop's
        // too): the search of the placeholder that takes its place reports
        // its syntax, as at the base, and walks it no more
        // (`walked_bodies`).
        if let Some(past) = past {
            if let Err(Stop::Failed(failure)) = lowered {
                return Err(Stop::Failed(failure));
            }
            self.walked_bodies.insert(node);
            // (Its expression body refused for its own: so is the closure in
            // the fixed program, which stops at it, I-549.)
            if matches!(lowered, Err(Stop::Refused))
                && !self
                    .rooted_search
                    .is_rooted_stop(stops, self.refusal_mark())
            {
                self.rooted_search.note_refused(node);
                if past == PastStop::Covered {
                    return Err(self.refused_past_cover(node));
                }
            }
            // (One a rooted part stopped is a rooted use, noted after its
            // body's refusals: they are its body's, not the stop's, which
            // the unit around it is searched past.)
            if past == PastStop::Rooted {
                let refusals = self.refusal_mark();
                self.rooted_search.note_rooted(node, refusals);
            }
            return Err(past.stop());
        }
        let (kind, name_used) = lowered?;
        // (Walked whole: a search past a rooted use beside it walks it no
        // more, `walked_bodies`.)
        self.walked_bodies.insert(node);
        let span = self.span(node)?;
        let id = self.push_expr(kind, span, ty.clone())?;
        // A function expression and an object literal's method have a
        // receiver of their own, which the back end binds at a call of a
        // property (`receivers`); an arrow function has none.
        if node.kind(ast) != SyntaxKind::ArrowFunction {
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

    /// The stop of the closure `node`, refused for a part of its own (its
    /// result, its expression body) past one an error covers: the fixed
    /// program refuses the closure there, and what holds it stops with it
    /// (`a.map((e) => 1 as unknown as symbol)` of an `a` of an error's
    /// type refuses the closure alone, I-548), its body walked no further.
    fn refused_past_cover(&mut self, node: Node) -> Stop {
        self.walked_bodies.insert(node);
        Stop::Refused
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
            || self.modules.is_root(list.parent(ast).parent(ast))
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
        // A name of a case block of the shared form is a `let` slot around
        // its `switch` (`guarded`), which its body reads through its test:
        // binding it in the body would rebind the slot.
        if self.is_hoisted(symbol) {
            return None;
        }
        self.is_declared_as(symbol, ty).then_some((symbol, name))
    }

    /// Whether the variable `symbol` is declared with the type `ty`, as
    /// TypeScript reads it: an alias's label is the type it names.
    fn is_declared_as(&mut self, symbol: SymbolId, ty: &Type) -> bool {
        let declared = self.slot_type(symbol);
        matches!(self.lower_type(declared), Ok(Some(lowered)) if lowered.without_aliases() == ty)
    }

    /// What the function `node` (an arrow function, a function expression
    /// or a nested function) is before its body: its parameters, each a
    /// required name, with their types, its result's type and its own
    /// type, a function type, generic where its signature has type
    /// parameters of its own (declared, or taken from its contextual
    /// signature: INT-038). A form the lowering does not take is refused
    /// at it: `async` (its modifier), a generator (its `*`), a parameter
    /// that is no required name (INT-037; a pattern lowers since INT-057,
    /// `patterns`; `this`, which O-60 rejects, `receivers`).
    fn closure_header(&mut self, node: Node) -> Step<ClosureHeader> {
        let ast = self.ast;
        let is_declaration = node.kind(ast) == SyntaxKind::FunctionDeclaration;
        if let Some(modifier) = node.modifiers(ast).nodes(ast).iter().next() {
            // (One the language does not allow there is the pin's error at
            // it, which covers it.)
            if is_misplaced_modifier(ast, node, modifier) {
                return Err(self.refuse_kind(modifier));
            }
            return Err(self.refuse_syntax_kind(modifier));
        }
        if let Some(asterisk) = present(node.asterisk_token(ast)) {
            return Err(self.refuse_syntax_kind(asterisk));
        }
        // A nested function with no body is an overload's signature. (A
        // defence, the name: a function declaration of a block that has
        // none carries `export default`, a modifier, refused above.)
        // An object literal's method with no body is the checker's grammar
        // error (TS1005), which covers it where it is reported within it.
        if is_bodiless_literal_method(ast, node) {
            return Err(self.refuse(node, BODILESS_METHOD));
        }
        if node.body(ast).is_nil() || (is_declaration && node.name(ast).is_nil()) {
            return Err(self.refuse_syntax_kind(node));
        }
        let signature = self.checker.get_signature_from_declaration(node);
        let parameters: Vec<TypeId> = self
            .checker
            .sig(signature)
            .type_parameters
            .iter()
            .copied()
            .collect();
        if parameters.is_empty() {
            return self.closure_header_parts(node, None, OwnTypeParameters::default(), None);
        }
        // A generic closure: its own type first, which names its type
        // parameters; the rest of the header is written by those names.
        let at = if is_declaration { node.name(ast) } else { node };
        let own_id = self.closure_type(node);
        let mark = self.part_mark();
        let ty = match self.lower_closure_own_type(at, own_id) {
            Ok(ty) => ty,
            // An own type an error covers, or one rooted at a refused
            // alias, of type parameters the closure declares: its header
            // and its body are asked by those names all the same, as a
            // plain closure's are (D-617 (4), I-529).
            // A closure that declares none has its contextual signature's
            // (I-540), named as its own type names them where it lowers.
            // Its bounds are parts of its header too, asked past.
            Err(stop) => {
                let own_stop = self.past_stop(None, stop, mark)?;
                let mut past = Some(own_stop);
                let generics = if node.type_parameters(ast).is_empty() {
                    GenericParameters {
                        names: parameters
                            .iter()
                            .map(|parameter| self.own_type_parameter_name(*parameter))
                            .collect(),
                        ..GenericParameters::default()
                    }
                } else if node.type_parameters(ast).len() == parameters.len() {
                    let (generics, bounds) = self.header_type_parameters(
                        node,
                        super::parameters::TypeParameterNaming::Renamed,
                    )?;
                    if let Some(bounds) = bounds {
                        past = Some(PastStop::join(past, bounds));
                    }
                    generics
                } else {
                    // A defence: a signature's own type parameters are
                    // those its declaration writes, or, of none written,
                    // its contextual signature's.
                    return Err(own_stop.stop());
                };
                let own = OwnTypeParameters {
                    parameters: parameters.clone(),
                    generics: generics.clone(),
                };
                let header =
                    self.with_named_type_parameters(&parameters, &generics.names, |lowerer| {
                        lowerer.closure_header_parts(node, Some(Type::Error), own, past)
                    })?;
                return Ok(header);
            }
        };
        let Type::Function { generics, .. } = ty.peel() else {
            return Err(self.refuse_type(at, own_id));
        };
        let own = OwnTypeParameters {
            parameters,
            generics: generics.clone(),
        };
        let names = own.generics.names.clone();
        let type_parameters = own.parameters.clone();
        self.with_named_type_parameters(&type_parameters, &names, |lowerer| {
            lowerer.closure_header_parts(node, Some(ty), own, None)
        })
    }

    /// The closure's own type, `own` (the checker's), lowered: refused at
    /// `at` where it is outside the subset.
    fn lower_closure_own_type(&mut self, at: Node, own: TypeId) -> Step<Type> {
        // A function with properties (`g.x = 1`) is O-84's refusal
        // (`refused`, INT-053).
        if self.has_function_properties(own) {
            return Err(self.refuse_function_with_properties(at, own));
        }
        match self.lower_type(own) {
            Ok(Some(_)) if self.is_value_decided(at, own) => {
                Err(self.refuse_decided_value(at, own))
            }
            Ok(Some(lowered)) => Ok(lowered),
            Ok(_) => Err(self.refuse_type(at, own)),
            Err(exceeded) => {
                let span = self.span(at)?;
                Err(Stop::Failed(exceeded.into_failure(Some(span))))
            }
        }
    }

    /// [`Self::closure_header`] past its syntax: the parameters, the
    /// result and the own type `ty` of the closure `node` (lowered here
    /// where it is not given), with its own type parameters `own`, past
    /// `past`, the stop of the parts asked before (its own type, its
    /// bounds).
    fn closure_header_parts(
        &mut self,
        node: Node,
        ty: Option<Type>,
        own: OwnTypeParameters,
        past: Option<PastStop>,
    ) -> Step<ClosureHeader> {
        let ast = self.ast;
        let is_declaration = node.kind(ast) == SyntaxKind::FunctionDeclaration;
        // A part an error covers, or one rooted at a refused alias, stops
        // the closure, but after the rest of its header and its body are
        // walked for refusals of their own (`x = f(1)` beside a result of
        // `symbol`, I-524; the body, I-529, I-532, I-534): `past`.
        let HeaderParameters {
            lowered: params,
            stopped,
            stop: mut past,
        } = match self.lower_header_parameters(node, past) {
            // (Not of a covered `this` parameter, which stops the header at
            // once.)
            Err(Stop::Covered)
                if !is_declaration && crate::ast::get_this_parameter(ast, node).is_nil() =>
            {
                return Err(self.refused_past_cover(node));
            }
            header => header?,
        };
        let signature = self.checker.get_signature_from_declaration(node);
        let result = self.result_type(node);
        let site = if is_declaration {
            return_site(ast, node)
        } else {
            present(node.type_(ast))
        };
        let mark = self.part_mark();
        let ret = match self.lower_annotated_type_at(result, node, site) {
            Ok(ret) => ret,
            Err(stop) => {
                past = Some(match self.past_stop(past, stop, mark) {
                    Err(Stop::Covered) if !is_declaration => {
                        return Err(self.refused_past_cover(node));
                    }
                    past => past?,
                });
                Type::Error
            }
        };
        if past.is_some() {
            return Ok(ClosureHeader {
                params,
                ret,
                ty: Type::Error,
                own,
                past,
                stopped,
            });
        }
        // The function's own type, which its reads have: the checker's, a
        // function type of these parameters' slots (`parameters`) and this
        // result, with the predicate of a type guard or an assertion, and
        // nothing else (the validator holds the closure to it). One that
        // is more (a property, a predicate of `this`) is refused as a
        // top-level function's is.
        let at = if is_declaration { node.name(ast) } else { node };
        let own_id = self.closure_type(node);
        self.function_predicate(node, signature, site, (at, own_id))?;
        let ty = match ty {
            Some(ty) => ty,
            None => self.lower_closure_own_type(at, own_id)?,
        };
        let ty = own_rest_type(&params, ty);
        let ty = if self.names_synthesized_alias(&ty) {
            type_of_signature(&params, &ret, &own.generics, ty)
        } else {
            ty
        };
        let invoked = crate::ast::get_immediately_invoked_function_expression(ast, node);
        let ty = if !invoked.is_nil() && self.spreads_fixed_tuples(invoked) {
            invoked_closure_type(&params, ty)
        } else {
            ty
        };
        Ok(ClosureHeader {
            params,
            ret,
            ty,
            own,
            past: None,
            stopped: Vec::new(),
        })
    }

    /// Whether every spread argument of the call `call` is of a tuple type
    /// of fixed length (a spread array literal's, `...[1, 2]`): its
    /// elements are the arguments the closure's one call passes. One of a
    /// tuple of a rest element is refused at the spread, as before.
    fn spreads_fixed_tuples(&mut self, call: Node) -> bool {
        let ast = self.ast;
        call.arguments(ast)
            .iter()
            .filter(|argument| argument.kind(ast) == SyntaxKind::SpreadElement)
            .all(|spread| {
                let Some(ty) = self
                    .expression_facts(spread.expression(ast))
                    .map(|facts| facts.ty)
                else {
                    return false;
                };
                self.checker.is_tuple_type(ty)
                    && !self
                        .checker
                        .target_tuple_type(ty)
                        .combined_flags
                        .intersects(crate::prelude::ElementFlags::VARIABLE)
            })
    }

    /// The checker's type of the function `node`: its symbol's, which is
    /// the type the checker gives an arrow function or a function
    /// expression too (`checkFunctionExpressionOrObjectLiteralMethod`).
    fn closure_type(&mut self, node: Node) -> TypeId {
        if let Some(wider) = self.wider_function(node) {
            return wider;
        }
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
        let in_constructor = std::mem::replace(&mut self.in_constructor, false);
        let state = &mut self.closure_state;
        state.depth = state.depth.saturating_add(1);
        // (Nothing binds the name before, and nothing reads it after the
        // body but what is declared after: a function expression's name
        // is its own, and a `const` is bound again by its declaration.)
        // (One whose header a covered or rooted part stopped has no type:
        // a read of its name is that stop's.)
        if let Some(symbol) = own {
            self.closure_state.own_names.insert(symbol, false);
            if header.past.is_some() {
                self.refuse_symbol(symbol);
                self.rooted_search.note_declarations([symbol]);
            } else {
                self.bind_local(symbol, header.ty.clone());
            }
        }
        // A generic closure's body is written by its type parameters'
        // names, which closures inside it list among those in scope.
        let generic_names = header.own.generics.names.clone();
        let type_parameters = header.own.parameters.clone();
        let enclosing = self.closure_state.generic_names.len();
        self.closure_state
            .generic_names
            .extend(generic_names.iter().cloned());
        let named = self.closure_state.named_log.len();
        for parameter in &type_parameters {
            if !self.closure_state.named_before.contains_key(parameter) {
                let before = self.renamed_type_parameters.get(parameter).cloned();
                self.closure_state.named_before.insert(*parameter, before);
                self.closure_state.named_log.push(*parameter);
            }
        }
        // (A plain closure's types are the memos' as anywhere.)
        let lowered = if type_parameters.is_empty() {
            self.lower_closure_parts(node, &header)
        } else {
            self.with_named_type_parameters(&type_parameters, &generic_names, |lowerer| {
                lowerer.lower_closure_parts(node, &header)
            })
        };
        self.closure_state.generic_names.truncate(enclosing);
        while self.closure_state.named_log.len() > named
            && let Some(parameter) = self.closure_state.named_log.pop()
        {
            self.closure_state.named_before.remove(&parameter);
        }
        let name_used = own
            .and_then(|symbol| self.closure_state.own_names.remove(&symbol))
            .unwrap_or(false);
        let state = &mut self.closure_state;
        state.depth = state.depth.saturating_sub(1);
        self.in_function = in_function;
        self.in_constructor = in_constructor;
        self.leave_scope();
        let (params, body) = lowered?;
        let closure = TypedExprKind::Closure {
            generics: header.own.generics,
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
        self.set_aside_parameters(&header.stopped)?;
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
        // (Searched past a use rooted at a refused alias it stops at, as a
        // statement is, I-534.)
        let uses = self.rooted_search.uses_mark();
        if prologue.is_empty() {
            let lowered = self.lower_expression(body);
            return Ok(ClosureBody::Expr(
                self.search_past_rooted(lowered, uses, body)?.0,
            ));
        }
        let span = self.span(body)?;
        // The `return` is a level below the block, its value one below it.
        let returned = self.below(body, 2, |lowerer| {
            let lowered = lowerer.lower_expression(body);
            let (value, _) = lowerer.search_past_rooted(lowered, uses, body)?;
            lowerer.push_stmt(TypedStmtKind::Return(Some(value)), span)
        })?;
        // (The block is a level above its statements, each entered below
        // it: its own level meets no bound they do not.)
        let wrapped = self.wrap_in_prologue(prologue, returned, body)?;
        Ok(ClosureBody::Block(wrapped))
    }

    /// The type parameters a closure created here may use: those of the
    /// top-level function whose body holds it and of the generic closures
    /// around it (`runtime_generics`, as upstream lists every one in
    /// scope but the closure's own), by name.
    pub(super) fn enclosing_type_parameters(&mut self) -> Vec<String> {
        let ast = self.ast;
        let mut names: Vec<String> = Vec::new();
        if let Some(function) = self.current_function {
            for parameter in function.type_parameters(ast).iter() {
                let name = match self.name_before_closures(parameter) {
                    Some(Some(name)) => name,
                    Some(None) => literal_text(parameter.name(ast).text(ast)),
                    None => self.type_parameter_name(parameter),
                };
                names.push(name);
            }
        }
        // An instance member of a generic class: the class's own.
        if let Some(context) = self.class_context.as_ref()
            && !context.in_static
        {
            names.extend(
                context
                    .declaration
                    .type_parameters(ast)
                    .iter()
                    .map(|parameter| literal_text(parameter.name(ast).text(ast))),
            );
        }
        names.extend(self.closure_state.generic_names.iter().cloned());
        names.sort();
        names.dedup();
        names
    }

    /// Of the type parameter declared by `parameter`, the name it had
    /// before the outermost generic closure around the place named it
    /// afresh ([`ClosureState::named_before`]'s), where one did.
    fn name_before_closures(&mut self, parameter: Node) -> Option<Option<String>> {
        if self.closure_state.named_before.is_empty() {
            return None;
        }
        let symbol = self.checker.get_symbol_of_declaration(parameter);
        if symbol.is_nil() {
            return None;
        }
        let declared = self.checker.get_declared_type_of_symbol(symbol);
        self.closure_state.named_before.get(&declared).cloned()
    }

    // ------------------------------------------------------------------
    // Variables and enums used before their declaration
    // ------------------------------------------------------------------

    /// Notes the locals and enums the block `block` declares, before any
    /// statement of it is lowered: a closure may read one that is declared
    /// later.
    fn note_pending_locals(&mut self, block: Node) -> Result<(), CompilerFailure> {
        let scope = self.current_scope();
        self.note_pending(block, PendingPlace::Local(scope))
    }

    /// Notes the globals and enums the script declares, before any
    /// statement of it is lowered: a closure of the top level may read one
    /// that is declared later (a function's body is lowered after every
    /// global).
    pub(super) fn note_pending_globals(&mut self) -> Result<(), CompilerFailure> {
        let roots: Vec<Node> = self.modules.roots().collect();
        for root in roots {
            self.note_pending(root, PendingPlace::Global)?;
        }
        Ok(())
    }

    /// Notes the variables that the `let` and `const` statements of
    /// `holder` (a block, or the script) declare, and its enums, each
    /// declared at `place`. A `const enum` has no variable: its members
    /// are read anywhere. (A symbol is its declaration's alone, so one
    /// noted is never read once its block is left.)
    fn note_pending(&mut self, holder: Node, place: PendingPlace) -> Result<(), CompilerFailure> {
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
                                place,
                                closures,
                                form: PendingForm::Enum { statement },
                                name: node.name(ast),
                            },
                        );
                    }
                }
                SyntaxKind::VariableStatement => {
                    let lowerable = self.variables_are_lowerable(node);
                    self.note_variables(node, closures, lowerable, place);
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
                // TS2304; a `var` there is the function's name.) A `var`
                // is the function's name wherever it is, in a loop's head
                // or a block inside the statement too (row `var`, the
                // syntax gate's error since PRF-001, refused with its
                // statement; I-202, INT-022): the `let` and `const` of such
                // a block are its own.
                _ => {
                    let mut bodies = vec![(node, false)];
                    while let Some((next, in_block)) = bodies.pop() {
                        match next.kind(ast) {
                            SyntaxKind::IfStatement => {
                                bodies.push((next.then_statement(ast), in_block));
                                bodies.extend(
                                    present(next.else_statement(ast)).map(|body| (body, in_block)),
                                );
                            }
                            SyntaxKind::ForStatement
                            | SyntaxKind::ForInStatement
                            | SyntaxKind::ForOfStatement => {
                                if let Some(head) = present(next.initializer(ast))
                                    && head.kind(ast) == SyntaxKind::VariableDeclarationList
                                    && binding_kind(ast, head).is_none()
                                {
                                    self.note_declarations(head, closures, place);
                                }
                                bodies.push((next.statement(ast), in_block));
                            }
                            SyntaxKind::WhileStatement
                            | SyntaxKind::DoStatement
                            | SyntaxKind::LabeledStatement
                            | SyntaxKind::WithStatement => {
                                bodies.push((next.statement(ast), in_block));
                            }
                            SyntaxKind::Block if self.closure_state.scanned_blocks.insert(next) => {
                                bodies
                                    .extend(next.statements(ast).iter().map(|inner| (inner, true)));
                            }
                            // A `switch`'s clauses are blocks of the
                            // contract's (`switches`, INT-055), each walked
                            // once.
                            SyntaxKind::SwitchStatement
                                if self.closure_state.scanned_blocks.insert(next) =>
                            {
                                for clause in next.case_block(ast).clauses(ast).nodes(ast).iter() {
                                    bodies.extend(
                                        clause.statements(ast).iter().map(|inner| (inner, true)),
                                    );
                                }
                            }
                            // A `try`'s blocks (`exceptions`, INT-056).
                            SyntaxKind::TryStatement => {
                                bodies.push((next.try_block(ast), in_block));
                                for clause in super::exceptions::catch_clauses(ast, next) {
                                    bodies.push((clause.block(ast), in_block));
                                }
                                bodies.extend(
                                    present(next.finally_block(ast)).map(|body| (body, in_block)),
                                );
                            }
                            SyntaxKind::VariableStatement
                                if !in_block
                                    || binding_kind(ast, next.declaration_list(ast)).is_none() =>
                            {
                                self.note_variables(next, closures, false, place);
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
    /// declares as pending, declared at `place` where the walk is in
    /// `closures` closures; `lowerable` is whether the lowering takes the
    /// statement by its syntax.
    fn note_variables(
        &mut self,
        statement: Node,
        closures: u32,
        lowerable: bool,
        place: PendingPlace,
    ) {
        let list = statement.declaration_list(self.ast);
        self.note_list(list, closures, lowerable, place);
    }

    /// Notes the variables the `let` or `const` head `list` of a `for`
    /// declares as pending in the `for`'s scope, the current one: a
    /// closure of one declarator may read a later one (INT-022).
    pub(super) fn note_pending_head(&mut self, list: Node) {
        let place = PendingPlace::Local(self.current_scope());
        let closures = self.closure_state.depth;
        let lowerable = binding_kind(self.ast, list).is_some();
        self.note_list(list, closures, lowerable, place);
    }

    /// Notes the names the patterns of the parameters `params` declare as
    /// pending in the parameters' scope, the current one, before the
    /// prologue binds them: a closure of an earlier default, or of an
    /// earlier element's, may read a later one (CD-014, INT-057), as a
    /// block's closures read its later locals.
    pub(super) fn note_pending_parameter_patterns(
        &mut self,
        params: &[super::parameters::Parameter],
    ) {
        for param in params {
            if let Some(pattern) = param.pattern {
                self.note_pending_pattern(pattern);
            }
        }
    }

    /// Notes the names the pattern `pattern` declares as pending in the
    /// current scope, before its statements bind them: a closure of one
    /// element's default may read a later one (a parameter's, a loop
    /// head's; a declaration's are noted with its block's, `note_list`).
    pub(super) fn note_pending_pattern(&mut self, pattern: Node) {
        let ast = self.ast;
        let place = PendingPlace::Local(self.current_scope());
        let closures = self.closure_state.depth;
        for element in super::patterns::pattern_names(ast, pattern) {
            let symbol = self.checker.get_symbol_of_declaration(element);
            self.closure_state.pending.insert(
                symbol,
                Pending {
                    place,
                    closures,
                    form: PendingForm::Variable { lowerable: true },
                    name: element.name(ast),
                },
            );
        }
    }

    /// [`Self::note_variables`] of a loop head's declaration list, which
    /// the lowering refuses (a `var`).
    fn note_declarations(&mut self, list: Node, closures: u32, place: PendingPlace) {
        self.note_list(list, closures, false, place);
    }

    fn note_list(&mut self, list: Node, closures: u32, lowerable: bool, place: PendingPlace) {
        let ast = self.ast;
        let declarators = list.declarations(ast).nodes(ast);
        for declarator in declarators.iter() {
            // (A `let` without an initializer lowers since INT-022; a
            // `const` without one is the pin's TS1155, and a pattern without
            // one TS1182. A pattern's names lower since INT-057.)
            let lowerable = lowerable
                && (declarator.initializer(ast).is_some()
                    || (binding_kind(ast, list) == Some(GlobalKind::Let)
                        && !super::patterns::is_pattern(ast, declarator.name(ast))));
            // A work list: a pattern nests as deep as the parser allows.
            let mut pending = vec![declarator];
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
                self.closure_state.pending.insert(
                    symbol,
                    Pending {
                        place,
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
    /// `using`. (A modifier is `export`, whose reads name the export's
    /// symbol, or the pin's or the profile's error.)
    fn variables_are_lowerable(&self, statement: Node) -> bool {
        binding_kind(self.ast, statement.declaration_list(self.ast)).is_some()
    }

    /// The binding of the variable `symbol`, used at `node` before its
    /// declaration is lowered, when a closure uses it there ([`Ahead`]);
    /// a variable whose declaration the lowering refuses is that
    /// refusal's. A use in the frame that declares the variable is the
    /// pin's error (TS2448), no closure's.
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
            Err(exceeded) => {
                let span = self.span(node)?;
                Err(Stop::Failed(exceeded.into_failure(Some(span))))
            }
        }
    }

    /// What the variable `symbol` is to a closure that uses it before its
    /// declaration is lowered; `None` for any other symbol or place. A
    /// global is read by its name: the back end's guard throws until its
    /// declaration has run. A local is one of the scope of the block that
    /// declares it, of its declared type: its scope is its whole block,
    /// with a cell from the block's start, and a use before its
    /// declaration has run throws `ReferenceError` (CD-014).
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
        let declared = self.slot_type(symbol);
        // A `let` without an initializer is of its slot (INT-022): of
        // `unknown` for TypeScript's evolving `let x;` (and `let x = null;`
        // or `undefined`, `autoType` too, I-485), else of its type with
        // `undefined` where that holds none.
        let declaration = pending.name.parent(self.ast);
        let uninitialized = declaration.kind(self.ast) == SyntaxKind::VariableDeclaration
            && declaration.initializer(self.ast).is_nil();
        let ty = if declared == self.checker.auto_type {
            Type::Unknown
        } else {
            // (A generic function type is written there, INT-038, as
            // anywhere since INT-049.)
            let Some(ty) = self.lower_type(declared)? else {
                return Ok(Some(Ahead::Refused));
            };
            if uninitialized {
                self.uninitialized_slot(symbol, ty)
            } else {
                ty
            }
        };
        let binding = match pending.place {
            PendingPlace::Local(scope) => Binding::Local(ty.clone(), scope),
            PendingPlace::Global => {
                let name = literal_text(pending.name.text(self.ast));
                Binding::Global(self.top_symbol(pending.name, &name), ty.clone())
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
    /// block of the scope `scope` starts, if one is, wait for `wait`, an
    /// enum of that block: whether one does.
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
    /// member's value alone does not say what the program does there; the
    /// contract has no variable of the enum to say it (EXT-001). A nested
    /// function of the enum's block waits for the enum's declaration
    /// ([`Hoisting`]); any other closure's read is refused. A read in the
    /// frame that declares the enum is not a closure's (the pin reports
    /// it, TS2450), and a `const enum` is never pending.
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
        if let (PendingPlace::Local(scope), PendingForm::Enum { statement }) =
            (pending.place, pending.form)
            && self.wait_for(scope, (statement, symbol))
        {
            return Ok(());
        }
        let name = literal_text(pending.name.text(self.ast));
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
    /// refused: its binding holds the function only once the enum it
    /// needs is declared (EXT-001).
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
        let name = literal_text(node.text(ast));
        let enum_name = literal_text(declared.text(ast));
        let construct =
            format!("a use of `{name}` before `{enum_name}`, which it needs, is declared");
        let note = format!(
            "the function `{name}` reads the enum `{enum_name}`, itself or through a function it names, so it is created once `{enum_name}` is declared; use `{name}` after the declaration of `{enum_name}`, or declare `{enum_name}` first"
        );
        Err(self.refuse_with_note(node, &construct, note))
    }

    /// The assignments of the closures of the nested functions that wait
    /// for the enum the statement `statement` declares, if it declares
    /// one, lowered or refused: each function is no longer waiting, and
    /// the assignments stand here, in the order of the functions'
    /// declarations. (Two declarations of one function, the pin's error,
    /// are two closures of one symbol.)
    pub(super) fn release_declared_by(&mut self, statement: Node) -> Vec<StmtId> {
        if statement.kind(self.ast) != SyntaxKind::EnumDeclaration {
            return Vec::new();
        }
        let symbol = self.checker.get_symbol_of_declaration(statement);
        let state = &mut self.closure_state;
        let functions = state.assigned_after.remove(&symbol).unwrap_or_default();
        let mut assignments = Vec::with_capacity(functions.len());
        for (function, assignment) in functions {
            state.waiting.remove(&function);
            assignments.push(assignment);
        }
        assignments
    }

    /// The declarations that take the place of the refused or covered
    /// `let` or `const` statement `statement` beside its placeholder: of
    /// each local of it that a closure created before it reads (a nested
    /// function's, created when the block starts, or any other), the
    /// local, holding a placeholder, so that the closure's read names a
    /// local of the tree.
    pub(super) fn declare_read_ahead(&mut self, statement: Node) -> Step<Vec<StmtId>> {
        let ast = self.ast;
        // (The second test is a shortcut: nothing was read ahead.)
        if statement.kind(ast) != SyntaxKind::VariableStatement
            || self.closure_state.read_ahead.is_empty()
        {
            return Ok(Vec::new());
        }
        let list = statement.declaration_list(ast);
        let Some(kind) = binding_kind(ast, list) else {
            return Ok(Vec::new());
        };
        // (Each name of a pattern too, `patterns`.)
        self.declare_names_read_ahead(super::patterns::named_declarations(ast, list), kind)
    }

    /// [`Self::declare_read_ahead`] of the declarations `declarations` of
    /// names of `kind`: of each a closure created before reads, the local,
    /// holding a placeholder.
    pub(super) fn declare_names_read_ahead(
        &mut self,
        declarations: Vec<Node>,
        kind: GlobalKind,
    ) -> Step<Vec<StmtId>> {
        let ast = self.ast;
        let mut declared = Vec::new();
        for declaration in declarations {
            let name = declaration.name(ast);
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
            let doc = self.binding_doc(declaration)?;
            let local = match kind {
                GlobalKind::Let => TypedStmtKind::Let {
                    name,
                    ty,
                    value,
                    boxed: false,
                    doc,
                },
                GlobalKind::Const => TypedStmtKind::Const {
                    name,
                    ty,
                    value,
                    doc,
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
        // (Each name of a pattern too, `patterns`.)
        for declaration in super::patterns::named_declarations(ast, list) {
            let name_node = declaration.name(ast);
            let symbol = self.checker.get_symbol_of_declaration(declaration);
            let Some(ty) = self.closure_state.read_ahead.get(&symbol).cloned() else {
                continue;
            };
            let name = self.ident(name_node)?;
            let mangled = self.top_symbol(name_node, &name.name);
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
            let doc = self.binding_doc(declaration)?;
            self.typed_ast.globals.push(TypedGlobal {
                name: name.clone(),
                mangled_name: mangled.clone(),
                ty: ty.clone(),
                kind,
                doc,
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
        // (Once: what it reports is the same wherever it is searched from,
        // `searched_functions`.)
        if !self.searched_functions.insert(node) {
            return Ok(());
        }
        self.report_unlowered_in_closure_header(node)?;
        let body = node.body(ast);
        if body.is_nil() {
            return Ok(());
        }
        // The search of a function inside a function is bounded as the
        // walk of one is.
        self.enter(node)?;
        let walks = std::mem::replace(&mut self.search_walks, false);
        // A `return` in it is the function's, not a constructor's around
        // it, as in the walk (`lower_closure`).
        let in_constructor = std::mem::replace(&mut self.in_constructor, false);
        // Its parameters' defaults, then its body (INT-037).
        let searched = self.report_unlowered_in_defaults(node).and_then(|()| {
            if body.kind(ast) == SyntaxKind::Block {
                self.report_unlowered_in(body)
            } else {
                self.report_unlowered_under(body)
            }
        });
        self.in_constructor = in_constructor;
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
            // (With a pattern's defaults, `patterns`, INT-057.)
            self.report_in_covered_binding(parameter)?;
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
            if is_misplaced_modifier(ast, node, modifier) {
                return self.report_once(modifier, |lowerer| lowerer.refuse_kind(modifier));
            }
            return self.report_unlowered(modifier, &super::kind_phrase(modifier.kind(ast)));
        }
        if let Some(asterisk) = present(node.asterisk_token(ast)) {
            return self.report_unlowered(asterisk, &super::kind_phrase(asterisk.kind(ast)));
        }
        // (A generic closure lowers since INT-038, as `closure_header`
        // writes it; INT-049 found this search still reported it.)
        if is_bodiless_literal_method(ast, node) {
            return self.report_once(node, |lowerer| lowerer.refuse(node, BODILESS_METHOD));
        }
        // (A defence, the name: as in `closure_header`.)
        if node.body(ast).is_nil() || (is_declaration && node.name(ast).is_nil()) {
            return self.report_unlowered(node, &super::kind_phrase(node.kind(ast)));
        }
        for parameter in node.parameters(ast).iter() {
            self.report_unlowered_parameter(parameter)?;
        }
        Ok(())
    }

    // ------------------------------------------------------------------
    // Nested functions
    // ------------------------------------------------------------------

    /// Opens the block `block`: notes its locals and enums, and lowers the
    /// functions it declares. Each one's binding, holding a placeholder,
    /// and the closures that wait for no enum go to `statements`, the
    /// block's first; the others are assigned where the enum they wait
    /// for is declared ([`Self::release_declared_by`]), and their names
    /// are refused until then.
    pub(super) fn open_block(
        &mut self,
        block: Node,
        statements: &mut Vec<StmtId>,
    ) -> Step<OpenBlock> {
        let ast = self.ast;
        self.note_pending_locals(block)?;
        self.refuse_labeled_declarations(block);
        let mut open = OpenBlock::default();
        // Every function's name first: any of them may name any other.
        let mut bound = Vec::new();
        for (statement, declaration) in block.statements(ast).iter().enumerate() {
            // (A function of a case block of the shared form is its
            // `switch`'s, `open_case_block`.)
            if declaration.kind(ast) != SyntaxKind::FunctionDeclaration
                || self.guards.hoisted_functions.contains(&declaration)
            {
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
            bindings.extend(self.nested_function_binding(&function)?);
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

    /// Opens the case block of a `switch` of the shared form (`switches`,
    /// `guarded`), whose clauses declare the functions `functions`: each
    /// one's binding, holding a placeholder, then its closure, go to
    /// `statements`, after the declarations of the block's names, which
    /// any clause may then call. A closure's uses of the block's names
    /// are tested wherever they stand (`guarding_everywhere`): JavaScript
    /// creates the function where the block starts, so it may run before
    /// any declaration of the block. None waits for an enum: an enum of
    /// the block is guarded, and its members' reads are tested.
    pub(super) fn open_case_block(
        &mut self,
        functions: &[Node],
        statements: &mut Vec<StmtId>,
    ) -> Step<()> {
        let mut bound = Vec::with_capacity(functions.len());
        let mut left_out = Vec::new();
        for (index, declaration) in functions.iter().copied().enumerate() {
            self.guards.hoisted_functions.insert(declaration);
            match self.declare_nested_function(declaration)? {
                Declared::Bound(header) => {
                    let symbol = self.checker.get_symbol_of_declaration(declaration);
                    bound.push((index, declaration, symbol, header));
                }
                Declared::LeftOut(placeholder) => left_out.extend(placeholder),
            }
        }
        let mut bindings = Vec::with_capacity(bound.len());
        let mut assignments = Vec::with_capacity(bound.len());
        for (index, declaration, symbol, header) in bound {
            let function = self.guarding_everywhere(|lowerer| {
                lowerer.hoist_nested_function(index, declaration, symbol, header)
            })?;
            bindings.extend(self.nested_function_binding(&function)?);
            match function.closure {
                HoistedClosure::Assigned(assignment) => assignments.push(assignment),
                HoistedClosure::LeftOut(placeholder) => left_out.extend(placeholder),
            }
        }
        statements.extend(bindings);
        statements.extend(assignments);
        statements.extend(left_out);
        Ok(())
    }

    /// Binds the nested function `declaration` in its block's scope, or,
    /// where the lowering refuses it (reported here, once), makes the
    /// placeholder that takes its statement's place; its reads are then
    /// that error's.
    fn declare_nested_function(&mut self, declaration: Node) -> Step<Declared> {
        // (The header keeps nothing, so this is the placeholder's mark.)
        let mark = self.kept_mark();
        let symbol = self.checker.get_symbol_of_declaration(declaration);
        // A second implementation of a name (the pin's TS2393), which the
        // function's type is not of: left out, as at the top level, the name
        // the first's.
        if !self.is_refused(symbol)
            && let Some(first) = self.implementation_before(symbol, declaration)
        {
            let first = self.span(first.name(self.ast))?;
            let stop = self.redeclared(declaration.name(self.ast), first);
            if matches!(stop, Stop::Covered) {
                self.report_unlowered_in(declaration)?;
            }
            return Ok(Declared::LeftOut(
                self.statement_placeholder(declaration, mark)?,
            ));
        }
        // The implementation after an overload's signatures, each refused
        // where it is: no error of its own, as at the top level.
        let header = if self.is_refused(symbol) && declaration.body(self.ast).is_some() {
            Err(self.refused_elsewhere())
        } else {
            self.closure_header(declaration)
        };
        match header {
            // One whose header a covered or rooted part stopped is hoisted
            // with the others, so that its body is walked where theirs are
            // (`hoist_nested_function`), and left out: a read of its name
            // is that stop's.
            Ok(header) if header.past.is_some() => {
                self.refuse_stopped_declarations(declaration);
                Ok(Declared::Bound(header))
            }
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

    /// The first declaration of the function `symbol` that has a body, where
    /// it is another than `declaration`, which has one.
    fn implementation_before(&self, symbol: SymbolId, declaration: Node) -> Option<Node> {
        let ast = self.ast;
        let has_body = |function: &Node| {
            function.kind(ast) == SyntaxKind::FunctionDeclaration && function.body(ast).is_some()
        };
        if !has_body(&declaration) {
            return None;
        }
        let declarations = &self.checker.sym(symbol).declarations;
        let first = declarations.iter().copied().find(has_body)?;
        (first != declaration).then_some(first)
    }

    /// The nested function `declaration` (`symbol`, declared by the
    /// statement `statement` of its block) with its closure lowered, the
    /// last enum of the block that the closure reads and the functions of
    /// the block that it names.
    fn hoist_nested_function(
        &mut self,
        statement: usize,
        declaration: Node,
        symbol: SymbolId,
        header: ClosureHeader,
    ) -> Step<Hoisted> {
        let (params, ret, ty, own) = (
            header.params.clone(),
            header.ret.clone(),
            header.ty.clone(),
            header.own.clone(),
        );
        self.closure_state.hoisting.push(Hoisting {
            scope: self.current_scope(),
            last: None,
            names: Vec::new(),
        });
        let mark = self.kept_mark();
        let past = header.past;
        let assigned = self.assign_nested_function(declaration, header);
        let hoisting = self.closure_state.hoisting.pop();
        let closure = match assigned {
            // (Its body walked past its header's stop, D-617 (4): left out,
            // and searched for its syntax, as at the base.)
            Ok(_) if past.is_some() => {
                let placeholder = self.statement_placeholder(declaration, mark)?;
                if past == Some(PastStop::Covered) {
                    self.report_unlowered_in(declaration)?;
                }
                HoistedClosure::LeftOut(placeholder)
            }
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
            stopped: past.is_some(),
            params,
            ret,
            ty,
            own,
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
    fn nested_function_binding(&mut self, function: &Hoisted) -> Step<Option<StmtId>> {
        // (One left out for its header's stop has none.)
        if function.stopped {
            return Ok(None);
        }
        let ast = self.ast;
        let name_node = function.declaration.name(ast);
        let name = self.ident(name_node)?;
        let span = name.span;
        let mut params = Vec::with_capacity(function.params.len());
        for param in &function.params {
            params.push(typed_param(param.name.clone(), param));
        }
        // The `let`, its closure and the closure's body are each a level
        // of the tree. (A defence, both bounds: the assignment of the
        // function's closure, lowered before, is as deep.)
        let body = self.below(name_node, 3, |lowerer| {
            lowerer.push_stmt(TypedStmtKind::Block(Vec::new()), span)
        })?;
        let closure = TypedExprKind::Closure {
            generics: function.own.generics.clone(),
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
        .map(Some)
    }
}

/// The type of the immediately invoked closure of the parameters `params`
/// and the checker's type `own`: of their slots, a call leaving out the
/// omittable ones their forms count (a closure of a rest parameter keeps
/// its own, [`own_rest_type`]). The checker counts the arguments where it
/// makes the closure's signature before a spread array literal is typed a
/// tuple of its elements, and types the parameters after
/// (`((y, z) => z)(...[1, 2])` is of `(y: number, z?: number | undefined)`
/// with a `z` of `number`): the closure's one call passes every argument
/// its parameters' types count, so the parameters' own type is its.
fn invoked_closure_type(params: &[super::parameters::Parameter], own: Type) -> Type {
    if params
        .iter()
        .any(|param| param.form == super::parameters::Form::Rest)
    {
        return own;
    }
    match own {
        Type::Function {
            generics,
            ret,
            predicate,
            has_rest,
            ..
        } => {
            let forms: Vec<super::parameters::Form> =
                params.iter().map(|param| param.form).collect();
            Type::Function {
                generics,
                params: params.iter().map(|param| param.slot.clone()).collect(),
                optional: super::parameters::omittable_count(&forms),
                ret,
                predicate,
                has_rest,
            }
        }
        other => other,
    }
}

/// The type of a closure of the parameters `params`, the result `ret` and the
/// type parameters `generics`, whose own type, the checker's, is `own` and names
/// an alias synthesized for a type met inside itself: of the types of its
/// signature. Where such a type is met decides what ends at the reference (the
/// result of a function that returns itself is the function type, and in the
/// function type the reference), so the two may be written apart for one type.
fn type_of_signature(
    params: &[super::parameters::Parameter],
    ret: &Type,
    generics: &GenericParameters,
    own: Type,
) -> Type {
    match own {
        Type::Function {
            optional,
            predicate,
            has_rest,
            ..
        } if generics.names.is_empty() || predicate.is_none() => Type::Function {
            generics: generics.clone(),
            params: params.iter().map(|param| param.slot.clone()).collect(),
            optional,
            ret: Box::new(ret.clone()),
            predicate,
            has_rest,
        },
        other => other,
    }
}

/// The type of a closure of the parameters `params` whose own type, the
/// checker's, is `own`: `own`, but where the closure's rest parameter is of
/// a tuple's type (INT-044, D-315), the type of its own rest parameter
/// (`parameters::with_tuple_rest`).
fn own_rest_type(params: &[super::parameters::Parameter], own: Type) -> Type {
    let tuple_rest = params.last().is_some_and(|last| {
        last.form == super::parameters::Form::Rest && matches!(last.slot.peel(), Type::Tuple(_))
    });
    if !tuple_rest {
        return own;
    }
    let forms: Vec<super::parameters::Form> = params.iter().map(|param| param.form).collect();
    super::parameters::with_tuple_rest(
        own,
        params.iter().map(|param| param.slot.clone()).collect(),
        super::parameters::omittable_count(&forms),
    )
}
