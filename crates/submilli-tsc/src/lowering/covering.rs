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
//! type, the reads of its body and what it returns (any other error in a
//! body is no part of the type, but an implicit `any` of a declaration
//! inside it is, through that declaration). An error counts at the node
//! it is reported at; at a declaration's plain name only an implicit
//! `any`'s; and in a part that decides a type by its value (an unannotated
//! declaration's value, a returned expression) only where the checker
//! typed the value there `any` or with its error type: an argument's
//! error leaves its call at the declared return type (I-457); at a value
//! iterated, an error of its iteration, which makes its elements `any`.
//! A value decides declarations that do not hold it too (I-458): a
//! `for…of` head's, its variables; an assignment's, a variable TypeScript
//! types by its assignments (its auto type: a `let` of no annotation and
//! no initializer, or one of `null`, `undefined` or `[]`), whose reads are
//! of a type an error made only where the checker typed them `any`.
//!
//! What it does not own: deciding what a construct is (the walk's), and
//! the errors themselves (the checks', reported as they are).

use submilli_front_end::compiler_error::CompilerFailure;
use submilli_front_end::{Diagnostic, Severity, Span};

use crate::ast::Ast;
use crate::ast::skip_parentheses;
use crate::prelude::{Checker, Node, SyntaxKind, TypeFlags, TypeId};
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::Files;
use rustc_hash::{FxHashMap, FxHashSet};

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

/// The codes of the pin's errors of a value that cannot be iterated, which
/// leave it no iteration types and its elements `any`
/// (`reportTypeNotIterableError`, `getIterationTypesOfIterator`: no
/// `[Symbol.iterator]()` or `[Symbol.asyncIterator]()`, TS2488, TS2504,
/// TS2548, TS2549; no `next()`, TS2489, TS2519; a result of no `value`,
/// TS2490, TS2547). Any other error at a value iterated (a use before its
/// declaration, TS2448; a `return` or `throw` that is no method, TS2767,
/// which leaves `next()`'s elements) leaves its elements the checker's.
fn is_iteration_error_code(code: i32) -> bool {
    matches!(code, 2488..=2490 | 2504 | 2519 | 2547..=2549)
}

