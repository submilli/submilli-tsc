//! The note of a narrowing that a row refused (PRF-005, D-954): rows
//! `narrowing-across-calls` (O-127, with `captured-reassignment`, O-36),
//! `narrowing-across-own-calls` (O-132) and `path-narrowing-across-calls`
//! (O-136, PRF-025) give a read the declared type
//! where TypeScript's narrowing may not hold at run time, so a read that
//! needed it is an error of the pin's code (a member the declared type
//! lacks, a value that may be `null`, an assignment). The checker records
//! each refused read with its cause (`Checker::refused_narrowings`); a
//! diagnostic in the statement of such a read gets a note per variable:
//! why its narrowing does not hold, and the rows' repair, to read the
//! value into a `const` and narrow that, with the location of the cause
//! (the other function's write, the call, the write through another
//! reference) as a related one.
//!
//! The rows of PRF-026 widen a read the same way and are noted too:
//! `case-test-assignment` (O-187), `coalesce-condition-narrowing` (O-128)
//! and `loop-incomplete-narrowing` (O-130) (I-843). A read whose value a
//! `const` holds is noted where that `const` is read un-narrowed
//! (`reached_reads`), as its error is there.
//!
//! Two rows of PRF-027 give a read another type than TypeScript's and are
//! noted the same way: `evolving-variable-fallback` (O-186), a read of a
//! variable of no written type that is `unknown`, and `brand-member`
//! (O-135), a read of a member no branded primitive has, `undefined`, and
//! each read of a variable a pattern binds to one (`note_pattern_reads`).

use submilli_front_end::compiler_error::CompilerFailure;

use rustc_hash::{FxHashMap, FxHashSet};

use super::Hinter;
use super::rank::count;
use crate::ast::Ast;
use crate::diagnostic::{Help, Related};
use crate::frontend::diagnosticwriter::FileLike;
use crate::prelude::{
    Checker, Node, NodeFlags, RefusedNarrowing, SymbolId, SyntaxKind, TypeFlags, TypeId,
    is_function_like_kind, is_statement, is_string_or_numeric_literal_like, is_synthetic_node,
};
use crate::program::Program;
use crate::sources::text_of;

/// Notes the reads that a loop widened in a way that only the order of
/// TypeScript's own check tells: `grown` are reads whose walk met such a loop
/// (`Checker::settle_walk_notes`), and where a diagnostic of `reported` is in
/// the function of one, or in its file where it is in none, such a check of
/// the program is made again, once, for the reads there
/// (`Checker::note_reads_by_order`).
pub(super) fn note_reads_by_order(
    program: &Program,
    checker: &mut Checker<'_>,
    grown: &[Node],
    reported: &[crate::prelude::Diagnostic],
) {
    let ast = program.ast();
    let holders: FxHashSet<Node> = grown.iter().map(|&read| holder_of(ast, read)).collect();
    let mut asked: Vec<Node> = Vec::new();
    for &holder in &holders {
        let file = crate::ast::get_source_file_of_node(ast, holder);
        let holds_one = reported.iter().any(|diagnostic| {
            diagnostic.file == file
                && holder.pos(ast) <= diagnostic.pos
                && diagnostic.end <= holder.end(ast)
        });
        if holds_one {
            reads_in(ast, holder, &mut asked);
        }
    }
    asked.sort_unstable();
    let asked_files: FxHashSet<Node> = asked
        .iter()
        .map(|&read| crate::ast::get_source_file_of_node(ast, read))
        .collect();
    let files: Vec<Node> = program
        .files
        .iter()
        .map(|file| file.root)
        .filter(|&file| {
            !crate::ast::with_source_file_info(ast, file, |info| info.is_declaration_file)
        })
        .collect();
    let last = files.iter().rposition(|file| asked_files.contains(file));
    if let Some(checked) = last.and_then(|last| files.get(..=last)) {
        checker.note_reads_by_order(&asked, checked);
    }
}

/// The function `node` is in, its file where it is in none.
fn holder_of(ast: &Ast, node: Node) -> Node {
    let function = crate::ast::get_containing_function(ast, node);
    if function.is_some() {
        function
    } else {
        crate::ast::get_source_file_of_node(ast, node)
    }
}

