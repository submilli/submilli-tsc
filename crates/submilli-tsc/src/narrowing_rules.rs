//! The `strict` narrowing rows (PRF-028), rules of the layer after the
//! check (D-231): the flow walk is the pin's (with rows O-127 to O-136's
//! hooks), and each read it narrowed is held to what this language profile
//! narrows. STC0079, at a read whose use needs the narrowed type
//! ([`uses`], D-989):
//!
//! - **`getter-narrowing`** (O-38): a read of a path that goes through a
//!   getter (an accessor of a class, an interface or an object literal, an
//!   auto-accessor): each read runs the getter, whose value may differ.
//! - **`stable-predicate-reference`** (O-37): a read of an element of an
//!   array or a tuple; and a read of a property path that a call of a
//!   user's predicate or assertion narrows, or an aliased condition with a
//!   call or a write after it ([`predicates`]).
//! - **`closure-assignment-extent`** (O-39): a read of a variable in a
//!   function created within the value of an assignment of that variable,
//!   in the declaration list that declares it (`let x: A | B = a, z = (x =
//!   (h = () => x, b))`): TypeScript takes the assignment to end where its
//!   target does there (`extendAssignmentPosition` stops at the
//!   variable's own statement), so it keeps the narrowing before it in the
//!   function, which runs after it. (In a later statement the function
//!   reads the declared type in TypeScript too.)
//!
//! STC0080, at a call or a name:
//!
//! - **`declared-never-calls`** (O-39): a call that ends the flow by a
//!   function whose `never` is inferred ([`callables`]).
//! - **`self-referencing-iife`** (O-39): the own name of a named function
//!   expression that is called where it is written, in its body, where the
//!   body changes what TypeScript narrows as one run of it ([`callables`]).
//!
//! STC0081, at a write or a `delete` (`narrowed-this-member-write`,
//! O-173, [`this_writes`]; `narrowed-view-member-write`, O-195,
//! [`view_writes`]).
//!
//! The lowering lowers the reads and the calls as TypeScript means them,
//! so STC0079 and STC0080 cover none of its refusals (`front_end`'s
//! `UNCOVERING`); STC0081 is the lowering's own criterion at the write it
//! refuses.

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

mod callables;
mod predicates;
mod stores;
pub(crate) mod this_writes;
mod uses;
mod view_origins;
mod view_writes;

use rustc_hash::{FxHashMap, FxHashSet};
use submilli_front_end::compiler_error::CompilerFailure;

use crate::ast::Ast;
use crate::diagnostic::{Diagnostic, Stc};
use crate::prelude::{
    AssignmentKind, Checker, ExpressionFacts, ModifierFlags, Node, ObjectFlags, SymbolFlags,
    SymbolId, SyntaxKind, TypeData, TypeFlags, TypeId, get_assignment_target_kind,
    get_immediately_invoked_function_expression, get_source_file_of_node, is_assignment_operator,
    is_external_module, is_function_like, skip_parentheses,
};
use crate::program::{CheckerPool, Program};
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::Files;
use crate::span_sets::Inners;

/// The repair of a pattern whose element is narrowed.
const PATTERN_REPAIR: &str = "take the value apart first, then test and use the `const` it binds";
/// The repair of a closure an assignment's own value creates.
const CLOSURE_REPAIR: &str = "create the function after the assignment, in a statement of its own, or test the variable in the function before using it";

/// A finding, by position: its range, its code, its row, its message and
/// its repair.
struct Finding {
    start: i32,
    end: i32,
    code: Stc,
    row: &'static str,
    message: String,
    repair: String,
}