/// The codes of the pin's errors of a call of a value that may be `null`
/// or `undefined` (TS2721, TS2722, TS2723: `checkNonNullType` of a
/// callee): a plain call of a member ending a chain of its own in
/// parentheses (`(x?.h.at)(1)`) is lowered as the call its fix writes,
/// `(x?.h.at!)(1)` (`chains`' `parenthesized_member_chain`), so that what
/// is refused of it is what stays refused once the error is fixed (I-436,
/// I-455).
fn is_nullish_call_code(code: i32) -> bool {
    matches!(code, 2721..=2723)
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
    /// The spans of the checker's errors of a value that cannot be
    /// iterated ([`is_iteration_error_code`]), sorted.
    iteration: Vec<(u32, u32, u32)>,
    /// The spans of the checker's errors of a call of a value that may be
    /// `null` or `undefined` ([`is_nullish_call_code`]), sorted.
    nullish_calls: Vec<(u32, u32, u32)>,
    /// The spans of the errors of any other code, sorted.
    not_nullish_calls: Vec<(u32, u32, u32)>,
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
        let mut iteration = Vec::new();
        let mut nullish_calls = Vec::new();
        let mut not_nullish_calls = Vec::new();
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
            if code.is_some_and(is_iteration_error_code) {
                iteration.push(key);
            }
            if code.is_some_and(is_nullish_call_code) {
                nullish_calls.push(key);
            } else {
                not_nullish_calls.push(key);
            }
        }
        spans.sort_unstable();
        spans.dedup();
        elaborable.sort_unstable();
        elaborable.dedup();
        implicit_any.sort_unstable();
        implicit_any.dedup();
        iteration.sort_unstable();
        iteration.dedup();
        nullish_calls.sort_unstable();
        nullish_calls.dedup();
        not_nullish_calls.sort_unstable();
        not_nullish_calls.dedup();
        Covering {
            errors: spans,
            elaborable,
            implicit_any,
            iteration,
            nullish_calls,
            not_nullish_calls,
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
        checker: &mut Checker<'_>,
        files: &Files<'_>,
        root: Node,
    ) -> Result<(), CompilerFailure> {
        if !self.reported {
            return Ok(());
        }
        let ast = files.ast();
        let mut starts = TokenStarts::default();
        let mut declarations = Declarations::default();
        // The targets of evolving variables' assignments: written, no read.
        let mut written: FxHashSet<Node> = FxHashSet::default();
        // The closures whose bodies decide a call of a type of its own
        // (`closures_deciding`), each with the counting around the call.
        let mut closures: FxHashMap<Node, Counting> = FxHashMap::default();
        let mut pending = vec![Walked {
            node: root,
            reads: None,
            errors: None,
            counting: Counting::Always,
            returns: None,
            place: Place::Other,
        }];
        while let Some(mut walked) = pending.pop() {
            let node = walked.node;
            let start = starts.of(ast, node, root);
            let span = files.span(root, start, node.end(ast).max(start))?;
            let key = (span.file.0, span.start, span.end);
            let (typed, read) = match checker.typed_facts().expression(node) {
                Some(facts) => (Some(facts.ty), facts.symbol),
                None => (None, None),
            };
            if typed.is_some_and(|ty| checker.is_error_type(ty)) {
                self.recovered.push(key);
            }
            let made = typed.is_some_and(|ty| is_made_by_error(checker, ty));
            if let Some(counting) = closures.remove(&node) {
                walked.counting = counting;
            }
            let around = walked.counting;
            if typed.is_some() {
                for closure in walked.enter_typed(ast, checker, made) {
                    closures.insert(closure, around);
                }
            }
            if let (Some(symbol), Some(ty), false) = (read, typed, written.contains(&node)) {
                let declaration = checker.sym(symbol).value_declaration;
                if !declaration.is_nil() {
                    // (An evolving array's read is of `any[]`, TypeScript's
                    // auto array type. The element's query, the walk's one
                    // that takes the checker `&mut`, reads an array's type
                    // argument the check of the read resolved.)
                    let read_made = made
                        || (checker.is_array_type(ty) && {
                            let element = checker.get_element_type_of_array_type(ty);
                            is_made_by_error(checker, element)
                        });
                    declarations.note_read(declaration, (key, walked.reads), read_made);
                }
            }
            let declared_until = decided_until(ast, node);
            let at_node = self.counts_at(&walked, around, key, declared_until.is_some());
            // An error at a node that declares nothing is of the
            // declaration around it.
            if declared_until.is_none()
                && at_node
                && let Some(holder) = walked.errors
            {
                declarations.note_error(holder);
            }
            if let Some(decided) = value_decided(ast, checker, node) {
                let held = add_decided(&mut declarations, &walked, &decided, &mut written);
                push_value_children(ast, node, &walked, held, &decided, &mut pending);
                continue;
            }
            let Some(until) = declared_until else {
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
            // body's reads alone; under a node of a type of its own none,
            // whose type it is no part of (a closure's parameter passed to
            // a call of a declared return type).
            let entry = declarations.add(node, keys, walked.errors_around(), element, at_node);
            push_children(ast, node, &walked, Some((entry, until)), &mut pending);
        }
        (self.tainted, self.tainted_declarations) = declarations.tainted();
        self.recovered.sort_unstable();
        self.recovered.dedup();
        Ok(())
    }

    /// Whether an error at `walked`'s node, whose span is `key`, is of the
    /// declaration that decides with it: at a declaration's plain name, an
    /// implicit `any`'s alone; at a declaration itself (`declaration`), any
    /// but under a value of a declared type, whose own type it is no part
    /// of; in a part that decides by its value, one where the checker typed
    /// the value `any` or with its error type, and an error of its
    /// iteration at a value iterated (a spread's, a `for…of` head's), which
    /// makes its elements `any` though the value's own type is the
    /// checker's. (An implicit `any`'s error is of an `any` the checker
    /// made, of a type it reads as `any[]` too: TS7005 at a read of an
    /// evolving array.)
    ///
    /// An error of iteration counts by the counting `around` the node
    /// (before the node's own, [`Walked::enter_typed`]): a value iterated
    /// that is a call of a declared type (`[...k()]`) has its elements
    /// `any` all the same.
    fn counts_at(
        &self,
        walked: &Walked,
        around: Counting,
        key: (u32, u32, u32),
        declaration: bool,
    ) -> bool {
        if walked.place == Place::Name {
            return self.implicit_any.binary_search(&key).is_ok();
        }
        let iteration = walked.place == Place::Iterated
            && !matches!(around, Counting::Declared)
            && self.iteration.binary_search(&key).is_ok();
        let counts = iteration
            || match walked.counting {
                Counting::Always | Counting::Made => true,
                Counting::Unmade => self.implicit_any.binary_search(&key).is_ok(),
                Counting::Declared => false,
            };
        let at_declaration = declaration && !matches!(walked.counting, Counting::Declared);
        (counts || at_declaration) && self.errors.binary_search(&key).is_ok()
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

    /// Whether an error of a call of a value that may be `null` or
    /// `undefined` ([`is_nullish_call_code`]) is reported at exactly `span`.
    pub(crate) fn is_nullish_call_at(&self, span: Span) -> bool {
        self.nullish_calls
            .binary_search(&(span.file.0, span.start, span.end))
            .is_ok()
    }

    /// Whether an error of another code than those is reported at exactly
    /// `span`.
    pub(crate) fn is_other_than_nullish_call_at(&self, span: Span) -> bool {
        self.not_nullish_calls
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
/// error at it (`errors`, as `counting` says), the declaration a `return`
/// in the body around it decides (`returns`: a body of no written return
/// type), and its [`Place`].
struct Walked {
    node: Node,
    reads: Option<usize>,
    errors: Option<usize>,
    counting: Counting,
    returns: Option<usize>,
    place: Place,
}

/// Where a node of the walk is, for the errors at it that count
/// ([`Covering::counts_at`]).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    /// The plain name of the declaration around it: an implicit `any`'s
    /// error alone counts.
    Name,
    /// A value iterated (an array spread's operand, a `for…of` head's
    /// value): an error of its iteration counts too.
    Iterated,
    /// Any other node.
    Other,
}

/// Which errors at a node count for the declaration it decides
/// ([`Walked`]). In a part that decides a type by its value (an
/// unannotated declaration's initializer, a returned expression), only an
/// error that made the value's type: a call's argument error leaves the
/// call at its declared return type (I-457).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Counting {
    /// Any error: a part that decides a type by what it writes (an
    /// annotation, a signature).
    Always,
    /// In a value part, where the nearest node the checker typed, at or
    /// around the node, is typed `any` or with its error type: an error
    /// counts.
    Made,
    /// In a value part, where that node is typed otherwise: an error of its
    /// iteration at a value iterated ([`Place::Iterated`],
    /// [`is_iteration_error_code`]) and an implicit `any`'s alone count.
    Unmade,
    /// In a value part, under a node of a type of its own that an error
    /// below it does not make (a call's declared return type, a cast's, a
    /// comma's left operand, whose value is dropped): no error counts.
    Declared,
}

/// The pseudo-declarations of a value of [`value_decided`]: the holder of
/// its reads and the holder of its errors.
#[derive(Clone, Copy)]
struct Holders {
    reads: usize,
    errors: usize,
}

impl Walked {
    /// The declaration a declaration at `self`'s node holds its errors for:
    /// the errors' holder around it, but none under a node of a type of
    /// its own, whose type it is no part of.
    fn errors_around(&self) -> Option<usize> {
        match self.counting {
            Counting::Declared => None,
            Counting::Always | Counting::Made | Counting::Unmade => self.errors,
        }
    }

    /// Enters `self`'s node, which the checker typed (`made`: `any` or its
    /// error type): inside a part that decides a type by its value, the
    /// counting is by the nearest node the checker typed. Of a call of a
    /// type of its own, the closures whose bodies decide it
    /// ([`closures_deciding`]), which keep the counting around the call.
    fn enter_typed(&mut self, ast: &Ast, checker: &Checker<'_>, made: bool) -> Vec<Node> {
        if !matches!(self.counting, Counting::Made | Counting::Unmade) {
            return Vec::new();
        }
        if made {
            self.counting = Counting::Made;
            return Vec::new();
        }
        if declares_its_type(ast, checker, self.node) {
            self.counting = Counting::Declared;
            return closures_deciding(ast, checker, self.node);
        }
        self.counting = Counting::Unmade;
        Vec::new()
    }

    /// A child of `self`'s node, with the same declarations.
    fn child(&self, node: Node) -> Walked {
        Walked {
            node,
            reads: self.reads,
            errors: self.errors,
            counting: self.counting,
            returns: self.returns,
            place: Place::Other,
        }
    }

    /// A child of `self`'s node whose value decides the declaration
    /// `entry`: its reads and its errors (by the value) are `entry`'s.
    fn value(&self, node: Node, entry: usize) -> Walked {
        self.value_held(
            node,
            Holders {
                reads: entry,
                errors: entry,
            },
        )
    }

    /// A child of `self`'s node whose reads `held.reads` holds and whose
    /// errors (by the value) `held.errors` does; under a node of a type of
    /// its own (a closure passed to a call of a declared return type), as
    /// that node's.
    fn value_held(&self, node: Node, held: Holders) -> Walked {
        let counting = match self.counting {
            Counting::Declared => Counting::Declared,
            Counting::Always | Counting::Made | Counting::Unmade => Counting::Unmade,
        };
        Walked {
            reads: Some(held.reads),
            errors: Some(held.errors),
            counting,
            ..self.child(node)
        }
    }
}

/// Pushes the children of `walked`'s node, which is the declaration
/// `entry` (whose deciding part ends at `until`) or none. Inside a
/// declaration's deciding part, both its reads and its errors are its own
/// (of an unannotated variable's, parameter's or property's, a binding
/// element's or an object literal's property, the errors by its value);
/// past it (an annotated variable's initializer), the declaration's around
/// it. A function's body decides nothing where its return type is written,
/// and, where it is not, decides by its reads and by the errors of what it
/// returns (the type it returns; any other error in it is no part of the
/// function's type, but an implicit `any` of a declaration inside it is,
/// through that declaration's reads).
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
    let function = is_function_like(ast, node);
    let body = function
        .then(|| node.body(ast))
        .filter(|body| !body.is_nil());
    let annotated = !node.type_(ast).is_nil();
    let counting = if function || annotated {
        Counting::Always
    } else {
        Counting::Unmade
    };
    // A comma's left operand is no part of its value, wherever the comma
    // is (a computed property name's `[(e, "k")]` is `"k"`).
    let comma_left = (node.kind(ast) == SyntaxKind::BinaryExpression
        && node.operator_token(ast).kind(ast) == SyntaxKind::CommaToken)
        .then(|| node.left(ast));
    let name = node.name(ast);
    let plain = !name.is_nil()
        && matches!(
            name.kind(ast),
            SyntaxKind::Identifier
                | SyntaxKind::PrivateIdentifier
                | SyntaxKind::StringLiteral
                | SyntaxKind::NumericLiteral
        );
    // A `return`'s expression decides the type of the body it is in.
    let returning = node.kind(ast) == SyntaxKind::ReturnStatement;
    // (An object's spread iterates nothing.)
    let spread = node.kind(ast) == SyntaxKind::SpreadElement;
    node.for_each_child(ast, |child| {
        let pushed = if Some(child) == comma_left {
            Walked {
                counting: Counting::Declared,
                ..walked.child(child)
            }
        } else if spread {
            Walked {
                place: Place::Iterated,
                ..walked.child(child)
            }
        } else if Some(child) == body {
            // What the body returns decides the declaration of the errors
            // around it (a closure that declares nothing, inside a body, none:
            // `[1].forEach(() => nope)` is no part of the body's function);
            // its reads, the reads' holder.
            let (returns, body_reads) = if annotated {
                (None, None)
            } else {
                (errors, reads)
            };
            match (returns, child.kind(ast) == SyntaxKind::Block) {
                // An arrow function's expression body is what it returns.
                (Some(holder), false) => Walked {
                    returns,
                    ..walked.value(child, holder)
                },
                _ => Walked {
                    reads: body_reads,
                    errors: None,
                    returns,
                    ..walked.child(child)
                },
            }
        } else if returning && let Some(holder) = walked.returns {
            walked.value(child, holder)
        } else if entry.is_some_and(|(_, until)| child.pos(ast) >= until) {
            walked.child(child)
        } else if entry.is_some() {
            // (A pattern a declaration names is written: an error at it, of
            // the value it takes apart, decides its elements.)
            Walked {
                reads,
                errors,
                counting: if child == name {
                    Counting::Always
                } else {
                    counting
                },
                place: if plain && child == name {
                    Place::Name
                } else {
                    Place::Other
                },
                ..walked.child(child)
            }
        } else {
            walked.child(child)
        };
        pending.push(pushed);
        false
    });
}