/// Adds the names and accesses in `holder` to `reads`, but for those in a
/// function within it: one walk, by an explicit stack.
fn reads_in(ast: &Ast, holder: Node, reads: &mut Vec<Node>) {
    let mut stack = vec![holder];
    while let Some(node) = stack.pop() {
        if node != holder && crate::ast::is_function_like(ast, node) {
            continue;
        }
        if matches!(
            node.kind(ast),
            SyntaxKind::Identifier
                | SyntaxKind::PropertyAccessExpression
                | SyntaxKind::ElementAccessExpression
        ) {
            reads.push(node);
        }
        node.for_each_child(ast, |child| {
            stack.push(child);
            false
        });
    }
}

/// Notes the reads of each variable that a pattern binds to a brand's
/// phantom member (`tag` of `({ tag }: Id) => tag`) as the pattern's own
/// read is noted: the type a diagnostic there reports is that read's. One
/// walk of each file that holds such a pattern, by an explicit stack.
pub(super) fn note_pattern_reads(ast: &Ast, checker: &mut Checker<'_>) {
    let mut bound: FxHashMap<Node, FxHashSet<SymbolId>> = FxHashMap::default();
    for (&read, cause) in &checker.refused_narrowings {
        let element = read.parent(ast);
        if matches!(cause, RefusedNarrowing::BrandMember)
            && element.kind(ast) == SyntaxKind::BindingElement
            && element.name(ast).kind(ast) == SyntaxKind::Identifier
        {
            bound
                .entry(crate::ast::get_source_file_of_node(ast, read))
                .or_default()
                .insert(element.symbol(ast));
        }
    }
    let mut reads = Vec::new();
    for (root, symbols) in &bound {
        let mut stack = vec![*root];
        while let Some(node) = stack.pop() {
            if node.kind(ast) == SyntaxKind::Identifier
                && checker
                    .typed_facts()
                    .expression(node)
                    .and_then(|facts| facts.symbol)
                    .is_some_and(|symbol| symbols.contains(&symbol))
            {
                reads.push(node);
            }
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
        }
    }
    for read in reads {
        checker
            .refused_narrowings
            .entry(read)
            .or_insert(RefusedNarrowing::BrandMember);
    }
}

/// A place where the value of the refused read `read` is.
#[derive(Clone, Copy)]
struct Reached {
    /// The refused read, a read of the `const` that holds its value, or a
    /// call that returns it.
    at: Node,
    read: Node,
    /// Whether `at` reads a `const` that holds the value.
    held: bool,
    /// The last call, of a function of no written return type, that
    /// returned the value on its way to `at`.
    call: Option<Node>,
}

impl Reached {
    const fn read(read: Node) -> Reached {
        Reached {
            at: read,
            read,
            held: false,
            call: None,
        }
    }
}

/// Where the values of the refused reads are read again. The reads of the
/// `const`s that hold one (`const k = o.v`, `const { v } = o`, `const { v:
/// k } = o`): where the type of such a read is the `const`'s, no test of the
/// `const` narrowed it, so an error there is of the narrowing the first read
/// did not hold (I-839). And, of a parameter whose default an assignment may
/// undo, the calls of the functions that return it with no return type of
/// their own, through others that return such a call (I-880): the
/// `undefined` is in the call's type. One walk of each file that holds a
/// value so passed on, by an explicit stack; each place once.
fn reached_reads(ast: &Ast, checker: &mut Checker<'_>) -> Vec<Reached> {
    let mut work: Vec<Reached> = checker
        .refused_narrowings
        .iter()
        .filter(|(_, cause)| !matches!(cause, RefusedNarrowing::BrandMember))
        .map(|(&read, _)| Reached::read(read))
        .collect();
    // (By place, so that the first read of a call that returns two is the
    // same in every run.)
    work.sort_unstable_by_key(|value| std::cmp::Reverse((value.read.pos(ast), value.read.0)));
    let mut uses: FxHashMap<Node, FxHashMap<Node, Vec<Node>>> = FxHashMap::default();
    let mut seen: FxHashSet<Node> = FxHashSet::default();
    // (By file: the functions whose calls are reached.)
    let mut called: FxHashSet<(Node, Node)> = FxHashSet::default();
    let mut reached = Vec::new();
    while let Some(value) = work.pop() {
        let mut next = Vec::new();
        if !value.held
            && let Some(declaration) = holding_const(ast, value.at)
        {
            let declared = checker.get_type_of_symbol(declaration.symbol(ast));
            for &at in uses_of(ast, checker, &mut uses, value.read, declaration) {
                if at.kind(ast) == SyntaxKind::Identifier
                    && checker
                        .typed_facts()
                        .expression(at)
                        .is_some_and(|facts| facts.ty == declared)
                {
                    next.push(Reached {
                        at,
                        held: true,
                        ..value
                    });
                }
            }
        }
        if matches!(
            checker.refused_narrowings.get(&value.read),
            Some(RefusedNarrowing::DefaultUndone { .. })
        ) && gives_undefined(checker, ast, value.at)
            && let Some(function) = returning_function(ast, value.at)
            && called.insert((
                crate::ast::get_source_file_of_node(ast, value.read),
                function,
            ))
        {
            for &at in uses_of(ast, checker, &mut uses, value.read, function) {
                if at.kind(ast) == SyntaxKind::CallExpression && gives_undefined(checker, ast, at) {
                    next.push(Reached {
                        at,
                        read: value.read,
                        held: false,
                        call: Some(at),
                    });
                }
            }
        }
        work.extend(next.into_iter().filter(|value| seen.insert(value.at)));
        if value.at != value.read {
            reached.push(value);
        }
    }
    reached
}

