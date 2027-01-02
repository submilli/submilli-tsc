//! Row `missing-value` (D-098, D-126, INT-010, D-766): a read that may
//! find no value, decided over the lowered tree.
//!
//! TypeScript types an element of an array, a string or a `Uint8Array`, an
//! element of a tuple past its required ones, a key read through an index
//! signature and a capture group of a match as the element's type `T`,
//! though JavaScript gives `undefined` where nothing is there. The row
//! keeps `T` and decides each such read where it is used, as upstream's
//! back end runs it (`widened_missing_reads`, `maybe_missing_locals`,
//! `missing_reads_undefined`, `widened_bindings`; the contract's notes on
//! them):
//!
//! - at a check (`??` and `||` left, `!`, `typeof`, both sides of `===` and
//!   `!==`, a condition of `if`, `while`, `do`, `for` and `?:`, `&&` and
//!   `||` in one, a `switch`'s discriminant unless it is exhaustive with no
//!   `default`) a missing value is `undefined`: the read is typed
//!   `T | undefined` and its written type recorded;
//! - so it is where the value goes straight into a place whose declared
//!   type names `undefined` (an optional or `| undefined` parameter as
//!   instantiated, a written `| undefined` result, an object literal's
//!   property, an array literal's element, a class field's initializer, a
//!   target TypeScript does not narrow by the assignment, a cast);
//! - so it is where TypeScript narrows the place by the store to `T` (a
//!   global, a parameter, its default, a local a closure captures, a
//!   property or element target TypeScript narrows) and its declared type
//!   names `undefined`: row `missing-read-storage` (INT-141, `stored_reads`)
//!   decides the later reads the store reaches, which are checked (decided
//!   here as reads that may find no value) or its error;
//! - a function's own `let` or `const` without an annotation, captured by
//!   no closure, holds such a read as it is: stored as `T | undefined`, it
//!   is a check where a check uses it and throws `MissingValueError` with
//!   its message where anything else does; a local whose type names
//!   `undefined` holds it too, as TypeScript narrows it to `T`;
//! - anywhere else the read throws `MissingValueError` where it finds no
//!   value, which the back end does for a read typed `T`.
//!
//! A `JSON.stringify` call of a value that may have no JSON text
//! (`undefined`, a function), typed `string`, is such a read (O-126,
//! I-885): `JSON.stringify(v) ?? ""` takes its missing text as `undefined`.
//!
//! The pass runs once the lowering built the whole tree, over each root
//! (the top level, each function, each class member's body and field
//! initializer), in the evaluation order TypeScript's checker infers in:
//! first a walk that finds the locals a closure captures, then the walk
//! that decides. Each node is visited once a walk, the array of a call's
//! arguments too, which many reads share; the recursion is as
//! deep as the tree, which the lowering bounds (`MAX_TYPED_HEIGHT`).
//!
//! The lowering records what the tree cannot tell ([`MissingFacts`]): the
//! reads TypeScript resolved through an index signature, the values that
//! go into a parameter, a written result, an object literal's property or
//! an array literal's element whose type names `undefined`, the locals
//! with an annotation and the generic reads whose missing key reads
//! `undefined`.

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

use rustc_hash::{FxHashMap, FxHashSet};
use submilli_front_end::compiler_error::{CompilerFailure, CompilerStage};
use submilli_front_end::narrowing::{BindingId, cast_info_for};
use submilli_front_end::typed_ast::{
    ClosureBody, PostfixTarget, TypedArrayElement, TypedChainPart, TypedClassAccessor,
    TypedExprKind, TypedObjectFieldSource, TypedObjectMember, TypedParam, TypedStmtKind,
    TypedSwitchValue, TypedTypeDecl,
};
use submilli_front_end::{
    BinOp, ExprId, FileId, Intrinsic, MaybeMissingLocal, Span, StmtId, Type, TypedAst, UnOp,
};

use super::script::{Lowerer, MAX_TYPED_HEIGHT, Step, Stop};
use crate::prelude::{Node, SignatureKind, SyntaxKind, TypeData, TypeFlags, TypeId};
use crate::sources::Files;

/// What the lowering records for the pass that the tree cannot tell.
#[derive(Default)]
pub(super) struct MissingFacts {
    /// The spans of the element and property reads TypeScript resolved to
    /// no property: through an index signature (`may_find_no_value`), and
    /// of the `JSON.stringify` calls that may give no text
    /// (`text_may_miss`).
    pub(super) unresolved: FxHashSet<Span>,
    /// Those of [`Self::unresolved`] that are `JSON.stringify` calls: the
    /// error of a use of one a local holds says why it has no text (I-1018).
    pub(super) texts: FxHashSet<Span>,
    /// The values that go straight into a place whose type names
    /// `undefined` that the tree does not type (an argument's parameter, a
    /// written result, an object literal's property, an array literal's
    /// element, an assignment's target property or element TypeScript does
    /// not narrow by it, a static field's initializer).
    pub(super) places: FxHashSet<ExprId>,
    /// The name spans of the `let`s and `const`s with a written type.
    pub(super) annotated: FxHashSet<Span>,
    /// The name spans of the `let`s with no written type and no
    /// initializer, whose slot holds what is assigned to them (I-693).
    pub(super) auto_typed: FxHashSet<Span>,
    /// The values the lowering typed wider than TypeScript does (`ruled_out`),
    /// each that of a cast to the type of its place: the cast carries a missing
    /// value as the value does.
    pub(super) wider_values: FxHashSet<ExprId>,
    /// The operands of the operators the lowering typed `unknown`, since no
    /// more than their truth is used (`conditions`' `value_operands`): each
    /// takes a missing value as `undefined`.
    pub(super) tested_parts: FxHashSet<ExprId>,
    /// The discriminants held in `#switch_n` of the `switch`es that go on past
    /// their cases for a value none of them is (`switches`): each is a check
    /// (I-731).
    pub(super) checked_discriminants: FxHashSet<ExprId>,
    /// The right operands of the logical assignments (`??=`, `||=`,
    /// `&&=`) of a name: the operator of a local's is its stored value.
    pub(super) logical_rights: FxHashSet<ExprId>,
    /// The spans of the generic element reads (`o[k]` of a type
    /// parameter's value), each with whether its missing key reads
    /// `undefined`: TypeScript's base constraint of the read holds it.
    pub(super) generic_reads: FxHashMap<Span, bool>,
    /// The values assigned by `=`, `??=`, `||=` or `&&=` to each local,
    /// by its declaration, of the files in `walked`
    /// (`may_hold_missing_read`).
    assigned: FxHashMap<Node, Vec<Node>>,
    /// The source files whose assignments `assigned` holds.
    walked: FxHashSet<Node>,
    /// The locals, by their declarations, a destructuring assignment of
    /// the files in `walked` writes an element or a property to.
    destructured: FxHashSet<Node>,
    /// Whether each object or array literal's value is held at the type
    /// its members' contextual types come from
    /// (`literal_held_as_contextual`).
    literal_holders: FxHashMap<Node, bool>,
    /// Whether each local, by its declaration, may hold a read that may
    /// find no value (`declaration_holds`).
    holds: FxHashMap<Node, bool>,
    /// Whether each expression, without its parentheses, is or names a
    /// value that may be such a read (`may_hold_missing_read`): known for
    /// the expressions a walk that found none went through, and for those
    /// on the way to the one it found.
    values: FxHashMap<Node, bool>,
    /// The answers of none `holds` and `values` were given, in order: a
    /// local walk of `stored_reads` that fails or runs again forgets those
    /// given since it began ([`Self::forget_absent_values_since`]).
    absent: Vec<Answer>,
    /// The answers of one `holds` and `values` were given, for
    /// [`Self::forget_missing_values`].
    missing: Vec<Answer>,
    /// The reads of places a store of a missing value reaches that are
    /// checked or go into a place whose type names `undefined` (row
    /// `missing-read-storage`, `stored_reads`): decided as reads that may
    /// find no value, read at `T | undefined` from the place
    /// ([`Pass::unnarrow`]).
    pub(super) stored_reads: FxHashSet<ExprId>,
    /// The reads TypeScript types `never` of a local that may hold a value it
    /// rules out (`ruled_out`): more than a missing one is left there.
    pub(super) ruled_out_reads: FxHashSet<ExprId>,
    /// The values stored into a place TypeScript narrows by the store
    /// whose declared type names `undefined` (a module-level binding, a
    /// parameter and its default, a captured local, a property or an
    /// element TypeScript narrows) that may hold a read that may find no
    /// value: the store takes a missing value as `undefined` (row
    /// `missing-read-storage`, `stored_reads`).
    pub(super) storage_stores: FxHashSet<ExprId>,
    /// The name spans of the variables a function (or a class member's
    /// initializer) reads that another declares (`stored_reads`'
    /// `note_capture`, by their symbols): such a local is a capture, which
    /// holds no read ([`Pass::can_hold`], I-699).
    pub(super) captured: FxHashSet<Span>,
    /// The values where a read of row `missing-read-storage` goes that
    /// TypeScript would take as `T | undefined` had the place the row's
    /// type (`stored_reads`' `taken`): each takes a missing value as
    /// `undefined` (I-693).
    pub(super) taken: FxHashSet<ExprId>,
    /// The expressions whose value nothing follows past a cast the lowering
    /// wrote: an assertion to another type, and an operator whose right
    /// operand is cast (`conditions`' `left_out_operand`) beside a left one
    /// the back end does not follow. What they give is of their type.
    pub(super) held_values: FxHashSet<Node>,
    /// The expressions of which `held_values` says so or not: those lowered,
    /// and those of an initializer asked about before (`stale_reads`'
    /// `foresee_casts`).
    pub(super) decided_casts: FxHashSet<Node>,
}

/// An answer of [`MissingFacts`]' memos, logged by what it says for
/// [`MissingFacts::forget_absent_values_since`] and
/// [`MissingFacts::forget_missing_values`].
#[derive(Clone, Copy)]
enum Answer {
    /// `values`' answer of an expression.
    Value(Node),
    /// `holds`' answer of a local, by its declaration.
    Holds(Node),
}

impl MissingFacts {
    /// Forgets the answers of [`Lowerer::may_hold_missing_read`] given
    /// before the reads row `missing-read-storage` checks were known
    /// (`stored_reads`), which are values that may be a missing read.
    pub(super) fn forget_values(&mut self) {
        self.values.clear();
        self.holds.clear();
        self.absent.clear();
        self.missing.clear();
    }

    /// Whether `node` was answered to be a value that may be a read that may
    /// find no value.
    pub(super) fn is_known_missing(&self, node: Node) -> bool {
        self.values.get(&node) == Some(&true)
    }

    /// Forgets the answers that an expression or a local may hold a read that
    /// may find no value, in the work of those answers alone: given before an
    /// expression it may take that value from was held to its type
    /// (`held_values`).
    pub(super) fn forget_missing_values(&mut self) {
        for answer in std::mem::take(&mut self.missing) {
            match answer {
                Answer::Value(node) => self.values.remove(&node),
                Answer::Holds(node) => self.holds.remove(&node),
            };
        }
    }

    /// Forgets the answers that an expression or a local holds no read that
    /// may find no value, given before more reads row
    /// `missing-read-storage` checks were known (`stored_reads`' rounds):
    /// an answer that one does stays, as more such reads only add to it.
    pub(super) fn forget_absent_values(&mut self) {
        self.values.retain(|_, holds| *holds);
        self.holds.retain(|_, holds| *holds);
        self.absent.clear();
    }

    /// How many answers of none were given so far: the mark a local walk
    /// takes when it begins ([`Self::forget_absent_values_since`]).
    pub(super) fn absent_mark(&self) -> usize {
        self.absent.len()
    }

    /// Forgets the answers of none given since the log held `mark`
    /// answers, in the work of those answers alone. (No answer turns to one
    /// within a walk: each memo is read before it answers.)
    pub(super) fn forget_absent_values_since(&mut self, mark: usize) {
        while self.absent.len() > mark {
            let Some(answer) = self.absent.pop() else {
                break;
            };
            let (memo, node) = match answer {
                Answer::Value(node) => (&mut self.values, node),
                Answer::Holds(node) => (&mut self.holds, node),
            };
            memo.remove(&node);
        }
    }
}

/// The read a value may be missing by ([`Pass::origin`]).
#[derive(Clone, Copy)]
enum Origin {
    /// None: the value is no read that may miss.
    None,
    /// The read at this span.
    Read(Span),
    /// Reads that differ by the part that ran.
    Mixed,
}

/// What a walk of the values of some expressions found
/// (`value_sources`).
struct ValueSources {
    /// The expression the walk went through to a read that may find no
    /// value, or to a value known to be or name one, where it found one.
    found: Option<Node>,
    /// The declarations of the locals the expressions may be the value
    /// of, each with the name the walk read it by.
    declarations: Vec<(Node, Node)>,
    /// The expressions the walk went through, each with the one it came
    /// from (none for a root).
    from: FxHashMap<Node, Option<Node>>,
}

/// Decides the reads of `typed_ast` that may find no value, and gives the
/// types it wrote, each with the span of a node or a declaration of it;
/// `with_errors` where the tree comes beside errors.
///
/// # Errors
///
/// An internal failure where a node is missing from the tree or the tree
/// is taller than the lowering allows.
fn decide(
    typed_ast: &mut TypedAst,
    facts: &MissingFacts,
    files: &Files<'_>,
    with_errors: bool,
) -> Result<Vec<(Type, Span)>, CompilerFailure> {
    let roots = roots(typed_ast);
    let mut pass = Pass {
        ast: typed_ast,
        facts,
        files,
        entered: FxHashSet::default(),
        texts: FxHashMap::default(),
        mode: Mode::Captures,
        bindings: Vec::new(),
        by_span: FxHashMap::default(),
        visible: FxHashMap::default(),
        scopes: Vec::new(),
        captured: FxHashSet::default(),
        closures: 0,
        depth: 0,
        missable: FxHashSet::default(),
        never_elements: FxHashSet::default(),
        uses: FxHashMap::default(),
        written: Vec::new(),
        retyped: FxHashSet::default(),
        in_test: FxHashMap::default(),
        carries_stored: FxHashMap::default(),
        chain_reads: FxHashMap::default(),
        stored_visited: Vec::new(),
        plain_places: FxHashSet::default(),
        packed_generic: FxHashSet::default(),
    };
    for root in &roots {
        pass.root(root)?;
    }
    pass.mode = Mode::Decide;
    pass.entered.clear();
    for root in &roots {
        pass.root(root)?;
    }
    // A defence: every read of row `missing-read-storage` the walk met was
    // decided (widened, or left out of the tree by the check that took it),
    // as the rule accepted it only for that. (Of a tree that runs: beside an
    // error, the check that the rule found may be left out of it.)
    for id in pass.stored_visited.iter().filter(|_| !with_errors) {
        let expr = pass.ast.try_expr(*id).map_err(arena)?;
        if !pass.ast.widened_missing_reads.contains_key(id)
            && !matches!(expr.kind, TypedExprKind::Undefined)
        {
            return Err(internal(
                "a checked read of a place that may hold a missing value was not decided",
            ));
        }
    }
    Ok(pass.written)
}

/// A root of the tree the pass walks.
enum Root {
    /// A list of statements (the top level, a function's or a class
    /// member's body block), with the parameters it binds.
    Statements(Vec<StmtId>, Vec<(String, Span)>),
    /// A class field's initializer, with whether its field's type names
    /// `undefined` (or the field is optional).
    Initializer(ExprId, bool),
}

/// The names and spans of `params`.
fn parameters(params: &[TypedParam]) -> Vec<(String, Span)> {
    params
        .iter()
        .map(|param| (param.name.name.clone(), param.name.span))
        .collect()
}

/// The roots of `typed_ast`: the top level, each function's body, each
/// class member's body and each class field's initializer.
fn roots(typed_ast: &TypedAst) -> Vec<Root> {
    let mut roots = vec![Root::Statements(
        typed_ast.top_level_statements.clone(),
        Vec::new(),
    )];
    roots.extend(
        typed_ast
            .functions
            .iter()
            .map(|function| Root::Statements(vec![function.body], parameters(&function.params))),
    );
    for decl in &typed_ast.types {
        let TypedTypeDecl::Class(class) = decl else {
            continue;
        };
        if let Some(constructor) = &class.constructor {
            roots.push(Root::Statements(
                vec![constructor.body],
                parameters(&constructor.params),
            ));
        }
        for method in &class.methods {
            roots.push(Root::Statements(
                vec![method.body],
                parameters(&method.params),
            ));
        }
        for accessor in &class.accessors {
            let params = match accessor {
                TypedClassAccessor::Getter { .. } => Vec::new(),
                TypedClassAccessor::Setter { param, .. } => parameters(std::slice::from_ref(param)),
            };
            roots.push(Root::Statements(vec![accessor.body()], params));
        }
        for field in &class.fields {
            if let Some(initializer) = field.initializer {
                roots.push(Root::Initializer(
                    initializer,
                    field.optional || field.ty.names_undefined(),
                ));
            }
        }
    }
    roots
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// The first walk: the locals a closure captures.
    Captures,
    /// The second walk: the decisions.
    Decide,
}

/// A binding of the root being walked.
struct Local {
    name: String,
    /// Its declaration's name span (`maybe_missing_locals`' key).
    span: Span,
    /// How many closures the walk was in where it is declared.
    closures: u32,
    /// Whether a `let` or a `const` statement declares it (no parameter,
    /// no loop or catch variable).
    statement: bool,
    is_const: bool,
    /// Its declared type, once its declaration was walked.
    ty: Option<Type>,
    /// The read it holds, once it holds one.
    holds: Option<Span>,
    /// Whether it is stored as `T | undefined` though declared `T`: an
    /// unannotated local holding a read.
    widened_storage: bool,
    /// The type its reads take where the pass wrote its declaration's
    /// type `T | undefined`: a temporary holding `typeof`'s operand.
    retyped: Option<Type>,
    /// A held value ([`is_held_value`]) whose value goes into a place
    /// whose type names `undefined` (the assignment's target, the
    /// dispatched call's parameter): its uses there take a missing value
    /// as `undefined`.
    assigned_place: bool,
}

struct Pass<'t, 'f> {
    ast: &'t mut TypedAst,
    facts: &'t MissingFacts,
    files: &'t Files<'f>,
    /// The arrays of a call's arguments (`tuple_call_spread_sources`) the
    /// walk entered: evaluated once, at the first of the reads that share
    /// one, and a walk at each would double at each nested call.
    entered: FxHashSet<ExprId>,
    /// The caller's text of each file asked for.
    texts: FxHashMap<FileId, Option<CallerText<'t>>>,
    mode: Mode,
    bindings: Vec<Local>,
    /// The binding each declaration's name span declares, in the root.
    by_span: FxHashMap<Span, usize>,
    /// The bindings in scope by name, innermost last.
    visible: FxHashMap<String, Vec<usize>>,
    /// The bindings each enclosing scope declares, innermost last.
    scopes: Vec<Vec<usize>>,
    /// The declarations (by name span) a closure uses from outside it.
    captured: FxHashSet<Span>,
    closures: u32,
    depth: u32,
    /// The reads that may find no value, and the nodes whose value is one
    /// (a conditional's branch, a comma's result).
    missable: FxHashSet<ExprId>,
    /// The reads of an element of a `never[]`, in `missable` until a local
    /// would hold one ([`Pass::leave_never_elements`]).
    never_elements: FxHashSet<ExprId>,
    /// The uses of a local holding a read (a `LocalRef`, or a `Narrowed`
    /// read of one), with the local.
    uses: FxHashMap<ExprId, usize>,
    /// The types the pass wrote, each with the span of its node or
    /// declaration: their runtime tests and shapes are the tree's.
    written: Vec<(Type, Span)>,
    /// The nodes whose type the pass wrote: a literal holding one takes
    /// its type.
    retyped: FxHashSet<ExprId>,
    /// Whether each node decided in a test took a missing value
    /// (`absorb_in_test`).
    in_test: FxHashMap<ExprId, bool>,
    /// Whether each value asked of carries a read of row
    /// `missing-read-storage` (`carries_stored_read`).
    carries_stored: FxHashMap<ExprId, bool>,
    /// The read the value each chain's held value (`#chain_n`, by its
    /// name's span) may be missing by, where it took one.
    chain_reads: FxHashMap<Span, Span>,
    /// The reads of row `missing-read-storage` the deciding walk met
    /// (`MissingFacts::stored_reads`), each decided by the walk's end.
    stored_visited: Vec<ExprId>,
    /// The reads of row `missing-read-storage` TypeScript narrowed to
    /// `never` read as their place's plain read
    /// ([`Self::read_place_plainly`]).
    plain_places: FxHashSet<ExprId>,
    /// The array and tuple literals that pack the rest arguments of a call
    /// of a generic function ([`Self::packed_literal`]).
    packed_generic: FxHashSet<ExprId>,
}

