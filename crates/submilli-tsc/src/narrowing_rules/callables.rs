//! The rows of O-39 that are about a call, STC0080 (D-989):
//!
//! - **`declared-never-calls`**: TypeScript ends the flow at a call whose
//!   signature is declared `never`, and reads the signature of a union of
//!   functions off one member, the first declared: whether a call by a
//!   `const g = b ? fail : loop` ends it depends on which of the two is
//!   annotated and written first. Here every function that the callee may
//!   hold, as its syntax shows it, is declared `never`.
//! - **`self-referencing-iife`**: TypeScript reads the body of a function
//!   expression that is called where it is written as code of the function
//!   around it, run once. One that names itself may run again, so what its
//!   body changes of the code around it (a variable it assigns, a property
//!   path narrowed before it) is not what the flow walk saw. One that
//!   changes nothing of the kind (recursion over its own parameters and
//!   variables, a `const` it reads) is TypeScript's.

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

use super::predicates::{PathKey, path_key};
use super::{Finding, Rules, Scopes, is_path_step};
use crate::ast::Ast;
use crate::diagnostic::Stc;
use crate::flow_walks::{FlowWalks, Visit, is_join};
use crate::prelude::{
    AssignmentKind, Checker, FlowFlags, Name, Node, SymbolFlags, SymbolId, SyntaxKind, TypeFlags,
    TypeId, for_each_return_statement, get_assignment_target_kind,
    get_immediately_invoked_function_expression, is_dotted_name, is_function_like,
};
use crate::scanner_util::get_token_pos_of_node;

/// The repair of a call that ends the flow by an inferred `never`.
const NEVER_REPAIR: &str = "annotate the function's return type (`: never`), or call it in a statement of its own, which does not end the code after it";
/// The repair of a named function expression called where it is written.
const INVOKED_REPAIR: &str = "declare the function in a statement of its own (`function visit() { … }`) and call it: TypeScript then reads its body as code that runs at each call";

/// The checker's flow queries the walks of the paths narrowed before a
/// function expression ask per program at most; past it a join keeps the
/// narrowing (the fail-safe).
const QUERIES: usize = 4096;

/// What a callee may hold that is not declared `never`.
#[derive(Clone, Copy)]
enum Inferred {
    /// This function, of no return type annotation.
    Function(Node),
    /// A value whose functions the syntax does not show.
    Unknown,
}

/// What the calls' rule has decided.
pub(super) struct NeverCalls {
    /// Of a callee's symbol, what it may hold that is not declared `never`.
    inferred: FxHashMap<SymbolId, Option<Inferred>>,
    /// The walks from a path's read to a narrowing before the function
    /// expression it is in.
    before: FlowWalks<(PathKey, Node)>,
}

impl Default for NeverCalls {
    fn default() -> Self {
        NeverCalls {
            inferred: FxHashMap::default(),
            before: FlowWalks::new(QUERIES),
        }
    }
}

/// A named function expression that is called where it is written, around
/// the walk.
pub(super) struct Invoked {
    pub(super) function: Node,
    name: Name,
    symbol: SymbolId,
    /// The functions around it ([`Scopes::functions`]).
    functions: usize,
    /// The first reference to it in it.
    reference: Option<Node>,
    /// The variables declared outside it that its body assigns, in its own
    /// flow, each where it first does.
    writes: Vec<(SymbolId, Node)>,
    written: FxHashSet<SymbolId>,
    /// The variables that its flow reads narrowed.
    narrowed: FxHashSet<SymbolId>,
    /// The property paths that its flow reads narrowed, with their types
    /// before.
    paths: Vec<(Node, TypeId)>,
}

impl Invoked {
    /// The function expression `node` where it has a name and is called
    /// where it is written, inside `functions` functions.
    pub(super) fn at(ast: &Ast, node: Node, functions: usize) -> Option<Self> {
        if node.kind(ast) != SyntaxKind::FunctionExpression
            || node.name(ast).is_nil()
            || !super::is_run_in_place(ast, node)
        {
            return None;
        }
        Some(Invoked {
            function: node,
            name: node.name(ast).text_name(ast),
            symbol: node.symbol(ast),
            functions,
            reference: None,
            writes: Vec::new(),
            written: FxHashSet::default(),
            narrowed: FxHashSet::default(),
            paths: Vec::new(),
        })
    }

    /// Whether `node` is in the function.
    fn holds(&self, ast: &Ast, node: Node) -> bool {
        node.pos(ast) >= self.function.pos(ast) && node.end(ast) <= self.function.end(ast)
    }
}

impl Scopes {
    /// Notes the read `node` of a property path narrowed from `declared`.
    pub(super) fn note_path(&mut self, node: Node, declared: TypeId) {
        if let Some(invoked) = self.invoked.last_mut()
            && invoked.functions == self.functions.len()
        {
            invoked.paths.push((node, declared));
        }
    }
}