/// A value that decides the type of declarations that do not hold it
/// ([`value_decided`]).
struct Decided {
    declarations: Vec<Node>,
    value: Node,
    by: DecidedBy,
}

/// How a value of [`value_decided`] decides its declarations.
#[derive(Clone, Copy)]
enum DecidedBy {
    /// A `for…of` head's: its elements are the variables'.
    Iteration,
    /// An assignment's, to `target`, of an evolving variable, whose reads
    /// are of the type its assignments give it where each read is.
    Assignment { target: Node },
}

/// Where `node` holds a value that decides the type of declarations that
/// do not hold it, those declarations and the value (I-458): a `for…of`
/// head's iterated value, of the variables its list declares; and the
/// assigned value of an assignment to a variable the checker types by
/// its assignments (TypeScript's auto type, `autoType` or `autoArrayType`:
/// a `let` or `var` of no annotation and no initializer, or one of `null`
/// or `undefined` (`autoType`) or `[]` (`autoArrayType`), not a pattern,
/// not exported, not ambient, not a catch clause's;
/// `getTypeForVariableLikeDeclaration`).
fn value_decided(ast: &Ast, checker: &Checker<'_>, node: Node) -> Option<Decided> {
    match node.kind(ast) {
        SyntaxKind::ForOfStatement => {
            let list = node.initializer(ast);
            if list.kind(ast) != SyntaxKind::VariableDeclarationList {
                return None;
            }
            Some(Decided {
                declarations: list.declarations(ast).nodes(ast).iter().collect(),
                value: node.expression(ast),
                by: DecidedBy::Iteration,
            })
        }
        SyntaxKind::BinaryExpression
            if node.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken =>
        {
            let target = skip_parentheses(ast, node.left(ast));
            if target.kind(ast) != SyntaxKind::Identifier {
                return None;
            }
            let facts = checker.typed_facts().expression(target)?;
            let declaration = checker.sym(facts.symbol?).value_declaration;
            if declaration.is_nil() || declaration.kind(ast) != SyntaxKind::VariableDeclaration {
                return None;
            }
            // (The variable's declared type, as the check of the target
            // recorded it: the walk asks the checker nothing.)
            let declared = facts.declared?;
            let auto = declared == checker.auto_type || declared == checker.auto_array_type;
            auto.then(|| Decided {
                declarations: vec![declaration],
                value: node.right(ast),
                by: DecidedBy::Assignment { target },
            })
        }
        _ => None,
    }
}