/// The slack past the lowering's height a walk allows (a node of the tree
/// is one level of it, and a widening walks back down a branch).
const SLACK: u32 = 2;

/// `Ok` where the type `ty` the pass wrote at `span` keeps to the
/// contract's limits on a type's size and depth (`type_size`), as each
/// type the lowering builds must; the limit's failure otherwise.
fn within_limits(ty: &Type, span: Span) -> Result<(), CompilerFailure> {
    submilli_front_end::type_size::check(ty)
        .map_err(|exceeded| super::types::TypeLimit::from(exceeded).into_failure(Some(span)))
}

fn internal(message: &str) -> CompilerFailure {
    CompilerFailure::Internal {
        stage: CompilerStage::Infer,
        span: None,
        message: format!("lowering: missing reads: {message}"),
    }
}

fn arena(error: submilli_front_end::arena::ArenaError) -> CompilerFailure {
    error.into_compiler_failure(CompilerStage::Infer)
}

impl Pass<'_, '_> {
    fn enter(&mut self) -> Result<(), CompilerFailure> {
        if self.depth > MAX_TYPED_HEIGHT.saturating_mul(SLACK) {
            return Err(internal("the tree is taller than the lowering allows"));
        }
        self.depth = self.depth.saturating_add(1);
        Ok(())
    }

    fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    fn deciding(&self) -> bool {
        self.mode == Mode::Decide
    }

    fn root(&mut self, root: &Root) -> Result<(), CompilerFailure> {
        self.bindings.clear();
        self.by_span.clear();
        self.visible.clear();
        self.scopes.clear();
        self.missable.clear();
        self.never_elements.clear();
        self.uses.clear();
        self.closures = 0;
        self.depth = 0;
        match root {
            Root::Statements(statements, params) => {
                self.push_scope();
                for (name, span) in params {
                    self.declare(name, *span, false, false);
                }
                self.declare_ahead(statements)?;
                let walked = statements
                    .iter()
                    .try_for_each(|statement| self.stmt(*statement));
                self.pop_scope();
                walked
            }
            Root::Initializer(value, names_undefined) => {
                self.expr(*value)?;
                if self.deciding() && *names_undefined {
                    self.absorb(*value)?;
                }
                Ok(())
            }
        }
    }

    // ----- Scopes -----

    fn push_scope(&mut self) {
        self.scopes.push(Vec::new());
    }

    fn pop_scope(&mut self) {
        for index in self.scopes.pop().unwrap_or_default() {
            if let Some(name) = self.bindings.get(index).map(|local| local.name.clone())
                && let Some(stack) = self.visible.get_mut(&name)
            {
                stack.pop();
            }
        }
    }

    /// Declares a binding in the innermost scope.
    fn declare(&mut self, name: &str, span: Span, statement: bool, is_const: bool) -> usize {
        let index = self.bindings.len();
        self.bindings.push(Local {
            name: name.to_string(),
            span,
            closures: self.closures,
            statement,
            is_const,
            ty: None,
            holds: None,
            widened_storage: false,
            retyped: None,
            assigned_place: false,
        });
        self.by_span.insert(span, index);
        self.visible
            .entry(name.to_string())
            .or_default()
            .push(index);
        if let Some(scope) = self.scopes.last_mut() {
            scope.push(index);
        }
        index
    }

    /// Declares the `let`s and `const`s of `statements` in the innermost
    /// scope: a closure before one may use it.
    fn declare_ahead(&mut self, statements: &[StmtId]) -> Result<(), CompilerFailure> {
        for statement in statements {
            let declared = match &self.ast.try_stmt(*statement).map_err(arena)?.kind {
                TypedStmtKind::Let { name, .. } => Some((name.name.clone(), name.span, false)),
                TypedStmtKind::Const { name, .. } => Some((name.name.clone(), name.span, true)),
                _ => None,
            };
            if let Some((name, span, is_const)) = declared {
                let initialization = self.ast.parameter_initializations.contains(statement);
                self.declare(&name, span, !initialization, is_const);
            }
        }
        Ok(())
    }

    /// The binding `name` names where the walk is.
    fn resolve(&self, name: &str) -> Option<usize> {
        self.visible
            .get(name)
            .and_then(|stack| stack.last().copied())
    }

    /// A use or a write of the local `name`: in the first walk, a capture
    /// where a closure uses a binding from outside it. (A root's use of a
    /// binding of another root, a class member's of a local around its
    /// class, is in the facts' `captured`, by the binding's symbol.)
    fn reference(&mut self, name: &str) {
        if self.deciding() {
            return;
        }
        if let Some(local) = self
            .resolve(name)
            .and_then(|index| self.bindings.get(index))
            && local.closures < self.closures
        {
            self.captured.insert(local.span);
        }
    }

    /// Whether the binding `index` may hold a read: a `let` or `const`
    /// statement's local, not a lowering's temporary but a held value
    /// ([`is_held_value`]), that no closure captures (the walk's, or the
    /// source's by symbol, `MissingFacts::captured`).
    fn can_hold(&self, index: usize) -> bool {
        self.bindings.get(index).is_some_and(|local| {
            local.statement
                && (!local.name.starts_with('#') || is_held_value(&local.name))
                && !self.captured.contains(&local.span)
                && !self.facts.captured.contains(&local.span)
        })
    }

    // ----- The walk -----

    fn stmt(&mut self, id: StmtId) -> Result<(), CompilerFailure> {
        self.enter()?;
        let walked = self.stmt_kind(id);
        self.leave();
        walked
    }

    fn stmt_kind(&mut self, id: StmtId) -> Result<(), CompilerFailure> {
        let kind = shallow(&self.ast.try_stmt(id).map_err(arena)?.kind);
        match kind {
            Shallow::Block(statements) => {
                self.push_scope();
                let walked = self
                    .declare_ahead(&statements)
                    .and_then(|()| statements.iter().try_for_each(|child| self.stmt(*child)));
                self.pop_scope();
                walked?;
            }
            Shallow::Local { value } => {
                self.expr(value)?;
                self.local(id)?;
            }
            Shallow::Rebox { name } => self.reference(&name),
            Shallow::If {
                condition,
                then_block,
                else_block,
            } => {
                self.expr(condition)?;
                if self.deciding() {
                    self.absorb_in_test(condition)?;
                }
                self.stmt(then_block)?;
                if let Some(else_block) = else_block {
                    self.stmt(else_block)?;
                }
            }
            Shallow::While { condition, body } => {
                self.expr(condition)?;
                if self.deciding() {
                    self.absorb_in_test(condition)?;
                }
                self.stmt(body)?;
            }
            Shallow::DoWhile { body, condition } => {
                self.stmt(body)?;
                self.expr(condition)?;
                if self.deciding() {
                    self.absorb_in_test(condition)?;
                }
            }
            Shallow::For {
                init,
                condition,
                update,
                body,
            } => {
                self.push_scope();
                let walked = self.for_parts(&init, condition, update, body);
                self.pop_scope();
                walked?;
            }
            Shallow::ForOf {
                name,
                span,
                iter,
                body,
            } => {
                self.expr(iter)?;
                self.push_scope();
                self.declare(&name, span, false, false);
                let walked = self.stmt(body);
                self.pop_scope();
                walked?;
            }
            Shallow::Switch {
                discriminant,
                labels,
                bodies,
            } => {
                self.expr(discriminant)?;
                // (A discriminant read as its place's plain read, I-704,
                // states the place's type too.)
                // (A discriminant held in `#switch_n`, `local`, is read at
                // its type with `undefined` where it holds a checked read.)
                if self.deciding()
                    && !self.ast.exhaustive_switches.contains(&discriminant)
                    && (self.absorb(discriminant)?
                        || self.plain_places.contains(&discriminant)
                        || self.holds_checked_read(discriminant)?)
                {
                    self.widen_discriminant(id, discriminant)?;
                }
                for label in labels {
                    self.expr(label)?;
                }
                for body in bodies {
                    self.stmt(body)?;
                }
            }
            Shallow::Return(value) => {
                if let Some(value) = value {
                    self.expr(value)?;
                    self.place(value)?;
                }
            }
            Shallow::Expr(value) => self.expr(value)?,
            Shallow::Discarded(value) => {
                self.expr(value)?;
                if self.deciding() {
                    self.discard(value)?;
                }
            }
            Shallow::Try {
                body,
                catches,
                finally,
            } => {
                self.stmt(body)?;
                for (name, span, body) in catches {
                    self.push_scope();
                    self.declare(&name, span, false, false);
                    let walked = self.stmt(body);
                    self.pop_scope();
                    walked?;
                }
                if let Some(finally) = finally {
                    self.stmt(finally)?;
                }
            }
            Shallow::AssignLocal { name, value } => {
                self.expr(value)?;
                self.reference(&name);
                self.assign_local(id)?;
            }
            Shallow::Assign { parts, value } => {
                for part in parts {
                    self.expr(part)?;
                }
                self.expr(value)?;
                self.place(value)?;
            }
            Shallow::NarrowRegion { source, body } => {
                self.expr(source)?;
                self.stmt(body)?;
            }
            Shallow::None => {}
        }
        Ok(())
    }

    fn for_parts(
        &mut self,
        init: &[StmtId],
        condition: Option<ExprId>,
        update: Option<StmtId>,
        body: StmtId,
    ) -> Result<(), CompilerFailure> {
        self.declare_ahead(init)?;
        for statement in init {
            self.stmt(*statement)?;
        }
        if let Some(condition) = condition {
            self.expr(condition)?;
            if self.deciding() {
                self.absorb_in_test(condition)?;
            }
        }
        self.stmt(body)?;
        if let Some(update) = update {
            self.stmt(update)?;
        }
        Ok(())
    }

    fn expr(&mut self, id: ExprId) -> Result<(), CompilerFailure> {
        if self.ast.tuple_call_spread_sources.contains(&id) && !self.entered.insert(id) {
            return Ok(());
        }
        self.enter()?;
        let walked = self.expr_kind(id);
        self.leave();
        walked?;
        if self.deciding() && self.facts.taken.contains(&id) {
            self.absorb(id)?;
        }
        Ok(())
    }

    fn expr_kind(&mut self, id: ExprId) -> Result<(), CompilerFailure> {
        let expr = self.ast.try_expr(id).map_err(arena)?;
        match &expr.kind {
            TypedExprKind::LocalRef { ident, .. } => {
                let name = ident.name.clone();
                self.reference(&name);
                if self.deciding() {
                    self.local_use(id, &name)?;
                }
                return Ok(());
            }
            TypedExprKind::Sequence { stmts, result } => {
                let (stmts, result) = (stmts.clone(), *result);
                self.push_scope();
                let walked = self.declare_ahead(&stmts).and_then(|()| {
                    stmts
                        .iter()
                        .try_for_each(|statement| self.stmt(*statement))
                        .and_then(|()| self.expr(result))
                });
                self.pop_scope();
                walked?;
                if self.deciding() {
                    self.forward(id, result)?;
                    self.note_carrier(id, &[result])?;
                }
                return Ok(());
            }
            TypedExprKind::Closure {
                params,
                body,
                captured,
                ..
            } => {
                let params = parameters(params);
                let captured: Vec<String> =
                    captured.iter().map(|var| var.name.name.clone()).collect();
                let body = match body {
                    ClosureBody::Expr(value) => Err(*value),
                    ClosureBody::Block(block) => Ok(*block),
                };
                for name in &captured {
                    if !self.deciding()
                        && let Some(local) = self.resolve(name).and_then(|i| self.bindings.get(i))
                    {
                        self.captured.insert(local.span);
                    }
                }
                self.closures = self.closures.saturating_add(1);
                self.push_scope();
                for (name, span) in &params {
                    self.declare(name, *span, false, false);
                }
                let walked = match body {
                    Err(value) => self.expr(value).and_then(|()| self.place(value)),
                    Ok(block) => self.stmt(block),
                };
                self.pop_scope();
                self.closures = self.closures.saturating_sub(1);
                return walked;
            }
            _ => {}
        }
        let last = match &expr.kind {
            TypedExprKind::GenericCall { args, .. } => args.last().map(|arg| arg.expr),
            TypedExprKind::CallClosure {
                args, type_args, ..
            } if !type_args.is_empty() => args.last().copied(),
            _ => None,
        };
        if let Some(last) = last
            && self.ast.is_rest_packed_call(expr.span)
            && self
                .ast
                .authored_call_arguments(expr.span)
                .is_none_or(|authored| !authored.iter().any(|argument| argument.expr_id() == last))
        {
            self.packed_generic.extend(self.packed_literal(last)?);
        }
        let expr = self.ast.try_expr(id).map_err(arena)?;
        let children = children(&expr.kind);
        for child in &children.walked {
            self.expr(*child)?;
        }
        if let Some(name) = &children.local {
            self.reference(name);
        }
        if !self.deciding() {
            return Ok(());
        }
        let expr = self.ast.try_expr(id).map_err(arena)?;
        if self.facts.stored_reads.contains(&id) {
            if Self::decided_type(&expr.ty) {
                self.missable.insert(id);
                self.stored_visited.push(id);
            } else if matches!(expr.ty.peel(), Type::Never) {
                // A read TypeScript narrowed to `never` (`G === undefined`
                // after the store), which holds `undefined` under the row:
                // the place's own read, of its declared type, where it is
                // checked or taken (I-704).
                self.read_place_plainly(id)?;
            }
        }
        let expr = self.ast.try_expr(id).map_err(arena)?;
        match &expr.kind {
            TypedExprKind::Binary { op, lhs, rhs } => {
                let (op, lhs, rhs) = (*op, *lhs, *rhs);
                match op {
                    BinOp::Eq | BinOp::NotEq => {
                        self.absorb(lhs)?;
                        self.absorb(rhs)?;
                    }
                    // Its value may be its right operand's (and an `&&`'s
                    // its left operand's falsy one): a missing read of
                    // either reaches a check or a place where the operator
                    // does (I-696; D-767's `||` and `&&` outside a test).
                    BinOp::Or => {
                        self.absorb_in_test(lhs)?;
                        self.forward(id, rhs)?;
                        self.note_carrier(id, &[rhs])?;
                    }
                    BinOp::And => {
                        self.forward(id, lhs)?;
                        // (What `t &&= c[0]` stores, whose operator names the
                        // `undefined` of `t` itself.)
                        if self.facts.logical_rights.contains(&rhs) && self.names_holder(lhs)? {
                            self.leave_never_elements(rhs)?;
                        }
                        self.forward(id, rhs)?;
                        self.note_carrier(id, &[lhs, rhs])?;
                    }
                    _ => {}
                }
            }
            TypedExprKind::Unary {
                op: UnOp::Not,
                operand,
            } => {
                let operand = *operand;
                self.absorb_in_test(operand)?;
            }
            TypedExprKind::TypeofTag { value, .. } => {
                let value = *value;
                self.absorb(value)?;
            }
            // `instanceof` tests its operand: a missing value is no
            // instance (I-692).
            TypedExprKind::InstanceOf { value, .. } => {
                let value = *value;
                self.absorb(value)?;
            }
            // A non-null assertion, which the runtime checks (O-42), of a
            // read of row `missing-read-storage` (`stored_reads`): checked
            // at its place's type with `undefined` (I-692). (A read that
            // may find no value throws its own error first.)
            TypedExprKind::NonNullAssert { value } => {
                let value = *value;
                if self.carries_stored_read(value)? {
                    self.absorb(value)?;
                }
            }
            TypedExprKind::NullishCoalesce { lhs, rhs } => {
                let (lhs, rhs) = (*lhs, *rhs);
                self.absorb(lhs)?;
                self.forward(id, rhs)?;
                // Its value may be its right operand's: a missing read of
                // it reaches a check where the `??` does (`a ?? b ?? 8`).
                self.note_carrier(id, &[rhs])?;
            }
            TypedExprKind::Ternary { cond, then_, else_ } => {
                let (cond, then_, else_) = (*cond, *then_, *else_);
                self.absorb_in_test(cond)?;
                self.forward(id, then_)?;
                self.forward(id, else_)?;
                self.note_carrier(id, &[then_, else_])?;
            }
            TypedExprKind::EffectThen { effect, result } => {
                let (effect, result) = (*effect, *result);
                // The effect's value goes nowhere (a comma's left operand,
                // `void`'s operand), as an expression statement's: a store
                // it ends in takes its value as such a store does (I-701).
                self.discard(effect)?;
                self.forward(id, result)?;
                self.note_carrier(id, &[result])?;
            }
            TypedExprKind::Cast {
                value,
                target_ty,
                check,
            } => {
                let (value, names_undefined, target_holds_undefined, checked) = (
                    *value,
                    target_ty.names_undefined(),
                    target_ty.holds_undefined(),
                    check.is_some(),
                );
                if self.retyped.contains(&value) && self.dissolve_identity_cast(id, value)? {
                    // A literal the pass retyped to the cast's own type
                    // (`{ v: xs[5] } as { v: number | undefined }`): the
                    // literal in the cast's place.
                } else if names_undefined {
                    if self.absorb(value)? {
                        self.dissolve_identity_cast(id, value)?;
                    }
                } else if target_holds_undefined {
                    // A cast to `unknown`, which holds `undefined` (I-695).
                    self.absorb(value)?;
                } else if !checked && self.plain_places.contains(&value) {
                    // A cast with no check of a place's plain read, which
                    // TypeScript typed `never` (`read_place_plainly`): its
                    // value is the place's, `undefined` included, typed
                    // with it, and is such a read in turn (I-704): the read
                    // itself where that is its own type (as a cast of a
                    // value to its own type is no cast).
                    let expr = self.ast.try_expr_mut(id).map_err(arena)?;
                    if let TypedExprKind::Cast { target_ty, .. } = &mut expr.kind {
                        *target_ty = Type::union(vec![target_ty.clone(), Type::Undefined]);
                    }
                    expr.ty = Type::union(vec![expr.ty.clone(), Type::Undefined]);
                    self.written.push((expr.ty.clone(), expr.span));
                    self.retyped.insert(id);
                    self.plain_places.insert(id);
                    self.dissolve_identity_cast(id, value)?;
                } else if !checked || self.facts.wider_values.contains(&value) {
                    // A widening cast (`xs[3] as P` of a `Q[]`): its value
                    // is its operand's, a missing one included, which
                    // reaches a check where the cast does (I-690).
                    self.note_carrier(id, &[value])?;
                } else if self.carries_stored_read(value)? {
                    // A cast with a run-time check (row `checked-as`) of a
                    // read of row `missing-read-storage`: it tests the
                    // place's value, `undefined` included, as a non-null
                    // assertion does (I-723). (A read that may find no
                    // value throws its own error first.)
                    self.absorb(value)?;
                }
            }
            TypedExprKind::Narrowed { source, .. } => {
                let source = *source;
                self.narrowed_use(id, source)?;
                // A read TypeScript narrowed to `never` by a check of the
                // same reference (`xs[0] ?? (xs[0] ?? 1)`), whose read
                // may find no value: a missing read at its own check,
                // read there as the plain read (I-669).
                // So is every other view of such a read: of a type
                // parameter's value that TypeScript reads at its bound
                // (`xs[0]` of a `T[]` whose `T extends A | B`, I-3569), and
                // of one that an earlier test narrowed without a word of a
                // missing value (`r["k"]` past `r["k"] === "a"`).
                if self.missable.contains(&source) {
                    self.narrowed_read(id, source)?;
                }
            }
            TypedExprKind::IndexAccess { receiver, index } => {
                let (receiver, index) = (*receiver, *index);
                self.index_read(id, receiver, index)?;
            }
            TypedExprKind::FieldAccess { receiver, name, .. } => {
                let (receiver, name) = (*receiver, name.name.clone());
                self.field_read(id, receiver, &name)?;
            }
            TypedExprKind::IntrinsicCall {
                kind: Intrinsic::JsonStringify,
                ..
            } => {
                if Self::decided_type(&expr.ty) && self.facts.unresolved.contains(&expr.span) {
                    self.missable.insert(id);
                }
            }
            TypedExprKind::ObjectLiteral { .. } => self.object_literal(id)?,
            TypedExprKind::ArrayLiteral { .. } => self.array_literal(id)?,
            TypedExprKind::TupleLiteral { .. } => self.tuple_literal(id)?,
            _ => {}
        }
        for value in children.places {
            self.place(value)?;
        }
        Ok(())
    }