impl Rules<'_, '_, '_> {
    /// Notes the identifier `node` with the function expressions called
    /// where they are written around it.
    pub(super) fn name_of_invoked(&mut self, node: Node, scopes: &mut Scopes) {
        if scopes.invoked.is_empty() {
            return;
        }
        let ast = self.ast;
        let written = get_assignment_target_kind(ast, node) != AssignmentKind::NONE;
        let facts = self.checker.typed_facts().expression(node).copied();
        let symbol = facts.and_then(|facts| facts.symbol).or_else(|| {
            written
                .then(|| self.checker.get_resolved_symbol_or_nil(node))
                .filter(|symbol| symbol.is_some())
        });
        let Some(symbol) = symbol else {
            return;
        };
        let name = node.text_name(ast);
        for invoked in scopes.invoked.iter_mut().rev() {
            if invoked.name == name && invoked.symbol == symbol {
                invoked.reference.get_or_insert(node);
                return;
            }
        }
        let data = self.checker.sym(symbol);
        let declaration = data.value_declaration;
        if !data.flags.intersects(SymbolFlags::VARIABLE) || declaration.is_nil() {
            return;
        }
        let narrowed = facts.is_some_and(|facts| {
            facts
                .declared
                .is_some_and(|declared| self.is_narrowed(declared, facts.ty))
        });
        if !written && !narrowed {
            return;
        }
        for invoked in scopes.invoked.iter_mut().rev() {
            // (Of a variable another function assigns, no function's read
            // is narrowed, O-127.)
            if invoked.functions != scopes.functions.len() || invoked.holds(ast, declaration) {
                break;
            }
            if narrowed {
                invoked.narrowed.insert(symbol);
            }
            if written && invoked.written.insert(symbol) {
                invoked.writes.push((symbol, node));
            }
        }
    }

    /// The walk leaves the function expression `invoked`: its finding, at
    /// the first reference to it in it, where its body changes what the
    /// flow walk read as one run of it.
    pub(super) fn invoked(&mut self, root: Node, invoked: Invoked, scopes: &mut Scopes) {
        let ast = self.ast;
        let changed = invoked.reference.and_then(|reference| {
            let written = invoked
                .writes
                .iter()
                .find(|(symbol, _)| {
                    invoked.narrowed.contains(symbol) || self.is_narrowable(*symbol)
                })
                .map(|&(_, at)| at);
            let changed = written.or_else(|| {
                invoked
                    .paths
                    .iter()
                    .find(|&&(read, declared)| self.narrowed_before(&invoked, read, declared))
                    .map(|&(read, _)| read)
            })?;
            Some((reference, changed))
        });
        if let Some((reference, changed)) = changed {
            let name = crate::quoting::quoted_source(ast, root, reference);
            let text = crate::quoting::quoted_source(ast, root, changed);
            self.found.push(Finding {
                start: get_token_pos_of_node(ast, reference, root, false),
                end: reference.end(ast),
                code: Stc::CallFlow,
                row: "self-referencing-iife",
                message: format!(
                    "'{name}' names the function it is in, which is called where it is written and uses '{text}' of the code around it: TypeScript reads such a body as run once, so what it narrows '{text}' to does not hold when '{name}' runs again."
                ),
                repair: INVOKED_REPAIR.to_string(),
            });
        }
        // (Its paths are its caller's flow's too.)
        for (read, declared) in invoked.paths {
            scopes.note_path(read, declared);
        }
    }

    /// Whether TypeScript narrows the variable `symbol` at an assignment or
    /// a test whatever it is: a union (`boolean` too), an `unknown`, a type
    /// parameter's, or one typed by its assignments.
    fn is_narrowable(&mut self, symbol: SymbolId) -> bool {
        let ty = self.checker.get_type_of_symbol(symbol);
        self.checker.ty(ty).flags.intersects(
            TypeFlags::UNION
                | TypeFlags::BOOLEAN
                | TypeFlags::UNKNOWN
                | TypeFlags::ANY
                | TypeFlags::INSTANTIABLE,
        )
    }

    /// Whether the narrowing of the path `read`, of the type `declared`
    /// before it, comes from before the function expression `invoked`,
    /// which reads it.
    fn narrowed_before(&mut self, invoked: &Invoked, read: Node, declared: TypeId) -> bool {
        let ast = self.ast;
        let mut base = read;
        while is_path_step(ast, base) {
            base = base.expression(ast);
        }
        // (A `this` is the function's own.)
        if base.kind(ast) != SyntaxKind::Identifier {
            return false;
        }
        let symbol = self.checker.get_resolved_symbol_or_nil(base);
        if symbol.is_nil() {
            return false;
        }
        let declaration = self.checker.sym(symbol).value_declaration;
        if declaration.is_some() && invoked.holds(ast, declaration) {
            return false;
        }
        let Some(reads) = self.checker.hook_path_reads(read, declared) else {
            return false;
        };
        let checker = &mut *self.checker;
        let key = path_key(checker, ast, read, declared).map(|key| (key, invoked.function));
        self.never
            .before
            .reaches(ast, read.flow_node(ast), key, &mut |walks, at| {
                let data = at.data;
                if data.flags.intersects(FlowFlags::ASSIGNMENT)
                    && data.node.is_some()
                    && (checker.is_matching_reference(read, data.node)
                        || checker.contains_matching_reference(read, data.node))
                    || checker.path_narrowing_ends_at(read, &reads, data).is_some()
                {
                    return Visit::Stop;
                }
                let outside = data.node.is_some() && !invoked.holds(ast, data.node);
                if !outside && !(at.exact && !at.first && is_join(data)) {
                    return Visit::Past;
                }
                let undone = walks.take_query()
                    && checker.get_flow_type_of_reference_ex(
                        read,
                        declared,
                        declared,
                        Node::NIL,
                        at.flow,
                    ) == declared;
                match (undone, outside) {
                    (true, _) => Visit::Stop,
                    (false, true) => Visit::Found,
                    (false, false) => Visit::Past,
                }
            })
    }

    /// The finding at the call `node`, an operand of a comma, that ends the
    /// flow where a function its callee may hold is not declared `never`.
    /// (TypeScript asks of a call that is a statement for a callee of a
    /// written type, whose `never` is declared.)
    pub(super) fn never_call(&mut self, root: Node, node: Node) {
        let ast = self.ast;
        let parent = node.parent(ast);
        let callee = node.expression(ast);
        if parent.kind(ast) != SyntaxKind::BinaryExpression
            || parent.operator_token(ast).kind(ast) != SyntaxKind::CommaToken
            || !is_dotted_name(ast, callee)
        {
            return;
        }
        let signature = self.checker.get_effects_signature(node);
        if signature.is_nil() {
            return;
        }
        let returned = self.checker.get_return_type_of_signature(signature);
        if !self.checker.ty(returned).flags.intersects(TypeFlags::NEVER) {
            return;
        }
        let Some(function) = self.inferred_never(callee) else {
            return;
        };
        let text = crate::quoting::quoted_source(ast, root, callee);
        let named = match function {
            Inferred::Function(function) => function_name(ast, function),
            Inferred::Unknown => None,
        };
        let named = named.map_or_else(|| "a function".to_string(), |name| format!("'{name}'"));
        self.found.push(Finding {
            start: get_token_pos_of_node(ast, node, root, false),
            end: node.end(ast),
            code: Stc::CallFlow,
            row: "declared-never-calls",
            message: format!(
                "The call of '{text}' ends the code after it, but it may call {named}, whose return type 'never' is inferred: in this language profile only a call of functions declared ': never' does."
            ),
            repair: NEVER_REPAIR.to_string(),
        });
    }

    /// What the callee `callee` may hold that is not declared `never`, as
    /// its syntax shows it.
    fn inferred_never(&mut self, callee: Node) -> Option<Inferred> {
        let symbol = self.checker.get_resolved_symbol_or_nil(callee);
        if symbol.is_some()
            && let Some(&known) = self.never.inferred.get(&symbol)
        {
            return known;
        }
        let found = held_functions(self.checker, self.ast, callee);
        if symbol.is_some() {
            self.never.inferred.insert(symbol, found);
        }
        found
    }
}

