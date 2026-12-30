//! Row `narrowing-across-own-calls` (the operator's O-132, D-239): which
//! calls of a function end a narrowing it holds of a variable it assigns
//! itself (PRF-005, D-955).
//!
//! TypeScript narrows a variable by the tests and assignments its reading
//! function's flow walk sees, and the walk does not follow a call: a
//! variable of the top level that only the reading function assigns may
//! change at a call that runs that function again. (A variable another
//! function assigns keeps TypeScript's narrowing, and the program checks
//! the value at the read's use: row `narrowing-across-calls`, O-127 as
//! amended, D-1021.) The analysis finds, in one walk of each source file of
//! the program (not of a declaration file, which runs nothing), kept for
//! the program's check:
//!
//! - **The writers of each variable**: the containers that assign it (a
//!   write is an identifier the pin takes as an assignment's target,
//!   `getAssignmentTargetKind`, through assertions and parentheses), other
//!   than the one that declares it. A container is the pin's flow container
//!   (`getControlFlowContainer`): a function-like node that is not
//!   immediately invoked, a property declaration, a module block or a
//!   source file (a class's static block is its container's flow, whose
//!   walk sees it). The analysis asks the checker for nothing that may
//!   check an expression (an alias's target, a symbol's late-bound
//!   exports): such a check would read a variable, whose walk asks for the
//!   analysis again.
//! - **The calls that may run a function again** (O-132): of a variable of
//!   a source file's or a namespace's top level whose one writer is the
//!   reading function, the calls in that function that may run it (a
//!   member's computed name runs in the container that evaluates its class
//!   or object literal). A call is direct where
//!   its callee (through parentheses) is a name of a function declaration
//!   with a body, of a function expression's own name, or of a `const`
//!   initialized by a function expression or an arrow function; it runs
//!   that function. A call or a `new` of a value of the default library
//!   (the prelude), or of a method of a primitive or of one of the
//!   library's containers by its receiver's written type
//!   (`written_types`, I-831, D-992), whose arguments hold no function of
//!   the program (a bounded look finds only primitives, the library's
//!   values, and values of a written type that holds none) runs none,
//!   unless the program lets out a value of the library the call reads,
//!   which it may write (`exposes`), or gives a member of its own the
//!   method's name (`Members`), or a member the library's own code runs at
//!   an object it is given (`Members::converts`: only a primitive then runs
//!   none, but in a method that reads no member, `STORES`). Any other call (a member's, a
//!   `new`, `super(...)`, of an import, of any other value) may run any
//!   function the program lets out as a value: every container but a
//!   source file, a module block, and a function only ever called
//!   directly by name, if at all (one neither exported nor named anywhere
//!   but as a direct callee). A call may run
//!   the function it is in where its target is in the function's strongly
//!   connected component of this call graph (Tarjan's, iterative). The
//!   flow walk of a read of such a variable ends at a call node of the
//!   binder (`Binder::note_call`) whose range holds such a call
//!   (`Checker::hook_call_endings`): there the read has the type the
//!   function's start gives it.
//!
//! What is left out is stated in the rows: a function run with no call
//! node (a getter, a setter, an iterator, a `toString` the runtime calls,
//! a class's static field initializers at its evaluation) is row
//! `implicit-calls`'s
//! (`Proposed`), and a `let` a closure captures that only the closure
//! assigns is O-132's `Proposed` part. A call taken as one that may run a
//! function though it does not (its callee's value, its arguments) is an
//! over-approximation: the read has the declared type, and a read that
//! needed the narrowing is a type error, with the rows' repair (read the
//! value into a `const` first).
//!
//! Names resolve as the checker resolves them (`resolveName`, with no
//! diagnostic and no use marked), but for an alias (an import), whose
//! target the lookup does not resolve, as that may check an expression
//! (`export default a.b`): it is passed over as one whose target has no
//! value, and its name may then be the alias's target or the symbol of an
//! outer scope, each taken where it is the more conservative
//! (`Checker::stability_name`). The walks use explicit stacks.
//!
//! SUBMILLI INTERVENTION (D-231): this module is Submilli's, a part of the
//! profile hooks' module, with no counterpart in the pin; Go: none.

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

use std::rc::Rc;

use super::held_arrays::is_name;
use super::written_types::{TYPE_BUDGET, WrittenNames};
use crate::prelude::*;

/// By call node of the binder and reading function, the node a walk goes
/// to past the run of call nodes it starts (`Checker::past_call_nodes`): a
/// table by file and local index for the walks no call ends (reachability's
/// and most reads'), each step of a run one array read, and a map for the
/// walks of a reading function.
#[derive(Default)]
pub struct CallNodeSkips {
    /// By file, by local index: `NIL` where none is known.
    plain: Vec<Vec<FlowNodeId>>,
    by_reader: FxHashMap<(FlowNodeId, Node), FlowNodeId>,
}

impl CallNodeSkips {
    /// The node past the run from `label` for a walk of `reader` (`None`:
    /// one no call ends), if known.
    pub(crate) fn get(&self, label: FlowNodeId, reader: Option<Node>) -> Option<FlowNodeId> {
        match reader {
            Some(reader) => self.by_reader.get(&(label, reader)).copied(),
            None => self
                .plain
                .get(label.file_index())?
                .get(label.local_index())
                .copied()
                .filter(|known| known.is_some()),
        }
    }

    /// Records `to` as the node past the run from `label` for `reader`.
    pub(crate) fn insert(&mut self, label: FlowNodeId, reader: Option<Node>, to: FlowNodeId) {
        match reader {
            Some(reader) => {
                self.by_reader.insert((label, reader), to);
            }
            None => {
                let (file, index) = (label.file_index(), label.local_index());
                if self.plain.len() <= file {
                    self.plain.resize_with(file.saturating_add(1), Vec::new);
                }
                if let Some(table) = self.plain.get_mut(file) {
                    if table.len() <= index {
                        table.resize(index.saturating_add(1), FlowNodeId::NIL);
                    }
                    if let Some(slot) = table.get_mut(index) {
                        *slot = to;
                    }
                }
            }
        }
    }
}

/// Why a read holds no narrowing TypeScript gives it (the hints' note,
/// `Checker::refused_narrowings`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefusedNarrowing {
    /// A call node between the narrowing and the read (`call`, the call or
    /// the expression whose calls ran there) may run the reading function
    /// again, which assigns the variable.
    UndoneByCall { call: Node },
    /// A `case`'s test that may have run assigns the variable, or an
    /// object of the path, at `at` (row `case-test-assignment`, O-187).
    CaseTestWrite { at: Node },
    /// The condition `at`, a `??`, narrows nothing (row
    /// `coalesce-condition-narrowing`, O-128).
    CoalescingCondition { at: Node },
    /// The value of a condition may be the one a left operand had, with the
    /// rest not run: `at` is the logical assignment whose left side that is
    /// (rows `coalesce-assignment-narrowing`, O-205, and
    /// `and-assignment-narrowing`, O-210), or an operand of a logical
    /// expression whose member an optional chain reads (row
    /// `optional-chain-condition-narrowing`, O-206), or that is the left
    /// operand of a `??` (O-210).
    LeftOperandValue { at: Node },
    /// The right side of the assignment `at`, in a condition, tested the
    /// variable before it was assigned (row `assigned-condition-old-value`,
    /// O-211).
    OldValue { at: Node },
    /// The value of `at`, the test of a `case` of a `switch (true)`, may be
    /// truthy and not `true` (row `switch-true-truthy-case`, O-212).
    CaseValue { at: Node },
    /// The value that `at` compares with `true` or `false` may be another of
    /// the same truth (row `boolean-comparison-truthiness`, O-587).
    BooleanComparison { at: Node },
    /// The left side of `at`, an `&&` or an `||`, tested the variable before
    /// the right side wrote it (row `later-operand-write`, O-588).
    LaterWrite { at: Node },
    /// The value that `at`, an `===` or a `case`'s test, compares the variable
    /// with may be an object of a type that TypeScript leaves out (rows
    /// `narrowing-equality-overlap`, O-253, and `switch-equality-overlap`,
    /// O-585).
    EqualObjects { at: Node },
    /// The test `at`, by `typeof` for the name of a primitive type, found any
    /// value of it: the variable was a literal type of it or `void` (row
    /// `void-value-test`, O-661).
    VoidTest { at: Node },
    /// A later turn of the loop `at` gives the variable a type that
    /// TypeScript's analysis leaves out (row `loop-incomplete-narrowing`,
    /// O-130).
    LaterTurn { at: Node },
    /// The variable of `declaration`, which TypeScript types by its
    /// assignments, is one the flow walk cannot type at the read (row
    /// `evolving-variable-fallback`, O-186).
    Undetermined { declaration: Node },
    /// The read is of a member of a branded primitive that no value of the
    /// primitive has (row `brand-member`, O-135).
    BrandMember,
}