/// Adds the pseudo-declarations of the value `decided` of
/// [`value_decided`] at `walked`'s node: one of its reads, held as the
/// reads around it are (what its value reads, they did before), and one of
/// its errors, held as the errors around it are (in a body none: an error
/// there is no part of the function's type; under a node of a type of its
/// own none: no part of that type). Each decides `decided`'s declarations;
/// an assignment's target is written, no read.
fn add_decided(
    declarations: &mut Declarations,
    walked: &Walked,
    decided: &Decided,
    written: &mut FxHashSet<Node>,
) -> Holders {
    let node = walked.node;
    let held = Holders {
        reads: declarations.add(node, Vec::new(), walked.reads, false, false),
        errors: declarations.add(node, Vec::new(), walked.errors_around(), false, false),
    };
    for holder in [held.reads, held.errors] {
        declarations.note_decided(holder, decided.declarations.clone());
    }
    if let DecidedBy::Assignment { target } = decided.by {
        declarations.note_evolving(&decided.declarations);
        written.insert(target);
    }
    held
}

/// Pushes the children of `node`, the pseudo-declarations `held` of the
/// value `decided` of [`value_decided`]: the value decides them, the rest
/// is `walked`'s.
fn push_value_children(
    ast: &Ast,
    node: Node,
    walked: &Walked,
    held: Holders,
    decided: &Decided,
    pending: &mut Vec<Walked>,
) {
    node.for_each_child(ast, |child| {
        // The value decides its declarations whatever is around it (a call
        // or a cast of a type of its own, a comma's left operand): a value
        // part of its own.
        pending.push(if child == decided.value {
            Walked {
                place: match decided.by {
                    DecidedBy::Iteration => Place::Iterated,
                    DecidedBy::Assignment { .. } => Place::Other,
                },
                counting: Counting::Unmade,
                ..walked.value_held(child, held)
            }
        } else {
            walked.child(child)
        });
        false
    });
}