/// The errors of the narrowing rows over the caller's sources, in the
/// caller's order of the files and by position in each.
///
/// # Errors
///
/// An internal failure when a finding's range is outside its file.
pub(crate) fn check(
    program: &Program,
    pool: &mut CheckerPool<'_>,
    files: &Files<'_>,
    pin_errors: &Inners,
) -> Result<Vec<Diagnostic>, CompilerFailure> {
    let ast = program.ast();
    let checker = pool.checker();
    checker.begin_query();
    let mut predicates = predicates::Predicates::new();
    for root in files.roots() {
        // An explicit stack: a source nests as deep as the parser allows.
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            match node.kind(ast) {
                SyntaxKind::CallExpression => predicates.note(checker, ast, files, root, node),
                SyntaxKind::Identifier => predicates.note_name(checker, ast, root, node),
                _ => {}
            }
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
        }
    }
    predicates.sort(ast);
    let mut rules = Rules {
        checker,
        ast,
        files,
        predicates,
        getters: FxHashMap::default(),
        accessors: FxHashMap::default(),
        reported: FxHashSet::default(),
        never: callables::NeverCalls::default(),
        stores: stores::Stores::new(),
        functions: FxHashMap::default(),
        found: Vec::new(),
    };
    let mut classes = this_writes::Classes::default();
    let mut diagnostics = Vec::new();
    for root in files.roots() {
        rules.walk(root);
        let mut found = std::mem::take(&mut rules.found);
        found.extend(this_writes::findings(
            rules.checker,
            ast,
            files,
            root,
            &mut classes,
        ));
        found.sort_by(|a, b| (a.start, a.end, a.code).cmp(&(b.start, b.end, b.code)));
        for finding in found {
            let span = files.span(root, finding.start, finding.end)?;
            // (An error the pin reports in the construct comes first.)
            if pin_errors.any_within(span) {
                continue;
            }
            diagnostics.push(
                Diagnostic::stc(finding.code, span, finding.message)
                    .with_note(finding.repair)
                    .with_rule(finding.row),
            );
        }
    }
    Ok(diagnostics)
}

/// A step of the walk over a source.
enum Step {
    Enter(Node),
    Leave(Node),
}

/// What the walk is inside of.
#[derive(Default)]
struct Scopes {
    /// The functions around, but the ones called where they are written
    /// (whose flow is their caller's), from the outermost.
    functions: Vec<Node>,
    /// Of each variable, the assignments of it whose value is around, by
    /// the functions around each.
    assigned: FxHashMap<SymbolId, Vec<usize>>,
    /// The variables that the assignment whose value the node is assigns.
    values: FxHashMap<Node, Vec<SymbolId>>,
    /// The named function expressions around that are called where they are
    /// written.
    invoked: Vec<callables::Invoked>,
}

/// The rules over one program's check.
struct Rules<'c, 'a, 's> {
    checker: &'c mut Checker<'a>,
    ast: &'s Ast,
    files: &'s Files<'s>,
    predicates: predicates::Predicates,
    /// Of an access, the getter its path goes through, if any.
    getters: FxHashMap<Node, Option<SymbolId>>,
    /// Whether a member read on a receiver's type is a getter's.
    accessors: FxHashMap<(TypeId, SymbolId), bool>,
    /// The accesses that a reported read of a longer path holds.
    reported: FxHashSet<Node>,
    never: callables::NeverCalls,
    stores: stores::Stores,
    /// Whether a type holds the checker's `Function`
    /// (`function_type_rules`).
    functions: FxHashMap<TypeId, bool>,
    found: Vec<Finding>,
}

/// How a read is written.
#[derive(Clone, Copy)]
enum Read {
    /// An expression.
    Access,
    /// An element of a pattern.
    Pattern,
}

/// How a rule holds a read not narrowed.
enum Held {
    /// By a getter of the path.
    Getter(SymbolId),
    /// An element's.
    Element,
    /// By a predicate's call or an aliased condition.
    Predicate,
    /// In a function that an assignment of the variable creates.
    Closure,
}