impl RefusedNarrowing {
    /// Whether a test of the read right before its use narrows it no more
    /// than the refused one: not where a `case`'s test, a condition or a later
    /// turn of a loop undid that one alone.
    pub fn refuses_every_test(self) -> bool {
        !matches!(
            self,
            Self::CaseTestWrite { .. }
                | Self::CoalescingCondition { .. }
                | Self::LeftOperandValue { .. }
                | Self::OldValue { .. }
                | Self::CaseValue { .. }
                | Self::BooleanComparison { .. }
                | Self::LaterWrite { .. }
                | Self::EqualObjects { .. }
                | Self::VoidTest { .. }
                | Self::LaterTurn { .. }
        )
    }
}

/// The first two containers, other than the declaring one, that write a
/// variable.
#[derive(Clone, Copy, Default)]
struct Writers {
    first: Option<Node>,
    second: Option<Node>,
}

/// What a call runs.
#[derive(Clone, Copy)]
enum Target {
    /// The function of this container.
    Direct(Node),
    /// Any function let out as a value.
    Any,
    /// No function of the program, unless the program writes or lets out
    /// a value of the default library the call reads (by index in the
    /// walk's lists of them): a call of the library's with arguments that
    /// hold no function of the program.
    Library(usize),
}

/// Most nodes the check of a call's arguments reads (past it, the call
/// may run any function let out as a value).
const ARGUMENT_BUDGET: usize = 64;

/// Most parts of a list an argument's check takes: one more than it reads.
const PARTS: usize = ARGUMENT_BUDGET + 1;

/// The analysis of a program (the module documentation).
#[derive(Default)]
pub(crate) struct Stability {
    /// By variable (the merged symbol of its export, if any): its writers.
    writers: FxHashMap<SymbolId, Writers>,
    /// By variable: its declaring container.
    declaring: FxHashMap<SymbolId, Node>,
    /// By container that is the one writer of a variable of a source
    /// file's or a namespace's top level: its calls that may run it again, sorted by
    /// start (none: no entry).
    own_calls: FxHashMap<Node, Rc<[Node]>>,
}

/// What the walk keeps of each container.
struct Containers {
    index: FxHashMap<Node, usize>,
    /// By index: the container (`None`: the value node).
    nodes: Vec<Option<Node>>,
    /// By index: its calls with their targets (none for the value node, at
    /// index 0, whose edges `Checker::call_graph` makes).
    calls: Vec<Vec<(Node, Target)>>,
}

impl Containers {
    /// The index of `node`'s container entry, made on first use.
    fn of(&mut self, node: Node) -> usize {
        if let Some(&index) = self.index.get(&node) {
            return index;
        }
        let index = self.nodes.len();
        self.index.insert(node, index);
        self.nodes.push(Some(node));
        self.calls.push(Vec::new());
        index
    }
}

/// The container of index 0 of [`Containers`]: the value node, whose
/// calls are those of any function let out as a value.
const VALUE_NODE: usize = 0;

/// What the second walk of the analysis finds (`walk_containers`).
struct Walked<'a> {
    containers: Containers,
    /// By function's name: the function its direct call runs.
    targets: FxHashMap<SymbolId, Option<Node>>,
    /// The functions let out as values.
    escaped: FxHashSet<Node>,
    /// The functions a `const` is initialized by.
    bound: FxHashSet<Node>,
    /// By declaration: its declaring container.
    declared_in: FxHashMap<Node, Node>,
    declared_functions: Vec<Node>,
    /// The library's values the program writes or lets out.
    exposed: FxHashSet<SymbolId>,
    library: Library<'a>,
    members: Members,
    writes: Vec<(SymbolId, Node)>,
}

impl Walked<'_> {
    /// The node of the call graph a call of `target` goes to (`None`: no
    /// function of the program).
    fn graph_node(&self, target: Target) -> Option<usize> {
        match target {
            Target::Direct(target) => Some(
                self.containers
                    .index
                    .get(&target)
                    .copied()
                    .unwrap_or(VALUE_NODE),
            ),
            Target::Any => Some(VALUE_NODE),
            Target::Library(reads) => self
                .library
                .runs_any(reads, &self.exposed)
                .then_some(VALUE_NODE),
        }
    }
}

/// Whether `node` is a container of this analysis (the module
/// documentation).
fn is_container(ast: &Ast, node: Node) -> bool {
    let kind = node.kind(ast);
    is_function_like_kind(kind) && get_immediately_invoked_function_expression(ast, node).is_nil()
        || matches!(
            kind,
            SyntaxKind::ModuleBlock | SyntaxKind::SourceFile | SyntaxKind::PropertyDeclaration
        )
}

/// Whether a call of `container` may run it again: no source file or
/// module block is called.
fn is_callable(ast: &Ast, container: Node) -> bool {
    !matches!(
        container.kind(ast),
        SyntaxKind::ModuleBlock | SyntaxKind::SourceFile
    )
}

/// The callee of the call-like `node` (through parentheses): a call's
/// expression, a `new`'s, a tagged template's tag; `None` for any other
/// node.
fn callee(ast: &Ast, node: Node) -> Option<Node> {
    let called = match node.kind(ast) {
        SyntaxKind::CallExpression | SyntaxKind::NewExpression => node.expression(ast),
        SyntaxKind::TaggedTemplateExpression => node.tag(ast),
        _ => return None,
    };
    let called = skip_parentheses(ast, called);
    called.is_some().then_some(called)
}

/// Whether the identifier `node` is a name of an export specifier whose
/// declaration is not of a module's top level (a grammar error, which the
/// pin's `checkExportDeclaration` checks no further).
fn is_unchecked_export_name(ast: &Ast, node: Node) -> bool {
    let parent = node.parent(ast);
    parent.kind(ast) == SyntaxKind::ExportSpecifier
        && !matches!(
            parent.parent(ast).parent(ast).parent(ast).kind(ast),
            SyntaxKind::SourceFile | SyntaxKind::ModuleBlock
        )
}

/// Whether `node` is the target of an assignment, through the type
/// assertions, `satisfies` and parentheses TypeScript's assignment takes
/// as its reference (`(g as T) = 5`, `checkReferenceExpression`), which
/// the pin's `getAssignmentTargetKind` does not walk.
pub(super) fn is_written(ast: &Ast, node: Node) -> bool {
    let (top, _) = past_assertions(ast, node);
    get_assignment_target_kind(ast, top) != AssignmentKind::NONE
}

/// Whether `node` is a container (a method or an accessor) whose name is
/// computed: the name runs where the class or the object literal is
/// evaluated, not in the container's own run. (A property declaration's
/// computed name that holds a call is TS1166.)
fn is_computed_member_name_container(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::MethodDeclaration | SyntaxKind::GetAccessor | SyntaxKind::SetAccessor
    ) && is_container(ast, node)
        && node.name(ast).kind(ast) == SyntaxKind::ComputedPropertyName
}

/// Whether the identifier `node` is the callee of a call-like node, through
/// parentheses.
fn is_callee(ast: &Ast, node: Node) -> bool {
    let mut child = node;
    let mut parent = node.parent(ast);
    while parent.kind(ast) == SyntaxKind::ParenthesizedExpression {
        child = parent;
        parent = parent.parent(ast);
    }
    match parent.kind(ast) {
        SyntaxKind::CallExpression | SyntaxKind::NewExpression => parent.expression(ast) == child,
        SyntaxKind::TaggedTemplateExpression => parent.tag(ast) == child,
        _ => false,
    }
}