/// Whether the checker's type `ty` of a value is `any` or its error type:
/// one an error may have made.
fn is_made_by_error(checker: &Checker<'_>, ty: TypeId) -> bool {
    checker.is_error_type(ty) || checker.ty(ty).flags.intersects(TypeFlags::ANY)
}

/// Of the call or tagged template `node` whose signature it resolved to is
/// a function's of no written return type, the closures of no written
/// return type its callee's value is: in parentheses, either branch of a
/// conditional, a comma's or an assignment's right operand, and the
/// operands TypeScript's type of a logical operator holds (a closure is
/// never falsy or nullish: of `&&` and `&&=` the right one; of `||`, `??`,
/// `||=` and `??=` the left one, and the right one where the left is no
/// closure). What their bodies return is the call's type. The rest of the
/// callee (a condition, a comma's left operand, an assignment's target, a
/// receiver, a closure of a written return type) decides nothing of it,
/// nor does a `new`'s class, whose instance is no type a body returns.
/// Linear in the callee's size; no node is the value of two callees.
fn closures_deciding(ast: &Ast, checker: &Checker<'_>, node: Node) -> Vec<Node> {
    let callee = match node.kind(ast) {
        SyntaxKind::CallExpression => node.expression(ast),
        SyntaxKind::TaggedTemplateExpression => node.tag(ast),
        _ => return Vec::new(),
    };
    let Some(signature) = checker
        .typed_facts()
        .expression(node)
        .and_then(|facts| facts.signature)
    else {
        return Vec::new();
    };
    let declaration = checker.sig(signature).declaration;
    if declaration.is_nil() || !is_unannotated_function(ast, declaration) {
        return Vec::new();
    }
    let mut closures = Vec::new();
    let mut values = vec![callee];
    while let Some(value) = values.pop() {
        match value.kind(ast) {
            SyntaxKind::ParenthesizedExpression => values.push(value.expression(ast)),
            SyntaxKind::ConditionalExpression => {
                values.push(value.when_true(ast));
                values.push(value.when_false(ast));
            }
            SyntaxKind::BinaryExpression => match value.operator_token(ast).kind(ast) {
                SyntaxKind::CommaToken
                | SyntaxKind::EqualsToken
                | SyntaxKind::AmpersandAmpersandToken
                | SyntaxKind::AmpersandAmpersandEqualsToken => values.push(value.right(ast)),
                SyntaxKind::BarBarToken
                | SyntaxKind::QuestionQuestionToken
                | SyntaxKind::BarBarEqualsToken
                | SyntaxKind::QuestionQuestionEqualsToken => {
                    let left = value.left(ast);
                    values.push(left);
                    if !matches!(
                        skip_parentheses(ast, left).kind(ast),
                        SyntaxKind::FunctionExpression | SyntaxKind::ArrowFunction
                    ) {
                        values.push(value.right(ast));
                    }
                }
                _ => {}
            },
            SyntaxKind::FunctionExpression | SyntaxKind::ArrowFunction
                if is_unannotated_function(ast, value) =>
            {
                closures.push(value);
            }
            _ => {}
        }
    }
    closures
}

