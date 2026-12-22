//! Rows `narrowing-across-calls` (the operator's O-127, D-232),
//! `narrowing-across-own-calls` (O-132, D-239) and `captured-reassignment`
//! (O-36, whose case O-127 covers): which variables hold a narrowing in
//! which functions (PRF-005, D-954).
//!
//! TypeScript narrows a variable by the tests and assignments its reading
//! function's flow walk sees, and the walk does not follow a call. A
//! variable that a function other than the reading one assigns may change
//! at any call, and a variable of the top level that only the reading
//! function assigns may change at a call that runs that function again.
//! The analysis finds, in one walk of each source file of the program
//! (not of a declaration file, which runs nothing), kept for the
//! program's check:
//!
//! - **The writers of each variable** (O-127): the containers that assign
//!   it (a write is an identifier the pin takes as an assignment's
//!   target, `getAssignmentTargetKind`, through assertions and
//!   parentheses), other than the one that declares it. A container is the pin's flow container
//!   (`getControlFlowContainer`): a function-like node that is not
//!   immediately invoked, a property declaration, a module block or a
//!   source file (a class's static block is its container's flow, whose
//!   walk sees it). The declaring
//!   container's writes are its own walk's: no other function's run can
//!   interleave with them, a function's run of the declaring function
//!   being another frame of its own variables, while neither the
//!   declaring nor the reading container is an `async` function or a
//!   generator (whose suspension lets other code run; refused by the
//!   syntax gate, `async-await` and `generators`). A read in a container
//!   that is not among the writers of a variable another container
//!   assigns holds no narrowing (`Checker::hook_assigned_elsewhere`), nor
//!   does a read of a mutable variable of an ambient declaration (a
//!   package's or the prelude's `let`), which code the program does not
//!   show may assign, or of a mutable export of a namespace, which any
//!   code that reaches the namespace's object may assign (a qualified
//!   name, a value of the namespace, a merged class's `this`). The
//!   analysis asks the checker for nothing that may check an expression
//!   (an alias's target, a symbol's late-bound exports): such a check
//!   would read a variable, whose hook asks for the analysis again.
//! - **The calls that may run a function again** (O-132): of a variable of
//!   a source file's or a namespace's top level whose one writer is the
//!   reading function, the calls in that function that may run it (a
//!   member's computed name runs in the container that evaluates its class
//!   or object literal). A call is direct where
//!   its callee (through parentheses) is a name of a function declaration
//!   with a body, of a function expression's own name, or of a `const`
//!   initialized by a function expression or an arrow function; it runs
//!   that function. A call or a `new` of a value of the default library
//!   (the prelude) whose arguments hold no function of the program (a
//!   bounded look finds only primitives and the library's values) runs
//!   none, unless the program lets out a value of the library the call
//!   reads, which it may write (`exposes`). Any other call (a member's, a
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

use std::cell::Cell;
use std::rc::Rc;

use super::held_arrays::is_name;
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
    /// Another container assigns the variable: `at` is one such write (an
    /// identifier).
    AssignedElsewhere { at: Node },
    /// The variable is a mutable one of an ambient declaration.
    Ambient,
    /// The variable is a mutable export of a namespace, which any code
    /// that reaches the namespace's object may assign.
    NamespaceExport,
    /// A call node between the narrowing and the read (`call`, the call or
    /// the expression whose calls ran there) may run the reading function
    /// again, which assigns the variable.
    UndoneByCall { call: Node },
    /// A call or a write between the narrowing of a property path and its
    /// read (`at`: the call, the expression whose calls ran there, or the
    /// written target; `write`: a write) may write the path (row
    /// `path-narrowing-across-calls`, O-136).
    PathUndone { at: Node, write: bool },
    /// The variable of `declaration`, which TypeScript types by its
    /// assignments, is one the flow walk cannot type at the read (row
    /// `evolving-variable-fallback`, O-186).
    Undetermined { declaration: Node },
    /// The read is of a member of a branded primitive that no value of the
    /// primitive has (row `brand-member`, O-135).
    BrandMember,
}

