//! The errors reported before the lowering (INT-026, D-235): the
//! checker's, and those of the checks that run beside it (`unavailable`,
//! `modules`, `bindings`), by span. A program with an error is lowered
//! too: its tree comes back with every diagnostic, unfit to compile. What
//! an error is at, or what the checker typed with its error type, is a
//! placeholder of the tree (`null` typed `Type::Error`, upstream's own
//! form), and a construct the lowering would refuse for its facts while
//! an error lies inside it is covered by that error: it reports nothing
//! of its own (one root, no cascade). A construct refused for its syntax
//! alone is reported beside the errors, never instead of them.
//!
//! An expression the checker typed with its error type (a read of a name
//! whose declaration names an unresolved type, an operation on an
//! unresolved name) covers what holds it too: its root is an error
//! reported elsewhere. So does a read of a name whose declaration an
//! error lies within (I-200, I-264, I-366: an implicit `any`, a closure
//! the checker rejected, a method of duplicate type parameters), or a
//! read of a name whose declaration holds such a read: the value is of a
//! type the error made, which may reach any construct that holds it. Of a
//! declaration, what decides that type: a variable's, a parameter's or a
//! property's annotation where it has one, else the whole of it; a
//! function's or a method's signature and, where it writes no return
//! type, the reads of its body (an error in a body is no part of the
//! type, but an implicit `any` of a declaration inside it is, through that
//! declaration); an error counts at the node it is reported at, and at a
//! declaration's plain name only an implicit `any`'s.
//!
//! What it does not own: deciding what a construct is (the walk's), and
//! the errors themselves (the checks', reported as they are).

use submilli_front_end::compiler_error::CompilerFailure;
use submilli_front_end::{Diagnostic, Severity, Span};

use crate::ast::Ast;
use crate::prelude::{Checker, Node, SyntaxKind};
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::Files;
use rustc_hash::FxHashMap;

/// The codes of the errors an argument's own check reports, which the
/// pin's elaboration of a failed argument into it never does
/// (`elaborateError` reports the relation's errors, of no such code): a
/// grammar error (TS1000 to TS1999: TS1117, a property named twice in a
/// literal), a shorthand property of no value in scope (TS18004) and a
/// cast's conversion (TS2352). An argument with such an error is no
/// failed argument of its call (I-251).
fn is_own_error_code(code: i32) -> bool {
    matches!(code, 1000..=1999 | 18004 | 2352)
}

/// The codes of the pin's errors of an implicit `any` (`noImplicitAny`,
/// which `submilli` mode's `strict` sets), reported at the name of the
/// declaration whose type the `any` is: a variable's (TS7005, TS7034), a
/// parameter's (TS7006, TS7019), a member's (TS7008, TS7018, TS7032,
/// TS7033), a binding element's (TS7031), a type circular in its own
/// initializer (TS7022), and a function's return type (TS7010, TS7011,
/// TS7023, TS7024, TS7025). Any other error at a declaration's name (a
/// property not definitely assigned, TS2564) is no part of its type.
fn is_implicit_any_code(code: i32) -> bool {
    matches!(
        code,
        7005 | 7006
            | 7008
            | 7010
            | 7011
            | 7018
            | 7019
            | 7022
            | 7023
            | 7024
            | 7025
            | 7031
            | 7032
            | 7033
            | 7034
    )
}

/// The first token's start of each node start asked for: the nodes of a
/// left spine (a chain of operators, members or calls) share their start,
/// and each would rescan the trivia before it.
#[derive(Default)]
pub(crate) struct TokenStarts(FxHashMap<i32, i32>);

impl TokenStarts {
    /// The start of `node`'s first token in the file `root`.
    pub(crate) fn of(&mut self, ast: &Ast, node: Node, root: Node) -> i32 {
        // A missing node (of no width, the parser's recovery) starts at its
        // position, not at the token after it that a node of its position
        // starts at: it is not memoized.
        if node.end(ast) <= node.pos(ast) {
            return get_token_pos_of_node(ast, node, root, false);
        }
        *self
            .0
            .entry(node.pos(ast))
            .or_insert_with(|| get_token_pos_of_node(ast, node, root, false))
    }
}