/// Whether `node` is a function of no written return type.
fn is_unannotated_function(ast: &Ast, node: Node) -> bool {
    is_function_like(ast, node) && node.type_(ast).is_nil()
}

/// Whether `node` is of a type of its own, which an error inside it does
/// not make: a call or a `new` at its signature's declared return type
/// (not one whose type arguments the checker infers from the arguments,
/// [`infers_type_arguments`]), a tagged template's, a cast's.
fn declares_its_type(ast: &Ast, checker: &Checker<'_>, node: Node) -> bool {
    match node.kind(ast) {
        SyntaxKind::CallExpression
        | SyntaxKind::NewExpression
        | SyntaxKind::TaggedTemplateExpression => !infers_type_arguments(ast, checker, node),
        SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression => true,
        _ => false,
    }
}

/// Whether the call `node` resolved to an instance of a generic signature
/// whose type arguments it writes none of: the checker inferred them from
/// the arguments, which decide its type.
pub(crate) fn infers_type_arguments(ast: &Ast, checker: &Checker<'_>, node: Node) -> bool {
    if !node.type_arguments(ast).is_empty() {
        return false;
    }
    let Some(signature) = checker
        .typed_facts()
        .expression(node)
        .and_then(|facts| facts.signature)
    else {
        return false;
    };
    let target = checker.sig(signature).target;
    !target.is_nil() && !checker.sig(target).type_parameters.is_empty()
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
    /// The declarations whose type it decides beside the one around it
    /// (of a pseudo-declaration of [`value_decided`]), by their nodes.
    decides: Vec<Node>,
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
    /// The reads of each declaration by its node: the read's span, the
    /// declaration that holds the read, if any, and whether the checker
    /// typed the read `any` or with its error type.
    reads: FxHashMap<Node, Vec<Read>>,
    /// The evolving variables ([`value_decided`]) by their declarations'
    /// nodes: a read of one is of the type its assignments give it there,
    /// so only one the checker typed `any` (or with its error type), or an
    /// array of it (the auto array type's), is of a type an error made
    /// (I-458: `let v; v = f(1); v = 1; [v]` reads a `number`; of TS7034
    /// at its name too, a read the checker types by flow, `k = h(); k.has`,
    /// is of `h`'s type; a read of a type holding an `any` deeper,
    /// `() => any`, is I-494's).
    evolving: FxHashSet<Node>,
}