impl Rules<'_, '_, '_> {
    /// The findings of the source `root`, but the writes of a narrowed
    /// `this`.
    fn walk(&mut self, root: Node) {
        let ast = self.ast;
        let mut scopes = Scopes::default();
        let mut stack = vec![Step::Enter(root)];
        let mut children: Vec<Node> = Vec::new();
        while let Some(step) = stack.pop() {
            let node = match step {
                Step::Enter(node) => node,
                Step::Leave(node) => {
                    self.leave(root, node, &mut scopes);
                    continue;
                }
            };
            if self.enter(root, node, &mut scopes) {
                stack.push(Step::Leave(node));
            }
            node.for_each_child(ast, |child| {
                children.push(child);
                false
            });
            // (In the order of the source.)
            while let Some(child) = children.pop() {
                stack.push(Step::Enter(child));
            }
        }
    }

    /// The findings at `node`; whether the walk is told when it leaves it.
    fn enter(&mut self, root: Node, node: Node, scopes: &mut Scopes) -> bool {
        let ast = self.ast;
        let mut told = false;
        if let Some(variables) = scopes.values.get(&node) {
            for &variable in variables {
                let depth = scopes.functions.len();
                scopes.assigned.entry(variable).or_default().push(depth);
            }
            told = true;
        }
        match node.kind(ast) {
            SyntaxKind::Identifier => self.name(root, node, scopes),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                self.access(root, node, scopes);
            }
            SyntaxKind::BinaryExpression => {
                if is_assignment_operator(node.operator_token(ast).kind(ast)) {
                    let variables = self.assigned_variables(node.left(ast));
                    if !variables.is_empty() {
                        scopes.values.insert(node.right(ast), variables);
                    }
                }
            }
            SyntaxKind::CallExpression => self.never_call(root, node),
            _ => {}
        }
        if let Some((pattern, value)) = crate::pattern_reads::destructuring(ast, node) {
            self.pattern(root, pattern, value);
        }
        if runs_later(ast, node) {
            scopes.functions.push(node);
            told = true;
        } else if let Some(invoked) = callables::Invoked::at(ast, node, scopes.functions.len()) {
            scopes.invoked.push(invoked);
            told = true;
        }
        told
    }

    /// The walk leaves `node`, which it was told of ([`Self::enter`]).
    fn leave(&mut self, root: Node, node: Node, scopes: &mut Scopes) {
        if runs_later(self.ast, node) {
            scopes.functions.pop();
        } else if scopes
            .invoked
            .last()
            .is_some_and(|invoked| invoked.function == node)
            && let Some(invoked) = scopes.invoked.pop()
        {
            self.invoked(root, invoked, scopes);
        }
        if let Some(variables) = scopes.values.remove(&node) {
            for variable in variables {
                if let Some(around) = scopes.assigned.get_mut(&variable) {
                    around.pop();
                    if around.is_empty() {
                        scopes.assigned.remove(&variable);
                    }
                }
            }
        }
    }

    /// The findings at the identifier `node`: a read of a variable in a
    /// function that an assignment of it creates.
    fn name(&mut self, root: Node, node: Node, scopes: &mut Scopes) {
        self.name_of_invoked(node, scopes);
        if scopes.assigned.is_empty() {
            return;
        }
        let Some(facts) = self.checker.typed_facts().expression(node).copied() else {
            return;
        };
        let (Some(symbol), Some(declared)) = (facts.symbol, facts.declared) else {
            return;
        };
        // (The outermost function that an assignment around creates.)
        let Some(&created) = scopes
            .assigned
            .get(
                &self
                    .checker
                    .get_export_symbol_of_value_symbol_if_exported(symbol),
            )
            .and_then(|around| around.first())
            .and_then(|&outermost| scopes.functions.get(outermost))
        else {
            return;
        };
        if self.is_narrowed(declared, facts.ty) {
            // Its own tests narrow the declared type it starts with.
            let held = self.checker.get_flow_type_of_reference_ex(
                node,
                declared,
                declared,
                created,
                node.flow_node(self.ast),
            );
            self.read(root, node, declared, facts.ty, held, &Held::Closure);
        }
    }

    /// The findings at the access `node`.
    fn access(&mut self, root: Node, node: Node, scopes: &mut Scopes) {
        let ast = self.ast;
        let Some(facts) = self.checker.typed_facts().expression(node).copied() else {
            return;
        };
        let Some(declared) = self.declared(node, &facts) else {
            return;
        };
        if !self.is_narrowed(declared, facts.ty) {
            return;
        }
        scopes.note_path(node, declared);
        if self.reported.contains(&node) {
            return;
        }
        if let Some(getter) = self.getter(node) {
            self.read(
                root,
                node,
                declared,
                facts.ty,
                declared,
                &Held::Getter(getter),
            );
        } else if self.is_element(node) {
            self.read(root, node, declared, facts.ty, declared, &Held::Element);
        } else if let Some(without) =
            self.predicates
                .without(self.checker, ast, root, node, declared)
        {
            self.read(root, node, declared, facts.ty, without, &Held::Predicate);
        }
    }

    /// The type of the access `node`, recorded with `facts`, before the
    /// flow walk narrowed it (as `function_type_rules` reads it).
    fn declared(&mut self, node: Node, facts: &ExpressionFacts) -> Option<TypeId> {
        // (A target that is only written reads nothing.)
        if get_assignment_target_kind(self.ast, node) == AssignmentKind::DEFINITE {
            return None;
        }
        match facts.symbol {
            Some(symbol) if facts.narrowed_inside => Some(self.checker.get_type_of_symbol(symbol)),
            _ => facts.declared,
        }
    }

    /// Whether a read of the type `declared` before the flow walk is
    /// narrowed to `ty`: to a type that does not hold every value of it
    /// (an optional chain's, or a property's not yet assigned, is wider), by
    /// the profile's relation (an instance of one class is none of another
    /// of its shape).
    /// One narrowed to `Function` is row `no-function-type`'s error.
    fn is_narrowed(&mut self, declared: TypeId, ty: TypeId) -> bool {
        if ty == declared
            || self.checker.is_error_type(ty)
            || self.checker.is_error_type(declared)
            || crate::function_type_rules::holds_function(self.checker, &mut self.functions, ty)
        {
            return false;
        }
        self.checker.ty(declared).flags.intersects(TypeFlags::ANY)
            || !self.checker.is_type_assignable_in_profile(declared, ty)
    }

    /// The finding of the read `node`, narrowed from `declared` to `ty`,
    /// which the rule holds at the type `held`, where its use needs more.
    fn read(
        &mut self,
        root: Node,
        node: Node,
        declared: TypeId,
        ty: TypeId,
        held: TypeId,
        by: &Held,
    ) {
        if held == ty || uses::accepts(self, self.ast, node, held, ty) {
            return;
        }
        self.note_receivers(node);
        let ast = self.ast;
        let start = get_token_pos_of_node(ast, node, root, false);
        let text = crate::quoting::quoted_source(ast, root, node);
        self.report(start, node.end(ast), &text, (held, ty), by, Read::Access);
    }

    /// The accesses below the reported read `node` are its path's.
    fn note_receivers(&mut self, node: Node) {
        let ast = self.ast;
        let mut at = node;
        while is_path_step(ast, at) {
            at = at.expression(ast);
            // (Noted before, with the accesses below it.)
            if is_access(ast, at) && !self.reported.insert(at) {
                return;
            }
        }
    }

    /// Reports the read of `text` in the range `start..end`, held by `by` at
    /// the first type and narrowed to the second.
    fn report(
        &mut self,
        start: i32,
        end: i32,
        text: &str,
        (held, ty): (TypeId, TypeId),
        by: &Held,
        read: Read,
    ) {
        let narrowed = crate::quoting::shortened(&self.checker.type_to_string(ty));
        let whole = if self.checker.ty(held).flags.intersects(TypeFlags::ANY) {
            "unknown".to_string()
        } else {
            crate::quoting::shortened(&self.checker.type_to_string(held))
        };
        let types =
            format!("TypeScript types it '{narrowed}' here, this language profile '{whole}'.");
        // (The read once, held where a second one cannot differ.)
        let bind = match read {
            Read::Access => format!(
                "read it once into a `const` before the test (`const value = {text};`), then test and use `value`"
            ),
            Read::Pattern => PATTERN_REPAIR.to_string(),
        };
        let (row, message, repair) = match by {
            Held::Getter(getter) => {
                let getter = self.checker.symbol_to_string(*getter);
                (
                    "getter-narrowing",
                    format!(
                        "'{text}' reads the getter '{getter}', which may give another value at each read, so no test or write narrows it: {types}"
                    ),
                    bind,
                )
            }
            Held::Element => (
                "stable-predicate-reference",
                format!("'{text}' reads an element, which no test or write narrows: {types}"),
                bind,
            ),
            Held::Predicate => (
                "stable-predicate-reference",
                format!(
                    "'{text}' reads a property that the call which tested it, or code after the test, may have changed, so the test does not narrow it: {types}"
                ),
                bind,
            ),
            Held::Closure => (
                "closure-assignment-extent",
                format!(
                    "'{text}' is read in a function that an assignment of '{text}' creates, and the function runs after the assignment, so no test before it narrows '{text}': {types}"
                ),
                CLOSURE_REPAIR.to_string(),
            ),
        };
        self.found.push(Finding {
            start,
            end,
            code: Stc::UnstableNarrowing,
            row,
            message,
            repair,
        });
    }

    /// The getter that the path of the access `node` goes through, the
    /// nearest to the read; each access asked once.
    fn getter(&mut self, node: Node) -> Option<SymbolId> {
        let ast = self.ast;
        let mut asked = Vec::new();
        let mut at = node;
        let below = loop {
            if is_access(ast, at) {
                if let Some(&known) = self.getters.get(&at) {
                    break known;
                }
                asked.push(at);
            } else if !is_path_step(ast, at) {
                break None;
            }
            at = at.expression(ast);
        };
        let mut found = below;
        for access in asked.into_iter().rev() {
            if let Some(own) = self.own_getter(access) {
                found = Some(own);
            }
            self.getters.insert(access, found);
        }
        found
    }

    /// The getter the access `node` itself reads.
    fn own_getter(&mut self, node: Node) -> Option<SymbolId> {
        let facts = self.checker.typed_facts();
        let member = facts.expression(node).and_then(|facts| facts.symbol)?;
        let receiver = facts
            .expression(skip_parentheses(self.ast, node.expression(self.ast)))
            .map(|facts| facts.ty);
        self.is_getter(receiver, member).then_some(member)
    }

    /// Whether the member `member`, read on a value of the type `receiver`,
    /// is a getter's: of an accessor's declaration (a `get`, an
    /// auto-accessor) in a class, an interface or a type, or in an object
    /// literal where the receiver is that literal's object (a spread of it
    /// copies the value). One of the global scope (`Map.size`) runs no code
    /// of the program and gives the same value until a call, which ends a
    /// path's narrowing (O-136): it is a property's.
    fn is_getter(&mut self, receiver: Option<TypeId>, member: SymbolId) -> bool {
        let key = (receiver.unwrap_or(TypeId::NIL), member);
        if let Some(&known) = self.accessors.get(&key) {
            return known;
        }
        let ast = self.ast;
        let holders: Vec<Node> = self
            .checker
            .sym(member)
            .declarations
            .iter()
            .filter(|declaration| {
                (declaration.kind(ast) == SyntaxKind::GetAccessor
                    || declaration.kind(ast) == SyntaxKind::PropertyDeclaration
                        && declaration
                            .modifier_flags(ast)
                            .intersects(ModifierFlags::ACCESSOR))
                    && !is_of_global_scope(ast, self.files, **declaration)
            })
            .map(|declaration| declaration.parent(ast))
            .collect();
        let getter = !holders.is_empty()
            && receiver.is_none_or(|receiver| self.holds_accessor(receiver, &holders));
        self.accessors.insert(key, getter);
        getter
    }

    /// Whether a value of `receiver` has the accessor that one of
    /// `holders` declares, and no copy of its value: a part of the type is
    /// no object literal's, or is the literal that declares it.
    fn holds_accessor(&mut self, receiver: TypeId, holders: &[Node]) -> bool {
        let mut pending = vec![receiver];
        let mut seen: FxHashSet<TypeId> = FxHashSet::default();
        while let Some(ty) = pending.pop() {
            if !seen.insert(ty) {
                continue;
            }
            let inner = parts(self.checker, ty);
            if !inner.is_empty() {
                pending.extend(inner);
                continue;
            }
            let data = self.checker.ty(ty);
            let symbol = data.symbol;
            // (A variable's literal is widened, which keeps its symbol
            // alone.)
            let literal = data
                .object_flags
                .intersects(ObjectFlags::OBJECT_LITERAL | ObjectFlags::OBJECT_REST_TYPE)
                || symbol.is_some()
                    && self
                        .checker
                        .sym(symbol)
                        .flags
                        .intersects(SymbolFlags::OBJECT_LITERAL);
            if !literal {
                return true;
            }
            if symbol.is_some()
                && self
                    .checker
                    .sym(symbol)
                    .declarations
                    .iter()
                    .any(|declaration| holders.contains(declaration))
            {
                return true;
            }
        }
        false
    }

    /// Whether the access `node` reads an element of an array or a tuple:
    /// by a key that names no property of it but an index.
    fn is_element(&mut self, node: Node) -> bool {
        let ast = self.ast;
        if node.kind(ast) != SyntaxKind::ElementAccessExpression {
            return false;
        }
        let (name, named) = self.checker.get_accessed_property_name(node);
        if named && crate::element_keys::array_index(ast.names.text(&name)).is_none() {
            return false;
        }
        let receiver = self
            .checker
            .typed_facts()
            .expression(skip_parentheses(ast, node.expression(ast)))
            .map(|facts| facts.ty);
        receiver.is_some_and(|receiver| self.holds_elements(receiver))
    }

    /// Whether a value of `ty` may be an array or a tuple.
    fn holds_elements(&mut self, ty: TypeId) -> bool {
        let mut pending = vec![ty];
        let mut seen: FxHashSet<TypeId> = FxHashSet::default();
        while let Some(ty) = pending.pop() {
            if !seen.insert(ty) {
                continue;
            }
            let apparent = self.checker.get_apparent_type_exported(ty);
            if self.checker.is_array_or_tuple_type(apparent) {
                return true;
            }
            pending.extend(parts(self.checker, apparent));
        }
        false
    }

    /// The findings of the destructuring of `value` by `pattern` (a binding
    /// pattern, or an assignment's): each element that TypeScript narrows
    /// as the read of the member it takes (`getFlowTypeOfDestructuring`),
    /// whose binding's type is inferred from it.
    fn pattern(&mut self, root: Node, pattern: Node, value: Node) {
        let ast = self.ast;
        let reads = crate::pattern_reads::reads(self.checker, ast, pattern, value);
        if reads.is_empty() {
            return;
        }
        let of_value = self.getter_of_value(value);
        // The getter each read's path goes through.
        let mut getters: Vec<Option<SymbolId>> = Vec::with_capacity(reads.len());
        for read in reads {
            let above = match read.above {
                Some(place) => getters.get(place).copied().flatten(),
                None => of_value,
            };
            let getter = read
                .member
                .filter(|&member| self.is_getter(Some(read.receiver), member))
                .or(above);
            getters.push(getter);
            if !self.is_narrowed(read.declared, read.narrowed) {
                continue;
            }
            let held = if let Some(getter) = getter {
                Some((read.declared, Held::Getter(getter)))
            } else if read.indexed && self.holds_elements(read.receiver) {
                Some((read.declared, Held::Element))
            } else {
                let reference = self.checker.get_synthetic_element_access(read.element);
                if reference.is_nil() {
                    continue;
                }
                self.predicates
                    .without(self.checker, ast, root, reference, read.declared)
                    .map(|without| (without, Held::Predicate))
            };
            let Some((held, by)) = held else {
                continue;
            };
            if held == read.narrowed
                || crate::pattern_reads::assigned(ast, read.element)
                    .is_some_and(|target| uses::target_takes(self.checker, ast, target, held))
            {
                continue;
            }
            let start = get_token_pos_of_node(ast, read.element, root, false);
            let text = crate::quoting::quoted_source(ast, root, read.element);
            let types = (held, read.narrowed);
            self.report(
                start,
                read.element.end(ast),
                &text,
                types,
                &by,
                Read::Pattern,
            );
        }
    }

    /// The getter that the path of the destructured value `value` goes
    /// through.
    fn getter_of_value(&mut self, value: Node) -> Option<SymbolId> {
        let value = skip_parentheses(self.ast, value);
        is_access(self.ast, value)
            .then(|| self.getter(value))
            .flatten()
    }

    /// The variables that the assignment target `target` assigns: a name,
    /// or those of a pattern.
    fn assigned_variables(&mut self, target: Node) -> Vec<SymbolId> {
        let ast = self.ast;
        let mut variables = Vec::new();
        let mut stack = vec![target];
        while let Some(node) = stack.pop() {
            if node.kind(ast) == SyntaxKind::Identifier {
                if get_assignment_target_kind(ast, node) != AssignmentKind::NONE {
                    let symbol = self.checker.get_resolved_symbol_or_nil(node);
                    if symbol.is_nil() {
                        continue;
                    }
                    let symbol = self
                        .checker
                        .get_export_symbol_of_value_symbol_if_exported(symbol);
                    if self
                        .checker
                        .sym(symbol)
                        .flags
                        .intersects(SymbolFlags::VARIABLE)
                    {
                        variables.push(symbol);
                    }
                }
                continue;
            }
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
        }
        variables
    }
}