    // ----- Reads -----

    /// Whether a read typed `ty` is one the row decides: of a type with no
    /// room for `undefined`, and no error.
    fn decided_type(ty: &Type) -> bool {
        !ty.holds_undefined() && !matches!(ty.peel(), Type::Error | Type::Never)
    }

    fn index_read(
        &mut self,
        id: ExprId,
        receiver: ExprId,
        index: ExprId,
    ) -> Result<(), CompilerFailure> {
        let expr = self.ast.try_expr(id).map_err(arena)?;
        // A call's spread slot reads `undefined` where it is absent
        // (`call_spread_index_reads`): no read of the program's. (A
        // parameter's input, `parameter_inputs`, is a `LocalRef`, which
        // the validator holds it to, never an element read.)
        if self.ast.call_spread_index_reads.contains(&id) {
            return Ok(());
        }
        let span = expr.span;
        if !Self::decided_type(&expr.ty) {
            // An element of an array that TypeScript types `never[]` (`c[0]`
            // of a `const c = (b = [])`, I-3784): the back end gives what the
            // array holds and throws where it holds none, unless the read is
            // typed with `undefined`. (A missing key of a `never` record it
            // gives as `undefined` already.)
            if matches!(expr.ty.peel(), Type::Never) {
                let index = &self.ast.try_expr(index).map_err(arena)?.kind;
                let receiver = self.ast.source_type(receiver).map_err(arena)?;
                if element_read_may_miss(receiver, index) == Some(true) {
                    self.missable.insert(id);
                    self.never_elements.insert(id);
                }
            }
            return Ok(());
        }
        if let Some(gives_undefined) = self.facts.generic_reads.get(&span) {
            if *gives_undefined {
                self.ast.missing_reads_undefined.insert(id);
            } else {
                self.missable.insert(id);
            }
            return Ok(());
        }
        let receiver_ty = self.ast.source_type(receiver).map_err(arena)?;
        let index_expr = self.ast.try_expr(index).map_err(arena)?;
        let may_miss = match element_read_may_miss(receiver_ty, &index_expr.kind) {
            Some(may_miss) => may_miss,
            None => match object_read_may_miss(receiver_ty, &index_expr.ty) {
                Some(may_miss) => may_miss,
                None => self.facts.unresolved.contains(&span),
            },
        };
        if may_miss {
            self.missable.insert(id);
        }
        Ok(())
    }

    fn field_read(
        &mut self,
        id: ExprId,
        receiver: ExprId,
        name: &str,
    ) -> Result<(), CompilerFailure> {
        let expr = self.ast.try_expr(id).map_err(arena)?;
        if !Self::decided_type(&expr.ty) {
            return Ok(());
        }
        let span = expr.span;
        let receiver_ty = self.ast.source_type(receiver).map_err(arena)?;
        let may_miss = match receiver_ty.peel() {
            Type::Object {
                fields,
                index,
                more_indexes,
            } => !fields.contains_key(name) && (index.is_some() || !more_indexes.is_empty()),
            _ => self.facts.unresolved.contains(&span),
        };
        if may_miss {
            self.missable.insert(id);
        }
        Ok(())
    }

    /// A conditional, a comma, an `EffectThen` or a `??` whose value is one
    /// of `parts`: a missing read where a part may be one and its type has
    /// no room for `undefined`. One TypeScript typed `never` whose part is
    /// a place's plain read (`read_place_plainly`) is typed as its parts
    /// together, and is such a read in turn (I-704), with those of its other
    /// parts that may find no value taken as `undefined`. One of only parts
    /// that may find none is a missing read typed as them once it is taken
    /// ([`Self::type_as_its_parts`], I-726).
    fn note_carrier(&mut self, id: ExprId, parts: &[ExprId]) -> Result<(), CompilerFailure> {
        let ty = &self.ast.try_expr(id).map_err(arena)?.ty;
        if matches!(ty.peel(), Type::Never)
            && parts.iter().any(|part| self.plain_places.contains(part))
        {
            for part in parts {
                self.absorb(*part)?;
            }
            let ty = self.type_of_parts(parts)?;
            let expr = self.ast.try_expr_mut(id).map_err(arena)?;
            expr.ty = ty;
            self.written.push((expr.ty.clone(), expr.span));
            self.retyped.insert(id);
            self.plain_places.insert(id);
            return Ok(());
        }
        let ty = &self.ast.try_expr(id).map_err(arena)?.ty;
        if (Self::decided_type(ty) || matches!(ty.peel(), Type::Never))
            && parts.iter().any(|part| self.may_be_missing(*part))
        {
            self.missable.insert(id);
        }
        Ok(())
    }

    /// The type of a value that is one of `parts`.
    fn type_of_parts(&self, parts: &[ExprId]) -> Result<Type, CompilerFailure> {
        let mut types = Vec::with_capacity(parts.len());
        for part in parts {
            types.push(self.ast.try_expr(*part).map_err(arena)?.ty.clone());
        }
        Ok(Type::union(types))
    }

    /// Types the value `id`, one of parts that may find no value which
    /// [`Self::widen`] took, as those parts together where TypeScript typed
    /// it `never` (a read past a check of itself, `(c ? xs[0] : xs[0]) ?? 5`):
    /// what [`Self::unnarrow`] does for the read alone (I-726).
    fn type_as_its_parts(&mut self, id: ExprId) -> Result<(), CompilerFailure> {
        let expr = self.ast.try_expr(id).map_err(arena)?;
        if !matches!(expr.ty.peel(), Type::Never) {
            return Ok(());
        }
        let parts = carried_parts(&expr.kind);
        if parts.is_empty() {
            return Ok(());
        }
        let ty = self.type_of_parts(&parts)?;
        // (Of elements of a `never[]` alone it is the `never` it was, which
        // `widen` types with `undefined`.)
        if ty != Type::Undefined {
            self.ast.try_expr_mut(id).map_err(arena)?.ty = ty;
        }
        Ok(())
    }

    /// A `LocalRef` of `name`: a use of a local holding a read, which
    /// takes it as `undefined` where its own type names `undefined`.
    fn local_use(&mut self, id: ExprId, name: &str) -> Result<(), CompilerFailure> {
        let Some(index) = self.resolve(name) else {
            return Ok(());
        };
        if let Some(retyped) = self
            .bindings
            .get(index)
            .and_then(|local| local.retyped.clone())
        {
            let expr = self.ast.try_expr_mut(id).map_err(arena)?;
            if expr.ty != retyped {
                expr.ty = retyped.clone();
                self.written.push((retyped, expr.span));
                self.retyped.insert(id);
            }
            return Ok(());
        }
        if self
            .bindings
            .get(index)
            .is_none_or(|local| local.holds.is_none())
        {
            return Ok(());
        }
        self.uses.insert(id, index);
        if use_names_undefined(&self.ast.try_expr(id).map_err(arena)?.ty) {
            self.widen(id)?;
        }
        Ok(())
    }

    /// A `Narrowed` read whose source reads a local holding a read: a use
    /// of it, read as the local's plain read at the narrowed type (as
    /// upstream's checker reads it: a narrowing never proves the value
    /// present, and the back end tests such a read where its type has no
    /// room for `undefined`), which takes it as `undefined` where the
    /// narrowed type names `undefined`.
    fn narrowed_use(&mut self, id: ExprId, source: ExprId) -> Result<(), CompilerFailure> {
        let Some(index) = self.uses.get(&source).copied() else {
            return Ok(());
        };
        if self.facts.ruled_out_reads.contains(&id) {
            self.uses.remove(&source);
            return Ok(());
        }
        let inner = match &self.ast.try_expr(id).map_err(arena)?.kind {
            TypedExprKind::Narrowed { inner, .. } => *inner,
            _ => return Ok(()),
        };
        self.read_plainly(id, source, inner)?;
        self.uses.remove(&source);
        self.uses.insert(id, index);
        if use_names_undefined(&self.ast.try_expr(id).map_err(arena)?.ty) {
            self.widen(id)?;
        }
        Ok(())
    }

    /// A `Narrowed` read `id` whose source, an element's or a key's read, may
    /// find no value: such a read itself, which takes a missing value as
    /// `undefined` at once where its own type names it (the bound `N |
    /// undefined` of a `T`, whose plain read at `T` has no room for it).
    fn narrowed_read(&mut self, id: ExprId, source: ExprId) -> Result<(), CompilerFailure> {
        let ty = &self.ast.try_expr(id).map_err(arena)?.ty;
        if Self::decided_type(ty) || matches!(ty.peel(), Type::Never) {
            self.missable.insert(id);
        } else if ty.names_undefined() {
            let narrowed = ty.clone();
            self.widen_source(id, source, narrowed)?;
        }
        Ok(())
    }

    /// Types the source `source` of the `Narrowed` read `id`, a read that may
    /// find no value, with `undefined`, and the view of it as `narrowed`.
    fn widen_source(
        &mut self,
        id: ExprId,
        source: ExprId,
        narrowed: Type,
    ) -> Result<(), CompilerFailure> {
        self.widen(source)?;
        let declared = self.ast.try_expr(source).map_err(arena)?.ty.clone();
        if let TypedExprKind::Narrowed { cast_info, .. } =
            &mut self.ast.try_expr_mut(id).map_err(arena)?.kind
        {
            *cast_info = cast_info_for(declared, narrowed);
        }
        Ok(())
    }

    fn may_be_missing(&self, id: ExprId) -> bool {
        self.missable.contains(&id) || self.uses.contains_key(&id)
    }

    /// The span of the read the value `id` may be missing by; `id`'s own
    /// where its parts may be missing by different reads (a conditional's
    /// branches, a chain's missing value and its later step), which names
    /// the whole value that ran.
    fn origin(&mut self, id: ExprId) -> Result<Option<Span>, CompilerFailure> {
        Ok(match self.origin_part(id)? {
            Origin::None => None,
            Origin::Read(span) => Some(span),
            Origin::Mixed => Some(self.ast.try_expr(id).map_err(arena)?.span),
        })
    }

    fn origin_part(&mut self, id: ExprId) -> Result<Origin, CompilerFailure> {
        self.enter()?;
        let found = self.origin_of(id);
        self.leave();
        found
    }

    fn origin_of(&mut self, id: ExprId) -> Result<Origin, CompilerFailure> {
        if let Some(index) = self.uses.get(&id) {
            return Ok(self
                .bindings
                .get(*index)
                .and_then(|local| local.holds)
                .map_or(Origin::None, Origin::Read));
        }
        if !self.missable.contains(&id) {
            return Ok(Origin::None);
        }
        let expr = self.ast.try_expr(id).map_err(arena)?;
        let parts = carried_parts(&expr.kind);
        if parts.is_empty() {
            return Ok(Origin::Read(expr.span));
        }
        let mut found = Origin::None;
        for part in parts {
            found = match (found, self.origin_part(part)?) {
                (found, Origin::None) => found,
                (Origin::None, part) => part,
                (Origin::Read(first), Origin::Read(other)) if first == other => found,
                _ => Origin::Mixed,
            };
        }
        Ok(found)
    }

    // ----- Decisions -----

    /// Takes a missing value of `id` as `undefined`, if it may be one. One of
    /// a type that holds `undefined` without naming it (`unknown`, `any`) is no
    /// read the row decides (`decided_type`), but may be such a read's value:
    /// that is taken, and the type is as it was (I-921). (A check is above the
    /// values it takes, and none of them above a check: each is walked once.)
    fn absorb(&mut self, id: ExprId) -> Result<bool, CompilerFailure> {
        if self.may_be_missing(id) {
            self.widen(id)?;
            return Ok(true);
        }
        let expr = self.ast.try_expr(id).map_err(arena)?;
        if expr.ty.holds_undefined() {
            let parts = carried_parts(&expr.kind);
            self.enter()?;
            let absorbed = parts
                .into_iter()
                .try_for_each(|part| self.absorb(part).map(|_| ()));
            self.leave();
            absorbed?;
        }
        Ok(false)
    }

    /// [`Self::absorb`] in a test: through `&&`, `||` and `!`.
    /// Each node is decided in a test once (`in_test`): a `!` or `||`
    /// over a chain of them would otherwise walk the chain again at each.
    fn absorb_in_test(&mut self, id: ExprId) -> Result<bool, CompilerFailure> {
        if let Some(absorbed) = self.in_test.get(&id) {
            return Ok(*absorbed);
        }
        self.enter()?;
        let absorbed = self.absorb_in_test_of(id);
        self.leave();
        let absorbed = absorbed?;
        self.in_test.insert(id, absorbed);
        Ok(absorbed)
    }

    fn absorb_in_test_of(&mut self, id: ExprId) -> Result<bool, CompilerFailure> {
        match self.ast.try_expr(id).map_err(arena)?.kind {
            TypedExprKind::Binary {
                op: BinOp::And | BinOp::Or,
                lhs,
                rhs,
            } => {
                let left = self.absorb_in_test(lhs)?;
                let right = self.absorb_in_test(rhs)?;
                if left || right {
                    self.widen(id)?;
                }
                Ok(left || right)
            }
            TypedExprKind::Unary {
                op: UnOp::Not,
                operand,
            } => self.absorb_in_test(operand),
            _ => self.absorb(id),
        }
    }

    /// `part`, the value of `id`, goes where `id`'s does: into a place
    /// that takes `undefined` where `id`'s type names it. Where the type
    /// holds `undefined` without naming it (`unknown`), a read of row
    /// `missing-read-storage` that `part` carries is taken as `undefined`
    /// there too: the rule (`value_use`) climbs every carrier to where
    /// its value goes, and a check there cannot decide a carrier of no
    /// type the row decides (`decided_type`). So is any of an operator of
    /// which no more than the truth is used (`tested_parts`).
    fn forward(&mut self, id: ExprId, part: ExprId) -> Result<(), CompilerFailure> {
        let ty = &self.ast.try_expr(id).map_err(arena)?.ty;
        let (names, holds) = (ty.names_undefined(), ty.holds_undefined());
        if names
            || self.facts.tested_parts.contains(&part)
            || (holds && self.carries_stored_read(part)?)
        {
            self.absorb(part)?;
        }
        Ok(())
    }

    /// `id` goes into a place the lowering recorded as naming `undefined`
    /// (or is the use of an assignment's held value that does).
    fn place(&mut self, id: ExprId) -> Result<(), CompilerFailure> {
        let assigned_place = self
            .uses
            .get(&id)
            .and_then(|index| self.bindings.get(*index))
            .is_some_and(|local| local.assigned_place);
        if self.deciding() && (self.facts.places.contains(&id) || assigned_place) {
            self.absorb(id)?;
        }
        self.storage_store(id)
    }

    /// Whether `id` reads an assignment's held value (`#assigned_<n>`).
    fn is_assigned_use(&self, id: ExprId) -> bool {
        self.is_use_of(id, super::assignments::ASSIGNED_TEMPORARY)
    }

    /// Whether `id` reads a lowering's temporary of the role `role`.
    fn is_use_of(&self, id: ExprId, role: &str) -> bool {
        self.uses
            .get(&id)
            .and_then(|index| self.bindings.get(*index))
            .is_some_and(|local| is_role(&local.name, role))
    }

    /// The value `id` of an expression statement, which goes nowhere: an
    /// assignment's held value it ends in (`o.a ??= xs[5];`), through a conditional's branches, a
    /// comma's result, or the right operand of `??`, `||` or `&&` (where
    /// a logical assignment's held value is), reads as `undefined`, and
    /// the parts on the way to it are typed with `undefined` too.
    fn discard(&mut self, id: ExprId) -> Result<bool, CompilerFailure> {
        self.enter()?;
        let discarded = self.discard_of(id);
        self.leave();
        discarded
    }

    fn discard_of(&mut self, id: ExprId) -> Result<bool, CompilerFailure> {
        let kind = &self.ast.try_expr(id).map_err(arena)?.kind;
        // A widening cast's operand is discarded with it, its target typed
        // with `undefined` where the operand is (as `widen_parts` types it).
        if let Some((value, target_ty)) = self.carried_cast(kind)
            && !target_ty.holds_undefined()
        {
            if !self.discard(value)? {
                return Ok(false);
            }
            let expr = self.ast.try_expr_mut(id).map_err(arena)?;
            widen_cast(&mut expr.kind);
            expr.ty = Type::union(vec![expr.ty.clone(), Type::Undefined]);
            self.written.push((expr.ty.clone(), expr.span));
            self.retyped.insert(id);
            return Ok(true);
        }
        // The parts whose value the discarded one may be (`carried_parts`:
        // a conditional's branches, a comma's result, `??`'s and `||`'s
        // right operand, both of `&&`'s), each discarded in turn.
        let parts = carried_parts(kind);
        let parts: Vec<ExprId> = match kind {
            _ if !parts.is_empty() => parts,
            // (A read of the program's own is no check here: the row
            // throws at it, `xs[5];` included; a read of row
            // `missing-read-storage` reads its place, which holds
            // `undefined`, I-692; a chain's missing value is the
            // `undefined` its `?.` gives, the read tested, I-706.)
            _ if self.is_assigned_use(id)
                || self.is_use_of(id, super::chains::MISSING_TEMPORARY)
                || self.facts.stored_reads.contains(&id) =>
            {
                return self.absorb(id);
            }
            _ => return Ok(false),
        };
        let mut widened = false;
        for part in parts {
            widened |= self.discard(part)?;
        }
        if widened {
            let expr = self.ast.try_expr_mut(id).map_err(arena)?;
            if !expr.ty.holds_undefined() {
                expr.ty = Type::union(vec![expr.ty.clone(), Type::Undefined]);
                self.written.push((expr.ty.clone(), expr.span));
                self.retyped.insert(id);
            }
        }
        Ok(widened)
    }

    /// Whether the value `id` is, or carries (`carried_parts`, a widening
    /// cast's operand), a read of row `missing-read-storage`
    /// (`stored_reads`), as the rule's `value_use` climbs to a `!` (I-692).
    /// A walk of the carriers below `id`, which stops at a value asked
    /// of before (the pass asks a carrier's parts before it): each value
    /// walked once per answer kept.
    fn carries_stored_read(&mut self, id: ExprId) -> Result<bool, CompilerFailure> {
        if let Some(carries) = self.carries_stored.get(&id) {
            return Ok(*carries);
        }
        let mut pending = vec![id];
        let mut carries = false;
        while let Some(at) = pending.pop() {
            if self.facts.stored_reads.contains(&at)
                || (at != id && self.carries_stored.get(&at).copied() == Some(true))
            {
                carries = true;
                break;
            }
            if at != id && self.carries_stored.contains_key(&at) {
                continue;
            }
            let kind = &self.ast.try_expr(at).map_err(arena)?.kind;
            match self.carried_cast(kind) {
                Some((value, _)) => pending.push(value),
                None => pending.extend(carried_parts(kind)),
            }
        }
        self.carries_stored.insert(id, carries);
        Ok(carries)
    }