/// The spans of the errors reported before the lowering, sorted, each by
/// its file, start and end. An error of no extent (one placed at a file's
/// start, `Span::at`) is at no node and covers none.
#[derive(Debug, Default)]
pub(crate) struct Covering {
    errors: Vec<(u32, u32, u32)>,
    /// The spans of the errors of a code no argument's own check reports
    /// ([`is_own_error_code`]): the checker's of other codes, and every
    /// error of the checks beside it, sorted.
    elaborable: Vec<(u32, u32, u32)>,
    /// The spans of the checker's errors of an implicit `any`
    /// ([`is_implicit_any_code`]), sorted.
    implicit_any: Vec<(u32, u32, u32)>,
    /// The spans of the expressions the checker typed with its error
    /// type, sorted.
    recovered: Vec<(u32, u32, u32)>,
    /// The spans of the reads of a name whose declaration holds an error
    /// or such a read (see the module documentation), sorted.
    tainted: Vec<(u32, u32, u32)>,
    /// The spans of such declarations and of their names, sorted: a
    /// refusal of what one declares (a function's return type of an
    /// implicit `any`, at its name) is the error's too.
    tainted_declarations: Vec<(u32, u32, u32)>,
    /// Whether any error was reported, located or not: a tree with a
    /// placeholder is only made then.
    reported: bool,
}

impl Covering {
    /// The errors among `diagnostics`, of no code known.
    #[cfg(test)]
    pub(crate) fn new(diagnostics: &[Diagnostic]) -> Self {
        Self::with_codes(diagnostics, &[])
    }

    /// The errors among `diagnostics`, the first of which have the
    /// checker's `codes`, one each, in order (the checks beside it give
    /// errors of no code).
    pub(crate) fn with_codes(diagnostics: &[Diagnostic], codes: &[i32]) -> Self {
        let mut reported = false;
        let mut spans = Vec::new();
        let mut elaborable = Vec::new();
        let mut implicit_any = Vec::new();
        for (index, diagnostic) in diagnostics.iter().enumerate() {
            if diagnostic.severity != Severity::Error {
                continue;
            }
            reported = true;
            let span = diagnostic.span;
            if span.end <= span.start {
                continue;
            }
            let key = (span.file.0, span.start, span.end);
            spans.push(key);
            let code = codes.get(index).copied();
            if !code.is_some_and(is_own_error_code) {
                elaborable.push(key);
            }
            if code.is_some_and(is_implicit_any_code) {
                implicit_any.push(key);
            }
        }
        spans.sort_unstable();
        spans.dedup();
        elaborable.sort_unstable();
        elaborable.dedup();
        implicit_any.sort_unstable();
        implicit_any.dedup();
        Covering {
            errors: spans,
            elaborable,
            implicit_any,
            recovered: Vec::new(),
            tainted: Vec::new(),
            tainted_declarations: Vec::new(),
            reported,
        }
    }