/// The identifiers that read what `declaration` declares and the calls whose
/// callee it is, in the file of `read`, whose uses are gathered into `uses`
/// once.
fn uses_of<'u>(
    ast: &Ast,
    checker: &Checker<'_>,
    uses: &'u mut FxHashMap<Node, FxHashMap<Node, Vec<Node>>>,
    read: Node,
    declaration: Node,
) -> &'u [Node] {
    let root = crate::ast::get_source_file_of_node(ast, read);
    let of_file = uses.entry(root).or_insert_with(|| {
        let mut gathered: FxHashMap<Node, Vec<Node>> = FxHashMap::default();
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            let named = match node.kind(ast) {
                SyntaxKind::Identifier => node,
                SyntaxKind::CallExpression => node.expression(ast),
                _ => Node::NIL,
            };
            if named.is_some()
                && let Some(symbol) = checker
                    .typed_facts()
                    .expression(named)
                    .and_then(|facts| facts.symbol)
            {
                let declaration = checker.sym(symbol).value_declaration;
                gathered.entry(declaration).or_default().push(node);
            }
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
        }
        gathered
    });
    of_file.get(&declaration).map_or(&[], Vec::as_slice)
}

/// The declaration by which a call names the function of no written return
/// type that returns the value of `value` as its own: a function's or a
/// method's, or that of the variable or the property which an arrow or a
/// function expression initializes.
fn returning_function(ast: &Ast, value: Node) -> Option<Node> {
    let mut at = value;
    let function = loop {
        let parent = at.parent(ast);
        match parent.kind(ast) {
            SyntaxKind::ParenthesizedExpression | SyntaxKind::SatisfiesExpression => {}
            SyntaxKind::ConditionalExpression if parent.condition(ast) != at => {}
            SyntaxKind::BinaryExpression
                if matches!(
                    parent.operator_token(ast).kind(ast),
                    SyntaxKind::AmpersandAmpersandToken
                        | SyntaxKind::BarBarToken
                        | SyntaxKind::QuestionQuestionToken
                        | SyntaxKind::CommaToken
                ) && parent.right(ast) == at => {}
            SyntaxKind::ArrowFunction if parent.body(ast) == at => break parent,
            SyntaxKind::ReturnStatement => {
                break crate::ast::get_containing_function(ast, parent);
            }
            _ => return None,
        }
        at = parent;
    };
    if function.is_nil() || function.type_(ast).is_some() {
        return None;
    }
    match function.kind(ast) {
        SyntaxKind::FunctionDeclaration | SyntaxKind::MethodDeclaration => Some(function),
        SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression => {
            let mut held = function;
            while held.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
                held = held.parent(ast);
            }
            let holder = held.parent(ast);
            match holder.kind(ast) {
                SyntaxKind::VariableDeclaration | SyntaxKind::PropertyDeclaration
                    if holder.type_(ast).is_nil() =>
                {
                    Some(holder)
                }
                SyntaxKind::PropertyAssignment => Some(holder),
                _ => None,
            }
        }
        _ => None,
    }
}