    /// Types `id` `T | undefined`, recording its written type, and a
    /// conditional's or a comma's parts that may be missing too.
    fn widen(&mut self, id: ExprId) -> Result<(), CompilerFailure> {
        if self.ast.widened_missing_reads.contains_key(&id) {
            return Ok(());
        }
        self.enter()?;
        let widened = self.widen_parts(id);
        self.leave();
        widened?;
        let before = self.ast.try_expr(id).map_err(arena)?.ty.clone();
        self.unnarrow(id)?;
        self.type_as_its_parts(id)?;
        let expr = self.ast.try_expr_mut(id).map_err(arena)?;
        let written = expr.ty.clone();
        if !written.holds_undefined() {
            expr.ty = Type::union(vec![written.clone(), Type::Undefined]);
        }
        if expr.ty != before {
            self.written.push((expr.ty.clone(), expr.span));
            self.retyped.insert(id);
        }
        self.ast.widened_missing_reads.insert(id, written);
        // A cast with no check whose operand widening typed as its target
        // with `undefined` (a read narrowed to `never`, `xs[0] as number`
        // under `xs[0] === undefined`): the operand in its place, as a cast
        // of a value to its own type is no cast.
        if let TypedExprKind::Cast {
            value, check: None, ..
        } = &self.ast.try_expr(id).map_err(arena)?.kind
        {
            let value = *value;
            self.dissolve_identity_cast(id, value)?;
        }
        Ok(())
    }

    /// The value and the target of `kind` where it is a cast that gives its
    /// value, a missing one included: one with no check, or of an operator
    /// typed wider than TypeScript's type of it, which the cast is of.
    fn carried_cast<'k>(&self, kind: &'k TypedExprKind) -> Option<(ExprId, &'k Type)> {
        match kind {
            TypedExprKind::Cast {
                value,
                target_ty,
                check,
            } if check.is_none() || self.facts.wider_values.contains(value) => {
                Some((*value, target_ty))
            }
            _ => None,
        }
    }

    fn widen_parts(&mut self, id: ExprId) -> Result<(), CompilerFailure> {
        // A widening cast carrying its operand's missing value: the
        // operand typed with `undefined`, the cast to the target with it.
        let kind = &self.ast.try_expr(id).map_err(arena)?.kind;
        if let Some((value, target_ty)) = self.carried_cast(kind)
            && !target_ty.holds_undefined()
        {
            if !self.may_be_missing(value) {
                return Ok(());
            }
            self.widen(value)?;
            widen_cast(&mut self.ast.try_expr_mut(id).map_err(arena)?.kind);
            return Ok(());
        }
        let parts = carried_parts(&self.ast.try_expr(id).map_err(arena)?.kind);
        for part in parts {
            if self.may_be_missing(part) {
                self.widen(part)?;
            }
        }
        Ok(())
    }

    /// A read of row `missing-read-storage` (`stored_reads`) the lowering
    /// built narrowed to `T` (`Narrowed`), which [`Self::widen`] types `T |
    /// undefined`: read from the place at that type, the place's own read
    /// where its type is that (the source and the binding's read left out
    /// of the tree), narrowed to it otherwise. A read narrowed to `never`
    /// whose plain read may find no value (I-669) is that plain read, at
    /// its own type, which `widen` then types with `undefined`; one narrowed
    /// to another type (a type parameter's bound, I-3569) is narrowed from
    /// that plain read typed with it.
    fn unnarrow(&mut self, id: ExprId) -> Result<(), CompilerFailure> {
        let expr = self.ast.try_expr(id).map_err(arena)?;
        let TypedExprKind::Narrowed { source, inner, .. } = &expr.kind else {
            return Ok(());
        };
        let (source, inner) = (*source, *inner);
        if matches!(expr.ty.peel(), Type::Never) && self.missable.contains(&source) {
            // (I-669: the plain read, at its own type.)
            let source_expr = self.ast.try_expr(source).map_err(arena)?;
            let (kind, ty) = (source_expr.kind.clone(), source_expr.ty.clone());
            let expr = self.ast.try_expr_mut(id).map_err(arena)?;
            expr.kind = kind;
            expr.ty = ty;
            self.missable.remove(&source);
            for orphan in [source, inner] {
                let expr = self.ast.try_expr_mut(orphan).map_err(arena)?;
                expr.kind = TypedExprKind::Undefined;
                expr.ty = Type::Undefined;
                self.ast.widened_missing_reads.remove(&orphan);
                self.retyped.remove(&orphan);
            }
            return Ok(());
        }
        let is_missable = self.missable.contains(&source);
        if !self.facts.stored_reads.contains(&id) && !is_missable {
            return Ok(());
        }
        if expr.ty.holds_undefined() {
            return Ok(());
        }
        let widened = Type::union(vec![expr.ty.clone(), Type::Undefined]);
        // (I-3569: the read of a type parameter's value at its bound.)
        if is_missable {
            self.widen(source)?;
        }
        let source_expr = self.ast.try_expr(source).map_err(arena)?;
        if source_expr.ty == widened {
            let kind = source_expr.kind.clone();
            self.ast.try_expr_mut(id).map_err(arena)?.kind = kind;
            for orphan in [source, inner] {
                let expr = self.ast.try_expr_mut(orphan).map_err(arena)?;
                expr.kind = TypedExprKind::Undefined;
                expr.ty = Type::Undefined;
                self.ast.widened_missing_reads.remove(&orphan);
                self.retyped.remove(&orphan);
            }
            return Ok(());
        }
        let info = cast_info_for(source_expr.ty.clone(), widened.clone());
        if let TypedExprKind::Narrowed { cast_info, .. } =
            &mut self.ast.try_expr_mut(id).map_err(arena)?.kind
        {
            *cast_info = info;
        }
        let inner_expr = self.ast.try_expr_mut(inner).map_err(arena)?;
        inner_expr.ty = widened.clone();
        self.written.push((widened, inner_expr.span));
        self.retyped.insert(inner);
        Ok(())
    }

    /// The read `id` of row `missing-read-storage` TypeScript narrowed to
    /// `never`, which the lowering built as a `Narrowed` read of the place:
    /// the place's plain read in its stead, at the place's declared type
    /// (which names `undefined`), its source and inner read left out of
    /// the tree.
    fn read_place_plainly(&mut self, id: ExprId) -> Result<(), CompilerFailure> {
        let TypedExprKind::Narrowed { source, inner, .. } =
            &self.ast.try_expr(id).map_err(arena)?.kind
        else {
            return Err(internal(
                "a read narrowed to never of a place that may hold a missing value is no narrowed read",
            ));
        };
        let (source, inner) = (*source, *inner);
        let source_expr = self.ast.try_expr(source).map_err(arena)?;
        if !source_expr.ty.holds_undefined() {
            return Err(internal(
                "a read narrowed to never of a place that may hold a missing value reads no place of a type with undefined",
            ));
        }
        let (kind, ty) = (source_expr.kind.clone(), source_expr.ty.clone());
        let expr = self.ast.try_expr_mut(id).map_err(arena)?;
        expr.kind = kind;
        expr.ty = ty.clone();
        self.written.push((ty, expr.span));
        self.retyped.insert(id);
        self.plain_places.insert(id);
        for orphan in [source, inner] {
            let expr = self.ast.try_expr_mut(orphan).map_err(arena)?;
            expr.kind = TypedExprKind::Undefined;
            expr.ty = Type::Undefined;
            self.ast.widened_missing_reads.remove(&orphan);
            self.retyped.remove(&orphan);
        }
        Ok(())
    }

    /// The narrowed use `id` of a local holding a read, as the plain read
    /// `source` of the local at `id`'s type: its source and inner read
    /// are left out of the tree.
    fn read_plainly(
        &mut self,
        id: ExprId,
        source: ExprId,
        inner: ExprId,
    ) -> Result<(), CompilerFailure> {
        let source_expr = self.ast.try_expr(source).map_err(arena)?;
        let TypedExprKind::LocalRef { ident, boxed } = &source_expr.kind else {
            return Err(internal("a narrowed use reads no local"));
        };
        let kind = TypedExprKind::LocalRef {
            ident: ident.clone(),
            boxed: *boxed,
        };
        self.ast.try_expr_mut(id).map_err(arena)?.kind = kind;
        for orphan in [source, inner] {
            let expr = self.ast.try_expr_mut(orphan).map_err(arena)?;
            expr.kind = TypedExprKind::Undefined;
            expr.ty = Type::Undefined;
            self.ast.widened_missing_reads.remove(&orphan);
            self.retyped.remove(&orphan);
        }
        Ok(())
    }

    /// The cast `id` of the value `value`, which the pass widened to the
    /// cast's own type (`xs[i] as number | undefined`): the value in the
    /// cast's place, as the lowering steps through a cast to its operand's
    /// own type (`casts`), and the value's node left out of the tree.
    /// Whether it was of the cast's type, and so dissolved.
    fn dissolve_identity_cast(
        &mut self,
        id: ExprId,
        value: ExprId,
    ) -> Result<bool, CompilerFailure> {
        let cast = self.ast.try_expr(id).map_err(arena)?;
        let TypedExprKind::Cast { target_ty, .. } = &cast.kind else {
            return Ok(false);
        };
        let target = target_ty.clone();
        let inner = self.ast.try_expr(value).map_err(arena)?;
        if inner.ty != target {
            return Ok(false);
        }
        let (kind, ty) = (inner.kind.clone(), inner.ty.clone());
        let orphan = self.ast.try_expr_mut(value).map_err(arena)?;
        orphan.kind = TypedExprKind::Undefined;
        orphan.ty = Type::Undefined;
        let cast = self.ast.try_expr_mut(id).map_err(arena)?;
        cast.kind = kind;
        cast.ty = ty;
        if let Some(written) = self.ast.widened_missing_reads.remove(&value) {
            self.ast.widened_missing_reads.insert(id, written);
        }
        // (Taken as `undefined` there, the value is no missing read.)
        self.missable.remove(&value);
        self.uses.remove(&value);
        Ok(true)
    }

    // ----- Literals -----

    /// An object literal, its members walked: a property's value the
    /// lowering recorded as going into a property whose contextual type
    /// names `undefined` takes a missing value so, and the literal's field
    /// takes the type the pass wrote of its value (a nested literal's
    /// too).
    fn object_literal(&mut self, id: ExprId) -> Result<(), CompilerFailure> {
        let expr = self.ast.try_expr(id).map_err(arena)?;
        let TypedExprKind::ObjectLiteral { members, .. } = &expr.kind else {
            return Ok(());
        };
        if !matches!(expr.ty, Type::Object { .. }) {
            return Ok(());
        }
        let values: Vec<ExprId> = members
            .iter()
            .filter_map(|member| match member {
                TypedObjectMember::Value(value) | TypedObjectMember::Computed { value, .. } => {
                    Some(*value)
                }
                TypedObjectMember::Spread { .. } => None,
            })
            .collect();
        for value in &values {
            self.place(*value)?;
        }
        if !values.iter().any(|value| self.retyped.contains(value)) {
            return Ok(());
        }
        let mut updates = Vec::new();
        let expr = self.ast.try_expr(id).map_err(arena)?;
        if let TypedExprKind::ObjectLiteral { fields, .. } = &expr.kind {
            for (at, field) in fields.iter().enumerate() {
                if let TypedObjectFieldSource::Literal(value) = &field.source
                    && self.retyped.contains(value)
                {
                    let ty = self.ast.try_expr(*value).map_err(arena)?.ty.clone();
                    updates.push((at, field.name.name.clone(), ty));
                }
            }
        }
        if updates.is_empty() {
            return Ok(());
        }
        let expr = self.ast.try_expr_mut(id).map_err(arena)?;
        if let TypedExprKind::ObjectLiteral { fields, .. } = &mut expr.kind {
            for (at, _, ty) in &updates {
                if let Some(field) = fields.get_mut(*at) {
                    field.ty = ty.clone();
                }
            }
        }
        if let Type::Object { fields, .. } = &mut expr.ty {
            for (_, name, ty) in &updates {
                if let Some(field) = fields.get_mut(name) {
                    field.ty = ty.clone();
                }
            }
        }
        let span = expr.span;
        let ty = expr.ty.clone();
        if let TypedExprKind::ObjectLiteral { fields, .. } = &expr.kind {
            let layout = submilli_front_end::typed_ast::object_literal_layout(&ty, fields);
            self.written.push((layout, span));
        }
        self.written.push((ty, span));
        self.retyped.insert(id);
        Ok(())
    }

    /// The literal that packs the rest arguments of a call of a generic
    /// function or function value, `packed` its last argument, none the call
    /// writes: the array or tuple literal, or the one viewed as the rest's union. Its
    /// element types are those the callee declares, of its type parameters
    /// (`...x: T[]`), whose type arguments the call holds: an element that
    /// may be missing is taken as `undefined` where its type argument
    /// names it, and the literal keeps its type (I-889).
    fn packed_literal(&self, packed: ExprId) -> Result<Option<ExprId>, CompilerFailure> {
        Ok(match &self.ast.try_expr(packed).map_err(arena)?.kind {
            TypedExprKind::ArrayLiteral { .. } | TypedExprKind::TupleLiteral { .. } => Some(packed),
            TypedExprKind::Cast { value, .. } => {
                match &self.ast.try_expr(*value).map_err(arena)?.kind {
                    TypedExprKind::ArrayLiteral { .. } | TypedExprKind::TupleLiteral { .. } => {
                        Some(*value)
                    }
                    _ => None,
                }
            }
            _ => None,
        })
    }

    /// An array literal, its elements walked: an element the lowering
    /// recorded as going into an element whose contextual type names
    /// `undefined` takes a missing value so, and the literal's element
    /// type takes the types the pass wrote of its elements (but for one
    /// that packs a generic call's rest arguments, [`Self::packed_literal`]).
    fn array_literal(&mut self, id: ExprId) -> Result<(), CompilerFailure> {
        let expr = self.ast.try_expr(id).map_err(arena)?;
        let TypedExprKind::ArrayLiteral { elements, .. } = &expr.kind else {
            return Ok(());
        };
        let readonly = matches!(expr.ty, Type::Readonly(_));
        if !matches!(expr.ty.peel(), Type::Array(_)) {
            return Ok(());
        }
        let values: Vec<ExprId> = elements
            .iter()
            .filter_map(|element| match element {
                TypedArrayElement::Value(value) => Some(*value),
                TypedArrayElement::Spread(_) => None,
            })
            .collect();
        for value in &values {
            self.place(*value)?;
        }
        let mut members = Vec::new();
        for value in values.iter().filter(|value| self.retyped.contains(value)) {
            members.push(self.ast.try_expr(*value).map_err(arena)?.ty.clone());
        }
        if members.is_empty() || self.packed_generic.contains(&id) {
            return Ok(());
        }
        let expr = self.ast.try_expr_mut(id).map_err(arena)?;
        let TypedExprKind::ArrayLiteral { element_ty, .. } = &mut expr.kind else {
            return Ok(());
        };
        let element = Type::union(std::iter::once(element_ty.clone()).chain(members).collect());
        *element_ty = element.clone();
        let array = Type::Array(Box::new(element));
        expr.ty = if readonly {
            Type::Readonly(Box::new(array))
        } else {
            array
        };
        self.written.push((expr.ty.clone(), expr.span));
        self.retyped.insert(id);
        Ok(())
    }

    /// A tuple literal, its elements walked: an element whose type in the
    /// literal names `undefined`, or that the lowering recorded as going
    /// into such a place, takes a missing value so, and the literal's
    /// element types take the types the pass wrote of its elements (but for
    /// one that packs a generic call's rest arguments,
    /// [`Self::packed_literal`]).
    fn tuple_literal(&mut self, id: ExprId) -> Result<(), CompilerFailure> {
        let expr = self.ast.try_expr(id).map_err(arena)?;
        let TypedExprKind::TupleLiteral {
            elements,
            element_types,
        } = &expr.kind
        else {
            return Ok(());
        };
        let pairs: Vec<(ExprId, bool)> = elements
            .iter()
            .zip(element_types)
            .map(|(element, ty)| (*element, ty.names_undefined()))
            .collect();
        for (element, names_undefined) in &pairs {
            if *names_undefined {
                self.absorb(*element)?;
            } else {
                self.place(*element)?;
            }
        }
        let mut updates = Vec::new();
        for (at, (element, _)) in pairs.iter().enumerate() {
            if self.retyped.contains(element) {
                updates.push((at, self.ast.try_expr(*element).map_err(arena)?.ty.clone()));
            }
        }
        if updates.is_empty() || self.packed_generic.contains(&id) {
            return Ok(());
        }
        let expr = self.ast.try_expr_mut(id).map_err(arena)?;
        let TypedExprKind::TupleLiteral { element_types, .. } = &mut expr.kind else {
            return Ok(());
        };
        for (at, ty) in &updates {
            if let Some(slot) = element_types.get_mut(*at) {
                *slot = Type::union(vec![slot.clone(), ty.clone()]);
            }
        }
        let written = element_types.clone();
        // (One in a constant context is of the read-only form, I-607.)
        let tuple = match &mut expr.ty {
            Type::Readonly(mutable) => mutable.as_mut(),
            ty => ty,
        };
        if let Type::Tuple(tuple) = tuple {
            tuple.elements = written;
        }
        self.written.push((expr.ty.clone(), expr.span));
        self.retyped.insert(id);
        Ok(())
    }

    /// Whether `discriminant` reads a `switch`'s held discriminant
    /// (`#switch_n`) that `local` retyped to hold a checked read.
    fn holds_checked_read(&self, discriminant: ExprId) -> Result<bool, CompilerFailure> {
        let expr = self.ast.try_expr(discriminant).map_err(arena)?;
        Ok(matches!(
            &expr.kind,
            TypedExprKind::LocalRef { ident, .. }
                if is_role(&ident.name, super::switches::SWITCH_TEMPORARY)
        ) && self.retyped.contains(&discriminant))
    }

    fn widen_discriminant(
        &mut self,
        id: StmtId,
        discriminant: ExprId,
    ) -> Result<(), CompilerFailure> {
        let span = self.ast.try_stmt(id).map_err(arena)?.span;
        // A held one's written type is what its unmatched cases state, as a
        // plain one's is that `widen` lists.
        if self.holds_checked_read(discriminant)?
            && let TypedStmtKind::Switch {
                discriminant_ty, ..
            } = &self.ast.try_stmt(id).map_err(arena)?.kind
            && !discriminant_ty.holds_undefined()
            && !matches!(discriminant_ty.peel(), Type::Never)
        {
            let written = discriminant_ty.clone();
            self.ast.widened_missing_reads.insert(discriminant, written);
        }
        // A discriminant TypeScript narrowed to `never` by a check of the
        // same read (`xs[0] === undefined` around it) is the plain read
        // now (I-669, `unnarrow`): the switch states its type.
        let plain = self.ast.try_expr(discriminant).map_err(arena)?.ty.clone();
        let is_listed = self.ast.widened_missing_reads.contains_key(&discriminant);
        if let TypedStmtKind::Switch {
            discriminant_ty,
            unmatched,
            ..
        } = &mut self.ast.try_stmt_mut(id).map_err(arena)?.kind
            && !discriminant_ty.holds_undefined()
        {
            let is_never = matches!(discriminant_ty.peel(), Type::Never);
            let stated = if is_never {
                plain
            } else {
                discriminant_ty.clone()
            };
            *discriminant_ty = if stated.holds_undefined() {
                stated
            } else {
                Type::union(vec![stated, Type::Undefined])
            };
            // (Its cases leave `never` unmatched of either type; those of a
            // discriminant that is no listed read, a cast of one, state its
            // type.)
            if (is_never || !is_listed)
                && let Some(unmatched) = unmatched
            {
                unmatched.discriminant_ty = discriminant_ty.clone();
            }
            self.written.push((discriminant_ty.clone(), span));
        }
        Ok(())
    }

    // ----- Locals -----

    /// A `let` or `const` statement, its value walked.
    fn local(&mut self, id: StmtId) -> Result<(), CompilerFailure> {
        let statement = self.ast.try_stmt(id).map_err(arena)?;
        let (name, span, ty, value, is_const) = match &statement.kind {
            TypedStmtKind::Let {
                name, ty, value, ..
            } => (name.name.clone(), name.span, ty.clone(), *value, false),
            TypedStmtKind::Const {
                name, ty, value, ..
            } => (name.name.clone(), name.span, ty.clone(), *value, true),
            _ => return Ok(()),
        };
        let initialization = self.ast.parameter_initializations.contains(&id);
        let index = match self.by_span.get(&span) {
            Some(index) if self.resolve(&name) == Some(*index) => *index,
            _ => self.declare(&name, span, !initialization, is_const),
        };
        if let Some(local) = self.bindings.get_mut(index) {
            local.ty = Some(ty.clone());
        }
        if !self.deciding() {
            return Ok(());
        }
        // A parameter's default is no local that holds a read: where its
        // written type names `undefined`, its store takes a missing value
        // as `undefined` (row `missing-read-storage`, whose rule decides
        // the reads it reaches; `stored_reads`).
        if initialization {
            self.storage_store(value)?;
            return Ok(());
        }
        // `typeof`'s operand held in a temporary (`conditions`): a check.
        if is_role(&name, super::conditions::TYPEOF_TEMPORARY) {
            if self.absorb(value)? && !ty.holds_undefined() {
                let retyped = Type::union(vec![ty, Type::Undefined]);
                if let TypedStmtKind::Let { ty, .. } | TypedStmtKind::Const { ty, .. } =
                    &mut self.ast.try_stmt_mut(id).map_err(arena)?.kind
                {
                    *ty = retyped.clone();
                }
                self.written.push((retyped.clone(), span));
                if let Some(local) = self.bindings.get_mut(index) {
                    local.retyped = Some(retyped);
                }
            }
            return Ok(());
        }
        // The missing value of a chain whose `?.` tests a read that may
        // find no value (`chains`' `missing_absent`, INT-140): a local
        // holding the read the chain's held value may be missing by,
        // stored as its type with `undefined` and read at its type, so
        // each use decides it. Its `undefined` is listed as a read that
        // found no value (CD-047), so that the back end's present flag of a
        // local of a type parameter's type says it is missing.
        // Its declaration is spanned by the value the chain's `?.` tests,
        // whose `#chain_n` names it too.
        if is_role(&name, super::chains::MISSING_TEMPORARY) {
            let tested = self.ast.try_stmt(id).map_err(arena)?.span;
            let read = self.chain_reads.get(&tested).copied().unwrap_or(tested);
            let message = self.message_for(&name, span, read);
            self.ast.widened_bindings.insert(span);
            // (A right operand that may be one, `conditions`'
            // `missing_operand`, tells it by its value.)
            if matches!(
                self.ast.try_expr(value).map_err(arena)?.kind,
                TypedExprKind::Undefined
            ) {
                self.ast
                    .widened_missing_reads
                    .insert(value, Type::Undefined);
            }
            if let Some(local) = self.bindings.get_mut(index) {
                local.widened_storage = true;
            }
            self.hold_at(index, read, message);
            return Ok(());
        }
        // An assignment's value held as its result, or a dispatched call's
        // argument held for its branches: it holds the read as an
        // unannotated local does, each use deciding it (the store by the
        // target's type, each branch's argument by the parameter's).
        let assigned = is_held_value(&name);
        // A dispatched call's argument held for its branches whose read
        // the rule took at the call's parameter (row
        // `missing-read-storage`, `taken`): each branch's parameter has
        // room for `undefined` (the call's is their intersection), so the
        // temporary is its type with `undefined`, each use taking it.
        // So is a `switch`'s discriminant held for its labels that are no
        // literal (`#switch_n`) where a value none of them is goes on past
        // them (`checked_discriminants`, I-731): the `switch` states the type
        // with `undefined` (`widen_discriminant`).
        let is_plain = self.plain_places.contains(&value);
        if (is_role(&name, super::dispatch::ARGUMENT_TEMPORARY)
            && self.facts.taken.contains(&value))
            || (self.facts.checked_discriminants.contains(&value)
                && (is_plain || self.may_be_missing(value)))
        {
            self.absorb(value)?;
            if !ty.holds_undefined() {
                // (One TypeScript typed `never` is of the type of its value.)
                let held = if matches!(ty.peel(), Type::Never) {
                    self.ast.try_expr(value).map_err(arena)?.ty.clone()
                } else {
                    ty
                };
                let retyped = Type::union(vec![held, Type::Undefined]);
                if let TypedStmtKind::Let { ty, .. } | TypedStmtKind::Const { ty, .. } =
                    &mut self.ast.try_stmt_mut(id).map_err(arena)?.kind
                {
                    *ty = retyped.clone();
                }
                self.written.push((retyped.clone(), span));
                if let Some(local) = self.bindings.get_mut(index) {
                    local.retyped = Some(retyped);
                }
            }
            return Ok(());
        }
        if assigned {
            let in_place = self.facts.places.contains(&value) || self.is_storage_value(value)?;
            if let Some(local) = self.bindings.get_mut(index) {
                local.assigned_place = in_place;
            }
        }
        // A local that holds no read (one a closure captures) takes one as
        // `undefined` where its written type names it: TypeScript narrows
        // it to `T` by its initializer, and row `missing-read-storage`
        // decides the reads the store reaches (`stored_reads`); a
        // lowering's temporary has no reads TypeScript narrows.
        if !assigned && !self.can_hold(index) && self.is_storage_value(value)? {
            self.storage_store(value)?;
            return Ok(());
        }
        // (What a chain's `?.` tests is used past that test alone, which takes an
        // `undefined` that is there and a missing element alike.)
        if !is_role(&name, super::chains::CHAIN_TEMPORARY) {
            self.leave_never_elements(value)?;
        }
        // (One whose slot the lowering gives an `undefined`, `ruled_out`'s, is as
        // one annotated with it.)
        let is_stated = self.facts.annotated.contains(&span) || ty.names_undefined();
        // An assignment's held value of such a type is missing where the
        // operator of its logical assignment is (`on && (g &&= v)` of a `g: T |
        // undefined`, D-2189).
        if assigned && ty.names_undefined() {
            self.absorb_store(value)?;
            if self.can_hold(index) && self.ast.widened_missing_reads.contains_key(&value) {
                self.missable.insert(value);
                let message = self.message(&name, span, value)?;
                self.hold(index, value, message)?;
            }
            return Ok(());
        }
        if !assigned && (is_stated || name.starts_with('#')) {
            let absorbed = ty.names_undefined()
                && (name.starts_with('#') || self.can_hold(index))
                && self.absorb(value)?;
            if absorbed && self.can_hold(index) {
                let message = self.message(&name, span, value)?;
                self.hold(index, value, message)?;
            }
            // (The read a chain's held value may be missing by, which its
            // missing value names: `missing_absent`.)
            // (So of a value TypeScript types `never`: `missing_chain`.)
            let is_tested = absorbed && is_role(&name, super::chains::CHAIN_TEMPORARY)
                || is_role(&name, super::ruled_out::ANY_TEMPORARY)
                    && self.facts.taken.contains(&value);
            if is_tested && let Some(read) = self.origin(value)? {
                self.chain_reads.insert(span, read);
            }
            return Ok(());
        }
        // An error's value is no read the row decides (`decided_type`):
        // nothing to hold or widen. Nor is one TypeScript narrowed to `never`,
        // but of a read that may find none, which the local then holds.
        let is_missing_never = matches!(ty.peel(), Type::Never) && self.may_be_missing(value);
        if !self.can_hold(index) || !(Self::decided_type(&ty) || is_missing_never) {
            return Ok(());
        }
        let Some(read) = self.origin(value)? else {
            return Ok(());
        };
        let message = self.message_for(&name, span, read);
        self.widen(value)?;
        let storage = if ty.holds_undefined() {
            ty
        } else {
            Type::union(vec![ty, Type::Undefined])
        };
        if let TypedStmtKind::Let { ty, .. } | TypedStmtKind::Const { ty, .. } =
            &mut self.ast.try_stmt_mut(id).map_err(arena)?.kind
        {
            *ty = storage.clone();
        }
        self.written.push((storage.clone(), span));
        if let Some(local) = self.bindings.get_mut(index) {
            local.widened_storage = true;
            local.ty = Some(storage);
        }
        self.ast.widened_bindings.insert(span);
        self.hold_at(index, read, message);
        Ok(())
    }

    /// An `AssignLocal`, its value walked.
    fn assign_local(&mut self, id: StmtId) -> Result<(), CompilerFailure> {
        if !self.deciding() {
            return Ok(());
        }
        let statement = self.ast.try_stmt(id).map_err(arena)?;
        let TypedStmtKind::AssignLocal {
            ident,
            target_ty,
            value,
            ..
        } = &statement.kind
        else {
            return Ok(());
        };
        let (name, span, target_ty, value) =
            (ident.name.clone(), ident.span, target_ty.clone(), *value);
        if self.ast.parameter_initializations.contains(&id) {
            self.storage_store(value)?;
            return Ok(());
        }
        let Some(index) = self.resolve(&name) else {
            return Ok(());
        };
        let (widened_storage, is_const) = match self.bindings.get(index) {
            Some(local) => (local.widened_storage, local.is_const),
            None => return Ok(()),
        };
        if widened_storage {
            self.leave_never_elements(value)?;
            if let Some(part) = self.absorb_store(value)? {
                self.hold(index, part, assigned_message(&name))?;
            }
            if !target_ty.holds_undefined()
                && let TypedStmtKind::AssignLocal { target_ty, .. } =
                    &mut self.ast.try_stmt_mut(id).map_err(arena)?.kind
            {
                *target_ty = Type::union(vec![target_ty.clone(), Type::Undefined]);
                self.written.push((target_ty.clone(), span));
            }
            self.ast.widened_bindings.insert(span);
            return Ok(());
        }
        // A `let` of no written type and no initializer, whose slot holds
        // any value (`unknown`): it holds a read assigned to it, each use
        // deciding it as TypeScript narrows it (I-693).
        let auto_typed = self
            .bindings
            .get(index)
            .is_some_and(|local| self.facts.auto_typed.contains(&local.span));
        if auto_typed && !is_const && self.can_hold(index) {
            self.leave_never_elements(value)?;
            if let Some(part) = self.absorb_store(value)? {
                self.hold(index, part, assigned_message(&name))?;
            }
            return Ok(());
        }
        // A binding that holds no read (a parameter, one a closure
        // captures) takes one as `undefined` where its type names it:
        // TypeScript narrows it to `T` by the assignment, and row
        // `missing-read-storage` decides the reads the store reaches
        // (`stored_reads`).
        if is_const || !target_ty.names_undefined() || !self.can_hold(index) {
            self.storage_store(value)?;
            return Ok(());
        }
        self.leave_never_elements(value)?;
        if let Some(part) = self.absorb_store(value)? {
            self.hold(index, part, assigned_message(&name))?;
        }
        Ok(())
    }

    /// Whether `id` reads, narrowed or not, a local that may hold a read.
    fn names_holder(&self, id: ExprId) -> Result<bool, CompilerFailure> {
        let mut kind = &self.ast.try_expr(id).map_err(arena)?.kind;
        if let TypedExprKind::Narrowed { source, .. } = kind {
            kind = &self.ast.try_expr(*source).map_err(arena)?.kind;
        }
        Ok(match kind {
            TypedExprKind::LocalRef { ident, .. } => self
                .resolve(&ident.name)
                .is_some_and(|index| self.can_hold(index)),
            _ => false,
        })
    }

    /// Leaves each element of a `never[]` that `value` may be to throw where
    /// it is read, as no local holds one: its array may hold an `undefined`
    /// that is there (TypeScript gives an array of any type that name), which
    /// a use of the local at its type tells from a missing one by a present
    /// flag alone, and the contract gives that to a type parameter's (CD-508).
    /// Each part is a part of one value, so of the locals' values together each
    /// is met once.
    fn leave_never_elements(&mut self, value: ExprId) -> Result<(), CompilerFailure> {
        if self.never_elements.is_empty() || !self.missable.contains(&value) {
            return Ok(());
        }
        if self.never_elements.contains(&value) {
            self.missable.remove(&value);
            return Ok(());
        }
        let kind = &self.ast.try_expr(value).map_err(arena)?.kind;
        let parts = match self.carried_cast(kind) {
            Some((operand, _)) => vec![operand],
            None => carried_parts(kind),
        };
        if parts.is_empty() {
            return Ok(());
        }
        self.enter()?;
        let left = parts
            .iter()
            .try_for_each(|part| self.leave_never_elements(*part));
        self.leave();
        left?;
        if !parts.iter().any(|part| self.may_be_missing(*part)) {
            self.missable.remove(&value);
        }
        Ok(())
    }

    /// Takes a missing value of the value `value` an assignment stores as
    /// `undefined`, giving the part it may be missing by: the value, or
    /// the right operand of a logical assignment's `??`, `||` or `&&`
    /// (`n ||= xs[5]`, whose store takes it, D-767), the operator then
    /// widened as its parts are. None where the left one alone may be (`n &&=
    /// 5` of an `n` that holds a read, D-2189): the local holds it already.
    fn absorb_store(&mut self, value: ExprId) -> Result<Option<ExprId>, CompilerFailure> {
        let logical = match &self.ast.try_expr(value).map_err(arena)?.kind {
            TypedExprKind::NullishCoalesce { rhs, .. }
            | TypedExprKind::Binary {
                op: BinOp::Or, rhs, ..
            } => Some((None, *rhs)),
            TypedExprKind::Binary {
                op: BinOp::And,
                lhs,
                rhs,
            } => Some((Some(*lhs), *rhs)),
            _ => None,
        };
        let logical = logical.filter(|(_, rhs)| {
            self.facts.logical_rights.contains(rhs) || self.facts.storage_stores.contains(rhs)
        });
        let Some((lhs, rhs)) = logical else {
            return Ok(self.absorb(value)?.then_some(value));
        };
        let part = self.absorb(rhs)?.then_some(rhs);
        if part.is_none() && !lhs.is_some_and(|lhs| self.may_be_missing(lhs)) {
            return Ok(None);
        }
        // (Listed too: a local of a type parameter's type takes its present
        // flag from the operator's parts.)
        self.widen(value)?;
        Ok(part)
    }

    /// Whether the value `value` an assignment or a declaration stores is
    /// a store of row `missing-read-storage` (`stored_reads`): into a
    /// place TypeScript narrows by it whose declared type names
    /// `undefined`, of a value that may hold a read that may find no
    /// value, a logical assignment's operator whose right operand is one,
    /// or a conditional a branch of which is one.
    fn is_storage_value(&self, value: ExprId) -> Result<bool, CompilerFailure> {
        if self.facts.storage_stores.contains(&value) {
            return Ok(true);
        }
        Ok(match &self.ast.try_expr(value).map_err(arena)?.kind {
            TypedExprKind::NullishCoalesce { rhs, .. }
            | TypedExprKind::Binary {
                op: BinOp::Or | BinOp::And,
                rhs,
                ..
            } => self.facts.storage_stores.contains(rhs),
            // A parameter's default, which its prologue stores where the
            // argument is `undefined` (`p === undefined ? default : p`).
            TypedExprKind::Ternary { then_, else_, .. } => {
                self.facts.storage_stores.contains(then_)
                    || self.facts.storage_stores.contains(else_)
            }
            _ => false,
        })
    }

    /// A store of row `missing-read-storage` ([`Self::is_storage_value`])
    /// takes a missing value as `undefined`.
    fn storage_store(&mut self, value: ExprId) -> Result<(), CompilerFailure> {
        if self.deciding() && self.is_storage_value(value)? {
            self.absorb_store(value)?;
        }
        Ok(())
    }

    /// The local `index` holds the read `value` may be missing by.
    fn hold(
        &mut self,
        index: usize,
        value: ExprId,
        message: String,
    ) -> Result<(), CompilerFailure> {
        if let Some(read) = self.origin(value)? {
            self.hold_at(index, read, message);
        }
        Ok(())
    }

    fn hold_at(&mut self, index: usize, read: Span, mut message: String) {
        if self.facts.texts.contains(&read) {
            message.push_str(NO_JSON_TEXT);
        }
        let Some(local) = self.bindings.get_mut(index) else {
            return;
        };
        local.holds = Some(read);
        let has_present_flag = local
            .ty
            .as_ref()
            .is_some_and(Type::has_type_parameter_member);
        self.ast.maybe_missing_locals.insert(
            local.span,
            MaybeMissingLocal {
                message,
                has_present_flag,
            },
        );
    }

    fn message(
        &mut self,
        name: &str,
        binding: Span,
        value: ExprId,
    ) -> Result<String, CompilerFailure> {
        Ok(match self.origin(value)? {
            Some(read) => self.message_for(name, binding, read),
            None => format!("`{name}` is missing: the read it holds found no value"),
        })
    }

    /// The message of `MissingValueError` a use of the local `name`
    /// (bound at `binding`) throws where the read at `read` found no value
    /// (upstream's `missing_local_message`). A pattern's read is written
    /// as the element that binds the name: its destructured element.
    fn message_for(&mut self, name: &str, binding: Span, read: Span) -> String {
        let destructured =
            read.file == binding.file && read.start <= binding.start && binding.end <= read.end;
        let files = self.files;
        let caller = self
            .texts
            .entry(read.file)
            .or_insert_with(|| files.caller_text(read.file).map(CallerText::new))
            .as_ref();
        let start = usize::try_from(read.start).ok();
        let end = usize::try_from(read.end).ok();
        let quoted = caller
            .zip(start.zip(end))
            .and_then(|(caller, (start, end))| caller.text.get(start..end))
            .filter(|quoted| {
                // (At most 64 characters are at most 256 bytes: a longer
                // read is not scanned.)
                quoted.len() <= 256 && quoted.chars().count() <= 64 && !quoted.contains('\n')
            });
        let line = caller
            .zip(start)
            .and_then(|(caller, start)| caller.line(start));
        // A temporary has no name a reader wrote (upstream's hidden
        // binding's form).
        if name.starts_with('#') {
            return match (quoted, line) {
                (Some(quoted), Some(line)) => format!("`{quoted}` on line {line} found no value"),
                (_, Some(line)) => format!("the read on line {line} found no value"),
                _ => "the read found no value".to_string(),
            };
        }
        match (quoted, line) {
            (Some(_), Some(line)) if destructured => {
                format!(
                    "`{name}` is missing: its destructured element on line {line} found no value"
                )
            }
            (Some(quoted), Some(line)) => {
                format!("`{name}` is missing: `{quoted}` on line {line} found no value")
            }
            (None, Some(line)) => {
                format!("`{name}` is missing: the read on line {line} found no value")
            }
            // (No line: the source has no caller's text, so nothing is
            // quoted either; a quote always has its line.)
            (_, None) => format!("`{name}` is missing: the read it holds found no value"),
        }
    }
}