/// The root of the chain of property reads `node` is (through
/// parentheses and `!`): `console` of `console.log`; `None` where a link
/// has no expression.
fn chain_root(ast: &Ast, node: Node) -> Option<Node> {
    let mut at = node;
    while matches!(
        at.kind(ast),
        SyntaxKind::PropertyAccessExpression
            | SyntaxKind::ParenthesizedExpression
            | SyntaxKind::NonNullExpression
    ) {
        at = at.expression(ast);
    }
    at.is_some().then_some(at)
}

/// Whether the identifier `node`, a name a call's callee may read the
/// default library by, lets out the value it names, or a member of it,
/// where the program may write it: anywhere but as the root of a chain of
/// property reads (or the name itself) that is a callee, or whose value
/// an operator takes as a primitive (an arithmetic or comparing operand,
/// a unary operand, a template's substitution).
fn exposes(ast: &Ast, node: Node) -> bool {
    let mut top = node;
    let mut parent = node.parent(ast);
    while matches!(
        parent.kind(ast),
        SyntaxKind::PropertyAccessExpression
            | SyntaxKind::ParenthesizedExpression
            | SyntaxKind::NonNullExpression
    ) && parent.expression(ast) == top
    {
        top = parent;
        parent = parent.parent(ast);
    }
    if is_written(ast, top) {
        return true;
    }
    match parent.kind(ast) {
        SyntaxKind::CallExpression | SyntaxKind::NewExpression => parent.expression(ast) != top,
        SyntaxKind::TypeOfExpression
        | SyntaxKind::PrefixUnaryExpression
        | SyntaxKind::VoidExpression
        | SyntaxKind::TemplateSpan => false,
        SyntaxKind::BinaryExpression => matches!(
            parent.operator_token(ast).kind(ast),
            SyntaxKind::AmpersandAmpersandToken
                | SyntaxKind::BarBarToken
                | SyntaxKind::QuestionQuestionToken
                | SyntaxKind::CommaToken
                | SyntaxKind::EqualsToken
                | SyntaxKind::AmpersandAmpersandEqualsToken
                | SyntaxKind::BarBarEqualsToken
                | SyntaxKind::QuestionQuestionEqualsToken
        ),
        _ => true,
    }
}

/// The names the value of the argument `expression` may be, through the
/// forms `Checker::inert` looks through (parentheses, assertions, `!`, a
/// conditional's branches, the operands `&&`, `||`, `??` give back, the
/// right operand of `=` and `,`, the parts of an array or object literal),
/// at most [`ARGUMENT_BUDGET`] nodes, as
/// `inert` reads no more: added to `names`.
fn argument_names(ast: &Ast, expression: Node, names: &mut FxHashSet<Name>) {
    let mut stack = vec![expression];
    let mut budget = ARGUMENT_BUDGET;
    while let Some(node) = stack.pop() {
        let Some(left) = budget.checked_sub(1) else {
            return;
        };
        budget = left;
        match node.kind(ast) {
            SyntaxKind::Identifier => {
                names.insert(node.text_name(ast));
            }
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::AsExpression
            | SyntaxKind::SatisfiesExpression
            | SyntaxKind::TypeAssertionExpression
            | SyntaxKind::SpreadElement
            | SyntaxKind::SpreadAssignment => stack.push(node.expression(ast)),
            SyntaxKind::ArrayLiteralExpression => {
                stack.extend(node.elements(ast).iter().take(PARTS))
            }
            SyntaxKind::ObjectLiteralExpression => {
                stack.extend(node.properties(ast).iter().take(PARTS))
            }
            SyntaxKind::PropertyAssignment => stack.push(node.initializer(ast)),
            SyntaxKind::ShorthandPropertyAssignment => stack.push(node.name(ast)),
            SyntaxKind::ConditionalExpression => {
                stack.push(node.when_true(ast));
                stack.push(node.when_false(ast));
            }
            SyntaxKind::BinaryExpression => match node.operator_token(ast).kind(ast) {
                SyntaxKind::AmpersandAmpersandToken
                | SyntaxKind::BarBarToken
                | SyntaxKind::QuestionQuestionToken
                | SyntaxKind::AmpersandAmpersandEqualsToken
                | SyntaxKind::BarBarEqualsToken
                | SyntaxKind::QuestionQuestionEqualsToken => {
                    stack.push(node.left(ast));
                    stack.push(node.right(ast));
                }
                SyntaxKind::EqualsToken | SyntaxKind::CommaToken => stack.push(node.right(ast)),
                _ => {}
            },
            _ => {}
        }
    }
}

/// What the first walk of the analysis finds.
struct CallNames {
    /// The names a direct call may name: of functions and of `const`s a
    /// function initializes.
    names: FxHashSet<Name>,
    /// The names a call's callee (its chain's root) or arguments may read
    /// the default library by.
    roots: FxHashSet<Name>,
    members: Members,
}

/// The members the program writes: a call of one of the default library's
/// methods may run the program's member of its name (a class that extends
/// the library's or has its shape, an own property of a value of it).
#[derive(Default)]
struct Members {
    named: FxHashSet<Name>,
    /// The element accesses written by a key that is no literal.
    keyed: Vec<Node>,
    /// The members declared by a computed name that is no literal, which
    /// may be a constant's (`[K]` with `const K = "get"`).
    computed: Vec<Node>,
    /// Whether a function that writes members by a value's names, or a
    /// proxy, is named.
    any: bool,
    /// Whether the default library's own code may run a function of the
    /// program at an object it is given: a member by a name of
    /// `LIBRARY_CALLS`, a class's, an object literal's, or what a namespace
    /// or a module exports, one by a symbol of the library's
    /// (`Symbol.iterator`), a getter, which it reads (`Array.from` the
    /// `length`), or one of a name no syntax gives (`Object.fromEntries`).
    converts: bool,
    /// What each class extends (`Checker::extends_a_species`).
    extended: Vec<Node>,
}

/// The methods that the default library's functions call on an argument, a
/// receiver or an element (`JSON.stringify`, `join`, `replace` of a
/// `RegExp` of the program's class).
const LIBRARY_CALLS: [&str; 4] = ["toJSON", "toString", "valueOf", "exec"];

/// The methods of the library's containers that keep, find or give back the
/// values they are given and hold, and read no member of one: they run no
/// function of the program at an object, whatever its members
/// (`Members::converts`).
const STORES: [&str; 21] = [
    "add",
    "at",
    "clear",
    "delete",
    "entries",
    "fill",
    "get",
    "has",
    "includes",
    "indexOf",
    "keys",
    "lastIndexOf",
    "pop",
    "push",
    "reverse",
    "set",
    "shift",
    "slice",
    "splice",
    "unshift",
    "values",
];

/// Of `STORES`, those that make their result by the constructor of their
/// receiver (`Symbol.species`): the program's where a class of it extends
/// the receiver's (`Library::species`).
const MAKES_BY_SPECIES: [&str; 2] = ["slice", "splice"];

/// The default library's classes whose values no method makes another of by
/// their constructor.
const NO_SPECIES: [&str; 8] = [
    "Error",
    "EvalError",
    "RangeError",
    "ReferenceError",
    "SyntaxError",
    "TypeError",
    "URIError",
    "AggregateError",
];

/// The names of the library's functions that write members no syntax of
/// the program names, and of a value's prototype.
const MEMBER_WRITERS: [&str; 7] = [
    "assign",
    "defineProperty",
    "defineProperties",
    "setPrototypeOf",
    "Reflect",
    "Proxy",
    "__proto__",
];