    /// Adds the expressions of the script `root` that the checker typed
    /// with its error type, and the reads of a name whose declaration
    /// holds an error or such a read (the module documentation), found by
    /// one walk of its syntax, in a program with an error (in one without,
    /// there are none to add). The reads a declaration holds are found
    /// once, and each declaration is marked once: the work is linear in
    /// the script.
    ///
    /// # Errors
    ///
    /// An internal failure for a node whose range does not fit its file.
    pub(crate) fn add_recovered(
        &mut self,
        checker: &Checker<'_>,
        files: &Files<'_>,
        root: Node,
    ) -> Result<(), CompilerFailure> {
        if !self.reported {
            return Ok(());
        }
        let ast = files.ast();
        let mut starts = TokenStarts::default();
        let mut declarations = Declarations::default();
        let mut pending = vec![Walked {
            node: root,
            reads: None,
            errors: None,
            name: false,
        }];
        while let Some(walked) = pending.pop() {
            let node = walked.node;
            let start = starts.of(ast, node, root);
            let span = files.span(root, start, node.end(ast).max(start))?;
            let key = (span.file.0, span.start, span.end);
            let (error_typed, read) = match checker.typed_facts().expression(node) {
                Some(facts) => (checker.is_error_type(facts.ty), facts.symbol),
                None => (false, None),
            };
            if error_typed {
                self.recovered.push(key);
            }
            if let Some(symbol) = read {
                let declaration = checker.sym(symbol).value_declaration;
                if !declaration.is_nil() {
                    declarations.note_read(declaration, key, walked.reads);
                }
            }
            // An error at the node: of the declaration that decides with it
            // (at a declaration's plain name, an implicit `any`'s alone).
            let at_node = if walked.name {
                self.implicit_any.binary_search(&key).is_ok()
            } else {
                self.errors.binary_search(&key).is_ok()
            };
            let Some(until) = decided_until(ast, node) else {
                if at_node && let Some(holder) = walked.errors {
                    declarations.note_error(holder);
                }
                push_children(ast, node, &walked, None, &mut pending);
                continue;
            };
            let element = node.kind(ast) == SyntaxKind::BindingElement;
            let mut keys = vec![key];
            let name = node.name(ast);
            if !name.is_nil() {
                let start = starts.of(ast, name, root);
                let span = files.span(root, start, name.end(ast).max(start))?;
                keys.push((span.file.0, span.start, span.end));
            }
            // Held by the declaration whose type it decides: in a body of
            // no written return type none, which reaches the function by the
            // body's reads alone.
            let entry = declarations.add(node, keys, walked.errors, element, at_node);
            push_children(ast, node, &walked, Some((entry, until)), &mut pending);
        }
        (self.tainted, self.tainted_declarations) = declarations.tainted();
        self.recovered.sort_unstable();
        self.recovered.dedup();
        Ok(())
    }

    /// Whether an error was reported before the lowering.
    pub(crate) fn has_errors(&self) -> bool {
        self.reported
    }

    /// Whether an error is reported at exactly `span`.
    pub(crate) fn is_at(&self, span: Span) -> bool {
        self.errors
            .binary_search(&(span.file.0, span.start, span.end))
            .is_ok()
    }

    /// Whether an error of a code an argument's own check never reports
    /// ([`is_own_error_code`]) is reported at exactly `span`.
    pub(crate) fn is_elaborable_at(&self, span: Span) -> bool {
        self.elaborable
            .binary_search(&(span.file.0, span.start, span.end))
            .is_ok()
    }

    /// Whether a read of a name whose declaration holds an error (or such
    /// a read) lies within `span`: a value of a type the error made.
    pub(crate) fn is_tainted_within(&self, span: Span) -> bool {
        first_within(&self.tainted, span, None).is_some()
    }

    /// Whether `span` is of such a declaration, or of its name.
    pub(crate) fn is_tainted_declaration(&self, span: Span) -> bool {
        self.tainted_declarations
            .binary_search(&(span.file.0, span.start, span.end))
            .is_ok()
    }

    /// [`is_tainted_within`](Self::is_tainted_within), but for what lies
    /// within one of `holes` (spans inside `span` sorted by start that do
    /// not overlap: a call's arguments, an operator's operands).
    pub(crate) fn is_tainted_within_outside(&self, span: Span, holes: &[Span]) -> bool {
        any_within_outside(&self.tainted, span, holes, false)
    }

    /// Whether an error, or an expression the checker typed with its
    /// error type, lies within `span`.
    pub(crate) fn is_within(&self, span: Span) -> bool {
        first_within(&self.errors, span, None).is_some()
            || first_within(&self.recovered, span, None).is_some()
    }

    /// Whether an error starts where `span` starts and lies within it:
    /// one the pin reports at a statement's first token
    /// (`grammarErrorOnFirstToken`) or at the whole statement.
    pub(crate) fn starts_at_within(&self, span: Span) -> bool {
        let file = span.file.0;
        let from = self
            .errors
            .partition_point(|error| *error < (file, span.start, 0));
        self.errors
            .get(from..)
            .into_iter()
            .flatten()
            .take_while(|(error_file, start, _)| *error_file == file && *start == span.start)
            .any(|(_, _, end)| *end <= span.end)
    }

    /// [`is_within`](Self::is_within), but for what lies within one of
    /// `holes`: spans inside `span` sorted by start that do not overlap (a
    /// call's arguments, an operator's operands), whose errors inside are
    /// their own; with `at_holes`, an error at a hole is not left out (at
    /// an operand is what the operator reads).
    pub(crate) fn is_within_outside(&self, span: Span, holes: &[Span], at_holes: bool) -> bool {
        [&self.errors, &self.recovered]
            .into_iter()
            .any(|sorted| any_within_outside(sorted, span, holes, at_holes))
    }