/// The walk of [`Lowerer::declaration_holds`] over the locals whose
/// values name each other (Tarjan's strongly connected parts).
#[derive(Default)]
struct HoldsWalk {
    /// Each local entered, by its declaration, with its number.
    on_stack: FxHashMap<Node, usize>,
    /// The locals entered whose part is not decided yet.
    stack: Vec<Node>,
    /// The locals being walked, innermost last.
    frames: Vec<HoldsFrame>,
}

struct HoldsFrame {
    declaration: Node,
    index: usize,
    /// The lowest number of a local on the stack it reaches.
    low: usize,
    /// Whether it, or a local it reaches, may hold a read.
    holds: bool,
    /// The locals its values name, not walked yet.
    next: Vec<Node>,
}

/// Why a held `JSON.stringify` found no value, and its repair, in the words
/// of the back end's error at the call itself.
const NO_JSON_TEXT: &str = ": `undefined` and a function have no JSON text; check the value first, or use `JSON.stringify(value) ?? …`";

/// A caller's text with where each of its lines starts, built once per
/// file: a message's line is a search, not a count from the start.
struct CallerText<'t> {
    text: &'t str,
    /// The offset of each line's first byte, ascending, the first `0`.
    line_starts: Vec<usize>,
}

impl<'t> CallerText<'t> {
    fn new(text: &'t str) -> Self {
        let line_starts = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(at, _)| at.saturating_add(1)))
            .collect();
        CallerText { text, line_starts }
    }

    /// The 1-based line of the offset `at`, if it is in the text.
    fn line(&self, at: usize) -> Option<usize> {
        // (The first line starts at `0`, so the count is at least 1.)
        self.text
            .is_char_boundary(at)
            .then(|| self.line_starts.partition_point(|start| *start <= at))
    }
}