/// The declaration of the `const` that the read `read` gives its value and
/// its type: a variable's with no annotation, or a pattern's element with
/// no default.
fn holding_const(ast: &Ast, read: Node) -> Option<Node> {
    let mut value = read;
    let mut parent = read.parent(ast);
    while parent.kind(ast) == SyntaxKind::ParenthesizedExpression {
        value = parent;
        parent = parent.parent(ast);
    }
    let holds = match parent.kind(ast) {
        SyntaxKind::VariableDeclaration => {
            parent.initializer(ast) == value && parent.type_(ast).is_nil()
        }
        SyntaxKind::BindingElement => {
            parent.initializer(ast).is_nil()
                && crate::ast::get_root_declaration(ast, parent).kind(ast)
                    == SyntaxKind::VariableDeclaration
        }
        _ => false,
    };
    (holds
        && parent.name(ast).kind(ast) == SyntaxKind::Identifier
        && crate::ast::get_combined_node_flags(ast, parent).intersects(NodeFlags::CONST))
    .then_some(parent)
}

/// A refused read as the notes of a statement name it.
struct RefusedRead {
    /// The read in the statement, or a read of the `const` that holds it.
    at: Node,
    cause: RefusedNarrowing,
    /// The refused read's source text.
    name: String,
    /// The `const` that holds its value, where `at` reads that.
    held_by: Option<String>,
    /// The call that returned its value, where one did on its way to `at`.
    returned_by: Option<String>,
}

impl RefusedRead {
    /// Whether `at` is not the refused read itself.
    const fn is_elsewhere(&self) -> bool {
        self.held_by.is_some() || self.returned_by.is_some()
    }
}

/// The refused reads of a program, by the statement that holds each.
pub(super) struct Refused {
    by_statement: FxHashMap<Node, Vec<RefusedRead>>,
    /// The source files that hold one.
    files: FxHashSet<Node>,
}

/// The pin's errors of a member that a type lacks: TS2339, and TS2551 with a
/// name like it.
const NO_PROPERTY: [i32; 2] = [2339, 2551];

/// Whether the check typed the read `read` as neither `undefined`, on some
/// way, nor `never` (a read no value reaches): its error is of the value it
/// has. A read of no type of its own (a pattern's name) has none.
fn has_a_value(checker: &Checker<'_>, read: Node) -> bool {
    checker.typed_facts().expression(read).is_some_and(|facts| {
        !checker.maybe_type_of_kind(facts.ty, TypeFlags::UNDEFINED)
            && !checker.ty(facts.ty).flags.intersects(TypeFlags::NEVER)
    })
}

/// Whether the `undefined` that an earlier assignment may have stored in
/// the parameter with a default that `read` reads is in the read's type and
/// goes on to its use: a test or an assignment in the reading function may
/// have left another type, or `undefined` alone, and `!`, a fallback, a
/// comparison and `typeof` take it.
fn gives_undefined(checker: &Checker<'_>, ast: &Ast, read: Node) -> bool {
    let is_beside = checker.typed_facts().expression(read).is_some_and(|facts| {
        checker.maybe_type_of_kind(facts.ty, TypeFlags::UNDEFINED)
            && !checker.ty(facts.ty).flags.intersects(TypeFlags::UNDEFINED)
    });
    let mut at = read;
    while at.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
        at = at.parent(ast);
    }
    let user = at.parent(ast);
    is_beside
        && match user.kind(ast) {
            SyntaxKind::NonNullExpression | SyntaxKind::TypeOfExpression => false,
            SyntaxKind::BinaryExpression => match user.operator_token(ast).kind(ast) {
                SyntaxKind::QuestionQuestionToken | SyntaxKind::BarBarToken => user.left(ast) != at,
                SyntaxKind::EqualsEqualsToken
                | SyntaxKind::EqualsEqualsEqualsToken
                | SyntaxKind::ExclamationEqualsToken
                | SyntaxKind::ExclamationEqualsEqualsToken => false,
                _ => true,
            },
            _ => true,
        }
}

/// The innermost statement that holds `node` in its function, or the
/// field declaration or arrow function's expression body that does (`None`
/// if none: a read in a parameter's default).
fn statement_of(ast: &Ast, node: Node) -> Option<Node> {
    let mut at = node;
    while at.is_some() {
        if is_statement(ast, at) || at.kind(ast) == SyntaxKind::PropertyDeclaration {
            return Some(at);
        }
        let parent = at.parent(ast);
        if parent.kind(ast) == SyntaxKind::ArrowFunction && parent.body(ast) == at {
            return Some(at);
        }
        if is_function_like_kind(at.kind(ast)) {
            return None;
        }
        at = parent;
    }
    None
}