/// The first function of no return type annotation that the expression
/// `callee` may hold, as its syntax shows it: through the initializers of
/// the variables and the properties of no type annotation it names, the
/// branches of a conditional and a logical operator, and the values a
/// function of no annotation that it calls returns. What has a written type
/// holds functions of that type. What the walk does not follow (an element
/// of a pattern or an array, a generic function's result) may hold any: the
/// fail-safe.
fn held_functions(checker: &mut Checker<'_>, ast: &Ast, callee: Node) -> Option<Inferred> {
    // Each node once: the walk is as long as the declarations it reaches.
    let mut seen: FxHashSet<Node> = FxHashSet::default();
    let mut stack = vec![callee];
    while let Some(node) = stack.pop() {
        if !seen.insert(node) {
            continue;
        }
        match node.kind(ast) {
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::SatisfiesExpression => stack.push(node.expression(ast)),
            SyntaxKind::ConditionalExpression => {
                stack.push(node.when_true(ast));
                stack.push(node.when_false(ast));
            }
            SyntaxKind::BinaryExpression => match node.operator_token(ast).kind(ast) {
                SyntaxKind::BarBarToken
                | SyntaxKind::AmpersandAmpersandToken
                | SyntaxKind::QuestionQuestionToken => {
                    stack.push(node.left(ast));
                    stack.push(node.right(ast));
                }
                SyntaxKind::CommaToken | SyntaxKind::EqualsToken => stack.push(node.right(ast)),
                _ => return Some(Inferred::Unknown),
            },
            SyntaxKind::Identifier
            | SyntaxKind::PropertyAccessExpression
            | SyntaxKind::ElementAccessExpression => {
                let declarations = declarations(checker, node);
                if declarations.is_empty() && !is_undefined(checker, node) {
                    return Some(Inferred::Unknown);
                }
                stack.extend(declarations);
            }
            SyntaxKind::VariableDeclaration
            | SyntaxKind::PropertyDeclaration
            | SyntaxKind::PropertyAssignment => {
                if node.type_(ast).is_some() {
                    continue;
                }
                let initializer = node.initializer(ast);
                if initializer.is_nil() {
                    return Some(Inferred::Unknown);
                }
                stack.push(initializer);
            }
            SyntaxKind::ShorthandPropertyAssignment => {
                let symbol = checker.get_shorthand_assignment_value_symbol(node);
                if symbol.is_nil() {
                    return Some(Inferred::Unknown);
                }
                stack.extend(checker.sym(symbol).declarations.iter().copied());
            }
            SyntaxKind::FunctionDeclaration
            | SyntaxKind::FunctionExpression
            | SyntaxKind::ArrowFunction
            | SyntaxKind::MethodDeclaration => {
                if node.type_(ast).is_nil() {
                    return Some(Inferred::Function(node));
                }
            }
            SyntaxKind::CallExpression => match returned_by(checker, ast, node) {
                Some(values) => stack.extend(values),
                None => return Some(Inferred::Unknown),
            },
            // (What a type declares, and what is no function.)
            SyntaxKind::PropertySignature
            | SyntaxKind::MethodSignature
            | SyntaxKind::Parameter
            | SyntaxKind::GetAccessor
                if node.type_(ast).is_some() => {}
            SyntaxKind::NullKeyword | SyntaxKind::AsExpression => {}
            _ => return Some(Inferred::Unknown),
        }
    }
    None
}