/// Types a carrying cast (`Pass::carried_cast`) with room for `undefined`.
fn widen_cast(kind: &mut TypedExprKind) {
    if let TypedExprKind::Cast {
        target_ty, check, ..
    } = kind
    {
        *target_ty = Type::union(vec![target_ty.clone(), Type::Undefined]);
        if let Some(check) = check {
            **check = Type::union(vec![(**check).clone(), Type::Undefined]);
        }
    }
}

/// The parts of the expression `kind` whose value its own value may be, a
/// missing one included ([`Pass::note_carrier`]): a conditional's
/// branches, a `??`'s and a `||`'s right operand, both of an `&&`'s
/// operands (its left one's falsy value), a comma's result; none for any
/// other expression.
fn carried_parts(kind: &TypedExprKind) -> Vec<ExprId> {
    match kind {
        TypedExprKind::Ternary { then_, else_, .. } => vec![*then_, *else_],
        TypedExprKind::NullishCoalesce { rhs, .. }
        | TypedExprKind::Binary {
            op: BinOp::Or, rhs, ..
        } => vec![*rhs],
        TypedExprKind::Binary {
            op: BinOp::And,
            lhs,
            rhs,
        } => vec![*lhs, *rhs],
        TypedExprKind::Sequence { result, .. } | TypedExprKind::EffectThen { result, .. } => {
            vec![*result]
        }
        _ => Vec::new(),
    }
}

/// Whether the declarator `declaration` is a `let`'s with no written
/// type and no initializer in a declaration list (no `for…in` or
/// `for…of` head's, whose type is the loop's), whose slot holds what is
/// assigned to it (the lowering's `lower_local`, or `declare_guarded` for a
/// `case` clause's declared around its `switch`; the rule's holding local:
/// one criterion in both passes).
pub(super) fn is_auto_typed(ast: &crate::ast::Ast, declaration: Node) -> bool {
    let list = declaration.parent(ast);
    declaration.kind(ast) == SyntaxKind::VariableDeclaration
        && list.kind(ast) == SyntaxKind::VariableDeclarationList
        && !matches!(
            list.parent(ast).kind(ast),
            SyntaxKind::ForInStatement | SyntaxKind::ForOfStatement
        )
        && declaration.name(ast).kind(ast) == SyntaxKind::Identifier
        && !declaration.type_(ast).is_some()
        && !declaration.initializer(ast).is_some()
        && super::script::binding_kind(ast, list)
            == Some(submilli_front_end::typed_ast::GlobalKind::Let)
}

/// Whether `name` is a temporary that holds a value of the program's for
/// the places it goes to: an assignment's value held as its result
/// (`#assigned_<n>`), or a dispatched call's argument held for each of
/// its branches (`#argument_<n>`).
fn is_held_value(name: &str) -> bool {
    is_role(name, super::assignments::ASSIGNED_TEMPORARY)
        || is_role(name, super::dispatch::ARGUMENT_TEMPORARY)
}

/// Whether `name` is a lowering's temporary of the role `role`
/// (`#<role>_<n>`).
fn is_role(name: &str, role: &str) -> bool {
    name.strip_prefix('#')
        .and_then(|rest| rest.strip_prefix(role))
        .is_some_and(|rest| rest.starts_with('_'))
}

fn assigned_message(name: &str) -> String {
    format!("`{name}` is missing: a read assigned to it found no value")
}

/// Whether a use typed `ty` takes `undefined` (upstream's
/// `missing_local_use_names_undefined`).
fn use_names_undefined(ty: &Type) -> bool {
    match ty {
        Type::Refined { original, .. } => use_names_undefined(original),
        Type::Alias { ty, .. } | Type::Readonly(ty) => use_names_undefined(ty),
        Type::Union(members) => members.iter().any(use_names_undefined),
        Type::Undefined | Type::Void => true,
        _ => false,
    }
}

/// Whether a read of an element of a value of `receiver` at the index
/// `index` may find none (upstream's `index_read_may_miss`, and a tuple's
/// at a key past its required elements, which TypeScript reads through its
/// number index signature): `None` for a receiver read by name.
fn element_read_may_miss(receiver: &Type, index: &TypedExprKind) -> Option<bool> {
    let literal = match index {
        TypedExprKind::Number(n) => Some(*n),
        _ => None,
    };
    let receiver = receiver.peel();
    match receiver {
        // A union's read may miss where a member's may; it is decided
        // here where every member is read by index (a member read by name
        // is the other criteria's).
        Type::Union(members) => {
            let mut every_by_index = true;
            for member in members {
                match element_member_may_miss(member.peel(), literal) {
                    Some(true) => return Some(true),
                    Some(false) => {}
                    None => every_by_index = false,
                }
            }
            every_by_index.then_some(false)
        }
        other => element_member_may_miss(other, literal),
    }
}

/// [`element_read_may_miss`] of a receiver of no union type.
fn element_member_may_miss(receiver: &Type, literal: Option<f64>) -> Option<bool> {
    if receiver.is_regexp_match_array() {
        return Some(literal != Some(0.0));
    }
    Some(match receiver {
        Type::Array(_) | Type::Uint8Array => true,
        Type::Tuple(tuple) => {
            let prefix = tuple.required_prefix_len();
            !literal.is_some_and(|n| {
                n.is_finite()
                    && n.fract() == 0.0
                    && n >= 0.0
                    && u32::try_from(prefix).is_ok_and(|prefix| n < f64::from(prefix))
            })
        }
        other if other.is_string_shaped() => true,
        _ => return None,
    })
}

/// Whether a read of a value of the object type `receiver` by a key of
/// type `key` may find no value: a key no field of it is, read through its
/// index signature. `None` for a receiver of no object type.
fn object_read_may_miss(receiver: &Type, key: &Type) -> Option<bool> {
    let Type::Object {
        fields,
        index,
        more_indexes,
    } = receiver.peel()
    else {
        return None;
    };
    if index.is_none() && more_indexes.is_empty() {
        return Some(false);
    }
    Some(match finite_keys(key) {
        Some(keys) => keys.iter().any(|key| !fields.contains_key(key)),
        None => true,
    })
}

/// The property names a key of type `key` may be, if it is a finite union
/// of literals.
fn finite_keys(key: &Type) -> Option<Vec<String>> {
    match key.peel() {
        Type::StringLiteral(name) => Some(vec![name.clone()]),
        Type::NumberLiteral(n) => Some(vec![submilli_front_end::number_format::format_number_js(
            n.0,
        )]),
        Type::Union(members) => {
            let mut keys = Vec::new();
            for member in members {
                keys.extend(finite_keys(member)?);
            }
            Some(keys)
        }
        _ => None,
    }
}

/// A statement's parts the walk needs, out of the tree's borrow.
enum Shallow {
    Block(Vec<StmtId>),
    Local {
        value: ExprId,
    },
    Rebox {
        name: String,
    },
    If {
        condition: ExprId,
        then_block: StmtId,
        else_block: Option<StmtId>,
    },
    While {
        condition: ExprId,
        body: StmtId,
    },
    DoWhile {
        body: StmtId,
        condition: ExprId,
    },
    For {
        init: Vec<StmtId>,
        condition: Option<ExprId>,
        update: Option<StmtId>,
        body: StmtId,
    },
    ForOf {
        name: String,
        span: Span,
        iter: ExprId,
        body: StmtId,
    },
    Switch {
        discriminant: ExprId,
        labels: Vec<ExprId>,
        bodies: Vec<StmtId>,
    },
    Return(Option<ExprId>),
    Expr(ExprId),
    /// An expression statement's value, which goes nowhere.
    Discarded(ExprId),
    Try {
        body: StmtId,
        catches: Vec<(String, Span, StmtId)>,
        finally: Option<StmtId>,
    },
    AssignLocal {
        name: String,
        value: ExprId,
    },
    /// A write of a global, a field, a `super` property or an element: its
    /// receiver and key, and its value, which takes a missing value where
    /// the lowering recorded it as going into a place (a static field's
    /// initializer), or as a store of row `missing-read-storage` into a
    /// place TypeScript narrows by it (`stored_reads`).
    Assign {
        parts: Vec<ExprId>,
        value: ExprId,
    },
    NarrowRegion {
        source: ExprId,
        body: StmtId,
    },
    None,
}

/// The kind of the statement `kind`, its children's ids only.
fn shallow(kind: &TypedStmtKind) -> Shallow {
    match kind {
        TypedStmtKind::Block(statements) => Shallow::Block(statements.clone()),
        TypedStmtKind::Let { value, .. } | TypedStmtKind::Const { value, .. } => {
            Shallow::Local { value: *value }
        }
        TypedStmtKind::ReboxLocal { ident, .. } => Shallow::Rebox {
            name: ident.name.clone(),
        },
        TypedStmtKind::If {
            condition,
            then_block,
            else_block,
        } => Shallow::If {
            condition: *condition,
            then_block: *then_block,
            else_block: *else_block,
        },
        TypedStmtKind::While { condition, body } => Shallow::While {
            condition: *condition,
            body: *body,
        },
        TypedStmtKind::DoWhile { body, condition } => Shallow::DoWhile {
            body: *body,
            condition: *condition,
        },
        TypedStmtKind::For {
            init,
            condition,
            update,
            body,
        } => Shallow::For {
            init: init.clone(),
            condition: *condition,
            update: *update,
            body: *body,
        },
        TypedStmtKind::ForOf {
            name, iter, body, ..
        } => Shallow::ForOf {
            name: name.name.clone(),
            span: name.span,
            iter: *iter,
            body: *body,
        },
        TypedStmtKind::Switch {
            discriminant,
            cases,
            default,
            ..
        } => {
            let mut labels = Vec::new();
            for case in cases {
                for value in &case.values {
                    if let TypedSwitchValue::Expr {
                        label, comparison, ..
                    } = value
                    {
                        labels.push(*label);
                        labels.push(*comparison);
                    }
                }
            }
            let bodies = cases.iter().map(|case| case.body).chain(*default).collect();
            Shallow::Switch {
                discriminant: *discriminant,
                labels,
                bodies,
            }
        }
        TypedStmtKind::Break | TypedStmtKind::Continue => Shallow::None,
        TypedStmtKind::Return(value) => Shallow::Return(*value),
        TypedStmtKind::Throw { value } => Shallow::Expr(*value),
        TypedStmtKind::Expr(value) => Shallow::Discarded(*value),
        TypedStmtKind::Try {
            body,
            catches,
            finally,
        } => Shallow::Try {
            body: *body,
            catches: catches
                .iter()
                .map(|catch| (catch.binding.name.clone(), catch.binding.span, catch.body))
                .collect(),
            finally: *finally,
        },
        TypedStmtKind::AssignLocal { ident, value, .. } => Shallow::AssignLocal {
            name: ident.name.clone(),
            value: *value,
        },
        TypedStmtKind::AssignGlobal { value, .. } => Shallow::Assign {
            parts: Vec::new(),
            value: *value,
        },
        TypedStmtKind::AssignField {
            receiver, value, ..
        } => Shallow::Assign {
            parts: vec![*receiver],
            value: *value,
        },
        TypedStmtKind::SuperSet { value, .. } => Shallow::Assign {
            parts: Vec::new(),
            value: *value,
        },
        TypedStmtKind::AssignIndex {
            receiver,
            index,
            value,
            ..
        } => Shallow::Assign {
            parts: vec![*receiver, *index],
            value: *value,
        },
        TypedStmtKind::NarrowRegion { source, body, .. } => Shallow::NarrowRegion {
            source: *source,
            body: *body,
        },
    }
}

/// An expression's children the walk visits, in evaluation order, the
/// local it writes, and those of its children that go into a place the
/// lowering may have recorded (`MissingFacts::places`).
struct Children {
    walked: Vec<ExprId>,
    local: Option<String>,
    places: Vec<ExprId>,
}

/// The children of an expression other than a `LocalRef`, a `Sequence`
/// and a `Closure` (which the walk takes itself).
fn children(kind: &TypedExprKind) -> Children {
    let mut walked = Vec::new();
    let mut local = None;
    let mut places = Vec::new();
    match kind {
        TypedExprKind::Number(_)
        | TypedExprKind::BigInt(_)
        | TypedExprKind::String(_)
        | TypedExprKind::Boolean(_)
        | TypedExprKind::Null
        | TypedExprKind::Undefined
        | TypedExprKind::This
        | TypedExprKind::Regex { .. }
        | TypedExprKind::TemplateObject { .. }
        | TypedExprKind::LocalRef { .. }
        | TypedExprKind::LocalNarrowRef { .. }
        | TypedExprKind::GlobalRef { .. }
        | TypedExprKind::FunctionRef { .. }
        | TypedExprKind::ClassValue { .. }
        | TypedExprKind::PrivateStaticDefined { .. }
        | TypedExprKind::SuperGet { .. }
        | TypedExprKind::NumberEnumMember { .. }
        | TypedExprKind::StringEnumMember { .. }
        | TypedExprKind::Sequence { .. }
        | TypedExprKind::Closure { .. } => {}
        TypedExprKind::EffectThen { effect, result } => walked.extend([*effect, *result]),
        TypedExprKind::Binary { lhs, rhs, .. } | TypedExprKind::NullishCoalesce { lhs, rhs } => {
            walked.extend([*lhs, *rhs])
        }
        TypedExprKind::Unary { operand, .. } => walked.push(*operand),
        TypedExprKind::Call { args, .. }
        | TypedExprKind::VirtualCall { args, .. }
        | TypedExprKind::IntrinsicCall { args, .. }
        | TypedExprKind::SuperCtorCall { args, .. }
        | TypedExprKind::SuperMethodCall { args, .. } => {
            walked.extend(args.iter().copied());
            places.extend(args.iter().copied());
        }
        TypedExprKind::CallClosure {
            callee,
            receiver,
            args,
            ..
        } => {
            walked.push(*callee);
            walked.extend(*receiver);
            walked.extend(args.iter().copied());
            places.extend(args.iter().copied());
        }
        TypedExprKind::GenericCall { args, .. } => {
            walked.extend(args.iter().map(|arg| arg.expr));
            places.extend(args.iter().map(|arg| arg.expr));
        }
        TypedExprKind::MethodCall { receiver, args, .. } => {
            walked.push(*receiver);
            walked.extend(args.iter().copied());
            places.extend(args.iter().copied());
        }
        TypedExprKind::GenericMethodCall { receiver, args, .. } => {
            walked.push(*receiver);
            walked.extend(args.iter().map(|arg| arg.expr));
            places.extend(args.iter().map(|arg| arg.expr));
        }
        TypedExprKind::ObjectLiteral { members, .. } => {
            for member in members {
                match member {
                    TypedObjectMember::Computed { key, value } => walked.extend([*key, *value]),
                    TypedObjectMember::Value(value) => walked.push(*value),
                    TypedObjectMember::Spread { source, .. } => walked.push(*source),
                }
            }
        }
        TypedExprKind::ArrayLiteral { elements, .. } => {
            walked.extend(elements.iter().map(TypedArrayElement::expr_id));
        }
        TypedExprKind::TupleLiteral { elements, .. } => walked.extend(elements.iter().copied()),
        TypedExprKind::FieldAccess { receiver, .. }
        | TypedExprKind::DeleteField { receiver, .. }
        | TypedExprKind::InterfacePropertyAccess { receiver, .. } => walked.push(*receiver),
        TypedExprKind::IndexAccess { receiver, index } => walked.extend([*receiver, *index]),
        TypedExprKind::InstantiateFunction { value, .. }
        | TypedExprKind::TypeofTag { value, .. }
        | TypedExprKind::NonNullAssert { value }
        | TypedExprKind::Cast { value, .. }
        | TypedExprKind::InstanceOf { value, .. } => walked.push(*value),
        TypedExprKind::Narrowed { source, inner, .. } => walked.extend([*source, *inner]),
        TypedExprKind::Ternary { cond, then_, else_ } => walked.extend([*cond, *then_, *else_]),
        TypedExprKind::OptionalChain { base, parts } => {
            walked.push(*base);
            for part in parts {
                match part {
                    TypedChainPart::Index { idx, .. } => {
                        walked.push(*idx);
                    }
                    TypedChainPart::Call { args, .. } | TypedChainPart::MethodCall { args, .. } => {
                        walked.extend(args.iter().copied());
                    }
                    TypedChainPart::Constraint { .. }
                    | TypedChainPart::Field { .. }
                    | TypedChainPart::InterfaceProperty { .. }
                    | TypedChainPart::NonNull { .. } => {}
                }
            }
        }
        TypedExprKind::PostfixUnary { target, .. } => match target {
            PostfixTarget::Local { ident, .. } => local = Some(ident.name.clone()),
            PostfixTarget::Global { .. } => {}
            PostfixTarget::Field { receiver, .. } => walked.push(*receiver),
            PostfixTarget::Index {
                receiver, index, ..
            } => walked.extend([*receiver, *index]),
        },
    }
    Children {
        walked,
        local,
        places,
    }
}

impl Lowerer<'_, '_> {
    /// Decides the reads of the tree that may find no value
    /// ([`decide`]), and records the runtime tests and shapes of the types
    /// that writes.
    pub(super) fn decide_missing_reads(&mut self) -> Result<(), CompilerFailure> {
        let with_errors = self.covering().has_errors();
        let written = decide(
            &mut self.typed_ast,
            &self.missing_facts,
            self.files,
            with_errors,
        )?;
        for (ty, span) in written {
            within_limits(&ty, span)?;
            if let Err(stop) = self.record_runtime_type_test(&ty, span) {
                return Err(match stop {
                    Stop::Failed(failure) => failure,
                    Stop::Refused | Stop::Covered => {
                        internal("a written type's runtime test was refused")
                    }
                });
            }
            self.collect_shapes(&ty);
        }
        Ok(())
    }

    /// Whether the lowered read `id` is a chain's held value read past the
    /// `?.` that tested it (`#chain_<n>`, its path no deeper): a value the
    /// test found, which no store reaches. (A chain's hole read comes back
    /// as such a `Narrowed`, or as a `#called_<n>` local where it is
    /// plain, `chain_hole_read`.)
    fn reads_tested_chain_value(&self, id: ExprId) -> bool {
        self.typed_ast.try_expr(id).is_ok_and(|expr| {
            matches!(&expr.kind, TypedExprKind::Narrowed { path, .. }
                if path.chain.is_empty()
                    && matches!(&path.root, BindingId::Local { name, .. }
                        if is_role(name, super::chains::CHAIN_TEMPORARY)))
        })
    }

    /// The expression whose value `node` (with no parentheses) is, down
    /// the operators the lowering steps through to the expression it
    /// lowers in `node`'s place (`expressions`' `step_to_value`): a
    /// `satisfies` or a cast to its operand's own type
    /// (`transparent_operand`), an `&&`, `||` or `??` of its left
    /// operand's type (`sole_left_operand`). A read of row
    /// `missing-read-storage` under them is the lowered node's (I-702's
    /// `((G satisfies number) as number | string) ?? 1`). Each step is
    /// one operator in: as deep as the source nests them.
    fn stepped_read(&mut self, node: Node) -> Node {
        let mut node = node;
        while let Some(inner) = self
            .sole_left_operand(node)
            .or_else(|| self.transparent_operand(node))
        {
            node = super::expressions::skip_parentheses(self.ast, inner);
        }
        node
    }