/// Whether an error at `node` may be of the value of `read` in the same
/// statement: `node` holds the read, or is the name, the target or the
/// member that takes the read's own value (`z` of `const z = c ? k : 0`,
/// `b` of `{ b: k }`, `length` of `k.length`), not where another operand,
/// member or argument is (`a` of `{ a: 1, b: k }`, `f` of `f(k)`).
fn is_of_the_value(ast: &Ast, node: Node, read: Node) -> bool {
    let holds = |outer: Node, inner: Node| {
        outer.is_some() && outer.pos(ast) <= inner.pos(ast) && inner.end(ast) <= outer.end(ast)
    };
    if holds(node, read) {
        return true;
    }
    let mut child = read;
    loop {
        let parent = child.parent(ast);
        let taker = match parent.kind(ast) {
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::AsExpression
            | SyntaxKind::TypeAssertionExpression
            | SyntaxKind::SatisfiesExpression => {
                child = parent;
                continue;
            }
            SyntaxKind::ConditionalExpression if parent.condition(ast) != child => {
                child = parent;
                continue;
            }
            SyntaxKind::BinaryExpression => match parent.operator_token(ast).kind(ast) {
                SyntaxKind::AmpersandAmpersandToken
                | SyntaxKind::BarBarToken
                | SyntaxKind::QuestionQuestionToken
                | SyntaxKind::CommaToken => {
                    child = parent;
                    continue;
                }
                _ => parent.left(ast),
            },
            SyntaxKind::VariableDeclaration
            | SyntaxKind::PropertyDeclaration
            | SyntaxKind::PropertyAssignment
            | SyntaxKind::PropertyAccessExpression => parent.name(ast),
            _ => return false,
        };
        return holds(taker, node);
    }
}

/// The reads of a `const` that holds a refused read's value that a
/// statement's diagnostics are asked about.
const HELD_READS: usize = 8;

/// The longest source text of a refused read that a note names.
const NAMED_TEXT: usize = 60;

/// How a note names the refused read `read`, a variable or a property
/// path: its source text (`source_text`), or where it has none that a note
/// quotes (a destructuring's synthetic access, a long path, one on lines
/// of its own) its steps (`step_text`) after the nearest object that has
/// one (`o.v` of `const { v } = o`, `o.a.v` of `o\n.a\n.v`), or after `…`
/// past [`NAMED_TEXT`] steps or at an object that is no access; `None` for
/// another.
pub(super) fn read_text(ast: &Ast, read: Node) -> Option<String> {
    if let Some(text) = source_text(ast, read) {
        return Some(text);
    }
    let mut steps = vec![step_text(ast, read)?];
    let mut at = object_of(ast, read);
    let root = loop {
        if let Some(text) = source_text(ast, at) {
            break text;
        }
        if steps.len() >= NAMED_TEXT {
            break "…".to_string();
        }
        match step_text(ast, at) {
            Some(step) => steps.push(step),
            None => break "…".to_string(),
        }
        at = object_of(ast, at);
    };
    steps.reverse();
    Some(format!("{root}{}", steps.concat()))
}

/// The object of the step `step` (an access's expression, a qualified
/// name's left).
fn object_of(ast: &Ast, step: Node) -> Node {
    if step.kind(ast) == SyntaxKind::QualifiedName {
        step.left(ast)
    } else {
        step.expression(ast)
    }
}

/// A step of a path as a note writes it: `.v` (an identifier, a private
/// name, a qualified name's right), `["a-b"]` (a literal key that is no
/// identifier), `[k]` (a key of no literal, by its text, `[…]` where it
/// has none on one line), each name or key cut (`cut`); `None` for a node
/// that is no step.
fn step_text(ast: &Ast, step: Node) -> Option<String> {
    let name = match step.kind(ast) {
        SyntaxKind::PropertyAccessExpression => text_of(step.name(ast).text(ast)),
        SyntaxKind::QualifiedName => text_of(step.right(ast).text(ast)),
        SyntaxKind::ElementAccessExpression => {
            let argument = step.argument_expression(ast);
            if !is_string_or_numeric_literal_like(ast, argument) {
                let key = source_text(ast, argument).map_or_else(|| "…".to_string(), cut);
                return Some(format!("[{key}]"));
            }
            text_of(argument.text(ast))
        }
        _ => return None,
    };
    // (A private name is written after a dot, as is an identifier.)
    let dotted = step.kind(ast) == SyntaxKind::PropertyAccessExpression
        && step.name(ast).kind(ast) == SyntaxKind::PrivateIdentifier
        || crate::scanner_util::is_identifier_text(
            &name,
            crate::prelude::LanguageVariant::STANDARD,
        );
    let shown = cut(name);
    Some(if dotted {
        format!(".{shown}")
    } else {
        format!("[{shown:?}]")
    })
}