impl Members {
    /// Adds the member that `node` declares or writes, if any.
    fn add(&mut self, ast: &Ast, node: Node) {
        self.converts |= node.kind(ast) == SyntaxKind::GetAccessor;
        match node.kind(ast) {
            SyntaxKind::MethodDeclaration
            | SyntaxKind::GetAccessor
            | SyntaxKind::SetAccessor
            | SyntaxKind::PropertyDeclaration
            | SyntaxKind::PropertyAssignment
            | SyntaxKind::ShorthandPropertyAssignment => {
                let name = node.name(ast);
                if name.kind(ast) == SyntaxKind::ComputedPropertyName {
                    let key = name.expression(ast);
                    self.converts |= is_well_known_symbol(ast, key);
                    if !self.key(ast, key) {
                        self.computed.push(node);
                    }
                } else {
                    self.name(ast, name);
                }
            }
            SyntaxKind::Parameter
                if is_parameter_property_declaration(ast, node, node.parent(ast)) =>
            {
                self.name(ast, node.name(ast));
            }
            SyntaxKind::HeritageClause
                if node.token(ast) == SyntaxKind::ExtendsKeyword
                    && is_class_like(ast, node.parent(ast)) =>
            {
                self.extended.extend(node.types(ast).nodes(ast));
            }
            SyntaxKind::Identifier | SyntaxKind::StringLiteral => {
                let text = node.text(ast);
                self.any |= MEMBER_WRITERS.contains(&text);
                self.converts |= text == "fromEntries"
                    || LIBRARY_CALLS.contains(&text) && is_declared_name(ast, node);
            }
            SyntaxKind::PropertyAccessExpression
                if is_written(ast, node) || is_deleted(ast, node) =>
            {
                self.name(ast, node.name(ast));
            }
            SyntaxKind::ElementAccessExpression
                if is_written(ast, node) || is_deleted(ast, node) =>
            {
                let key = node.argument_expression(ast);
                if !self.key(ast, key) {
                    self.keyed.push(node);
                }
            }
            _ => {}
        }
    }

    /// Adds the name `node` (an identifier or a literal) of a member.
    fn name(&mut self, ast: &Ast, node: Node) {
        self.any |= MEMBER_WRITERS.contains(&node.text(ast));
        self.converts |= LIBRARY_CALLS.contains(&node.text(ast));
        self.named.insert(node.text_name(ast));
    }

    /// Adds the name the key `node` is a literal of; whether it is one.
    fn key(&mut self, ast: &Ast, node: Node) -> bool {
        let literal = is_string_or_numeric_literal_like(ast, node);
        if literal {
            self.name(ast, node);
        }
        literal
    }
}

/// Whether `name` is the name of a function, a variable, a class or an
/// export (`export { f as toJSON }`), which an object of the namespace or
/// the module that exports it has as a member.
fn is_declared_name(ast: &Ast, name: Node) -> bool {
    let parent = name.parent(ast);
    matches!(
        parent.kind(ast),
        SyntaxKind::FunctionDeclaration
            | SyntaxKind::VariableDeclaration
            | SyntaxKind::BindingElement
            | SyntaxKind::ClassDeclaration
            | SyntaxKind::ExportSpecifier
    ) && parent.name(ast) == name
}

/// The outermost expression of the value of `node` through parentheses,
/// `!` and assertions, and its parent.
fn past_assertions(ast: &Ast, node: Node) -> (Node, Node) {
    let mut top = node;
    let mut parent = node.parent(ast);
    while matches!(
        parent.kind(ast),
        SyntaxKind::AsExpression
            | SyntaxKind::TypeAssertionExpression
            | SyntaxKind::SatisfiesExpression
            | SyntaxKind::ParenthesizedExpression
            | SyntaxKind::NonNullExpression
    ) && parent.expression(ast) == top
    {
        top = parent;
        parent = parent.parent(ast);
    }
    (top, parent)
}

/// SUBMILLI INTERVENTION (O-203): the target of the write that the
/// assignment's flow node of `node` stands for: `node`, or what the
/// assertions around it make of a name written through them, whose node is
/// the name (`Binder::asserted_name`, row `asserted-write-narrowing`); Go:
/// checker/flow.go:getTypeAtFlowAssignment
pub(crate) fn written_target(ast: &Ast, node: Node) -> Node {
    past_assertions(ast, node).0
}

/// Whether the key `node` reads as one of the default library's symbols
/// (`Symbol.iterator`), which is the name of no method called by a name.
fn is_well_known_symbol(ast: &Ast, node: Node) -> bool {
    node.kind(ast) == SyntaxKind::PropertyAccessExpression
        && node.expression(ast).kind(ast) == SyntaxKind::Identifier
        && node.expression(ast).text(ast) == "Symbol"
}

/// Whether the access `node` is what a `delete` deletes, through
/// parentheses and assertions.
fn is_deleted(ast: &Ast, node: Node) -> bool {
    past_assertions(ast, node).1.kind(ast) == SyntaxKind::DeleteExpression
}

/// The value the write of `access`, an access or a name, may leave there:
/// that of an assignment's right side, none (a primitive) for an
/// arithmetic one and an update; `None` for a write by a pattern or a loop.
fn written_value(ast: &Ast, access: Node) -> Option<Option<Node>> {
    let (top, parent) = past_assertions(ast, access);
    match parent.kind(ast) {
        SyntaxKind::BinaryExpression if parent.left(ast) == top => {
            Some(match parent.operator_token(ast).kind(ast) {
                SyntaxKind::EqualsToken
                | SyntaxKind::AmpersandAmpersandEqualsToken
                | SyntaxKind::BarBarEqualsToken
                | SyntaxKind::QuestionQuestionEqualsToken => Some(parent.right(ast)),
                _ => None,
            })
        }
        SyntaxKind::PrefixUnaryExpression
        | SyntaxKind::PostfixUnaryExpression
        | SyntaxKind::DeleteExpression => Some(None),
        _ => None,
    }
}

/// The walk's record of the calls of the default library.
struct Library<'a> {
    /// The lookup of the names the walk meets.
    names: WrittenNames<'a>,
    /// By `Target::Library` index: the library's values the call reads.
    reads: Vec<Vec<SymbolId>>,
    /// The members the program writes, or `None` where it may write any.
    members: Option<FxHashSet<Name>>,
    /// Whether the library's own code may run a function of the program at
    /// an object of its declared type (`Members::converts`): only a
    /// primitive runs none, but where the call only stores or finds the
    /// object (`STORES`).
    converts: bool,
    /// Whether the library may make a value by a constructor of the
    /// program (`Checker::extends_a_species`).
    species: bool,
}

/// What `Checker::inert` asks of an expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Asked {
    /// Whether its value holds no function of the program.
    Value,
    /// Whether no value of the type it gives a variable or a container
    /// does.
    Type,
}

impl Library<'_> {
    /// Whether the call of `Target::Library(index)` may run any function
    /// let out as a value: one of the values it reads is one the program
    /// lets out (`exposes`).
    fn runs_any(&self, index: usize, exposed: &FxHashSet<SymbolId>) -> bool {
        match self.reads.get(index) {
            Some(reads) => reads.iter().any(|symbol| exposed.contains(symbol)),
            None => true,
        }
    }
}

/// The function a `const` declaration `node` is initialized by (through
/// parentheses), if it is a function expression or an arrow function.
fn const_function(ast: &Ast, node: Node) -> Option<Node> {
    if node.is_nil()
        || node.kind(ast) != SyntaxKind::VariableDeclaration
        || node.name(ast).kind(ast) != SyntaxKind::Identifier
        || !get_combined_node_flags(ast, node).intersects(NodeFlags::CONST)
    {
        return None;
    }
    let initializer = node.initializer(ast);
    if initializer.is_nil() {
        return None;
    }
    let function = skip_parentheses(ast, initializer);
    is_function_expression_or_arrow_function(ast, function).then_some(function)
}

/// The strongly connected component of each node of the graph `edges`
/// (Tarjan's algorithm, with an explicit stack of the nodes entered and
/// the next edge of each).
fn components(edges: &[Vec<usize>]) -> Vec<usize> {
    let mut tarjan = Tarjan {
        order: vec![None; edges.len()],
        low: vec![0; edges.len()],
        on_stack: vec![false; edges.len()],
        component: vec![0; edges.len()],
        stack: Vec::new(),
        work: Vec::new(),
        next: 0,
        components: 0,
    };
    for root in 0..edges.len() {
        if tarjan.order.get(root).is_some_and(Option::is_none) {
            tarjan.enter(root);
            tarjan.run(edges);
        }
    }
    tarjan.component
}