    /// Notes what the tree cannot tell of the expression `node` (in
    /// parentheses or not), lowered as `id`: a read TypeScript resolved
    /// through an index signature (or a union's read that some member
    /// reads through one), a generic element read's base constraint, and
    /// a value that goes straight into a place whose type names
    /// `undefined`.
    pub(super) fn note_missing_facts(&mut self, node: Node, id: ExprId) -> Step<()> {
        let ast = self.ast;
        let inner = super::expressions::skip_parentheses(ast, node);
        // Row `missing-read-storage` (`stored_reads`): a checked read of a
        // place a store of a missing value reaches, and such a store.
        // (Not the value a chain's `?.` holds, read again past its test:
        // `A?.length` reads `#chain_0` as the receiver of `length`, which
        // the test found to be a value.)
        let read = self.stepped_read(inner);
        if self.ruled_out_type(read).is_none() && self.is_ruled_out_never(read) {
            self.missing_facts.ruled_out_reads.insert(id);
        } else if self.stored_reads.checked.contains(&read) && !self.reads_tested_chain_value(id) {
            self.missing_facts.stored_reads.insert(id);
        }
        if self.stored_reads.taken.contains(&inner) {
            self.missing_facts.taken.insert(id);
        }
        if self.is_storage_store(node) {
            self.missing_facts.storage_stores.insert(id);
        }
        if matches!(
            inner.kind(ast),
            SyntaxKind::ElementAccessExpression | SyntaxKind::PropertyAccessExpression
        ) && (self.may_find_no_value(inner)
            || self.union_read_may_miss(inner)
            || self.absent_super_field(inner).is_some())
        {
            let span = self.span(inner)?;
            self.missing_facts.unresolved.insert(span);
        }
        // (The call itself, under a `satisfies` or a cast to its own type.)
        if self.text_may_miss(read) {
            let span = self.span(read)?;
            self.missing_facts.unresolved.insert(span);
            self.missing_facts.texts.insert(span);
        }
        // The right operand of a name's logical assignment, whose store the
        // operator is (`absorb_store`).
        let parent = node.parent(ast);
        if parent.kind(ast) == SyntaxKind::BinaryExpression
            && parent.right(ast) == node
            && matches!(
                parent.operator_token(ast).kind(ast),
                SyntaxKind::QuestionQuestionEqualsToken
                    | SyntaxKind::BarBarEqualsToken
                    | SyntaxKind::AmpersandAmpersandEqualsToken
            )
            && super::expressions::skip_parentheses(ast, parent.left(ast)).kind(ast)
                == SyntaxKind::Identifier
        {
            self.missing_facts.logical_rights.insert(id);
        }
        self.note_element_of_generic_type(inner, id)?;
        let expr = self
            .typed_ast
            .try_expr(id)
            .map_err(|error| Stop::Failed(arena(error)))?;
        let may_carry = matches!(
            expr.kind,
            TypedExprKind::IndexAccess { .. }
                | TypedExprKind::FieldAccess { .. }
                | TypedExprKind::LocalRef { .. }
                | TypedExprKind::Narrowed { .. }
                | TypedExprKind::Ternary { .. }
                | TypedExprKind::Sequence { .. }
                | TypedExprKind::EffectThen { .. }
                | TypedExprKind::NullishCoalesce { .. }
                // (The carriers the rule climbs to where their value goes,
                // `stored_reads`' `value_use`: `&&`'s and `||`'s operands,
                // I-696, and a cast of no check, I-702.)
                | TypedExprKind::Binary {
                    op: BinOp::And | BinOp::Or,
                    ..
                }
                | TypedExprKind::Cast { check: None, .. }
                | TypedExprKind::IntrinsicCall {
                    kind: Intrinsic::JsonStringify,
                    ..
                }
        );
        if may_carry && !expr.ty.holds_undefined() && self.goes_into_undefined_place(node) {
            self.missing_facts.places.insert(id);
        }
        Ok(())
    }

    /// Whether the value of the expression `node` goes straight into a
    /// place the tree does not type whose type names `undefined`: an
    /// argument's parameter as instantiated, the written result of the
    /// function it is returned from, an object literal's property or an
    /// array literal's element of such a contextual type, the property or
    /// element an assignment writes that TypeScript does not narrow by it,
    /// a static field's initializer.
    pub(super) fn goes_into_undefined_place(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let mut child = node;
        let mut parent = node.parent(ast);
        while parent.kind(ast) == SyntaxKind::ParenthesizedExpression {
            child = parent;
            parent = parent.parent(ast);
        }
        let wanted = match parent.kind(ast) {
            // (An expression of a call that is not its callee is an
            // argument: no scan of the arguments, which a call of many
            // would repeat for each.)
            SyntaxKind::CallExpression | SyntaxKind::NewExpression => {
                parent.expression(ast) != child
            }
            SyntaxKind::ReturnStatement => {
                let function = crate::ast::get_containing_function(ast, parent);
                function.is_some() && function.type_(ast).is_some()
            }
            SyntaxKind::ArrowFunction => parent.body(ast) == child && parent.type_(ast).is_some(),
            // A literal's member, where the literal's value is held at
            // the type the member's contextual type comes from.
            SyntaxKind::PropertyAssignment => {
                parent.initializer(ast) == child
                    && self.literal_held_as_contextual(parent.parent(ast))
            }
            SyntaxKind::ShorthandPropertyAssignment => {
                self.literal_held_as_contextual(parent.parent(ast))
            }
            SyntaxKind::ArrayLiteralExpression => self.literal_held_as_contextual(parent),
            // A static field's initializer (an instance field's is a root
            // of its own): TypeScript narrows no read of the field by it.
            SyntaxKind::PropertyDeclaration => parent.initializer(ast) == child,
            SyntaxKind::BinaryExpression => {
                parent.right(ast) == child
                    && matches!(
                        parent.operator_token(ast).kind(ast),
                        SyntaxKind::EqualsToken
                            | SyntaxKind::QuestionQuestionEqualsToken
                            | SyntaxKind::BarBarEqualsToken
                            | SyntaxKind::AmpersandAmpersandEqualsToken
                    )
                    && {
                        // A target TypeScript narrows by the assignment
                        // (its `isNarrowableReference`, each key named) is
                        // row `missing-read-storage`'s (`stored_reads`),
                        // which decides the reads the store reaches.
                        let target = super::expressions::skip_parentheses(ast, parent.left(ast));
                        matches!(
                            target.kind(ast),
                            SyntaxKind::PropertyAccessExpression
                                | SyntaxKind::ElementAccessExpression
                        ) && !self.is_storage_place(target)
                    }
            }
            _ => false,
        };
        if !wanted {
            return false;
        }
        self.checker.begin_query();
        let inner = super::expressions::skip_parentheses(ast, node);
        crate::generic_conversions::slot_type(self.checker, ast, inner)
            .is_some_and(|slot| self.checker_names_undefined(slot))
    }

    /// Whether the value of the object or array literal `literal` is held
    /// at the type its members' contextual types come from, so a member
    /// whose contextual type names `undefined` keeps it there (D-769):
    /// the outermost of the literals it is a member of goes into a call's
    /// argument, a written result, a local annotated with a name, a
    /// field's initializer, a default of a parameter written with a type
    /// (a pattern's too, I-698), a cast, or an assignment to no pattern; and
    /// the type each of those literals is held at is no union but for
    /// `undefined` and `null`, since TypeScript decides a union's member
    /// by the literal's own type (a store's narrowing, `in`, a
    /// discriminant), and a member it picks may hold the read at `T`.
    /// Not under a spread, as a conditional's branch, nor as a
    /// destructuring's value, where the literal is held at TypeScript's
    /// own type of it, nor under a `satisfies` whose type is not the one
    /// where its value goes (I-703). Decided once per literal
    /// (`MissingFacts::literal_holders`).
    pub(super) fn literal_held_as_contextual(&mut self, literal: Node) -> bool {
        let ast = self.ast;
        let mut chain = Vec::new();
        let mut outer = literal;
        let answer = loop {
            if let Some(held) = self.missing_facts.literal_holders.get(&outer) {
                break *held;
            }
            chain.push(outer);
            let mut child = outer;
            let mut parent = outer.parent(ast);
            while parent.kind(ast) == SyntaxKind::ParenthesizedExpression {
                child = parent;
                parent = parent.parent(ast);
            }
            match parent.kind(ast) {
                SyntaxKind::PropertyAssignment if parent.initializer(ast) == child => {
                    outer = parent.parent(ast);
                }
                SyntaxKind::ArrayLiteralExpression => outer = parent,
                // A `satisfies` whose type is the one where its value goes:
                // the members' contextual types come from that (I-703).
                SyntaxKind::SatisfiesExpression if self.satisfies_its_place(parent) => {
                    outer = parent;
                }
                _ => break self.outer_literal_held_as_contextual(child, parent),
            }
        };
        // Each literal of the chain, from the outermost in, is held as
        // the one around it is and at no union of its own.
        let mut held = answer;
        for literal in chain.into_iter().rev() {
            held = held && self.held_at_no_union(literal);
            self.missing_facts.literal_holders.insert(literal, held);
        }
        held
    }

    /// Whether the type the `satisfies` expression `satisfies` names is
    /// identical to the contextual type of its value, the type of where it
    /// goes: then its operand's contextual type is the type its value is
    /// held at ([`Self::literal_held_as_contextual`]).
    fn satisfies_its_place(&mut self, satisfies: Node) -> bool {
        self.checker.begin_query();
        let named = self
            .checker
            .get_type_from_type_node(satisfies.type_(self.ast));
        let Some(place) = crate::generic_conversions::slot_type(self.checker, self.ast, satisfies)
        else {
            return false;
        };
        self.checker.is_type_identical_to(named, place)
    }

    /// Whether the literal `literal`'s contextual type is known and no
    /// union but for `undefined` and `null` ([`Self::literal_held_as_contextual`]).
    fn held_at_no_union(&mut self, literal: Node) -> bool {
        self.checker.begin_query();
        let Some(slot) = crate::generic_conversions::slot_type(self.checker, self.ast, literal)
        else {
            return false;
        };
        self.union_members(slot)
            .into_iter()
            .filter(|member| {
                !self
                    .checker
                    .ty(*member)
                    .flags
                    .intersects(TypeFlags::UNDEFINED | TypeFlags::NULL)
            })
            .count()
            <= 1
    }

    /// [`Self::literal_held_as_contextual`]'s place of the outermost
    /// literal, `child` of `parent` (through parentheses).
    fn outer_literal_held_as_contextual(&self, child: Node, parent: Node) -> bool {
        let ast = self.ast;
        match parent.kind(ast) {
            SyntaxKind::CallExpression | SyntaxKind::NewExpression => {
                parent.expression(ast) != child
            }
            SyntaxKind::ReturnStatement => {
                let function = crate::ast::get_containing_function(ast, parent);
                function.is_some() && function.type_(ast).is_some()
            }
            SyntaxKind::ArrowFunction => parent.body(ast) == child && parent.type_(ast).is_some(),
            SyntaxKind::PropertyDeclaration => parent.initializer(ast) == child,
            // A parameter's default where the parameter is written with a
            // type: its names (a pattern's too) are of that type, which
            // TypeScript does not narrow by the default (I-698).
            SyntaxKind::Parameter => {
                parent.initializer(ast) == child && parent.type_(ast).is_some()
            }
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression => true,
            // A pattern's names are narrowed by the literal's own type
            // (a binding element's initial type is its initializer's).
            SyntaxKind::VariableDeclaration => {
                parent.initializer(ast) == child
                    && parent.type_(ast).is_some()
                    && parent.name(ast).kind(ast) == SyntaxKind::Identifier
            }
            SyntaxKind::BinaryExpression => {
                parent.right(ast) == child
                    && parent.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
                    && !matches!(
                        super::expressions::skip_parentheses(ast, parent.left(ast)).kind(ast),
                        SyntaxKind::ArrayLiteralExpression | SyntaxKind::ObjectLiteralExpression
                    )
            }
            _ => false,
        }
    }

    /// Whether the checker's type `ty` names `undefined` (a member is
    /// `undefined` or `void`) and holds no `unknown` or `any`, as the
    /// contract's `Type::names_undefined`.
    pub(super) fn checker_names_undefined(&self, ty: TypeId) -> bool {
        let members = self.union_members(ty);
        let has = |flags: TypeFlags| {
            members
                .iter()
                .any(|member| self.checker.ty(*member).flags.intersects(flags))
        };
        has(TypeFlags::UNDEFINED | TypeFlags::VOID) && !has(TypeFlags::UNKNOWN | TypeFlags::ANY)
    }

    /// The members of the checker's union `ty`, or `ty` alone.
    pub(super) fn union_members(&self, ty: TypeId) -> Vec<TypeId> {
        match &self.checker.ty(ty).data {
            TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
            _ => vec![ty],
        }
    }

    /// Notes the element read `node` lowered as `id` where it is typed as a
    /// generic indexed access (`o[k]` of an `o: { a?: number }` by a `k: Q`,
    /// I-511), which a route other than the generic receiver's lowered:
    /// decided by TypeScript's base constraint of it, as that route's read is.
    /// (The last step of an optional chain, `os[i]?.[k]`, is lowered inside
    /// the chain's held form: `chains`' `lower_chain_end_value`.)
    pub(super) fn note_element_of_generic_type(&mut self, node: Node, id: ExprId) -> Step<()> {
        if node.kind(self.ast) != SyntaxKind::ElementAccessExpression {
            return Ok(());
        }
        let expr = self
            .typed_ast
            .try_expr(id)
            .map_err(|error| Stop::Failed(arena(error)))?;
        let read = match &expr.kind {
            TypedExprKind::Narrowed { source, .. } => *source,
            _ => id,
        };
        let generic_read = self.typed_ast.try_expr(read).is_ok_and(|read| {
            matches!(read.kind, TypedExprKind::IndexAccess { .. })
                && matches!(read.ty.peel(), Type::IndexedAccess { .. })
        });
        if generic_read {
            let span = self.span(node)?;
            if !self.missing_facts.generic_reads.contains_key(&span) {
                self.note_generic_read(node)?;
            }
        }
        Ok(())
    }

    /// Notes the generic element read `node` (`o[k]` of a type parameter's
    /// value): its missing key reads `undefined` where TypeScript's base
    /// constraint of the read holds `undefined` (or there is none, an
    /// unbounded `T[K]`), and is decided as a missing read otherwise.
    pub(super) fn note_generic_read(&mut self, node: Node) -> Step<()> {
        let Some(read) = self.expression_facts(node).map(|facts| facts.ty) else {
            return Ok(());
        };
        self.note_generic_read_of(node, read)
    }

    /// Notes the generic element read at `at`, of TypeScript's type `read`
    /// ([`Self::note_generic_read`]; also a pattern's element by a computed
    /// key of a type parameter's value, whose read is at the key).
    pub(super) fn note_generic_read_of(&mut self, at: Node, read: TypeId) -> Step<()> {
        let span = self.span(at)?;
        // A read TypeScript resolved through the receiver's constraint
        // (`r[k]` of an `R extends Record<string, number>` is `number`)
        // is its own bound; only a type variable's may have none.
        let instantiable = self
            .checker
            .ty(read)
            .flags
            .intersects(TypeFlags::INSTANTIABLE);
        let constraint = if instantiable {
            self.checker.begin_query();
            self.checker.get_base_constraint_of_type(read)
        } else {
            read
        };
        let gives_undefined = constraint.is_nil() || {
            let members = self.union_members(constraint);
            members.iter().any(|member| {
                self.checker.ty(*member).flags.intersects(
                    TypeFlags::UNDEFINED | TypeFlags::VOID | TypeFlags::UNKNOWN | TypeFlags::ANY,
                )
            })
        };
        self.missing_facts
            .generic_reads
            .insert(span, gives_undefined);
        Ok(())
    }

    /// The values assigned by `=`, `??=`, `||=` or `&&=` to the local
    /// `declaration` declares, or as a shorthand member's default in a
    /// pattern, anywhere in its file: the file's assignments are collected
    /// once, on its first such question.
    pub(super) fn values_assigned_to(&mut self, declaration: Node) -> Vec<Node> {
        let ast = self.ast;
        let mut file = declaration;
        while file.parent(ast).is_some() {
            file = file.parent(ast);
        }
        if self.missing_facts.walked.insert(file) {
            let mut pending = vec![file];
            while let Some(node) = pending.pop() {
                if node.kind(ast) == SyntaxKind::BinaryExpression
                    && matches!(
                        node.operator_token(ast).kind(ast),
                        SyntaxKind::EqualsToken
                            | SyntaxKind::QuestionQuestionEqualsToken
                            | SyntaxKind::BarBarEqualsToken
                            | SyntaxKind::AmpersandAmpersandEqualsToken
                    )
                {
                    let target = super::expressions::skip_parentheses(ast, node.left(ast));
                    if target.kind(ast) == SyntaxKind::Identifier {
                        if let Some(declared) = self.declaration_of(target) {
                            self.missing_facts
                                .assigned
                                .entry(declared)
                                .or_default()
                                .push(node.right(ast));
                        }
                    } else if matches!(
                        target.kind(ast),
                        SyntaxKind::ArrayLiteralExpression | SyntaxKind::ObjectLiteralExpression
                    ) {
                        self.note_destructured(target);
                    }
                }
                // A `for…of` head's assignment pattern (`for ([v] of xss)`),
                // which takes each value apart as `[v] = …` does.
                if node.kind(ast) == SyntaxKind::ForOfStatement
                    && super::patterns::is_assignment_pattern(ast, node.initializer(ast))
                {
                    self.note_destructured(node.initializer(ast));
                }
                // A shorthand member's default in an assignment pattern
                // (`({ v = xs[5] } = o)`), which it stores where the
                // member is `undefined` (I-705): `k: v = xs[5]` is an
                // assignment the walk meets itself.
                if node.kind(ast) == SyntaxKind::ShorthandPropertyAssignment {
                    let default = node.object_assignment_initializer(ast);
                    // (The name's variable: its own symbol is the member's.)
                    let variable = self.checker.get_shorthand_assignment_value_symbol(node);
                    if default.is_some() && !variable.is_nil() {
                        let declared = self.checker.sym(variable).value_declaration;
                        self.missing_facts
                            .assigned
                            .entry(declared)
                            .or_default()
                            .push(default);
                    }
                }
                node.for_each_child(ast, |child| {
                    pending.push(child);
                    false
                });
            }
        }
        self.missing_facts
            .assigned
            .get(&declaration)
            .cloned()
            .unwrap_or_default()
    }

    /// Whether the element or property read `node` (in parentheses or
    /// not) may find no value, as row `missing-value` reads it: TypeScript
    /// resolved it to no one property ([`Self::may_find_no_value`]) and
    /// its key names no member every value declares
    /// ([`Self::reads_declared_members`]), it is a union's read through
    /// an index signature ([`Self::union_read_may_miss`]), or it reads a
    /// base's field through `super` ([`Self::absent_super_field`]).
    pub(super) fn read_may_miss(&mut self, node: Node) -> bool {
        // (A value TypeScript has none of has no element: `elements` reads none.)
        let access = super::expressions::skip_parentheses(self.ast, node);
        if access.kind(self.ast) == SyntaxKind::ElementAccessExpression
            && self.is_never(access.expression(self.ast))
        {
            return false;
        }
        (self.may_find_no_value(node) && !self.reads_declared_members(node))
            || self.union_read_may_miss(node)
            || self.absent_super_field(access).is_some()
    }

    /// Whether `node` (with no parentheses) is a call of `JSON.stringify`
    /// that may give no text, `undefined` at the type `string` (O-126): of
    /// a value that may be `undefined` or a function (upstream's
    /// `stringifies_to_undefined`, by the checker's type of it), or of a
    /// spread one. Every other value has a text.
    ///
    /// While row `missing-read-storage` is decided, only the calls its rule
    /// takes as stores (`stored_texts`): the missing text of any other,
    /// stored into a place of that row, throws at the store, as O-126 says.
    fn text_may_miss(&mut self, node: Node) -> bool {
        self.text_is_missable(node)
            && (self.stored_reads.is_decided || self.stored_reads.texts.takes(node))
    }