/// A write of a variable by a container other than its declaring one.
#[derive(Clone, Copy)]
struct Write {
    container: Node,
    at: Node,
}

/// What the walk found of the writes of one variable.
#[derive(Clone, Copy, Default)]
struct Writes {
    /// The first two writes, by distinct containers other than the
    /// declaring one.
    first: Option<Write>,
    second: Option<Write>,
    /// A write by the declaring container.
    declaring: Option<Write>,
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

/// The analysis of a program (the module documentation).
#[derive(Default)]
pub(crate) struct Stability {
    /// By variable (the merged symbol of its export, if any): its writes.
    writes: FxHashMap<SymbolId, Writes>,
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
    raw_writes: Vec<(SymbolId, Write)>,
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

/// Whether `container` is an `async` function or a generator.
fn suspends(ast: &Ast, container: Node) -> bool {
    is_function_like_kind(container.kind(ast))
        && get_function_flags(ast, container)
            .intersects(FunctionFlags::ASYNC | FunctionFlags::GENERATOR)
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
fn is_written(ast: &Ast, node: Node) -> bool {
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

/// Whether the variable declaration `declaration`, or the binding element
/// of one (`export let { a } = …`, through its patterns to the root
/// declaration, as the modifier flags are found), is an export of a
/// namespace (`namespace N { export let g = … }`): the namespace's object
/// holds it, and code the analysis does not follow (a value of the
/// namespace, a class's `this` the namespace merges with) may write it.
fn is_namespace_export(ast: &Ast, declaration: Node) -> bool {
    let root = get_root_declaration(ast, declaration);
    if root.kind(ast) != SyntaxKind::VariableDeclaration {
        return false;
    }
    // (Its list's statement's block; a declaration may have no parent, as
    // the runtime's built declarations have none.)
    let list = root.parent(ast);
    if list.is_nil() {
        return false;
    }
    let statement = list.parent(ast);
    statement.is_some()
        && statement.parent(ast).kind(ast) == SyntaxKind::ModuleBlock
        && get_combined_modifier_flags(ast, declaration).intersects(ModifierFlags::EXPORT)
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
/// right operand of `=` and `,`), at most [`ARGUMENT_BUDGET`] nodes, as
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
            | SyntaxKind::TypeAssertionExpression => stack.push(node.expression(ast)),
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

/// The analysis's lookup of a name (`Checker::stability_name`): the
/// checker's resolver, whose lookup passes over an alias that does not have
/// the meaning by its own flags, as the checker's does one whose target
/// has not, without resolving its target, and notes it in `aliased`.
struct Names<'a> {
    resolver: NameResolver<'a>,
    aliased: Rc<Cell<bool>>,
}

/// What an identifier names for the analysis (`Checker::stability_name`).
#[derive(Clone, Copy)]
struct Named {
    /// The variable (the merged symbol of its export, if any) it names
    /// where each alias the lookup passed over has no value: the pin's
    /// where it passed over none.
    symbol: Option<SymbolId>,
    /// Whether the lookup passed over an alias: the name may be the
    /// alias's target instead.
    aliased: bool,
}

impl Named {
    /// The symbol the name surely is: none where it may be an alias's
    /// target.
    fn sure(self) -> Option<SymbolId> {
        if self.aliased { None } else { self.symbol }
    }
}

/// The walk's record of the calls of the default library.
struct Library<'a> {
    /// The lookup of the names the walk meets.
    names: Names<'a>,
    /// By `Target::Library` index: the library's values the call reads.
    reads: Vec<Vec<SymbolId>>,
    /// Whether each source file is one of the default library's.
    files: FxHashMap<Node, bool>,
    /// The variable each identifier an argument's walk met names
    /// (`Checker::stability_name`), resolved once: a nested call's
    /// arguments are walked again from each call that holds it.
    symbols: FxHashMap<Node, Option<SymbolId>>,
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
    /// The lookup of the analysis's names (`Names`): the checker's
    /// resolver with a lookup that never resolves an alias's target.
    fn stability_names(&self) -> Names<'a> {
        let aliased = Rc::new(Cell::new(false));
        let noted = Rc::clone(&aliased);
        let mut resolver = self.create_name_resolver();
        let lookup: NameResolverLookupFn = Rc::new(
            move |c: &mut Checker, symbols: SymbolTable, key: &Name, meaning: SymbolFlags| {
                // (The checker's `get_symbol`, whose alias test resolves
                // the alias's target.)
                if !meaning.intersects(SymbolFlags::ALL) {
                    return SymbolId::NIL;
                }
                let found = c.symbols.get(symbols, key);
                let symbol = c.get_merged_symbol(found);
                if symbol.is_some() {
                    let flags = c.sym(symbol).flags;
                    if flags.intersects(meaning) {
                        return symbol;
                    }
                    if flags.intersects(SymbolFlags::ALIAS) {
                        noted.set(true);
                    }
                }
                SymbolId::NIL
            },
        );
        resolver.lookup = Some(lookup);
        Names { resolver, aliased }
    }

    /// What the identifier `node` names as a value (`Named`), as
    /// `getResolvedSymbol` resolves it but with no diagnostic, no use
    /// marked, and no alias's target resolved (`Names`).
    fn stability_name(&mut self, node: Node, names: &Names<'_>) -> Named {
        names.aliased.set(false);
        let text = self.resolver_name_text(node.text_name(self.ast));
        let symbol = names.resolver.resolve(
            self,
            node,
            text,
            SymbolFlags::VALUE | SymbolFlags::EXPORT_VALUE,
            None,
            false, /*isUse*/
            false, /*excludeGlobals*/
        );
        let aliased = names.aliased.get();
        let symbol =
            (!symbol.is_nil()).then(|| self.get_export_symbol_of_value_symbol_if_exported(symbol));
        Named { symbol, aliased }
    }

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
    /// library's, a chain of property reads from one or from a string or
    /// number literal) whose arguments hold no function of the program
    /// (`Self::inert`); else any function let out as a value. What the
    /// library calls with no call node (a `toString`, a `toJSON`, a
    /// getter) is row `implicit-calls`'s.
    fn library_call(&mut self, call: Node, library: &mut Library<'_>) -> Target {
        let mut reads = Vec::new();
        if !matches!(
            call.kind(self.ast),
            SyntaxKind::CallExpression | SyntaxKind::NewExpression
        ) || !self.inert(call, library, &mut reads)
        {
            return Target::Any;
        }
        let index = library.reads.len();
        library.reads.push(reads);
        Target::Library(index)
    }

    /// Whether the value of `expression` holds no function of the
    /// program, as far as [`ARGUMENT_BUDGET`] nodes of it tell: a
    /// primitive (a literal, a template, the value of an operator that
    /// gives one), a name of a variable a primitive annotation or literal
    /// types, a value of the default library, a call of the library's with
    /// such arguments (`Self::library_call`), and the operands an operator
    /// gives back (`&&`, `? :`, `=`). The library's values it reads are
    /// added to `reads`.
    fn inert(
        &mut self,
        expression: Node,
        library: &mut Library<'_>,
        reads: &mut Vec<SymbolId>,
    ) -> bool {
        let ast = self.ast;
        let mut stack = vec![expression];
        let mut budget = ARGUMENT_BUDGET;
        while let Some(node) = stack.pop() {
            let Some(left) = budget.checked_sub(1) else {
                return false;
            };
            budget = left;
            if node.is_nil() {
                return false;
            }
            match node.kind(ast) {
                SyntaxKind::CallExpression | SyntaxKind::NewExpression => {
                    let Some((called, root)) = callee(ast, node)
                        .and_then(|called| Some((called, chain_root(ast, called)?)))
                    else {
                        return false;
                    };
                    match root.kind(ast) {
                        SyntaxKind::Identifier => match self.library_value(root, library) {
                            Some(symbol) => reads.push(symbol),
                            None => return false,
                        },
                        SyntaxKind::StringLiteral
                        | SyntaxKind::NumericLiteral
                        | SyntaxKind::NoSubstitutionTemplateLiteral
                        | SyntaxKind::TemplateExpression
                            if root != called => {}
                        _ => return false,
                    }
                    stack.extend(node.arguments(ast).iter());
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
                | SyntaxKind::DeleteExpression => {}
                SyntaxKind::ParenthesizedExpression
                | SyntaxKind::NonNullExpression
                | SyntaxKind::AsExpression
                | SyntaxKind::SatisfiesExpression
                | SyntaxKind::TypeAssertionExpression => stack.push(node.expression(ast)),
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
                    // (An arithmetic, comparing or bitwise operator's
                    // value is a primitive.)
                    _ => {}
                },
                SyntaxKind::Identifier => {
                    if let Some(symbol) = self.library_value(node, library) {
                        reads.push(symbol);
                    } else if !self.primitive_variable(node, library, &mut budget) {
                        return false;
                    }
                }
                _ => return false,
            }
        }
        true
    }

    /// The variable the identifier `node` of a callee or of an argument's
    /// walk surely names ([`Self::stability_name`]; none where it may be
    /// an alias's target, which may hold any value), memoized in
    /// `library`.
    fn argument_symbol(&mut self, node: Node, library: &mut Library<'_>) -> Option<SymbolId> {
        if let Some(&known) = library.symbols.get(&node) {
            return known;
        }
        let symbol = self.stability_name(node, &library.names).sure();
        library.symbols.insert(node, symbol);
        symbol
    }

    /// The value of the default library the name `node` names (each of
    /// its declarations is in one of the library's files), if it does.
    fn library_value(&mut self, node: Node, library: &mut Library<'_>) -> Option<SymbolId> {
        let ast = self.ast;
        let symbol = self.argument_symbol(node, library)?;
        let declarations = &self.sym(symbol).declarations;
        if declarations.is_empty() {
            return None;
        }
        for &declaration in declarations.iter() {
            let file = get_source_file_of_node(ast, declaration);
            let is_library = match library.files.get(&file) {
                Some(&known) => known,
                None => {
                    let known = is_source_file_default_library(
                        self.program,
                        &source_file_info(ast, file).path,
                    );
                    library.files.insert(file, known);
                    known
                }
            };
            if !is_library {
                return None;
            }
        }
        Some(symbol)
    }

    /// Whether the name `node` names a variable or a parameter that holds
    /// only primitives: annotated with primitive types (keywords, literal
    /// and template literal types, unions of them), or with no annotation
    /// and a literal initializer of a primitive. Each type node read is
    /// charged to `budget`.
    fn primitive_variable(
        &mut self,
        node: Node,
        library: &mut Library<'_>,
        budget: &mut usize,
    ) -> bool {
        let ast = self.ast;
        let Some(symbol) = self.argument_symbol(node, library) else {
            return false;
        };
        if !self.sym(symbol).flags.intersects(SymbolFlags::VARIABLE) {
            return false;
        }
        let declaration = self.sym(symbol).value_declaration;
        if declaration.is_nil()
            || !matches!(
                declaration.kind(ast),
                SyntaxKind::VariableDeclaration | SyntaxKind::Parameter
            )
        {
            return false;
        }
        let annotation = declaration.type_(ast);
        if annotation.is_nil() {
            let initializer = declaration.initializer(ast);
            return initializer.is_some()
                && matches!(
                    initializer.kind(ast),
                    SyntaxKind::StringLiteral
                        | SyntaxKind::NumericLiteral
                        | SyntaxKind::BigIntLiteral
                        | SyntaxKind::NoSubstitutionTemplateLiteral
                        | SyntaxKind::TemplateExpression
                        | SyntaxKind::TrueKeyword
                        | SyntaxKind::FalseKeyword
                );
        }
        let mut stack = vec![annotation];
        while let Some(type_node) = stack.pop() {
            let Some(left) = budget.checked_sub(1) else {
                return false;
            };
            *budget = left;
            match type_node.kind(ast) {
                SyntaxKind::StringKeyword
                | SyntaxKind::NumberKeyword
                | SyntaxKind::BooleanKeyword
                | SyntaxKind::BigIntKeyword
                | SyntaxKind::SymbolKeyword
                | SyntaxKind::UndefinedKeyword
                | SyntaxKind::VoidKeyword
                | SyntaxKind::NeverKeyword
                | SyntaxKind::LiteralType
                | SyntaxKind::TemplateLiteralType => {}
                SyntaxKind::ParenthesizedType => stack.push(type_node.type_(ast)),
                SyntaxKind::UnionType => stack.extend(type_node.types(ast).nodes(ast).iter()),
                _ => return false,
            }
        }
        true
    }

    /// The analysis of the program (the module documentation), made on
    /// first use.
    pub(super) fn stability(&mut self) -> &Stability {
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
        let (names, roots) = Self::call_names(ast, &files);
        let mut walked = self.walk_containers(&files, &names, &roots);
        let mut stability = self.record_writes(&walked);
        let sole_writers = Self::sole_writers(ast, &stability);
        if sole_writers.is_empty() {
            return stability;
        }
        let edges = self.call_graph(&mut walked);
        Self::record_own_calls(ast, &walked, &edges, sole_writers, &mut stability);
        stability
    }

    /// The first walk: the names a direct call may name (of functions and
    /// of `const`s a function initializes), and those a call's callee may
    /// read the default library by (its chain's root).
    fn call_names(ast: &Ast, files: &[Node]) -> (FxHashSet<Name>, FxHashSet<Name>) {
        let mut names: FxHashSet<Name> = FxHashSet::default();
        let mut roots: FxHashSet<Name> = FxHashSet::default();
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
        (names, roots)
    }

    /// The second walk: each container with its calls and their targets,
    /// the functions let out as values or only ever called directly, the
    /// library's values the program lets out, and the writes of each
    /// variable with their containers.
    fn walk_containers(
        &mut self,
        files: &[Node],
        names: &FxHashSet<Name>,
        roots: &FxHashSet<Name>,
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
            names: self.stability_names(),
            reads: Vec::new(),
            files: FxHashMap::default(),
            symbols: FxHashMap::default(),
        };
        let mut raw_writes: Vec<(SymbolId, Write)> = Vec::new();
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
                                // (Memoized: a library call's callee root is this
                                // name, `library_call` looks it up again.)
                                .and_then(|called| self.argument_symbol(called, &mut library))
                                .and_then(|symbol| {
                                    *targets
                                        .entry(symbol)
                                        .or_insert_with(|| self.direct_target(symbol))
                                });
                            let target = direct.map_or(Target::Any, Target::Direct);
                            let target = match target {
                                Target::Any => self.library_call(node, &mut library),
                                target => target,
                            };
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
                                raw_writes.push((
                                    symbol,
                                    Write {
                                        container,
                                        at: node,
                                    },
                                ));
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
            raw_writes,
        }
    }