/// The state of [`components`].
struct Tarjan {
    /// By node: the order it was entered in, once entered.
    order: Vec<Option<usize>>,
    low: Vec<usize>,
    on_stack: Vec<bool>,
    component: Vec<usize>,
    stack: Vec<usize>,
    /// The nodes being walked, with the index of each one's next edge.
    work: Vec<(usize, usize)>,
    next: usize,
    components: usize,
}

impl Tarjan {
    fn enter(&mut self, node: usize) {
        if let (Some(order), Some(low), Some(on)) = (
            self.order.get_mut(node),
            self.low.get_mut(node),
            self.on_stack.get_mut(node),
        ) {
            *order = Some(self.next);
            *low = self.next;
            *on = true;
        }
        self.next = self.next.saturating_add(1);
        self.stack.push(node);
        self.work.push((node, 0));
    }

    fn run(&mut self, edges: &[Vec<usize>]) {
        while let Some(&(node, edge)) = self.work.last() {
            if let Some(last) = self.work.last_mut() {
                last.1 = edge.saturating_add(1);
            }
            match edges.get(node).and_then(|out| out.get(edge)).copied() {
                Some(successor) => match self.order.get(successor).copied().flatten() {
                    None => self.enter(successor),
                    Some(order) => {
                        if self.on_stack.get(successor) == Some(&true)
                            && let Some(low) = self.low.get_mut(node)
                        {
                            *low = (*low).min(order);
                        }
                    }
                },
                None => self.leave(node),
            }
        }
    }

    /// `node`'s edges are walked: its low link goes to its parent's, and a
    /// root takes its component off the stack.
    fn leave(&mut self, node: usize) {
        self.work.pop();
        let low = self.low.get(node).copied().unwrap_or(0);
        if let Some(&(parent, _)) = self.work.last()
            && let Some(parent_low) = self.low.get_mut(parent)
        {
            *parent_low = (*parent_low).min(low);
        }
        if self.order.get(node).copied().flatten() != Some(low) {
            return;
        }
        while let Some(member) = self.stack.pop() {
            if let Some(on) = self.on_stack.get_mut(member) {
                *on = false;
            }
            if let Some(component) = self.component.get_mut(member) {
                *component = self.components;
            }
            if member == node {
                break;
            }
        }
        self.components = self.components.saturating_add(1);
    }
}

impl<'a> Checker<'a> {
    /// The function a direct call of `symbol` runs (the module
    /// documentation): its one declaration with a body, of a function
    /// declaration or expression, or the function a `const` is
    /// initialized by.
    fn direct_target(&self, symbol: SymbolId) -> Option<Node> {
        let ast = self.ast;
        let data = self.sym(symbol);
        if data.flags.intersects(SymbolFlags::FUNCTION) {
            let mut bodies = data.declarations.iter().filter(|&&declaration| {
                matches!(
                    declaration.kind(ast),
                    SyntaxKind::FunctionDeclaration | SyntaxKind::FunctionExpression
                ) && declaration.body(ast).is_some()
            });
            return match (bodies.next(), bodies.next()) {
                (Some(&body), None) => Some(body),
                _ => None,
            };
        }
        if data.flags.intersects(SymbolFlags::BLOCK_SCOPED_VARIABLE) {
            return const_function(ast, data.value_declaration);
        }
        None
    }

    /// What the call-like `call` runs, of one whose callee is no direct
    /// call's: no function of the program (`Target::Library`) where it is
    /// a call or a `new` of a value of the default library (a name of the
    /// library's, a chain of property reads from one) or a call of a
    /// method of a primitive or of one of the library's containers, by its
    /// receiver's written type (`Checker::is_containers_method`), whose
    /// name the program gives no member of its own; and its arguments hold
    /// no function of the program (`Self::inert`); else any function let
    /// out as a value.
    fn library_call(&mut self, call: Node, library: &mut Library<'_>) -> Target {
        let ast = self.ast;
        let mut reads = Vec::new();
        if !matches!(
            call.kind(ast),
            SyntaxKind::CallExpression | SyntaxKind::NewExpression
        ) {
            return Target::Any;
        }
        let Some(called) = callee(ast, call) else {
            return Target::Any;
        };
        let read = chain_root(ast, called)
            .filter(|root| root.kind(ast) == SyntaxKind::Identifier)
            .and_then(|root| self.library_value(root, library));
        // (Whether only a primitive runs no function of the program.)
        let mut primitives = library.converts;
        match read {
            Some(symbol) => reads.push(symbol),
            None => {
                if called.kind(ast) == SyntaxKind::PropertyAccessExpression {
                    let method = called.name(ast).text(ast);
                    primitives &= !STORES.contains(&method)
                        || library.species && MAKES_BY_SPECIES.contains(&method);
                }
                let mut types = TYPE_BUDGET;
                if call.kind(ast) == SyntaxKind::NewExpression
                    || !self.is_containers_method(called, &mut library.names, &mut types)
                    || primitives
                        && !self.is_written_primitive(
                            called.expression(ast),
                            &mut library.names,
                            &mut types,
                        )
                    || library
                        .members
                        .as_ref()
                        .is_none_or(|members| members.contains(&called.name(ast).text_name(ast)))
                {
                    return Target::Any;
                }
            }
        }
        if !self.inert(
            call.arguments(ast).iter().take(PARTS).collect(),
            library,
            &mut reads,
            primitives,
        ) {
            return Target::Any;
        }
        let index = library.reads.len();
        library.reads.push(reads);
        Target::Library(index)
    }