    /// Whether an error lies within `span` but not within `inner`, a span
    /// inside it.
    pub(crate) fn is_within_but_not(&self, span: Span, inner: Span) -> bool {
        first_within(&self.errors, span, Some(inner)).is_some()
    }
}

/// A node of [`Covering::add_recovered`]'s walk, with the declarations
/// whose type what it holds decides: by its reads (`reads`) and by an
/// error at it (`errors`), and whether it is the plain name of the
/// declaration around it.
struct Walked {
    node: Node,
    reads: Option<usize>,
    errors: Option<usize>,
    name: bool,
}

/// Pushes the children of `walked`'s node, which is the declaration
/// `entry` (whose deciding part ends at `until`) or none. Inside a
/// declaration's deciding part, both its reads and its errors are its own;
/// past it (an annotated variable's initializer), the declaration's around
/// it. A function's body decides nothing where its return type is written,
/// and, where it is not, decides by its reads alone (the type it returns;
/// an error in it is no part of the function's type, but an implicit
/// `any` of a declaration inside it, which reaches it by that
/// declaration).
fn push_children(
    ast: &Ast,
    node: Node,
    walked: &Walked,
    entry: Option<(usize, i32)>,
    pending: &mut Vec<Walked>,
) {
    let (reads, errors) = match entry {
        Some((index, _)) => (Some(index), Some(index)),
        None => (walked.reads, walked.errors),
    };
    let body = is_function_like(ast, node)
        .then(|| node.body(ast))
        .filter(|body| !body.is_nil());
    let annotated = !node.type_(ast).is_nil();
    let name = node.name(ast);
    let plain = !name.is_nil()
        && matches!(
            name.kind(ast),
            SyntaxKind::Identifier
                | SyntaxKind::PrivateIdentifier
                | SyntaxKind::StringLiteral
                | SyntaxKind::NumericLiteral
        );
    node.for_each_child(ast, |child| {
        let pushed = if Some(child) == body {
            Walked {
                node: child,
                reads: if annotated { None } else { reads },
                errors: None,
                name: false,
            }
        } else if entry.is_some_and(|(_, until)| child.pos(ast) >= until) {
            Walked {
                node: child,
                reads: walked.reads,
                errors: walked.errors,
                name: false,
            }
        } else {
            Walked {
                node: child,
                reads,
                errors,
                name: entry.is_some() && plain && child == name,
            }
        };
        pending.push(pushed);
        false
    });
}

/// Whether `node` is a function, an arrow function, a method, an
/// accessor or a constructor: its body decides the type it returns.
fn is_function_like(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::FunctionDeclaration
            | SyntaxKind::FunctionExpression
            | SyntaxKind::ArrowFunction
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::GetAccessor
            | SyntaxKind::SetAccessor
            | SyntaxKind::Constructor
    )
}

/// The end of the part of the declaration `node` that decides the type
/// of what it declares, or `None` where `node` is no declaration a read
/// names ([`Covering::add_recovered`]): a variable's, a parameter's or a
/// property's annotation where it has one (its name and type), else the
/// whole of it (its initializer, a binding element's default, a
/// property's value); a function's, a method's or an accessor's whole,
/// whose body [`push_children`] reads apart.
fn decided_until(ast: &Ast, node: Node) -> Option<i32> {
    match node.kind(ast) {
        SyntaxKind::VariableDeclaration
        | SyntaxKind::Parameter
        | SyntaxKind::PropertyDeclaration => {
            let annotation = node.type_(ast);
            Some(if annotation.is_nil() {
                node.end(ast)
            } else {
                annotation.end(ast)
            })
        }
        SyntaxKind::BindingElement
        | SyntaxKind::PropertyAssignment
        | SyntaxKind::ShorthandPropertyAssignment
        | SyntaxKind::PropertySignature => Some(node.end(ast)),
        SyntaxKind::FunctionDeclaration
        | SyntaxKind::MethodDeclaration
        | SyntaxKind::MethodSignature
        | SyntaxKind::GetAccessor
        | SyntaxKind::SetAccessor => Some(node.end(ast)),
        _ => None,
    }
}