    /// Each variable's writes (`Writes`) and its declaring container.
    fn record_writes(&self, walked: &Walked<'_>) -> Stability {
        let mut stability = Stability::default();
        for &(symbol, write) in &walked.raw_writes {
            let declaration = self.sym(symbol).value_declaration;
            let declaring = walked.declared_in.get(&declaration).copied();
            if let Some(declaring) = declaring {
                stability.declaring.insert(symbol, declaring);
            }
            let writes = stability.writes.entry(symbol).or_default();
            if Some(write.container) == declaring {
                writes.declaring.get_or_insert(write);
            } else if writes.first.is_none() {
                writes.first = Some(write);
            } else if writes.second.is_none()
                && writes
                    .first
                    .is_some_and(|first| first.container != write.container)
            {
                writes.second = Some(write);
            }
        }
        stability
    }

    /// The containers that are the one writer of a variable of a source
    /// file's or a namespace's top level.
    fn sole_writers(ast: &Ast, stability: &Stability) -> FxHashSet<Node> {
        let mut sole_writers: FxHashSet<Node> = FxHashSet::default();
        for (symbol, writes) in &stability.writes {
            if let (Some(first), None) = (writes.first, writes.second)
                && let Some(&declaring) = stability.declaring.get(symbol)
                && matches!(
                    declaring.kind(ast),
                    SyntaxKind::SourceFile | SyntaxKind::ModuleBlock
                )
                && is_callable(ast, first.container)
            {
                sole_writers.insert(first.container);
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
    /// Rows `narrowing-across-calls` (O-127) and `captured-reassignment`
    /// (O-36): in `submilli` mode, why the read `node` of the variable
    /// `symbol` (the merged symbol of its export, if any) holds no
    /// narrowing, where a container other than the reading one assigns it
    /// (the module documentation), or it is a mutable variable of an
    /// ambient declaration; `None` otherwise, and in `pin` mode.
    pub(crate) fn hook_assigned_elsewhere(
        &mut self,
        node: Node,
        symbol: SymbolId,
    ) -> Option<RefusedNarrowing> {
        self.compiler_options.submilli_scope()?;
        let ast = self.ast;
        // (An import's binding reads the variable it names, which a
        // function of its module may assign: a package's `let` too.)
        let symbol = if self.sym(symbol).flags.intersects(SymbolFlags::ALIAS) {
            let target = self.resolve_alias(symbol);
            if target.is_nil() || target == self.unknown_symbol {
                return None;
            }
            self.get_export_symbol_of_value_symbol_if_exported(target)
        } else {
            symbol
        };
        let data = self.sym(symbol);
        if !data.flags.intersects(SymbolFlags::VARIABLE) {
            return None;
        }
        let declaration = data.value_declaration;
        if declaration.is_some()
            && declaration.flags(ast).intersects(NodeFlags::AMBIENT)
            && !self.is_var_const_like(declaration)
        {
            return Some(RefusedNarrowing::Ambient);
        }
        if declaration.is_some()
            && is_namespace_export(ast, declaration)
            && !self.is_var_const_like(declaration)
        {
            return Some(RefusedNarrowing::NamespaceExport);
        }
        let reader = self.get_control_flow_container(node);
        let writes = *self.stability().writes.get(&symbol)?;
        if let Some(other) = [writes.first, writes.second]
            .into_iter()
            .flatten()
            .find(|write| write.container != reader)
        {
            return Some(RefusedNarrowing::AssignedElsewhere { at: other.at });
        }
        let declaring = writes.declaring?;
        (declaring.container != reader
            && (suspends(ast, declaring.container) || suspends(ast, reader)))
        .then_some(RefusedNarrowing::AssignedElsewhere { at: declaring.at })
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
        let writes = stability.writes.get(&symbol)?;
        let (Some(first), None) = (writes.first, writes.second) else {
            return None;
        };
        let top_level = stability.declaring.get(&symbol).is_some_and(|&declaring| {
            matches!(
                declaring.kind(ast),
                SyntaxKind::SourceFile | SyntaxKind::ModuleBlock
            )
        });
        if first.container != reader || !top_level {
            return None;
        }
        let ends = stability.own_calls.get(&reader).cloned()?;
        Some((reader, ends))
    }
}