/// At most [`NAMED_TEXT`] characters of `text`, then `…` where it is cut.
fn cut(text: String) -> String {
    let mut shown: String = text.chars().take(NAMED_TEXT).collect();
    if shown.len() < text.len() {
        shown.push('…');
    }
    shown
}

/// The source text of `read` (from its first token, on one line, up to
/// [`NAMED_TEXT`] bytes); `None` for another (a synthetic node, a long
/// text).
fn source_text(ast: &Ast, read: Node) -> Option<String> {
    if read.kind(ast) == SyntaxKind::Identifier {
        return Some(text_of(read.text(ast)));
    }
    if is_synthetic_node(read) {
        return None;
    }
    let root = crate::ast::get_source_file_of_node(ast, read);
    if root.is_nil() {
        return None;
    }
    let start = usize::try_from(crate::scanner_util::get_token_pos_of_node(
        ast, read, root, false,
    ))
    .ok()?;
    let end = usize::try_from(read.end(ast)).ok()?;
    if end.saturating_sub(start) > NAMED_TEXT {
        return None;
    }
    let source = FileLike::Source(root).text(ast);
    let text = text_of(source.get(start..end)?);
    (!text.is_empty() && !text.contains(['\n', '\r'])).then_some(text)
}

impl Refused {
    pub(super) fn new(ast: &Ast, checker: &mut Checker<'_>) -> Refused {
        let mut by_statement: FxHashMap<Node, Vec<RefusedRead>> = FxHashMap::default();
        let mut files = FxHashSet::default();
        let reached = reached_reads(ast, checker);
        let reads = checker
            .refused_narrowings
            .keys()
            .map(|&read| Reached::read(read))
            .chain(reached);
        for Reached {
            at,
            read,
            held,
            call,
        } in reads
        {
            let Some(&cause) = checker.refused_narrowings.get(&read) else {
                continue;
            };
            // (A brand's member that a test or an assignment gave a value.)
            let told = match cause {
                RefusedNarrowing::BrandMember => !has_a_value(checker, read),
                RefusedNarrowing::DefaultUndone { .. } => gives_undefined(checker, ast, read),
                _ => true,
            };
            if !told {
                continue;
            }
            if let Some(statement) = statement_of(ast, at)
                && let Some(name) = read_text(ast, read)
            {
                files.insert(crate::ast::get_source_file_of_node(ast, at));
                by_statement
                    .entry(statement)
                    .or_default()
                    .push(RefusedRead {
                        at,
                        cause,
                        name,
                        held_by: held.then(|| text_of(at.text(ast))),
                        returned_by: call.map(|call| {
                            source_text(ast, call).unwrap_or_else(|| "this call".into())
                        }),
                    });
            }
        }
        // (The first read of each variable or path in its statement: a note
        // is of a variable or a path, so a diagnostic walks no read twice
        // for one. Of the `const`s that hold its value the first
        // [`HELD_READS`], as which of them an error is of depends on where
        // the read is, `is_of_the_value`.)
        for reads in by_statement.values_mut() {
            reads.sort_unstable_by_key(|read| (read.at.pos(ast), read.is_elsewhere()));
            let mut seen: FxHashMap<String, usize> = FxHashMap::default();
            reads.retain(|read| {
                let count = seen.entry(read.name.clone()).or_default();
                *count = count.saturating_add(1);
                *count == 1 || read.is_elsewhere() && *count <= HELD_READS
            });
        }
        Refused {
            by_statement,
            files,
        }
    }

    /// Whether the source file `root` holds a refused read.
    pub(super) fn holds(&self, root: Node) -> bool {
        self.files.contains(&root)
    }
}