/// A read of [`Declarations`]: its span, the declaration that holds it, if
/// any, and whether the checker typed it `any` or with its error type.
struct Read {
    span: (u32, u32, u32),
    around: Option<usize>,
    made: bool,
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
            decides: Vec::new(),
        });
        if let (true, Some(owner)) = (element, around) {
            self.elements.entry(owner).or_default().push(index);
        }
        index
    }

    /// Notes that the declaration `index` decides the types of the
    /// declarations `decided` too.
    fn note_decided(&mut self, index: usize, decided: Vec<Node>) {
        if let Some(entry) = self.entries.get_mut(index) {
            entry.decides = decided;
        }
    }

    /// Notes an error that decides the declaration `index`'s type.
    fn note_error(&mut self, index: usize) {
        if let Some(entry) = self.entries.get_mut(index) {
            entry.holds_error = true;
        }
    }

    /// Notes the read at `span`, held by `around`, of the name whose value
    /// declaration is `declaration`, `made` where the checker typed it
    /// `any` or with its error type.
    fn note_read(
        &mut self,
        declaration: Node,
        (span, around): ((u32, u32, u32), Option<usize>),
        made: bool,
    ) {
        self.reads
            .entry(declaration)
            .or_default()
            .push(Read { span, around, made });
    }

    /// Notes that `declarations` are of evolving variables.
    fn note_evolving(&mut self, declarations: &[Node]) {
        self.evolving.extend(declarations.iter().copied());
    }

    /// The spans of the reads of every declaration that holds an error or
    /// such a read, and of those declarations and their names, sorted: a
    /// declaration that holds one marks the declarations around it too, a
    /// marked one whose name is a pattern its binding elements (each name
    /// of its value), and the reads of a marked one mark the declarations
    /// that hold them, and one that decides others' types those. Each
    /// declaration is marked once.
    fn tainted(mut self) -> (Vec<(u32, u32, u32)>, Vec<(u32, u32, u32)>) {
        let mut marked = vec![false; self.entries.len()];
        let by_node: FxHashMap<Node, usize> = self
            .entries
            .iter()
            .enumerate()
            .map(|(index, entry)| (entry.node, index))
            .collect();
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
            work.extend(
                std::mem::take(&mut entry.decides)
                    .into_iter()
                    .filter_map(|decided| by_node.get(&decided).copied()),
            );
            let node = entry.node;
            work.extend(self.elements.remove(&index).unwrap_or_default());
            let evolving = self.evolving.contains(&node);
            for read in self.reads.remove(&node).unwrap_or_default() {
                if evolving && !read.made {
                    continue;
                }
                tainted.push(read.span);
                work.extend(read.around);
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