/// Whether the runtime's global scope declares `declaration`: a file that is
/// neither the caller's nor a package's module.
fn is_of_global_scope(ast: &Ast, files: &Files<'_>, declaration: Node) -> bool {
    let file = get_source_file_of_node(ast, declaration);
    file.is_some() && !files.is_source(file) && !is_external_module(ast, file)
}

/// The members of a union's or an intersection's type `ty`; none of any
/// other.
fn parts(checker: &Checker<'_>, ty: TypeId) -> Vec<TypeId> {
    match &checker.ty(ty).data {
        TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
        TypeData::Intersection(intersection) => intersection.union_or_intersection.types.to_vec(),
        _ => Vec::new(),
    }
}

/// Whether `node` is a property or an element access.
fn is_access(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
    )
}

/// Whether `node` is a step of a path: an access, or what TypeScript reads
/// a reference through.
fn is_path_step(ast: &Ast, node: Node) -> bool {
    is_access(ast, node)
        || matches!(
            node.kind(ast),
            SyntaxKind::ParenthesizedExpression
                | SyntaxKind::NonNullExpression
                | SyntaxKind::SatisfiesExpression
        )
}

/// Whether the function `node` is called where it is written and its body is
/// in the flow around it, as the binder binds it: no `async` function or
/// generator, whose body runs apart.
fn is_run_in_place(ast: &Ast, node: Node) -> bool {
    get_immediately_invoked_function_expression(ast, node).is_some()
        && !node.modifier_flags(ast).intersects(ModifierFlags::ASYNC)
        && node.asterisk_token(ast).is_nil()
}

/// Whether `node`'s body runs later than where it is written: a function
/// not called there, or a class's field but a static one.
fn runs_later(ast: &Ast, node: Node) -> bool {
    if is_function_like(ast, node) {
        return !is_run_in_place(ast, node);
    }
    node.kind(ast) == SyntaxKind::PropertyDeclaration
        && !node.modifier_flags(ast).intersects(ModifierFlags::STATIC)
}