/// The declarations of what the name or the access `node` names, an
/// import's of what it imports.
fn declarations(checker: &mut Checker<'_>, node: Node) -> Vec<Node> {
    let symbol = checker
        .typed_facts()
        .expression(node)
        .and_then(|facts| facts.symbol);
    let symbol = match symbol {
        Some(symbol) => symbol,
        None => checker.get_resolved_symbol_or_nil(node),
    };
    if symbol.is_nil() {
        return Vec::new();
    }
    let symbol = checker.resolve_symbol(symbol);
    if symbol.is_nil() {
        return Vec::new();
    }
    checker.sym(symbol).declarations.to_vec()
}

/// Whether `node` is the value `undefined`.
fn is_undefined(checker: &Checker<'_>, node: Node) -> bool {
    checker
        .typed_facts()
        .expression(node)
        .is_some_and(|facts| checker.ty(facts.ty).flags.intersects(TypeFlags::UNDEFINED))
}

/// The values that the function the call `call` calls returns; none where
/// its return type is written; `None` where the syntax does not show them:
/// of a generic function's or a generic type's member, whose written type
/// is what the call gives it.
fn returned_by(checker: &Checker<'_>, ast: &Ast, call: Node) -> Option<Vec<Node>> {
    let signature = checker
        .typed_facts()
        .expression(call)
        .and_then(|facts| facts.signature)?;
    let signature = checker.sig(signature);
    let function = signature.declaration;
    if signature.target.is_some() || function.is_nil() || !is_function_like(ast, function) {
        return None;
    }
    if function.type_(ast).is_some() {
        return Some(Vec::new());
    }
    let body = function.body(ast);
    if body.is_nil() {
        return None;
    }
    if body.kind(ast) != SyntaxKind::Block {
        return Some(vec![body]);
    }
    let mut returned = Vec::new();
    for_each_return_statement(ast, body, |statement| {
        let value = statement.expression(ast);
        if value.is_some() {
            returned.push(value);
        }
        false
    });
    Some(returned)
}

/// The name of the function `function`: its own, or that of the variable
/// or the property it initializes.
fn function_name(ast: &Ast, function: Node) -> Option<String> {
    let own = function.name(ast);
    let name = if own.is_some() {
        own
    } else {
        let parent = function.parent(ast);
        match parent.kind(ast) {
            SyntaxKind::VariableDeclaration
            | SyntaxKind::PropertyAssignment
            | SyntaxKind::PropertyDeclaration => parent.name(ast),
            _ => return None,
        }
    };
    (name.kind(ast) == SyntaxKind::Identifier).then(|| crate::sources::text_of(name.text(ast)))
}