impl Hinter<'_, '_, '_, '_> {
    /// The notes of the refused reads in the statement of `node`, the node of
    /// a diagnostic of the code `code`, one per variable, and the related
    /// location of each one's cause.
    pub(super) fn refused_narrowings(
        &mut self,
        refused: &Refused,
        (node, code): (Node, i32),
        related: &mut Vec<Related>,
    ) -> Result<Vec<Help>, CompilerFailure> {
        let ast = self.ast;
        let Some(reads) =
            statement_of(ast, node).and_then(|statement| refused.by_statement.get(&statement))
        else {
            return Ok(Vec::new());
        };
        let mut named = FxHashSet::default();
        let mut helps = Vec::new();
        for read in reads {
            // (Narrowing the `const` changes only what takes its value.)
            if read.is_elsewhere() && !is_of_the_value(ast, node, read.at) {
                continue;
            }
            // (Of a member that the type lacks, `undefined` is no cause.)
            if matches!(read.cause, RefusedNarrowing::DefaultUndone { .. })
                && NO_PROPERTY.contains(&code)
            {
                continue;
            }
            let (cause, name) = (read.cause, read.name.clone());
            if !named.insert(name.clone()) {
                continue;
            }
            // (Where a `const` holds the value, that is what to narrow.)
            let repair = |before: &str| match &read.held_by {
                Some(held) => format!("`{held}` holds the value read from it: narrow `{held}`"),
                None if before.is_empty() => {
                    format!("read `{name}` into a `const` and narrow that")
                }
                None => format!(
                    "read `{name}` into a `const` and narrow that before {before}, and read the `const`, not `{name}`, after it"
                ),
            };
            let declared = match cause {
                RefusedNarrowing::Undetermined { declaration } => {
                    text_of(declaration.name(ast).text(ast))
                }
                _ => String::new(),
            };
            let (text, cause_at) = match cause {
                RefusedNarrowing::AssignedElsewhere { at } => (
                    format!(
                        "`{name}` holds no narrowing here: another function assigns it, and any call may run that function, so a test or an assignment of `{name}` does not hold after it (row `narrowing-across-calls`); {}",
                        repair("")
                    ),
                    Some((
                        at,
                        format!("`{name}` is assigned here, in another function"),
                    )),
                ),
                RefusedNarrowing::Ambient => (
                    format!(
                        "`{name}` holds no narrowing: it is a mutable variable of a declaration, which code the program does not show may assign (row `narrowing-across-calls`); {}",
                        repair("")
                    ),
                    None,
                ),
                RefusedNarrowing::NamespaceExport => (
                    format!(
                        "`{name}` holds no narrowing: it is a mutable export of a namespace, which any code that reaches the namespace's object may assign (row `narrowing-across-calls`); {}",
                        repair("")
                    ),
                    None,
                ),
                RefusedNarrowing::PathUndone { at, write: false }
                    if !matches!(
                        at.kind(ast),
                        SyntaxKind::CallExpression
                            | SyntaxKind::NewExpression
                            | SyntaxKind::TaggedTemplateExpression
                    ) =>
                {
                    (
                        format!(
                            "`{name}` holds no narrowing past code that may run a call or write a property where it runs (a block that may have thrown, a `case`'s test, a class's static field or computed name, a conditional or logical expression): a call may write any object it reaches, and a write may reach it through another reference, so a test or an assignment of a property does not hold after it (row `path-narrowing-across-calls`); {}",
                            repair("that code")
                        ),
                        Some((
                            at,
                            format!(
                                "this code may run a call or write a property, which may change `{name}`"
                            ),
                        )),
                    )
                }
                RefusedNarrowing::PathUndone { at, write: false } => (
                    format!(
                        "`{name}` holds no narrowing past a call: a call may write any object it reaches, so a test or an assignment of a property does not hold after it (row `path-narrowing-across-calls`); {}",
                        repair("the call")
                    ),
                    Some((at, format!("this call may write `{name}`"))),
                ),
                RefusedNarrowing::PathUndone { at, write: true } => (
                    format!(
                        "`{name}` holds no narrowing past a write of a property it reads through another reference, which may hold the same object (row `path-narrowing-across-calls`); {}",
                        repair("the write")
                    ),
                    Some((at, format!("this write may change `{name}`"))),
                ),
                RefusedNarrowing::CaseTestWrite { at } => (
                    format!(
                        "`{name}` holds no narrowing past a `case`'s test that assigns it: any of the tests may have run, so `{name}` may hold what one assigned (row `case-test-assignment`); assign it before the `switch`, or test `{name}` again after the `case`"
                    ),
                    Some((at, format!("this `case`'s test assigns `{name}`"))),
                ),
                RefusedNarrowing::CoalescingCondition { at } => (
                    format!(
                        "`{name}` holds no narrowing by a condition of `??`: its false branch runs for a left operand of `0`, `\"\"` or `false` too, not only for one that is `null` or `undefined` (row `coalesce-condition-narrowing`); test `{name}` itself"
                    ),
                    Some((at, format!("this condition does not narrow `{name}`"))),
                ),
                RefusedNarrowing::LeftOperandValue { at } => {
                    let row = if at.operator_token(ast).kind(ast)
                        == SyntaxKind::AmpersandAmpersandToken
                    {
                        "optional-chain-condition-narrowing"
                    } else {
                        "coalesce-assignment-narrowing"
                    };
                    let file = crate::ast::get_source_file_of_node(ast, at);
                    let value = crate::quoting::quoted_source(ast, file, at);
                    let left = crate::quoting::quoted_source(ast, file, at.left(ast));
                    (
                        format!(
                            "`{name}` holds no narrowing by `{value}`: its value may be that of `{left}`, and then the right side has not run (row `{row}`); test `{name}` in a condition of its own"
                        ),
                        Some((at, format!("this may have the value of `{left}`"))),
                    )
                }
                RefusedNarrowing::LaterTurn { at } => (
                    format!(
                        "`{name}` holds no narrowing across the turns of the loop: a later turn may give it another type than the first (row `loop-incomplete-narrowing`); test `{name}` right before its use, or read it into a `const` there and narrow that"
                    ),
                    Some((at, format!("a later turn of this loop may change `{name}`"))),
                ),
                // (An import or a member of a namespace has the name of its
                // own; the repair is of the declaration's.)
                RefusedNarrowing::Undetermined { declaration } => (
                    format!(
                        "`{name}` is declared with no type, and what it holds here does not follow from the code before it in this function, so it is `unknown` (row `evolving-variable-fallback`); give it a type where it is declared (`let {declared}: string | null = null`), or read it into a `const` and narrow that (`const value = {name}; if (typeof value === \"string\") {{ … }}`)"
                    ),
                    Some((
                        declaration.name(ast),
                        format!("`{declared}` is declared here with no type"),
                    )),
                ),
                RefusedNarrowing::DefaultUndone { at } if read.returned_by.is_some() => (
                    format!(
                        "`{}` returns the value of `{name}`, which may be `undefined` when that function runs, though it has a default: an assignment may store `undefined` in it first (row `closure-parameter-default`); give the function a return type, and there test `{name}` or give a fallback (`{name} ?? …`)",
                        read.returned_by.as_deref().unwrap_or_default()
                    ),
                    Some((at, format!("this may store `undefined` in `{name}`"))),
                ),
                RefusedNarrowing::DefaultUndone { at } => (
                    format!(
                        "`{name}` may be `undefined` when this function runs, though it has a default: an assignment may store `undefined` in it first (row `closure-parameter-default`); test `{name}` or give a fallback here (`{name} ?? …`), or assign it a value whose stated type has no `undefined` (a variable's annotation, a function's return type)"
                    ),
                    Some((at, format!("this may store `undefined` in `{name}`"))),
                ),
                RefusedNarrowing::BrandMember => (
                    format!(
                        "`{name}` is `undefined` where the value read is a branded primitive (such as `string & {{ __brand: \"Id\" }}`): the members its brand states are phantom, and no primitive has them (row `brand-member`); state the member optional (`__brand?: \"Id\"`) and test the read, or read the brand from the type only (`Id[\"__brand\"]`)"
                    ),
                    None,
                ),
                RefusedNarrowing::UndoneByCall { call } => (
                    format!(
                        "`{name}` holds no narrowing past a call that may run this function again, which assigns `{name}` (row `narrowing-across-own-calls`); {}",
                        repair("the call")
                    ),
                    Some((
                        call,
                        format!("this call may run the function that assigns `{name}`"),
                    )),
                ),
            };
            // (Charged to the hints' shared budget: a statement of many
            // refused reads notes each at each of its diagnostics.)
            self.work.spend(count(text.len()));
            helps.push(Help::Note { text });
            if let Some((at, message)) = cause_at
                && let Some(span) = self.span_of(at)?
            {
                related.push(Related { span, message });
            }
        }
        Ok(helps)
    }
}