    /// Whether the values of `expressions` hold no function of the
    /// program, as far as [`ARGUMENT_BUDGET`] nodes of them and
    /// [`TYPE_BUDGET`] of the types they name tell: a primitive (a
    /// literal, a template, the value of an operator that gives one), an
    /// array or an object literal of such, a value of the default library,
    /// a call of the library's with such arguments, the operands an
    /// operator gives back (`&&`, `? :`, `=`), and a name, an access or a
    /// call whose written type holds none (`Checker::is_written_data`). Of
    /// an expression that types a variable (its initializer) or a method's
    /// receiver, whose values the program may put there later, it is the
    /// type that holds none (`Asked::Type`): no empty array or object, no
    /// value of the library's (`let p = parseInt`), and a call or a `new`
    /// of it only as its type arguments, its result's type or its argument
    /// tell (`Checker::makes_typed_data`).
    /// The library's values they read are added to `reads`. Where
    /// `primitives` (`Library::converts`) the names' values are asked to be
    /// primitives, as the library may run a function of the program at an
    /// object whose written type tells none.
    fn inert(
        &mut self,
        expressions: Vec<Node>,
        library: &mut Library<'_>,
        reads: &mut Vec<SymbolId>,
        primitives: bool,
    ) -> bool {
        let ast = self.ast;
        let mut stack: Vec<(Node, Asked)> = expressions
            .into_iter()
            .map(|expression| (expression, Asked::Value))
            .collect();
        let mut budget = ARGUMENT_BUDGET;
        let mut types = TYPE_BUDGET;
        while let Some((node, asked)) = stack.pop() {
            let Some(left) = budget.checked_sub(1) else {
                return false;
            };
            budget = left;
            if node.is_nil() {
                return false;
            }
            match node.kind(ast) {
                SyntaxKind::CallExpression | SyntaxKind::NewExpression => {
                    let stated = self.type_arguments_state(node, &mut library.names, &mut types);
                    if stated == Some(false) {
                        return false;
                    }
                    let arguments = node.arguments(ast).iter().take(PARTS);
                    // (The call itself is one of its container's; here its
                    // value is asked about.)
                    let root = callee(ast, node)
                        .and_then(|called| chain_root(ast, called))
                        .filter(|root| root.kind(ast) == SyntaxKind::Identifier);
                    if let Some(symbol) = root.and_then(|root| self.library_value(root, library)) {
                        if asked == Asked::Type
                            && stated.is_none()
                            && !self.makes_typed_data(node, &mut library.names, &mut types)
                        {
                            return false;
                        }
                        reads.push(symbol);
                        stack.extend(arguments.map(|argument| (argument, asked)));
                    } else if node.kind(ast) == SyntaxKind::NewExpression {
                        return false;
                    } else if !primitives
                        && let Some(called) = callee(ast, node)
                        && self.is_containers_method(called, &mut library.names, &mut types)
                    {
                        // (A method of a container that holds none gives
                        // none, given none: `m.get(k)`, `s.trim()`.)
                        stack.push((called.expression(ast), Asked::Type));
                        stack.extend(arguments.map(|argument| (argument, asked)));
                    } else if !self.is_inert_name(node, &mut stack, library, &mut types, primitives)
                    {
                        return false;
                    }
                }
                SyntaxKind::StringLiteral
                | SyntaxKind::NumericLiteral
                | SyntaxKind::BigIntLiteral
                | SyntaxKind::NoSubstitutionTemplateLiteral
                | SyntaxKind::TemplateExpression
                | SyntaxKind::RegularExpressionLiteral
                | SyntaxKind::TrueKeyword
                | SyntaxKind::FalseKeyword
                | SyntaxKind::NullKeyword
                | SyntaxKind::PrefixUnaryExpression
                | SyntaxKind::PostfixUnaryExpression
                | SyntaxKind::TypeOfExpression
                | SyntaxKind::VoidExpression
                | SyntaxKind::DeleteExpression
                | SyntaxKind::OmittedExpression => {}
                // (What an assertion states may be more than its operand is:
                // `null as F | null`.)
                SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression
                    if !is_const_assertion(ast, node) =>
                {
                    if !self.states_data(node.type_(ast), &mut library.names, &mut types) {
                        return false;
                    }
                    if asked == Asked::Value {
                        stack.push((node.expression(ast), asked));
                    }
                }
                SyntaxKind::ParenthesizedExpression
                | SyntaxKind::NonNullExpression
                | SyntaxKind::AsExpression
                | SyntaxKind::SatisfiesExpression
                | SyntaxKind::TypeAssertionExpression
                | SyntaxKind::SpreadElement
                | SyntaxKind::SpreadAssignment => stack.push((node.expression(ast), asked)),
                SyntaxKind::ArrayLiteralExpression => {
                    if asked == Asked::Type && node.elements(ast).len() == 0 {
                        return false;
                    }
                    let elements = node.elements(ast).iter().take(PARTS);
                    stack.extend(elements.map(|element| (element, asked)));
                }
                SyntaxKind::ObjectLiteralExpression => {
                    if asked == Asked::Type && node.properties(ast).len() == 0 {
                        return false;
                    }
                    let properties = node.properties(ast).iter().take(PARTS);
                    stack.extend(properties.map(|property| (property, asked)));
                }
                SyntaxKind::PropertyAssignment => stack.push((node.initializer(ast), asked)),
                SyntaxKind::ShorthandPropertyAssignment => stack.push((node.name(ast), asked)),
                SyntaxKind::ConditionalExpression => {
                    stack.push((node.when_true(ast), asked));
                    stack.push((node.when_false(ast), asked));
                }
                SyntaxKind::BinaryExpression => match node.operator_token(ast).kind(ast) {
                    SyntaxKind::AmpersandAmpersandToken
                    | SyntaxKind::BarBarToken
                    | SyntaxKind::QuestionQuestionToken
                    | SyntaxKind::AmpersandAmpersandEqualsToken
                    | SyntaxKind::BarBarEqualsToken
                    | SyntaxKind::QuestionQuestionEqualsToken => {
                        stack.push((node.left(ast), asked));
                        stack.push((node.right(ast), asked));
                    }
                    SyntaxKind::EqualsToken | SyntaxKind::CommaToken => {
                        stack.push((node.right(ast), asked));
                    }
                    // (An arithmetic, comparing or bitwise operator's
                    // value is a primitive.)
                    _ => {}
                },
                SyntaxKind::Identifier => {
                    if asked == Asked::Value
                        && let Some(symbol) = self.library_value(node, library)
                    {
                        reads.push(symbol);
                    } else if !self.is_inert_name(node, &mut stack, library, &mut types, primitives)
                    {
                        return false;
                    }
                }
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                    if !self.is_inert_name(node, &mut stack, library, &mut types, primitives) {
                        return false;
                    }
                }
                _ => return false,
            }
        }
        true
    }

    /// Whether the value of `node`, a name, an access or a call, holds no
    /// function of the program by its written type
    /// (`Checker::is_written_data`), which pushes the value it is read from
    /// on `stack`; a primitive alone where `primitives`.
    fn is_inert_name(
        &mut self,
        node: Node,
        stack: &mut Vec<(Node, Asked)>,
        library: &mut Library<'_>,
        types: &mut usize,
        primitives: bool,
    ) -> bool {
        if primitives {
            self.is_written_primitive(node, &mut library.names, types)
        } else {
            self.is_written_data(node, stack, &mut library.names, types)
        }
    }

    /// Whether the class that extends `extended` (an `extends` clause's
    /// type) may have its constructor run by a method of the default
    /// library's at a value of it (`Symbol.species`: `split` at a `RegExp`,
    /// `slice` at a `Uint8Array`): any but one that extends a class of the
    /// program, whose own clause is asked, or one of `NO_SPECIES`.
    fn extends_a_species(&mut self, extended: Node, library: &mut Library<'_>) -> bool {
        let ast = self.ast;
        let base = skip_parentheses(ast, extended.expression(ast));
        if base.kind(ast) != SyntaxKind::Identifier {
            return true;
        }
        let Some(symbol) = self.sure_value(base, &mut library.names) else {
            return true;
        };
        if self.is_librarys(symbol, &mut library.names) {
            return !NO_SPECIES.contains(&ast.names.text(&self.sym(symbol).name));
        }
        !self.sym(symbol).flags.intersects(SymbolFlags::CLASS)
    }

    /// The value of the default library the name `node` names (each of
    /// its declarations is in one of the library's files), if it does.
    fn library_value(&mut self, node: Node, library: &mut Library<'_>) -> Option<SymbolId> {
        let symbol = self.sure_value(node, &mut library.names)?;
        self.is_librarys(symbol, &mut library.names)
            .then_some(symbol)
    }

    /// The analysis of the program (the module documentation), made on
    /// first use.
    pub(super) fn stability(&mut self) -> &mut Stability {
        let stability = match self.stability.take() {
            Some(made) => made,
            None => Box::new(self.analyze_stability()),
        };
        self.stability.insert(stability)
    }

    fn analyze_stability(&mut self) -> Stability {
        let ast = self.ast;
        let files: Vec<Node> = self
            .files
            .iter()
            .copied()
            .filter(|&file| !with_source_file_info(ast, file, |info| info.is_declaration_file))
            .collect();
        let found = Self::call_names(ast, &files);
        let mut walked = self.walk_containers(&files, found);
        let mut stability = self.record_writers(&walked);
        let sole_writers = Self::sole_writers(ast, &stability);
        if sole_writers.is_empty() {
            return stability;
        }
        self.find_library_calls(&mut walked);
        let edges = self.call_graph(&mut walked);
        Self::record_own_calls(ast, &walked, &edges, sole_writers, &mut stability);
        stability
    }

    /// The first walk (`CallNames`).
    fn call_names(ast: &Ast, files: &[Node]) -> CallNames {
        let mut names: FxHashSet<Name> = FxHashSet::default();
        let mut roots: FxHashSet<Name> = FxHashSet::default();
        let mut members = Members::default();
        for &file in files {
            let mut stack = vec![file];
            while let Some(node) = stack.pop() {
                node.for_each_child(ast, |child| {
                    if !is_type_node(ast, child)
                        || child.kind(ast) == SyntaxKind::ExpressionWithTypeArguments
                    {
                        stack.push(child);
                    }
                    false
                });
                members.add(ast, node);
                let named = match node.kind(ast) {
                    SyntaxKind::FunctionDeclaration | SyntaxKind::FunctionExpression => {
                        Some(node.name(ast))
                    }
                    SyntaxKind::VariableDeclaration if const_function(ast, node).is_some() => {
                        Some(node.name(ast))
                    }
                    _ => None,
                };
                // (An anonymous function expression has no name.)
                if let Some(named) = named.filter(|named| named.is_some())
                    && named.kind(ast) == SyntaxKind::Identifier
                {
                    names.insert(named.text_name(ast));
                }
                // (The names a call's callee or arguments may read the
                // default library by: a callee's root, and a name an
                // argument's value may be, as `Checker::inert` reads them.)
                if matches!(
                    node.kind(ast),
                    SyntaxKind::CallExpression | SyntaxKind::NewExpression
                ) {
                    if let Some(root) = callee(ast, node).and_then(|called| chain_root(ast, called))
                        && root.kind(ast) == SyntaxKind::Identifier
                    {
                        roots.insert(root.text_name(ast));
                    }
                    for argument in node.arguments(ast).iter() {
                        argument_names(ast, argument, &mut roots);
                    }
                }
            }
        }
        CallNames {
            names,
            roots,
            members,
        }
    }

    /// The names of the members the program writes (`Members`), or `None`
    /// where it may write one of any name: by a function that makes one
    /// (`Object.assign`), or by a key or a computed name that names no one
    /// property and is no number and no symbol of the library's, of a value
    /// that may hold a function of the program.
    fn program_members(
        &mut self,
        members: Members,
        library: &mut Library<'_>,
    ) -> Option<FxHashSet<Name>> {
        let ast = self.ast;
        if members.any {
            return None;
        }
        for access in members.keyed {
            let mut types = TYPE_BUDGET;
            if self.is_written_number(
                access.argument_expression(ast),
                &mut library.names,
                &mut types,
            ) {
                continue;
            }
            // (The library's own functions run none of the program's.)
            let written = written_value(ast, access)?;
            if let Some(value) = written
                && !self.inert(vec![value], library, &mut Vec::new(), false)
            {
                return None;
            }
        }
        for member in members.computed {
            let key = member.name(ast).expression(ast);
            let mut types = TYPE_BUDGET;
            if is_well_known_symbol(ast, key)
                || self.is_written_number(key, &mut library.names, &mut types)
            {
                continue;
            }
            if member.kind(ast) != SyntaxKind::PropertyAssignment
                || !self.inert(
                    vec![member.initializer(ast)],
                    library,
                    &mut Vec::new(),
                    false,
                )
            {
                return None;
            }
        }
        Some(members.named)
    }

    /// The second walk: each container with its calls and their targets,
    /// the functions let out as values or only ever called directly, the
    /// library's values the program lets out, and the writes of each
    /// variable with their containers.
    fn walk_containers(
        &mut self,
        files: &[Node],
        CallNames {
            names,
            roots,
            members,
        }: CallNames,
    ) -> Walked<'a> {
        let ast = self.ast;
        let mut containers = Containers {
            index: FxHashMap::default(),
            nodes: Vec::new(),
            calls: Vec::new(),
        };
        // Index 0: any function let out as a value.
        containers.calls.push(Vec::new());
        containers.nodes.push(None);
        let mut targets: FxHashMap<SymbolId, Option<Node>> = FxHashMap::default();
        let mut escaped: FxHashSet<Node> = FxHashSet::default();
        // (The functions a `const` is initialized by.)
        let mut bound: FxHashSet<Node> = FxHashSet::default();
        let mut declared_in: FxHashMap<Node, Node> = FxHashMap::default();
        let mut declared_functions: Vec<Node> = Vec::new();
        // (The library's values the program writes or lets out, the
        // values each `Target::Library` call reads, and whether each file
        // is the library's.)
        let mut exposed: FxHashSet<SymbolId> = FxHashSet::default();
        let mut library = Library {
            names: self.written_names(),
            reads: Vec::new(),
            members: None,
            converts: false,
            species: false,
        };
        let mut writes: Vec<(SymbolId, Node)> = Vec::new();
        // (The second walk: each node with its container, and the container
        // whose run evaluates it: a member's computed name runs where the
        // class or the object literal is evaluated, though its container
        // is the member's, as the pin's binder binds it.)
        for &file in files {
            let mut stack = vec![(file, file, file)];
            while let Some((node, outer, outer_runs)) = stack.pop() {
                let (container, runs) = if is_container(ast, node) {
                    containers.of(node);
                    (node, node)
                } else {
                    (outer, outer_runs)
                };
                let evaluated_outside = is_computed_member_name_container(ast, node);
                node.for_each_child(ast, |child| {
                    if !is_type_node(ast, child)
                        || child.kind(ast) == SyntaxKind::ExpressionWithTypeArguments
                    {
                        let child_runs = if evaluated_outside && child == node.name(ast) {
                            outer_runs
                        } else {
                            runs
                        };
                        stack.push((child, container, child_runs));
                    }
                    false
                });
                match node.kind(ast) {
                    SyntaxKind::VariableDeclaration
                    | SyntaxKind::Parameter
                    | SyntaxKind::BindingElement => {
                        declared_in.insert(node, outer);
                        if let Some(function) = const_function(ast, node) {
                            bound.insert(function);
                            if get_combined_modifier_flags(ast, node)
                                .intersects(ModifierFlags::EXPORT)
                            {
                                escaped.insert(function);
                            }
                        }
                    }
                    SyntaxKind::FunctionDeclaration => {
                        declared_functions.push(node);
                        if has_syntactic_modifier(
                            ast,
                            node,
                            ModifierFlags::EXPORT | ModifierFlags::DEFAULT,
                        ) {
                            escaped.insert(node);
                        }
                    }
                    SyntaxKind::CallExpression
                    | SyntaxKind::NewExpression
                    | SyntaxKind::TaggedTemplateExpression => {
                        let called = callee(ast, node);
                        // (An immediately invoked function's body is its
                        // container's own flow: a call's callee, as the
                        // pin's `getImmediatelyInvokedFunctionExpression`
                        // takes it; a `new` or a tag of a function
                        // expression calls a container of its own.)
                        if !called.is_some_and(|called| {
                            is_function_expression_or_arrow_function(ast, called)
                                && get_immediately_invoked_function_expression(ast, called) == node
                        }) {
                            let direct = called
                                .filter(|called| called.kind(ast) == SyntaxKind::Identifier)
                                .and_then(|called| self.sure_value(called, &mut library.names))
                                .and_then(|symbol| {
                                    *targets
                                        .entry(symbol)
                                        .or_insert_with(|| self.direct_target(symbol))
                                });
                            let target = direct.map_or(Target::Any, Target::Direct);
                            let from = containers.of(runs);
                            if let Some(calls) = containers.calls.get_mut(from) {
                                calls.push((node, target));
                            }
                        }
                    }
                    // (A name of an `export { … }` the pin does not check,
                    // one out of a module's top level, is not resolved: its
                    // alias may be its own, TS2303 where the pin has none.)
                    SyntaxKind::Identifier if is_unchecked_export_name(ast, node) => {}
                    // (A name the lookup met an alias for is taken as the
                    // outer scope's symbol it may be too: a write of it, a
                    // library value it lets out, a function it lets out; the
                    // alias's own target, an import's, is no variable the
                    // program may write, nor a value but an exported one.)
                    SyntaxKind::Identifier => {
                        let assigned = is_written(ast, node);
                        if assigned {
                            if let Some(symbol) = self.stability_name(node, &library.names).symbol
                                && self.sym(symbol).flags.intersects(SymbolFlags::VARIABLE)
                            {
                                writes.push((symbol, container));
                            }
                        }
                        if roots.contains(&node.text_name(ast))
                            && !is_name(ast, node.parent(ast), node)
                            && exposes(ast, node)
                        {
                            if let Some(symbol) = self.stability_name(node, &library.names).symbol {
                                exposed.insert(symbol);
                            }
                        }
                        if !assigned
                            && names.contains(&node.text_name(ast))
                            && !is_name(ast, node.parent(ast), node)
                            && !is_callee(ast, node)
                        {
                            if let Some(symbol) = self.stability_name(node, &library.names).symbol
                                && let Some(target) = *targets
                                    .entry(symbol)
                                    .or_insert_with(|| self.direct_target(symbol))
                            {
                                escaped.insert(target);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        Walked {
            containers,
            targets,
            escaped,
            bound,
            declared_in,
            declared_functions,
            exposed,
            library,
            members,
            writes,
        }
    }

    /// Of the calls that `walk_containers` found no direct target of, those
    /// that run no function of the program (`library_call`): asked only
    /// where a variable has a sole writer, whose own calls the call graph
    /// tells.
    fn find_library_calls(&mut self, walked: &mut Walked<'_>) {
        let members = std::mem::take(&mut walked.members);
        let converts = members.converts;
        walked.library.species = members
            .extended
            .iter()
            .any(|&extended| self.extends_a_species(extended, &mut walked.library));
        walked.library.members = self.program_members(members, &mut walked.library);
        walked.library.converts =
            converts || walked.library.species || walked.library.members.is_none();
        for calls in &mut walked.containers.calls {
            for (call, target) in calls {
                if matches!(target, Target::Any) {
                    *target = self.library_call(*call, &mut walked.library);
                }
            }
        }
    }

    /// Each variable's writers (`Writers`) and its declaring container.
    fn record_writers(&self, walked: &Walked<'_>) -> Stability {
        let mut stability = Stability::default();
        for &(symbol, container) in &walked.writes {
            let declaration = self.sym(symbol).value_declaration;
            let declaring = walked.declared_in.get(&declaration).copied();
            if let Some(declaring) = declaring {
                stability.declaring.insert(symbol, declaring);
            }
            if Some(container) == declaring {
                continue;
            }
            let writers = stability.writers.entry(symbol).or_default();
            match writers.first {
                None => writers.first = Some(container),
                Some(first) if first != container => {
                    writers.second.get_or_insert(container);
                }
                Some(_) => {}
            }
        }
        stability
    }

    /// The containers that are the one writer of a variable of a source
    /// file's or a namespace's top level.
    fn sole_writers(ast: &Ast, stability: &Stability) -> FxHashSet<Node> {
        let mut sole_writers: FxHashSet<Node> = FxHashSet::default();
        for (symbol, writers) in &stability.writers {
            if let (Some(writer), None) = (writers.first, writers.second)
                && let Some(&declaring) = stability.declaring.get(symbol)
                && matches!(
                    declaring.kind(ast),
                    SyntaxKind::SourceFile | SyntaxKind::ModuleBlock
                )
                && is_callable(ast, writer)
            {
                sole_writers.insert(writer);
            }
        }
        sole_writers
    }

    /// The call graph: each container's calls, and from the value node
    /// ([`VALUE_NODE`]) to each function let out as a value.
    fn call_graph(&mut self, walked: &mut Walked<'_>) -> Vec<Vec<usize>> {
        let ast = self.ast;
        let count = walked.containers.nodes.len();
        let mut edges: Vec<Vec<usize>> = vec![Vec::new(); count];
        for (from, calls) in walked.containers.calls.iter().enumerate() {
            let mut out: Vec<usize> = calls
                .iter()
                .filter_map(|&(_, target)| walked.graph_node(target))
                .collect();
            out.sort_unstable();
            out.dedup();
            if let Some(slot) = edges.get_mut(from) {
                *slot = out;
            }
        }
        // (A function only ever called directly by name, if at all: a
        // function declaration that is the direct target of its name, or
        // a function a `const` is initialized by, that nothing lets out.)
        let mut direct: FxHashSet<Node> = walked
            .bound
            .iter()
            .copied()
            .filter(|function| !walked.escaped.contains(function))
            .collect();
        for &function in &walked.declared_functions {
            let symbol = self.get_merged_symbol(function.symbol(ast));
            if symbol.is_some()
                && !walked.escaped.contains(&function)
                && *walked
                    .targets
                    .entry(symbol)
                    .or_insert_with(|| self.direct_target(symbol))
                    == Some(function)
            {
                direct.insert(function);
            }
        }
        let values: Vec<usize> = walked
            .containers
            .nodes
            .iter()
            .enumerate()
            .filter(|&(_, node)| {
                node.is_some_and(|node| is_callable(ast, node) && !direct.contains(&node))
            })
            .map(|(index, _)| index)
            .collect();
        if let Some(slot) = edges.get_mut(VALUE_NODE) {
            *slot = values;
        }
        edges
    }

    /// Of each sole writer, its calls that may run it again: those whose
    /// target is in its component of `edges`.
    fn record_own_calls(
        ast: &Ast,
        walked: &Walked<'_>,
        edges: &[Vec<usize>],
        sole_writers: FxHashSet<Node>,
        stability: &mut Stability,
    ) {
        let component = components(edges);
        for writer in sole_writers {
            let Some(&from) = walked.containers.index.get(&writer) else {
                continue;
            };
            let own = component.get(from);
            let mut starts: Vec<Node> = walked
                .containers
                .calls
                .get(from)
                .map(|calls| {
                    calls
                        .iter()
                        .filter(|&&(_, target)| {
                            walked
                                .graph_node(target)
                                .is_some_and(|to| component.get(to) == own)
                        })
                        .map(|&(call, _)| call)
                        .collect()
                })
                .unwrap_or_default();
            if !starts.is_empty() {
                starts.sort_unstable_by_key(|call| call.pos(ast));
                stability.own_calls.insert(writer, starts.into());
            }
        }
    }
}

/// The antecedent of `data` if it is a call node of the binder
/// (`Binder::note_call`, `submilli` mode only): a branch label of one
/// antecedent with a node, which no label of the pin has.
pub fn call_node_antecedent(data: &FlowNode) -> Option<FlowNodeId> {
    match data.antecedents.as_slice() {
        [next] if data.flags.intersects(FlowFlags::BRANCH_LABEL) && data.node.is_some() => {
            Some(*next)
        }
        _ => None,
    }
}

/// The first call of `calls` that the call node of the binder whose node
/// is `ran` (a call, or an expression whose calls ran there) holds, of the
/// calls, sorted by start, that may run the reading function again
/// ([`Checker::hook_call_endings`]).
pub(crate) fn own_call_in(ast: &Ast, calls: &[Node], ran: Node) -> Option<Node> {
    if ran.is_nil() {
        return None;
    }
    let first = calls.partition_point(|call| call.pos(ast) < ran.pos(ast));
    calls
        .get(first)
        .copied()
        .filter(|call| call.pos(ast) < ran.end(ast))
}

/// Whether `ran` holds a call of `calls` ([`own_call_in`]).
pub(crate) fn ran_own_call(ast: &Ast, calls: &[Node], ran: Node) -> bool {
    own_call_in(ast, calls, ran).is_some()
}

impl Checker<'_> {
    /// SUBMILLI INTERVENTION (O-203): what the name `node` is written as,
    /// where it is: in `submilli` mode the target around it, through the
    /// assertions TypeScript's assignment takes (`written_target`, row
    /// `asserted-write-narrowing`); Go:
    /// checker/checker.go:markNodeAssignments
    pub(crate) fn hook_marked_target(&self, node: Node) -> Node {
        if self.compiler_options.submilli_scope().is_none() {
            return node;
        }
        written_target(self.ast, node)
    }

    /// Row `narrowing-across-own-calls` (O-132): in `submilli` mode, of a
    /// walk of the identifier `reference`, a read of a variable of a source
    /// file's or a namespace's top level whose one writer (but the top level) is the reading
    /// function: the starts of the function's calls that may run it again,
    /// at whose call nodes the walk ends (the module documentation), with
    /// the function; `None` otherwise, and in `pin` mode.
    pub(crate) fn hook_call_endings(&mut self, reference: Node) -> Option<(Node, Rc<[Node]>)> {
        self.compiler_options.submilli_scope()?;
        let ast = self.ast;
        if reference.kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        let symbol = self.get_resolved_symbol_or_nil(reference);
        if symbol.is_nil() || symbol == self.unknown_symbol {
            return None;
        }
        let symbol = self.get_export_symbol_of_value_symbol_if_exported(symbol);
        if !self.sym(symbol).flags.intersects(SymbolFlags::VARIABLE) {
            return None;
        }
        let reader = self.get_control_flow_container(reference);
        let stability = self.stability();
        let writers = stability.writers.get(&symbol)?;
        let (Some(writer), None) = (writers.first, writers.second) else {
            return None;
        };
        let top_level = stability.declaring.get(&symbol).is_some_and(|&declaring| {
            matches!(
                declaring.kind(ast),
                SyntaxKind::SourceFile | SyntaxKind::ModuleBlock
            )
        });
        if writer != reader || !top_level {
            return None;
        }
        let ends = stability.own_calls.get(&reader).cloned()?;
        Some((reader, ends))
    }
}