/// A declaration of [`Declarations`].
struct Declared {
    node: Node,
    /// The spans of the declaration and of its name.
    spans: Vec<(u32, u32, u32)>,
    /// The declaration that holds it, if any.
    around: Option<usize>,
    /// Whether an error that decides its type was found.
    holds_error: bool,
}

/// The declarations of a script a read may name, as a tree of what holds
/// what, and the reads that name each ([`Covering::add_recovered`]).
#[derive(Default)]
struct Declarations {
    /// Each declaration, by its index.
    entries: Vec<Declared>,
    /// The binding elements of each declaration whose name is a pattern,
    /// by its index: what declares the names of its value.
    elements: FxHashMap<usize, Vec<usize>>,
    /// The reads of each declaration by its node: the read's span and the
    /// declaration that holds the read, if any.
    reads: FxHashMap<Node, Vec<((u32, u32, u32), Option<usize>)>>,
}

impl Declarations {
    /// Adds the declaration `node`, of `spans` (its own and its name's),
    /// held by `around` (of a binding element, the declaration whose name
    /// is its pattern); the index it has.
    fn add(
        &mut self,
        node: Node,
        spans: Vec<(u32, u32, u32)>,
        around: Option<usize>,
        element: bool,
        holds_error: bool,
    ) -> usize {
        let index = self.entries.len();
        self.entries.push(Declared {
            node,
            spans,
            around,
            holds_error,
        });
        if let (true, Some(owner)) = (element, around) {
            self.elements.entry(owner).or_default().push(index);
        }
        index
    }

    /// Notes an error that decides the declaration `index`'s type.
    fn note_error(&mut self, index: usize) {
        if let Some(entry) = self.entries.get_mut(index) {
            entry.holds_error = true;
        }
    }

    /// Notes the read at `span`, held by `around`, of the name whose value
    /// declaration is `declaration`.
    fn note_read(&mut self, declaration: Node, span: (u32, u32, u32), around: Option<usize>) {
        self.reads
            .entry(declaration)
            .or_default()
            .push((span, around));
    }

    /// The spans of the reads of every declaration that holds an error or
    /// such a read, and of those declarations and their names, sorted: a
    /// declaration that holds one marks the declarations around it too, a
    /// marked one whose name is a pattern its binding elements (each name
    /// of its value), and the reads of a marked one mark the declarations
    /// that hold them. Each declaration is marked once.
    fn tainted(mut self) -> (Vec<(u32, u32, u32)>, Vec<(u32, u32, u32)>) {
        let mut marked = vec![false; self.entries.len()];
        let mut work: Vec<usize> = self
            .entries
            .iter()
            .enumerate()
            .filter_map(|(index, entry)| entry.holds_error.then_some(index))
            .collect();
        let mut tainted = Vec::new();
        let mut declarations = Vec::new();
        while let Some(index) = work.pop() {
            let (Some(mark), Some(entry)) = (marked.get_mut(index), self.entries.get_mut(index))
            else {
                continue;
            };
            if *mark {
                continue;
            }
            *mark = true;
            declarations.append(&mut entry.spans);
            work.extend(entry.around);
            let node = entry.node;
            work.extend(self.elements.remove(&index).unwrap_or_default());
            for (span, around) in self.reads.remove(&node).unwrap_or_default() {
                tainted.push(span);
                work.extend(around);
            }
        }
        tainted.sort_unstable();
        tainted.dedup();
        declarations.sort_unstable();
        declarations.dedup();
        (tainted, declarations)
    }
}

/// Whether a span of `sorted` lies within `span` but not within one of
/// `holes` (spans inside `span` sorted by start that do not overlap); with
/// `at_holes`, a span at a hole is not left out.
fn any_within_outside(
    sorted: &[(u32, u32, u32)],
    span: Span,
    holes: &[Span],
    at_holes: bool,
) -> bool {
    let file = span.file.0;
    let outside = |(_, start, end): &(u32, u32, u32)| {
        let index = holes.partition_point(|hole| hole.start <= *start);
        !index
            .checked_sub(1)
            .and_then(|before| holes.get(before))
            .is_some_and(|hole| {
                hole.file.0 == file
                    && *end <= hole.end
                    && !(at_holes && (hole.start, hole.end) == (*start, *end))
            })
    };
    let from = sorted.partition_point(|key| *key < (file, span.start, 0));
    sorted
        .get(from..)
        .into_iter()
        .flatten()
        .take_while(|(key_file, start, _)| *key_file == file && *start <= span.end)
        .any(|key| key.2 <= span.end && outside(key))
}