    /// [`Self::text_may_miss`] of the call itself, whichever row decides it.
    fn text_is_missable(&mut self, node: Node) -> bool {
        let ast = self.ast;
        if node.kind(ast) != SyntaxKind::CallExpression {
            return false;
        }
        let callee = super::expressions::skip_parentheses(ast, node.expression(ast));
        let is_stringify = self
            .expression_facts(callee)
            .and_then(|facts| facts.symbol)
            .and_then(|symbol| self.intrinsic(symbol))
            == Some(Intrinsic::JsonStringify);
        if !is_stringify {
            return false;
        }
        let Some(value) = node.arguments(ast).first() else {
            return false;
        };
        let Some(facts) = self.expression_facts(value) else {
            // (A spread is no expression of a type of its own.)
            return true;
        };
        self.union_members(facts.ty).into_iter().any(|member| {
            let flags = self.checker.ty(member).flags;
            flags.intersects(
                TypeFlags::ANY
                    | TypeFlags::UNKNOWN
                    | TypeFlags::UNDEFINED
                    | TypeFlags::VOID
                    | TypeFlags::NON_PRIMITIVE
                    | TypeFlags::INSTANTIABLE_NON_PRIMITIVE
                    | TypeFlags::INTERSECTION,
            ) || (flags.intersects(TypeFlags::OBJECT)
                && (self.checker.is_empty_object_type(member)
                    || [SignatureKind::CALL, SignatureKind::CONSTRUCT]
                        .into_iter()
                        .any(|kind| !self.checker.get_signatures_of_type(member, kind).is_empty())))
        })
    }

    /// Whether the element read `node` (in parentheses or not) is by a key
    /// whose values are names (a union of them, or a type parameter's
    /// bound to one, `keyed`' [`Self::key_names`]) that each member of the
    /// receiver's type declares as a property (`c[k]` of a `k: K`, `K
    /// extends "m"`, of a `c: A | B` whose classes both declare `m`): it
    /// finds a value, though TypeScript resolves it to no one property. As
    /// many lookups as the key's names times the receiver's members.
    fn reads_declared_members(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let node = super::expressions::skip_parentheses(ast, node);
        if node.kind(ast) != SyntaxKind::ElementAccessExpression {
            return false;
        }
        let key = super::expressions::skip_parentheses(ast, node.argument_expression(ast));
        let Some(names) = self.key_names(key) else {
            return false;
        };
        if !names.elements.is_empty() {
            return false;
        }
        let Some(receiver) = self
            .expression_facts(node.expression(ast))
            .map(|facts| facts.ty)
        else {
            return false;
        };
        self.union_members(receiver).into_iter().all(|member| {
            let apparent = self.checker.get_apparent_type_exported(member);
            names.members.iter().all(|(name, _)| {
                !self
                    .checker
                    .get_type_of_property_of_type_exported(
                        apparent,
                        &crate::sources::port_text(name),
                    )
                    .is_nil()
            })
        })
    }

    /// Whether the member read `node` (in parentheses or not) of a value
    /// of a union reads its name through an index signature in a member
    /// of the union that declares no such property (I-379): the
    /// dispatch's branch for that member is the plain read of it, which
    /// may find no value, though the checker resolved the read to the
    /// union's property.
    pub(super) fn union_read_may_miss(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let node = super::expressions::skip_parentheses(ast, node);
        if !matches!(
            node.kind(ast),
            SyntaxKind::ElementAccessExpression | SyntaxKind::PropertyAccessExpression
        ) {
            return false;
        }
        let Some(receiver) = self
            .expression_facts(node.expression(ast))
            .map(|facts| facts.ty)
        else {
            return false;
        };
        let members = self.union_members(receiver);
        if members.len() < 2 {
            return false;
        }
        let Some(name) = self.accessed_name(node) else {
            return false;
        };
        members.into_iter().any(|member| {
            let apparent = self.checker.get_apparent_type_exported(member);
            self.checker
                .get_type_of_property_of_type_exported(apparent, &crate::sources::port_text(&name))
                .is_nil()
                && !self
                    .checker
                    .get_applicable_index_info_for_name(apparent, &crate::sources::port_text(&name))
                    .is_nil()
        })
    }

    /// Whether the expression `node` (in parentheses or not) is or names
    /// a value that may be a read that may find no value
    /// (`missing_reads`): such a read, a function's own `let` or `const`
    /// a pattern binds, or one whose initializer, or (where its written
    /// type names `undefined`, as it takes such a read as it is) one of
    /// whose assigned values, is such a value; through conditionals,
    /// casts, commas and assignments. Where it is, a `??` or `||` on it
    /// takes its right operand, whatever its type says. Each local is
    /// decided once (`declaration_holds`).
    ///
    /// Each answer is kept for the expressions it decides: where none is
    /// found, every expression the walk went through (whose values are
    /// among the root's), and where one is, those on the way to it. A
    /// walk stops at an expression already decided, so chains nested
    /// through their bases are walked about once in all.
    pub(super) fn may_hold_missing_read(&mut self, node: Node) -> bool {
        let sources = self.value_sources(vec![node]);
        let mut found = sources.found;
        if found.is_none() {
            for (declaration, name) in &sources.declarations {
                if self.declaration_holds(*declaration) {
                    found = Some(*name);
                    break;
                }
            }
        }
        match found {
            Some(mut at) => {
                // Up the way to the root (within the walk: each step once).
                loop {
                    self.missing_facts.values.insert(at, true);
                    self.missing_facts.missing.push(Answer::Value(at));
                    match sources.from.get(&at) {
                        Some(Some(previous)) => at = *previous,
                        _ => break,
                    }
                }
                true
            }
            None => {
                for node in sources.from.keys() {
                    self.missing_facts.values.insert(*node, false);
                    self.missing_facts.absent.push(Answer::Value(*node));
                }
                false
            }
        }
    }

    /// Whether the value `value` may hold a read that may find no value,
    /// by its sources and the values of the locals it reads
    /// ([`Self::value_sources`], [`Self::declaration_holds`]), with no
    /// answer kept for it.
    pub(super) fn value_holds(&mut self, value: Node) -> bool {
        let sources = self.value_sources(vec![value]);
        sources.found.is_some()
            || sources
                .declarations
                .iter()
                .any(|(declaration, _)| self.declaration_holds(*declaration))
    }

    /// The expression by which the value `value` may be a read that may find
    /// no value, where one is found, and the declarations of the locals it
    /// may be the value of ([`Self::value_sources`]).
    pub(super) fn missing_sources(&mut self, value: Node) -> (Option<Node>, Vec<Node>) {
        let sources = self.value_sources(vec![value]);
        let declarations = sources
            .declarations
            .into_iter()
            .map(|(declaration, _)| declaration)
            .collect();
        (sources.found, declarations)
    }

    /// The values the local that `declaration` declares may take, a
    /// pattern's element its default ([`Self::declaration_values`]).
    pub(super) fn values_of_local(&mut self, declaration: Node) -> Vec<Node> {
        match declaration.kind(self.ast) {
            SyntaxKind::VariableDeclaration => self.declaration_values(declaration).1,
            SyntaxKind::BindingElement => {
                let default = declaration.initializer(self.ast);
                default.is_some().then_some(default).into_iter().collect()
            }
            _ => Vec::new(),
        }
    }

    /// The declaration of the variable the name `name` reads, if it has one.
    pub(super) fn local_declaration(&self, name: Node) -> Option<Node> {
        let symbol = self.expression_facts(name)?.symbol?;
        let declaration = self.checker.sym(symbol).value_declaration;
        (!declaration.is_nil()).then_some(declaration)
    }

    /// Whether `node` is a `??` or a `||` whose right operand may be an
    /// `undefined` that TypeScript leaves out of its type, by the left one's
    /// (`xs[5] ?? undefined`, `conditions`' `missing_operand`).
    pub(super) fn leaves_out_undefined(&mut self, node: Node) -> bool {
        let ast = self.ast;
        if node.kind(ast) != SyntaxKind::BinaryExpression
            || !matches!(
                node.operator_token(ast).kind(ast),
                SyntaxKind::QuestionQuestionToken | SyntaxKind::BarBarToken
            )
        {
            return false;
        }
        let right =
            self.typescript_type(super::expressions::skip_parentheses(ast, node.right(ast)));
        let (Some(right), Some(own)) = (right, self.typescript_type(node)) else {
            return false;
        };
        self.checker_names_undefined(right) && !self.may_hold_undefined(own)
    }

    /// Whether the values of the expressions `roots` may be a read that
    /// may find no value by themselves (one, or a local a pattern binds),
    /// and the declarations of the other locals they may be the value of.
    /// A value already decided (`MissingFacts::values`) is not walked
    /// again.
    fn value_sources(&mut self, roots: Vec<Node>) -> ValueSources {
        let ast = self.ast;
        let mut pending: Vec<(Node, Option<Node>)> =
            roots.into_iter().map(|root| (root, None)).collect();
        let mut sources = ValueSources {
            found: None,
            declarations: Vec::new(),
            from: FxHashMap::default(),
        };
        while let Some((node, previous)) = pending.pop() {
            self.stored_reads.walked_steps = self.stored_reads.walked_steps.saturating_add(1);
            let node = super::expressions::skip_parentheses(ast, node);
            if sources.from.contains_key(&node) {
                continue;
            }
            sources.from.insert(node, previous);
            if self.missing_facts.held_values.contains(&node) {
                continue;
            }
            // A read row `missing-read-storage` decides at a check is one
            // (`stored_reads`).
            if self.stored_reads.checked.contains(&node) {
                sources.found = Some(node);
                return sources;
            }
            match self.missing_facts.values.get(&node) {
                Some(true) => {
                    sources.found = Some(node);
                    return sources;
                }
                Some(false) => continue,
                None => {}
            }
            let from = Some(node);
            // An optional chain whose `?.` tests a value that may be a read
            // that may find no value is itself one where it finds none
            // (`chains`' `tests_missing_read`, INT-140): the values its
            // `?.`s test, a step of its own read here, any other value as
            // a value. Down the chain's steps, each once.
            if crate::ast::is_optional_chain(ast, node) {
                let mut step = node;
                loop {
                    let next = step.expression(ast);
                    let inside = crate::ast::is_optional_chain(ast, next);
                    if step.question_dot_token(ast).is_some() {
                        if !inside {
                            pending.push((next, from));
                        } else if matches!(
                            next.kind(ast),
                            SyntaxKind::ElementAccessExpression
                                | SyntaxKind::PropertyAccessExpression
                        ) && self.read_may_miss(next)
                        {
                            sources.found = Some(node);
                            return sources;
                        }
                    }
                    if !inside {
                        break;
                    }
                    step = next;
                }
            }
            match node.kind(ast) {
                SyntaxKind::ConditionalExpression => {
                    pending.push((node.when_true(ast), from));
                    pending.push((node.when_false(ast), from));
                    continue;
                }
                // A cast's operand, a comma's last, an assignment's value
                // (a logical one's target too), a `??`'s or a `||`'s right
                // operand, either of an `&&`'s is the value.
                SyntaxKind::AsExpression
                | SyntaxKind::TypeAssertionExpression
                | SyntaxKind::SatisfiesExpression => {
                    pending.push((node.expression(ast), from));
                    continue;
                }
                SyntaxKind::BinaryExpression => {
                    // (An operand folded away is in no tree.)
                    if let Some(left) = self.sole_left_operand(node) {
                        pending.push((left, from));
                        continue;
                    }
                    match node.operator_token(ast).kind(ast) {
                        // (A `??`'s value is its right operand's where it
                        // is not its left's, which `??` takes as absent.)
                        // (A `||`'s value is its right operand's where it
                        // is not its left's truthy one; an `&&`'s is its
                        // left operand's falsy one or its right's, I-696.)
                        SyntaxKind::CommaToken
                        | SyntaxKind::EqualsToken
                        | SyntaxKind::QuestionQuestionToken
                        | SyntaxKind::BarBarToken => {
                            pending.push((node.right(ast), from));
                            // (One that TypeScript gives no `undefined`, which
                            // its right operand may be, is one where its left
                            // operand is, I-1556.)
                            if self.leaves_out_undefined(node) {
                                pending.push((node.left(ast), from));
                            }
                        }
                        SyntaxKind::AmpersandAmpersandToken
                        | SyntaxKind::QuestionQuestionEqualsToken
                        | SyntaxKind::BarBarEqualsToken
                        | SyntaxKind::AmpersandAmpersandEqualsToken => {
                            pending.push((node.left(ast), from));
                            pending.push((node.right(ast), from));
                        }
                        _ => {}
                    }
                    continue;
                }
                SyntaxKind::ElementAccessExpression | SyntaxKind::PropertyAccessExpression => {
                    if self.read_may_miss(node) {
                        sources.found = Some(node);
                        return sources;
                    }
                    continue;
                }
                SyntaxKind::CallExpression => {
                    if self.text_may_miss(node) {
                        sources.found = Some(node);
                        return sources;
                    }
                    continue;
                }
                SyntaxKind::Identifier => {}
                _ => continue,
            }
            let Some(symbol) = self.expression_facts(node).and_then(|facts| facts.symbol) else {
                continue;
            };
            let declaration = self.checker.sym(symbol).value_declaration;
            // (`undefined`, a library's value, has none.)
            if declaration.is_nil() {
                continue;
            }
            // A function's own local, which the lowering declares; before
            // it does (row `missing-read-storage`'s rule asks first,
            // `stored_reads`), by its declaration (I-694), a pattern's
            // element where its read may find no value.
            let lowered = match self.binding(symbol) {
                Some(super::script::Binding::Local(..)) => true,
                Some(_) => continue,
                // (One not lowered yet, which a function hoisted above it or a
                // closure before it reads: its answer is that of after it.)
                None if self.stored_reads.is_decided
                    && super::stored_reads::is_function_local(ast, declaration) =>
                {
                    true
                }
                // (A local a closure reads holds none: `is_captured`.)
                None if super::stored_reads::is_function_local(ast, declaration)
                    && !self.is_captured(symbol) =>
                {
                    false
                }
                None => continue,
            };
            // (Before the lowering, by the rule's walk of the local, by the
            // stores that reach the read: `local_read_reached`.)
            if !lowered && let Some(reached) = self.local_read_reached(node) {
                if reached {
                    sources.found = Some(node);
                    return sources;
                }
                continue;
            }
            match declaration.kind(ast) {
                SyntaxKind::BindingElement if lowered || self.is_missing_element(declaration) => {
                    sources.found = Some(node);
                    return sources;
                }
                // (A pattern's element of a default, before the lowering,
                // may hold its default's value, as the rule's walk of the
                // local reads it: `walk_local`.)
                SyntaxKind::BindingElement => {
                    let default = declaration.initializer(ast);
                    if default.is_some() {
                        pending.push((default, from));
                    }
                }
                SyntaxKind::VariableDeclaration => sources.declarations.push((declaration, node)),
                _ => {}
            }
        }
        sources
    }

    /// The values a local's declaration `declaration` may take: its
    /// initializer, and where its slot names `undefined` (its written type
    /// does, or it is a `let` with a written type and no initializer,
    /// whose slot is the type with `undefined`, `uninitialized_slot`;
    /// I-689), the values assigned to it and whether a destructuring
    /// assignment writes it an element or a property, which may find no
    /// value (then a `??` on it keeps its right operand even where it may
    /// not miss): the pass holds a read assigned to such a local.
    fn declaration_values(&mut self, declaration: Node) -> (bool, Vec<Node>) {
        let ast = self.ast;
        let mut values = Vec::new();
        let mut destructured = false;
        if declaration.type_(ast).is_some() {
            let symbol = self.checker.get_symbol_of_declaration(declaration);
            let declared = self.slot_type(symbol);
            if !declaration.initializer(ast).is_some() || self.checker_names_undefined(declared) {
                values = self.values_assigned_to(declaration);
                destructured = self.missing_facts.destructured.contains(&declaration);
            }
        } else if is_auto_typed(ast, declaration) {
            // (A `let v;`, which holds a read assigned to it, I-693.)
            values = self.values_assigned_to(declaration);
            destructured = self.missing_facts.destructured.contains(&declaration);
        }
        let initializer = declaration.initializer(ast);
        if initializer.is_some() {
            values.push(initializer);
        }
        (destructured, values)
    }

    /// The declaration of the name `name` refers to, if any.
    fn declaration_of(&mut self, name: Node) -> Option<Node> {
        let symbol = self.checker.get_symbol_at_location(name, true);
        (!symbol.is_nil()).then(|| self.checker.sym(symbol).value_declaration)
    }

    /// Notes the names the destructuring assignment's target `pattern`
    /// writes an element or a property of the value to, with no default
    /// and no rest (`[v] = xs`, `({ a: v } = r)`), nested patterns too.
    fn note_destructured(&mut self, pattern: Node) {
        let ast = self.ast;
        let mut patterns = vec![pattern];
        while let Some(pattern) = patterns.pop() {
            for element in super::patterns::pattern_elements(ast, pattern)
                .into_iter()
                .flatten()
            {
                if element.rest || element.default.is_some() {
                    continue;
                }
                let target = super::expressions::skip_parentheses(ast, element.target);
                match target.kind(ast) {
                    // (A shorthand member's name writes its variable, not
                    // the member its own symbol is.)
                    SyntaxKind::Identifier
                        if element.node.kind(ast) == SyntaxKind::ShorthandPropertyAssignment =>
                    {
                        let variable = self
                            .checker
                            .get_shorthand_assignment_value_symbol(element.node);
                        if !variable.is_nil() {
                            let declared = self.checker.sym(variable).value_declaration;
                            self.missing_facts.destructured.insert(declared);
                        }
                    }
                    SyntaxKind::Identifier => {
                        if let Some(declared) = self.declaration_of(target) {
                            self.missing_facts.destructured.insert(declared);
                        }
                    }
                    SyntaxKind::ArrayLiteralExpression | SyntaxKind::ObjectLiteralExpression => {
                        patterns.push(target);
                    }
                    _ => {}
                }
            }
        }
    }

    /// Whether the local `root` declares may hold a read that may find no
    /// value ([`Self::may_hold_missing_read`]), decided once per local
    /// and kept (`MissingFacts::holds`): the locals whose values name
    /// each other are a graph, walked without recursion, each strongly
    /// connected part of it (locals that are each other's values) taking
    /// one answer when its walk ends.
    pub(super) fn declaration_holds(&mut self, root: Node) -> bool {
        if let Some(holds) = self.missing_facts.holds.get(&root) {
            return *holds;
        }
        let mut walk = HoldsWalk::default();
        self.enter_holds_walk(&mut walk, root);
        let mut answer = false;
        while let Some(frame) = walk.frames.last_mut() {
            if let Some(next) = frame.next.pop() {
                if let Some(holds) = self.missing_facts.holds.get(&next) {
                    frame.holds |= *holds;
                } else if let Some(index) = walk.on_stack.get(&next) {
                    frame.low = frame.low.min(*index);
                } else {
                    self.enter_holds_walk(&mut walk, next);
                }
                continue;
            }
            let Some(done) = walk.frames.pop() else {
                break;
            };
            // The first local of a strongly connected part: the part's
            // locals, above it on the stack, take its answer.
            if done.low == done.index {
                while let Some(member) = walk.stack.pop() {
                    self.missing_facts.holds.insert(member, done.holds);
                    let log = match done.holds {
                        true => &mut self.missing_facts.missing,
                        false => &mut self.missing_facts.absent,
                    };
                    log.push(Answer::Holds(member));
                    if member == done.declaration {
                        break;
                    }
                }
            }
            match walk.frames.last_mut() {
                Some(parent) => {
                    parent.low = parent.low.min(done.low);
                    parent.holds |= done.holds;
                }
                None => answer = done.holds,
            }
        }
        answer
    }

    /// Enters the local `declaration` declares in `walk`: numbered,
    /// stacked, its values' sources read.
    fn enter_holds_walk(&mut self, walk: &mut HoldsWalk, declaration: Node) {
        let index = walk.on_stack.len();
        walk.on_stack.insert(declaration, index);
        walk.stack.push(declaration);
        let (destructured, values) = self.declaration_values(declaration);
        let sources = self.value_sources(values);
        let holds = sources.found.is_some() || destructured;
        let next = sources
            .declarations
            .into_iter()
            .map(|(declaration, _)| declaration)
            .collect();
        walk.frames.push(HoldsFrame {
            declaration,
            index,
            low: index,
            holds,
            next,
        });
    }
}