/// The first span of `sorted`, by start, that lies within `span` and not
/// within `inner`. The spans that start inside `span` are a range of the
/// sorted list; one that starts there and ends past it is passed over.
fn first_within(
    sorted: &[(u32, u32, u32)],
    span: Span,
    inner: Option<Span>,
) -> Option<(u32, u32, u32)> {
    let file = span.file.0;
    let from = sorted.partition_point(|error| *error < (file, span.start, 0));
    sorted
        .get(from..)?
        .iter()
        .take_while(|(error_file, start, _)| *error_file == file && *start <= span.end)
        .find(|(_, start, end)| {
            *end <= span.end
                && !inner.is_some_and(|inner| {
                    inner.file.0 == file && *start >= inner.start && *end <= inner.end
                })
        })
        .copied()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use submilli_front_end::FileId;

    fn error(file: u32, start: u32, end: u32) -> Diagnostic {
        Diagnostic {
            severity: Severity::Error,
            span: Span::new(FileId(file), start, end).unwrap(),
            message: String::new(),
            help: Vec::new(),
            notes: Vec::new(),
        }
    }

    fn span(file: u32, start: u32, end: u32) -> Span {
        Span::new(FileId(file), start, end).unwrap()
    }

    #[test]
    fn an_error_covers_what_holds_it_and_is_at_its_own_span() {
        let covering = Covering::new(&[error(0, 10, 14), error(0, 30, 31)]);
        assert!(covering.has_errors());
        assert!(covering.is_at(span(0, 10, 14)));
        assert!(!covering.is_at(span(0, 10, 15)));
        assert!(covering.is_within(span(0, 8, 14)));
        assert!(covering.is_within(span(0, 10, 14)));
        assert!(!covering.is_within(span(0, 11, 20)));
        assert!(!covering.is_within(span(0, 15, 29)));
        // Another file's error covers nothing here.
        assert!(!covering.is_within(span(1, 0, 100)));
        // One that starts inside and ends past is passed over for the next.
        assert!(covering.is_within(span(0, 12, 31)));
        assert!(!covering.is_within(span(0, 12, 30)));
    }

    #[test]
    fn an_error_inside_a_hole_is_left_out() {
        let covering = Covering::new(&[error(0, 20, 22), error(0, 40, 41)]);
        let call = span(0, 10, 50);
        assert!(covering.is_within_outside(call, &[span(0, 18, 25)], false));
        assert!(!covering.is_within_outside(call, &[span(0, 18, 25), span(0, 30, 45)], false));
        assert!(covering.is_within_outside(call, &[span(0, 21, 25), span(0, 30, 45)], false));
        // An error at a hole: an argument's own, but at an operand.
        let at = [span(0, 20, 22), span(0, 30, 45)];
        assert!(!covering.is_within_outside(call, &at, false));
        assert!(covering.is_within_outside(call, &at, true));
        assert!(!covering.is_within_outside(span(0, 10, 30), &[span(0, 18, 25)], false));
    }

    #[test]
    fn an_error_inside_the_inner_span_is_left_out() {
        let covering = Covering::new(&[error(0, 20, 22)]);
        assert!(!covering.is_within_but_not(span(0, 10, 30), span(0, 18, 30)));
        assert!(covering.is_within_but_not(span(0, 10, 30), span(0, 23, 30)));
    }

    #[test]
    fn a_warning_or_an_error_of_no_extent_covers_nothing() {
        let mut warning = error(0, 10, 14);
        warning.severity = Severity::Warning;
        let covering = Covering::new(&[warning]);
        assert!(!covering.has_errors());
        assert!(!covering.is_within(span(0, 0, 100)));
        let covering = Covering::new(&[error(0, 0, 0)]);
        assert!(covering.has_errors());
        assert!(!covering.is_within(span(0, 0, 100)));
    }
}
