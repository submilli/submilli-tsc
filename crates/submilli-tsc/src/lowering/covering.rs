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
//! type, what it returns, with the reads in it (any other error or read
//! in a body is no part of the type, I-484, but an implicit `any` of a
//! declaration inside it is, through that declaration's reads in what it
//! returns); of a closure a call's type is what it returns (a closure
//! called where it is written, `closures_deciding`), what it returns
//! alone, not its parameters (I-490). An error counts at the node
//! it is reported at; at a declaration's plain name only an implicit
//! `any`'s; at an annotated declaration's own span none, an error of its
//! initializer's check (I-487); and in a part that decides a type by its
//! value (an unannotated
//! declaration's value, a returned expression) only where the checker
//! typed the value there `any` or with its error type: an argument's
//! error leaves its call at the declared return type (I-457); at a value
//! iterated, an error of its iteration, which makes its elements `any`.
//! A value decides declarations that do not hold it too (I-458): a
//! `for…of` head's, its variables, or the variables it assigns; an
//! assignment's (`=`, a logical assignment, a destructuring one), a
//! variable TypeScript types by its assignments (its auto type: a `let`
//! of no annotation and no initializer, or one of `null`, `undefined` or
//! `[]`); an evolving array's `push` or `unshift` arguments, or the value
//! of an element's assignment by a number (I-481). An evolving variable's
//! reads are of a type an error made only where the type the checker gave
//! the read holds an `any` ([`holds_any`], I-494).
//!
//! A read's declaration is its symbol's value declaration, or, of an
//! export's local (`export let v`), its exported symbol's (I-489).
//!
//! An error in a type node makes the type written there whatever it holds
//! (`"a" as keyof Nope`, `y is string` of no `y`): it decides the part its
//! type is of, and the evolving reads of what it decides (a writing mark).
//! A call of a type predicate in a condition narrows the name it passes in
//! the branch it guards: where the callee's read is of a type an error
//! made, so are the name's reads there. A conditional's condition decides
//! nothing of its value.
//!
//! Parts of their own (I-524). A type is the error's only where the parts
//! the error made are all that refuse it. The walk links each declaration
//! and value part (a returned expression, an annotation, an unannotated
//! declaration's value, a value that decides declarations that do not hold
//! it, and their branches, [`branches`]) to the declaration or part whose
//! type it is a part of ([`Walked::part_of`]). One no error decides whose
//! own type is refused for itself (asked by the lowering, [`Covering::own_parts`];
//! a written `any` and a class expression's value are, whatever is asked)
//! makes what holds it, and the reads of that which flow into a type,
//! [`Mixed`]: a refusal of what holds such a part stays once the errors
//! are fixed, and no error inside covers it.
//!
//! What it does not own: deciding what a construct is (the walk's), and
//! the errors themselves (the checks', reported as they are).

use submilli_front_end::compiler_error::CompilerFailure;
use submilli_front_end::{Diagnostic, Severity, Span};

use crate::ast::Ast;
use crate::ast::{is_type_node, skip_parentheses};
use crate::prelude::{
    Checker, Node, ObjectFlags, SignatureKind, SymbolFlags, SymbolId, SyntaxKind, TypeFlags, TypeId,
};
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

/// The code of the pin's error of a cast whose types do not overlap
/// (TS2352, `checkAssertionDeferred`): about the conversion, not about the
/// type the cast writes, which is the cast's own whatever is reported
/// (I-524).
const CONVERSION_CODE: i32 = 2352;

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
    /// The spans of the errors of another code than a cast's conversion
    /// ([`CONVERSION_CODE`]), sorted.
    not_conversions: Vec<(u32, u32, u32)>,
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
    /// The spans of every property or method signature the walk met,
    /// sorted: whether an error decides the type of one is the walk's
    /// (I-486), by what it writes.
    walked_signatures: Vec<(u32, u32, u32)>,
    /// The spans of the errors of the checks beside the checker (of no
    /// code: the rules', the gates'), sorted.
    beside: Vec<(u32, u32, u32)>,
    /// The spans of the arguments of the calls that infer their type
    /// arguments into the type they return ([`infers_type_arguments`],
    /// [`returns_type_variables`]) that an error decides the type of (as
    /// the walk decides a declaration's), sorted: such an error may make
    /// the call's type, whatever it holds (`g(nope)` of a `g<T>(x: T):
    /// (keyof T)[]`), and one of a type of its own makes nothing of it
    /// (`h(nope)` of an `h<T>(x: T): symbol[]`; `h(() => { nope; return s;
    /// })`, I-524).
    inferred_arguments: Vec<(u32, u32, u32)>,
    /// The spans of the outermost type nodes of the script (an annotation,
    /// a type argument, an alias's type), sorted: a type written there of
    /// an error (`keyof Nope`, `y is string` of no `y`) is the error's
    /// whatever it holds.
    type_nodes: Vec<(u32, u32, u32)>,
    /// Whether any error was reported, located or not: a tree with a
    /// placeholder is only made then.
    reported: bool,
    /// The walk's declarations, kept for the parts of their own
    /// ([`Self::own_parts`], [`Self::mixed`]).
    graph: Declarations,
    /// Whether each of `graph`'s declarations is marked (holds an error or
    /// a read of a type an error made).
    marked: Vec<bool>,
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
        let mut not_conversions = Vec::new();
        let mut beside = Vec::new();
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
            if code.is_none() {
                beside.push(key);
            }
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
            if code != Some(CONVERSION_CODE) {
                not_conversions.push(key);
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
        not_conversions.sort_unstable();
        not_conversions.dedup();
        beside.sort_unstable();
        beside.dedup();
        Covering {
            errors: spans,
            elaborable,
            implicit_any,
            iteration,
            nullish_calls,
            not_nullish_calls,
            not_conversions,
            recovered: Vec::new(),
            tainted: Vec::new(),
            tainted_declarations: Vec::new(),
            walked_signatures: Vec::new(),
            beside,
            type_nodes: Vec::new(),
            inferred_arguments: Vec::new(),
            reported,
            graph: Declarations::default(),
            marked: Vec::new(),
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
        // The values that decide declarations that do not hold them
        // (`value_decided`), each with its holders and place.
        let mut deciding: FxHashMap<Node, (Holders, Place)> = FxHashMap::default();
        // The reads of the error type of evolving variables, each with its
        // declaration, and the evolving variables an object rest writes:
        // those reads have no error for their root.
        let mut auto_recovered: Vec<((u32, u32, u32), Node)> = Vec::new();
        let suppressed = SuppressedLines::of(ast, root);
        // The root of each member, element or call chain met, by its nodes:
        // each chain is walked down once (`rest_read`).
        let mut spine_roots: FxHashMap<Node, Node> = FxHashMap::default();
        let mut rest_targets: FxHashSet<Node> = FxHashSet::default();
        // The arguments of the inferring calls not walked yet
        // (`inferred_arguments`).
        let mut arguments: FxHashSet<Node> = FxHashSet::default();
        let mut pending = vec![Walked {
            node: root,
            reads: None,
            errors: None,
            counting: Counting::Always,
            returns: None,
            place: Place::Other,
            called: false,
            part_of: None,
            part: false,
            split: false,
            in_alias: false,
            built: false,
        }];
        while let Some(mut walked) = pending.pop() {
            let node = walked.node;
            let start = starts.of(ast, node, root);
            let span = files.span(root, start, node.end(ast).max(start))?;
            let key = (span.file.0, span.start, span.end);
            let (typed, read, auto_typed) = match checker.typed_facts().expression(node) {
                Some(facts) => (
                    Some(facts.ty),
                    facts.symbol,
                    facts.declared.is_some_and(|declared| {
                        declared == checker.auto_type || declared == checker.auto_array_type
                    }),
                ),
                None => (None, None, false),
            };
            // An expression of the error type is the error's: its root is an
            // error reported elsewhere (I-200), but for one on a line a
            // suppression directive covers with no error within it (its own
            // error is the one hidden: no root), and a read of an object
            // rest's evolving target, or a member or call of one (whose error
            // type, `({ ...v } = o)`, is silent: no error's, I-524).
            if typed.is_some_and(|ty| checker.is_error_type(ty)) {
                // (One that reads a declaration has its root there, `q` of an
                // import of no module.)
                let hidden = suppressed.is_suppressed(start)
                    && span.start < span.end
                    && read.is_none_or(|symbol| symbol == checker.unknown_symbol)
                    && first_within(&self.errors, span, None).is_none();
                match rest_read(ast, checker, (node, read, auto_typed), &mut spine_roots) {
                    _ if hidden => {}
                    Some(declaration) => auto_recovered.push((key, declaration)),
                    None => self.recovered.push(key),
                }
            }
            if is_type_node(ast, node) && !is_type_node(ast, node.parent(ast)) {
                self.type_nodes.push(key);
            }
            if matches!(
                node.kind(ast),
                SyntaxKind::CallExpression | SyntaxKind::NewExpression
            ) && infers_type_arguments(ast, checker, node)
                && returns_type_variables(checker, node)
            {
                arguments.extend(node.arguments(ast).iter());
            }
            if let Some((callee, declaration, region)) = predicate_guard(ast, checker, node) {
                let mut key_of = |node: Node| -> Result<(u32, u32, u32), CompilerFailure> {
                    let start = starts.of(ast, node, root);
                    let span = files.span(root, start, node.end(ast).max(start))?;
                    Ok((span.file.0, span.start, span.end))
                };
                // (The predicate's declaration and its written type, of the
                // script's.)
                let predicate = checker
                    .typed_facts()
                    .expression(callee)
                    .and_then(|facts| facts.symbol)
                    .map(|symbol| value_declaration(checker, symbol))
                    .filter(|predicate| {
                        !predicate.is_nil()
                            && crate::ast::get_source_file_of_node(ast, *predicate) == root
                    });
                let written = predicate
                    .map(|predicate| predicate.type_(ast))
                    .filter(|written| {
                        !written.is_nil() && written.kind(ast) == SyntaxKind::TypePredicate
                    });
                let guard = Guard {
                    callee: key_of(callee)?,
                    written: written.map(&mut key_of).transpose()?,
                    declaration,
                    region: key_of(region)?,
                };
                declarations.guards.push(guard);
            }
            let made = typed.is_some_and(|ty| is_made_by_error(checker, ty));
            // A value decides its declarations whatever is around it (a call
            // or a cast of a type of its own, a comma's left operand): a value
            // part of its own.
            let decided_value = deciding.remove(&node);
            if let Some((held, place)) = decided_value {
                walked = Walked {
                    place,
                    counting: Counting::Unmade,
                    ..walked.value_held(node, held)
                };
            }
            if let Some(counting) = closures.remove(&node) {
                walked.counting = counting;
                // (A closure that is a value too, `(v = () => 1)()`, decides
                // its variable by its parameters as well.)
                walked.called = decided_value.is_none();
            }
            // An inferring call's argument holds the errors that decide its
            // type, held as the errors around it are.
            if arguments.remove(&node) {
                let entry = declarations.add_argument(node, key, walked.errors_around());
                walked.errors = Some(entry);
            }
            // A value part of its own (a returned expression, an initializer,
            // a value that decides declarations that do not hold it, and their
            // branches): what decides it (its errors and reads) is held apart,
            // as the holders around it would hold it.
            // (Where its reads and its errors have holders of their own, a
            // value that decides declarations, each its own: a part's twin
            // holds its reads.)
            if walked.part || decided_value.is_some() {
                let part = declarations.add(node, Vec::new(), walked.errors, false, false);
                declarations.set_part(part, walked.part_of.filter(|_| !walked.built), vec![node]);
                let reads = if walked.reads == walked.errors {
                    part
                } else {
                    declarations.add(node, Vec::new(), walked.reads, false, false)
                };
                declarations.note_part_span(part, key, (reads != part).then_some(reads));
                walked.reads = Some(reads);
                walked.errors = Some(part);
                walked.part_of = Some(part);
                walked.split = true;
            }
            // A written `any` is a part of the type it is in that no error
            // makes, refused for itself (`v = { a: 1 as any }`, `m(): any`),
            // and so is a class expression's value, a constructor the
            // lowering has no type of whatever its parts are.
            if let Some(holder) = walked.part_of.filter(|_| !walked.built) {
                match node.kind(ast) {
                    SyntaxKind::AnyKeyword => declarations.note_written_any(holder),
                    SyntaxKind::ClassExpression => declarations.note_class_value(holder),
                    _ => {}
                }
            }
            let around = walked.counting;
            if typed.is_some() {
                for closure in walked.enter_typed(ast, checker, made) {
                    closures.insert(closure, around);
                }
            }
            if let (Some(symbol), Some(ty), false) = (read, typed, written.contains(&node)) {
                let declaration = value_declaration(checker, symbol);
                if !declaration.is_nil() {
                    // (Whether the read is of a type an error made is asked
                    // of an evolving variable's alone, once the walk knows
                    // them: `Declarations::tainted`.)
                    let read_made = if made {
                        ReadMade::Made
                    } else {
                        ReadMade::Asked(ty)
                    };
                    declarations.note_read(
                        declaration,
                        (key, walked.reads, walked.part_of),
                        (read_made, flows_into_part(ast, node, &walked)),
                    );
                }
            } else if let Some(alias) = aliased_reference(ast, checker, node) {
                // A type written through an alias of the script is of the
                // alias's type: the alias's reads (`type T = typeof v` of a
                // `v` an error typed, I-481) are its too.
                declarations.note_read(
                    alias,
                    (key, walked.reads, walked.part_of),
                    (ReadMade::Made, flows_into_part(ast, node, &walked)),
                );
            }
            let declared_until = decided_until(ast, node);
            // (An annotated declaration's type is its annotation's: an error
            // at its own span, past the annotation, is of its initializer's
            // check, `p: number = v = "a"`, I-487.)
            let whole = declared_until.is_some_and(|until| until >= node.end(ast));
            let annotated_declaration = declared_until.is_some() && !whole;
            let at_node = !annotated_declaration
                && self.counts_at(&walked, around, key, declared_until.is_some());
            // An error at a node that declares nothing is of the
            // declaration around it.
            if declared_until.is_none()
                && at_node
                && let Some(holder) = walked.errors
            {
                declarations.note_error(holder);
                // (An implicit `any` at its name: the declaration's type is
                // the error's whole, whatever its parts are.)
                if walked.place == Place::Name {
                    declarations.note_implicit_any(holder);
                }
            }
            // An error in a type node makes the type written there whatever
            // it holds (`"a" as keyof Nope` is of `string | number |
            // symbol`, `y is string` of no `y`): it decides the part the
            // type is of, whatever the counting around it is, and its reads,
            // an evolving variable's of a type of no `any` too (I-524).
            if node.kind(ast) == SyntaxKind::TypeAliasDeclaration {
                walked.in_alias = true;
            }
            if let Some(holder) = walked.part_of
                && !walked.in_alias
                && self.errors.binary_search(&key).is_ok()
                && (is_type_node(ast, node) || {
                    let parent = node.parent(ast);
                    !parent.is_nil() && is_type_node(ast, parent)
                })
            {
                declarations.note_writing_error(holder);
            }
            if let Some(decided) = value_decided(ast, checker, node) {
                rest_targets.extend(decided.rests.iter().copied());
                let held = add_decided(&mut declarations, &walked, &decided, &mut written);
                let place = match decided.by {
                    DecidedBy::Iteration => Place::Iterated,
                    DecidedBy::Assignment | DecidedBy::ArrayOperation => Place::Other,
                };
                for value in &decided.values {
                    deciding.insert(*value, (held, place));
                }
                push_children((ast, &*checker), node, &walked, None, &mut pending);
                continue;
            }
            let Some(until) = declared_until else {
                // A closure of no written return type is a pseudo-declaration
                // of the walk, held as the errors around it are: what decides
                // its type (what it returns, its parameters) marks it, and so
                // what holds it as before, and a value of it is of a type the
                // error made (an operand, `f ?? (() => [...5])`, I-491).
                if matches!(
                    node.kind(ast),
                    SyntaxKind::FunctionExpression | SyntaxKind::ArrowFunction
                ) && node.type_(ast).is_nil()
                {
                    let closure = declarations.add(node, vec![key], walked.errors, false, false);
                    declarations.set_part(
                        closure,
                        walked.part_of.filter(|_| !walked.built),
                        vec![node],
                    );
                    walked.errors = Some(closure);
                    walked.part_of = Some(closure);
                }
                push_children((ast, &*checker), node, &walked, None, &mut pending);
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
            // Held by the declaration whose type it decides: in a body
            // none, which reaches the function by its reads in what the body
            // returns alone; under a node of a type of its own none,
            // whose type it is no part of (a closure's parameter passed to
            // a call of a declared return type).
            // (A signature's type is decided by what it writes, which the
            // walk reads exactly; a value's by what the checker typed, of
            // which an error at a closure of a type of no `any` it reads as
            // undecided, `async () => …` of no `Promise`.)
            if matches!(
                node.kind(ast),
                SyntaxKind::PropertySignature | SyntaxKind::MethodSignature
            ) {
                self.walked_signatures.push(key);
            }
            let entry = declarations.add(node, keys, walked.errors_around(), element, at_node);
            declarations.set_part(
                entry,
                walked.part_of.filter(|_| !walked.built),
                own_questions(ast, node),
            );
            push_children(
                (ast, &*checker),
                node,
                &walked,
                Some((entry, until)),
                &mut pending,
            );
        }
        self.recovered.extend(
            auto_recovered
                .into_iter()
                .filter(|(_, declaration)| !rest_targets.contains(declaration))
                .map(|(key, _)| key),
        );
        let marks = declarations.tainted(checker, &self.errors);
        self.tainted = marks.tainted;
        self.tainted_declarations = marks.declarations;
        self.inferred_arguments = marks.arguments;
        self.marked = marks.marked;
        self.graph = declarations;
        self.walked_signatures.sort_unstable();
        self.walked_signatures.dedup();
        // (A type node inside an expression inside a type node, a
        // parameter's type inside a function type, is within the outer one:
        // only the outermost are kept, which do not overlap.)
        self.type_nodes
            .sort_unstable_by_key(|&(file, start, end)| (file, start, std::cmp::Reverse(end)));
        let mut outermost: Vec<(u32, u32, u32)> = Vec::with_capacity(self.type_nodes.len());
        for node in std::mem::take(&mut self.type_nodes) {
            let within = outermost
                .last()
                .is_some_and(|last| last.0 == node.0 && node.2 <= last.2);
            if !within {
                outermost.push(node);
            }
        }
        self.type_nodes = outermost;
        self.recovered.sort_unstable();
        self.recovered.dedup();
        Ok(())
    }

    /// Whether an error at `walked`'s node, whose span is `key`, is of the
    /// declaration that decides with it: at a declaration's plain name, an
    /// implicit `any`'s alone; at a declaration itself (`declaration`), any
    /// but under a value of a declared type, whose own type it is no part
    /// of (an annotated one's own span the walk leaves out); in a part that
    /// decides by its value, one where the checker typed the value `any`
    /// or with its error type, and an error of its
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

    /// Whether an error of another code than a cast's conversion
    /// ([`CONVERSION_CODE`]) is reported at exactly `span`.
    pub(crate) fn is_other_than_conversion_at(&self, span: Span) -> bool {
        self.not_conversions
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

    /// Whether an error that may make a type of no `any` lies within
    /// `span`: one of the checks beside the checker (a rule's, STC0036 at a
    /// generic call its refusal holds, or a gate's), or one within a type node, where a
    /// type operator makes a type of the error's (`keyof Nope` is `string |
    /// number | symbol`).
    pub(crate) fn is_writing_error_within(&self, span: Span) -> bool {
        if first_within(&self.beside, span, None).is_some() {
            return true;
        }
        let file = span.file.0;
        let from = self
            .errors
            .partition_point(|error| *error < (file, span.start, 0));
        self.errors
            .get(from..)
            .into_iter()
            .flatten()
            .take_while(|(error_file, start, _)| *error_file == file && *start <= span.end)
            .filter(|(_, _, end)| *end <= span.end)
            .any(|&(_, start, end)| {
                // The type node that starts last at or before the error.
                let at = self
                    .type_nodes
                    .partition_point(|node| *node <= (file, start, u32::MAX));
                at.checked_sub(1)
                    .and_then(|index| self.type_nodes.get(index))
                    .is_some_and(|&(node_file, node_start, node_end)| {
                        node_file == file && node_start <= start && end <= node_end
                    })
            })
    }

    /// Whether an argument of a call that infers its type arguments into
    /// its type, whose type an error decides, lies within `span`: the
    /// call's type is of the error's `any` instantiated, which may hold no
    /// `any` (`{ r: g(nope) }`). Logarithmic in the arguments.
    pub(crate) fn is_inferred_argument_error_within(&self, span: Span) -> bool {
        first_within(&self.inferred_arguments, span, None).is_some()
    }

    /// Whether `span` is of a property or method signature the walk met
    /// that no error decides the type of (it holds none that counts for
    /// it, nor a read of a type an error made): an error inside it is
    /// about something else (its type parameter's constraint beside its
    /// implicit `any`, I-486).
    pub(crate) fn is_undecided_declaration(&self, span: Span) -> bool {
        let key = (span.file.0, span.start, span.end);
        self.walked_signatures.binary_search(&key).is_ok()
            && self.tainted_declarations.binary_search(&key).is_err()
    }

    /// [`is_tainted_within`](Self::is_tainted_within), but for what lies
    /// within one of `holes` (spans inside `span` sorted by start that do
    /// not overlap: a call's arguments, an operator's operands).
    pub(crate) fn is_tainted_within_outside(&self, span: Span, holes: &[Span]) -> bool {
        any_within_outside(&self.tainted, span, holes, false)
    }

    /// Whether `span` is of an expression the checker typed with its error
    /// type whose root is an error reported: one within it, or the
    /// declaration it reads (see `add_recovered`).
    pub(crate) fn is_recovered(&self, span: Span) -> bool {
        self.recovered
            .binary_search(&(span.file.0, span.start, span.end))
            .is_ok()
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

/// What of a program is of a type a part of its own makes refused, whatever
/// its errors are ([`Covering::mixed`], I-524): the spans of the
/// declarations and value parts whose type holds such a part (one no error
/// decides, refused for itself: a written `any`, a `symbol`), and of the
/// reads of them that flow into a type, sorted. A refusal of what holds
/// one stays once the program's errors are fixed: no error covers it.
#[derive(Debug, Default)]
pub(crate) struct Mixed {
    declarations: Vec<(u32, u32, u32)>,
    /// Those of a type around them (of a parent, [`Declared::parent`]),
    /// and the reads: what makes a type that holds them mixed too.
    within: Vec<(u32, u32, u32)>,
}

impl Mixed {
    /// Whether `span` is of such a declaration (or its name) or part.
    pub(crate) fn is_declaration(&self, span: Span) -> bool {
        self.declarations
            .binary_search(&(span.file.0, span.start, span.end))
            .is_ok()
    }

    /// Whether such a read, or such a declaration or part of a type
    /// around it, lies within `span`, not within one of `holes` (as
    /// [`Covering::is_tainted_within_outside`] takes them).
    pub(crate) fn is_within_outside(&self, span: Span, holes: &[Span]) -> bool {
        any_within_outside(&self.within, span, holes, false)
    }
}

/// The most types [`Covering::own_parts`]' questions ask in each of the
/// lowering's two passes (`script`'s `settle_mixed`, the first of which
/// reads the checker's flags alone): past it a part is not asked, and is
/// of no type of its own (the base's cover).
pub(crate) const MAX_OWN_QUESTIONS: usize = 1 << 16;

impl Covering {
    /// The declarations and value parts no error decides the type of (not
    /// marked), each by its index with the nodes whose types are its own
    /// (an expression's, a type node's): what [`Self::mixed`] asks whether
    /// it is refused for itself.
    pub(crate) fn own_parts(&self) -> impl Iterator<Item = (usize, &[Node])> {
        self.graph
            .entries
            .iter()
            .enumerate()
            .filter(|(index, entry)| {
                let marked = |index: usize| self.marked.get(index).copied().unwrap_or(false);
                let twin = match entry.kind {
                    EntryKind::Part { twin, .. } => twin,
                    EntryKind::Declaration | EntryKind::Argument { .. } => None,
                };
                !entry.own.is_empty() && !marked(*index) && !twin.is_some_and(marked)
            })
            .map(|(index, entry)| (index, entry.own.as_slice()))
    }

    /// The declarations and parts that write `any` in a deciding place,
    /// each with the nodes whose types are its own: what the lowering asks
    /// whether those types hold it (where an operator makes something
    /// else of it, they do not).
    pub(crate) fn written_any_parts(&self) -> impl Iterator<Item = (usize, &[Node])> {
        self.graph
            .entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| entry.written_any)
            .map(|(index, entry)| (index, entry.own.as_slice()))
    }

    /// What holds a part of its own refused for itself ([`Mixed`]): the
    /// declarations and parts `refused` (of [`Self::own_parts`]) and those
    /// that write `any`, and what their types are part of, through what
    /// holds them, the declarations they decide and their reads that flow
    /// into a type (a read in a body, a condition or a call's argument of a
    /// declared return type flows into none). Each declaration is visited
    /// once: linear in the walk.
    pub(crate) fn mixed(&self, ast: &Ast, refused: &[usize]) -> Mixed {
        let graph = &self.graph;
        if graph.entries.is_empty() {
            return Mixed::default();
        }
        let by_node = graph.by_node();
        let mut work: Vec<usize> = refused.to_vec();
        work.extend(
            graph
                .entries
                .iter()
                .enumerate()
                .filter_map(|(index, entry)| entry.class_value.then_some(index)),
        );
        let mut seen = vec![false; graph.entries.len()];
        let mut declarations = Vec::new();
        let mut within = Vec::new();
        // (A predicate of a type of its own narrows its names to it: their
        // reads in what it guards are of it too. One more pass takes them;
        // a predicate such reads make mixed in turn is not followed, which
        // keeps the walk linear.)
        let mut guards_taken = false;
        loop {
            let Some(index) = work.pop() else {
                if guards_taken {
                    break;
                }
                guards_taken = true;
                // (Where a part of its own lies in the predicate the guard's
                // declaration writes, not elsewhere in it: a parameter's
                // default is none of the narrowed type.)
                let mut mixed_so_far = declarations.clone();
                mixed_so_far.sort_unstable();
                mixed_so_far.dedup();
                let taken: Vec<bool> = graph
                    .guards
                    .iter()
                    .map(|guard| {
                        guard.written.is_some_and(|(file, start, end)| {
                            Span::new(submilli_front_end::FileId(file), start, end)
                                .is_ok_and(|span| first_within(&mixed_so_far, span, None).is_some())
                        })
                    })
                    .collect();
                for read in graph.guarded_reads_of(&taken) {
                    declarations.push(read.span);
                    if let Some(part_of) = read.part_of.filter(|_| read.flows) {
                        within.push(read.span);
                        work.push(part_of);
                    }
                }
                continue;
            };
            let (Some(mark), Some(entry)) = (seen.get_mut(index), graph.entries.get(index)) else {
                continue;
            };
            let part_span = match entry.kind {
                EntryKind::Argument { .. } => continue,
                EntryKind::Part { span, .. } => Some(span),
                EntryKind::Declaration => None,
            };
            if *mark || entry.implicit_any {
                continue;
            }
            *mark = true;
            declarations.extend(entry.spans.iter().copied());
            declarations.extend(part_span);
            if entry.parent.is_some() {
                within.extend(entry.spans.iter().copied());
                within.extend(part_span);
            }
            work.extend(entry.parent);
            work.extend(
                entry
                    .decides
                    .iter()
                    .filter_map(|decided| by_node.get(decided).copied()),
            );
            // (A use of an alias of the script is rooted at the alias's own
            // refusal, I-482.)
            if part_span.is_some() || entry.node.kind(ast) == SyntaxKind::TypeAliasDeclaration {
                continue;
            }
            // (A read an error is at, TS7005 of an implicit `any`, is of
            // the type the error made.)
            // (A read refused itself is of the type too; one that flows into
            // a type makes it so.)
            for read in graph.reads.get(&entry.node).into_iter().flatten() {
                if self.errors.binary_search(&read.span).is_ok() {
                    continue;
                }
                declarations.push(read.span);
                if let Some(part_of) = read.part_of.filter(|_| read.flows) {
                    within.push(read.span);
                    work.push(part_of);
                }
            }
        }
        for spans in [&mut declarations, &mut within] {
            spans.sort_unstable();
            spans.dedup();
        }
        Mixed {
            declarations,
            within,
        }
    }
}

/// A node of [`Covering::add_recovered`]'s walk, with the declarations
/// whose type what it holds decides: by its reads (`reads`) and by an
/// error at it (`errors`, as `counting` says), the declaration a `return`
/// in the body around it decides (`returns`: a body of no written return
/// type), its [`Place`], and whether it is a closure a call's type is
/// what it returns (`called`, [`closures_deciding`]).
struct Walked {
    node: Node,
    reads: Option<usize>,
    errors: Option<usize>,
    counting: Counting,
    returns: Option<usize>,
    place: Place,
    called: bool,
    /// The declaration (or the part of one) whose type the node's value
    /// or written type is a part of, if any ([`Declared::parent`]):
    /// none under a node of a type of its own (a call of a declared
    /// return type, a cast's operand), in a body, a condition or a comma's
    /// left operand.
    part_of: Option<usize>,
    /// Whether the node is a value part of `part_of` of its own (a
    /// returned expression, an unannotated declaration's initializer, a
    /// branch of one), made one when it is walked.
    part: bool,
    /// Whether the node is such a part, whose branches (a conditional's,
    /// a logical operator's operands, an array literal's elements) are
    /// parts of it in turn.
    split: bool,
    /// Whether the node is in an alias's declaration, whose errors decide
    /// nothing of its uses (`push_children`): no writing mark either.
    in_alias: bool,
    /// Whether the node is under a type an operator or a generic builds of
    /// it (a type reference's arguments, `keyof`, a conditional, an indexed
    /// access): what is written there is no part of its own of the type it
    /// is in (`ReturnType<(x: any) => number>` is `number`).
    built: bool,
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
            called: false,
            part_of: self.part_of,
            part: false,
            split: false,
            in_alias: self.in_alias,
            built: self.built,
        }
    }

    /// A child of `self`'s node that is no part of the type it is in.
    fn unpart(&self, node: Node) -> Walked {
        Walked {
            part_of: None,
            ..self.child(node)
        }
    }

    /// A child of `self`'s node that is a value part of `self`'s
    /// declaration or part.
    fn part(&self, node: Node) -> Walked {
        Walked {
            part: true,
            ..self.child(node)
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
            part_of: Some(held.reads),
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
/// and, where it is not, decides by the reads and the errors of what it
/// returns (the type it returns; any other error or read in it is no part
/// of the function's type, I-484, but an implicit `any` of a declaration
/// inside it is, through that declaration's reads in what it returns). A
/// closure a call's type is what it returns (`called`) decides it by that
/// alone, its parameters held by nothing (I-490).
fn push_children(
    (ast, checker): (&Ast, &Checker<'_>),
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
    // An alias's type is written: what its reads (`typeof v`) are decides
    // it, an error in it none (the error's type is in its uses, and an
    // alias of an error of its own, `new (...args?: any[]) => T`, decides
    // nothing of what is refused of them).
    let counting = if node.kind(ast) == SyntaxKind::TypeAliasDeclaration {
        Counting::Declared
    } else if function || annotated {
        Counting::Always
    } else {
        Counting::Unmade
    };
    // A comma's left operand is no part of its value, wherever the comma
    // is (a computed property name's `[(e, "k")]` is `"k"`).
    let comma_left = (node.kind(ast) == SyntaxKind::BinaryExpression
        && node.operator_token(ast).kind(ast) == SyntaxKind::CommaToken)
        .then(|| node.left(ast));
    // A conditional's condition is no part of its value either, and decides
    // nothing of what holds it (`return [f(1)].length > 0 ? s : 2`, I-524).
    let condition =
        (node.kind(ast) == SyntaxKind::ConditionalExpression).then(|| node.condition(ast));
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
    // Under a node of a type of its own (a call of a declared return type,
    // a cast), what is inside is no part of the type around it: of a cast,
    // its operand (its written type is the cast's).
    let declared_here = walked.counting == Counting::Declared;
    let unparted_all = declared_here
        && matches!(
            node.kind(ast),
            SyntaxKind::CallExpression
                | SyntaxKind::NewExpression
                | SyntaxKind::TaggedTemplateExpression
        );
    // A `satisfies`'s type writes nothing of the value's.
    let satisfied = (node.kind(ast) == SyntaxKind::SatisfiesExpression).then(|| node.type_(ast));
    // (A `const` assertion writes no type: its operand's is the cast's.)
    let unparted = (declared_here
        && matches!(
            node.kind(ast),
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression
        )
        && !is_const_assertion(ast, node))
    .then(|| node.expression(ast));
    // What a type operator or a generic builds of its operands: no part of
    // its own of the type it is in (`branches` takes a mapped type's
    // template apart).
    let builds = matches!(
        node.kind(ast),
        SyntaxKind::TypeReference
            | SyntaxKind::ExpressionWithTypeArguments
            | SyntaxKind::TypeOperator
            | SyntaxKind::ConditionalType
            | SyntaxKind::IndexedAccessType
            | SyntaxKind::MappedType
            | SyntaxKind::TemplateLiteralType
            | SyntaxKind::TypeQuery
            | SyntaxKind::ImportType
    );
    // The branches of a value part, parts of it in turn (`branches`).
    // (A set: a literal or a type of many parts asks of each child once.)
    let branches: FxHashSet<Node> = if walked.split {
        branches(ast, checker, node).into_iter().collect()
    } else {
        FxHashSet::default()
    };
    // A declaration's annotation is a part of its type (a function's
    // written result, an alias's type), and an unannotated one's value.
    let initializer = (entry.is_some()
        && matches!(
            node.kind(ast),
            SyntaxKind::VariableDeclaration
                | SyntaxKind::Parameter
                | SyntaxKind::PropertyDeclaration
                | SyntaxKind::PropertyAssignment
        ))
    .then(|| node.initializer(ast));
    let annotation = (entry.is_some() && annotated).then(|| node.type_(ast));
    node.for_each_child(ast, |child| {
        let pushed = if Some(child) == comma_left {
            Walked {
                counting: Counting::Declared,
                ..walked.unpart(child)
            }
        } else if Some(child) == condition {
            Walked {
                reads: None,
                errors: None,
                counting: Counting::Declared,
                ..walked.unpart(child)
            }
        } else if spread {
            Walked {
                place: Place::Iterated,
                ..walked.child(child)
            }
        } else if Some(child) == body {
            // What the body returns decides the declaration of the errors
            // around it (a closure that declares nothing, inside a body, none:
            // `[1].forEach(() => nope)` is no part of the body's function),
            // by its errors and its reads; the rest of the body decides
            // nothing of it (`f(1);` beside `return 1`, I-484).
            let returns = if annotated { None } else { errors };
            match (returns, child.kind(ast) == SyntaxKind::Block) {
                // An arrow function's expression body is what it returns.
                (Some(holder), false) => Walked {
                    returns,
                    part: true,
                    ..walked.value(child, holder)
                },
                _ => Walked {
                    reads: None,
                    errors: None,
                    returns,
                    ..walked.unpart(child)
                },
            }
        } else if walked.called && child.kind(ast) == SyntaxKind::Parameter {
            // A closure a call's type is what it returns: its parameters
            // decide nothing of the call, as the call's arguments do not
            // (`((x = nope) => s)()`, I-490).
            Walked {
                reads: None,
                errors: None,
                ..walked.unpart(child)
            }
        } else if returning && let Some(holder) = walked.returns {
            Walked {
                part: true,
                ..walked.value(child, holder)
            }
        } else if entry.is_some_and(|(_, until)| child.pos(ast) >= until) {
            walked.child(child)
        } else if let Some((index, _)) = entry {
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
                // (A type parameter's constraint decides no type it is of.)
                part_of: (child.kind(ast) != SyntaxKind::TypeParameter).then_some(index),
                part: Some(child) == initializer || Some(child) == annotation,
                ..walked.child(child)
            }
        } else if Some(child) == unparted {
            // (A cast's operand decides nothing of the type it writes: its
            // reads either, `f(1) as number | symbol`, I-524.)
            Walked {
                reads: None,
                ..walked.unpart(child)
            }
        } else if unparted_all
            || Some(child) == satisfied
            || child.kind(ast) == SyntaxKind::TypeParameter
        {
            // (A type parameter's constraint decides no type it is of.)
            walked.unpart(child)
        } else if branches.contains(&child) {
            walked.part(child)
        } else if builds {
            Walked {
                built: true,
                ..walked.child(child)
            }
        } else {
            walked.child(child)
        };
        pending.push(pushed);
        false
    });
}

/// Whether the read `node`, walked as `walked`, gives its own type to the
/// part it is in ([`Read::flows`]): it is the part itself, or a
/// shorthand's value, a spread's operand, a type query's name, the
/// receiver of an element read (an array's element is of each of its
/// parts), or a call's callee (what it returns may be of them).
fn flows_into_part(ast: &Ast, node: Node, walked: &Walked) -> bool {
    let parent = node.parent(ast);
    walked.split
        || matches!(
            parent.kind(ast),
            SyntaxKind::ShorthandPropertyAssignment
                | SyntaxKind::SpreadElement
                | SyntaxKind::SpreadAssignment
                | SyntaxKind::TypeQuery
        )
        || (matches!(
            parent.kind(ast),
            SyntaxKind::ElementAccessExpression | SyntaxKind::CallExpression
        ) && parent.expression(ast) == node)
}

/// Whether a value of the checker's type `ty` may be `null` or `undefined`
/// (of a union, a member's), as `??`'s type takes it.
fn may_be_nullish(checker: &Checker<'_>, ty: TypeId) -> bool {
    const NULLISH: TypeFlags = TypeFlags::NULL
        .union(TypeFlags::UNDEFINED)
        .union(TypeFlags::VOID)
        .union(TypeFlags::UNKNOWN);
    if checker.ty(ty).flags.intersects(NULLISH) {
        return true;
    }
    checker
        .ty(ty)
        .data
        .as_union_or_intersection_type()
        .is_some_and(|data| {
            checker.ty(ty).flags.intersects(TypeFlags::UNION)
                && data
                    .types
                    .iter()
                    .any(|member| checker.ty(*member).flags.intersects(NULLISH))
        })
}

/// Whether the cast `node` is a `const` assertion (`as const`, `<const>`),
/// whose type is its operand's (`isConstTypeReference`).
fn is_const_assertion(ast: &Ast, node: Node) -> bool {
    let written = node.type_(ast);
    !written.is_nil()
        && written.kind(ast) == SyntaxKind::TypeReference
        && written.type_arguments(ast).is_empty()
        && {
            let name = written.type_name(ast);
            name.kind(ast) == SyntaxKind::Identifier && &*name.text(ast) == "const"
        }
}

/// The children of the value part `node` whose types its own is made of
/// (its branches, each a part of it in turn): the expression in
/// parentheses, a conditional's branches, a logical operator's operands
/// (of `&&` the right one: its left one's is a falsy part), a comma's
/// right operand, an array literal's elements (its element type's); of a
/// type node, the types it is written of.
fn branches(ast: &Ast, checker: &Checker<'_>, node: Node) -> Vec<Node> {
    match node.kind(ast) {
        SyntaxKind::ParenthesizedExpression => vec![node.expression(ast)],
        SyntaxKind::ConditionalExpression => vec![node.when_true(ast), node.when_false(ast)],
        SyntaxKind::BinaryExpression => match node.operator_token(ast).kind(ast) {
            SyntaxKind::BarBarToken => vec![node.left(ast), node.right(ast)],
            // (Of `??`, the right one where TypeScript's type of the operator
            // may hold it: past a left one that may be nullish, not one of
            // `any`, the error's, which a fixed program's is rarely.)
            SyntaxKind::QuestionQuestionToken => {
                let left = node.left(ast);
                let reaches = checker
                    .typed_facts()
                    .expression(skip_parentheses(ast, left))
                    .is_some_and(|facts| {
                        !is_made_by_error(checker, facts.ty) && may_be_nullish(checker, facts.ty)
                    });
                if reaches {
                    vec![left, node.right(ast)]
                } else {
                    vec![left]
                }
            }
            SyntaxKind::AmpersandAmpersandToken | SyntaxKind::CommaToken => vec![node.right(ast)],
            _ => Vec::new(),
        },
        SyntaxKind::ArrayLiteralExpression => node.elements(ast).iter().collect(),
        // A type written of its parts: a union's or an intersection's
        // members, an array's element, a tuple's elements, a function
        // type's result (its parameters are declarations of it); a mapped
        // type's template, its values (its keys are its constraint's).
        SyntaxKind::UnionType
        | SyntaxKind::IntersectionType
        | SyntaxKind::ArrayType
        | SyntaxKind::TupleType
        | SyntaxKind::ParenthesizedType
        | SyntaxKind::OptionalType
        | SyntaxKind::RestType
        | SyntaxKind::NamedTupleMember
        | SyntaxKind::FunctionType => {
            let mut parts = Vec::new();
            node.for_each_child(ast, |child| {
                if is_type_node(ast, child) {
                    parts.push(child);
                }
                false
            });
            parts
        }
        // (A predicate's type, which a guard narrows its name to.)
        SyntaxKind::MappedType | SyntaxKind::TypePredicate => Some(node.type_(ast))
            .filter(|template| !template.is_nil())
            .into_iter()
            .collect(),
        _ => Vec::new(),
    }
}

/// The lines of a script a suppression directive (`// @ts-ignore`, `//
/// @ts-expect-error`) covers: those whose errors the program drops, the
/// next line of code after each directive, past blank and comment lines
/// (`getDiagnosticsWithPrecedingDirectives`). One pass over the lines.
struct SuppressedLines {
    line_starts: std::rc::Rc<[i32]>,
    suppressed: Vec<bool>,
}

impl SuppressedLines {
    fn of(ast: &Ast, root: Node) -> Self {
        let info = crate::ast::source_file_info(ast, root);
        if info.comment_directives.is_empty() {
            return SuppressedLines {
                line_starts: std::rc::Rc::from(Vec::new()),
                suppressed: Vec::new(),
            };
        }
        let line_starts = crate::scanner_util::get_ecma_line_starts(ast, root);
        let text = crate::ast::source_file_text(ast, root);
        let mut directive_lines: FxHashSet<i32> = FxHashSet::default();
        for directive in &info.comment_directives {
            directive_lines.insert(crate::scanner_util::compute_line_of_position(
                &line_starts,
                directive.loc.pos(),
            ));
        }
        let mut suppressed = Vec::with_capacity(line_starts.len());
        let mut pending = false;
        for (line, start) in line_starts.iter().enumerate() {
            suppressed.push(pending);
            let line = i32::try_from(line).unwrap_or(i32::MAX);
            if directive_lines.contains(&line) {
                pending = true;
            } else if !usize::try_from(*start)
                .is_ok_and(|start| is_comment_or_blank_line(&text, start))
            {
                pending = false;
            }
        }
        SuppressedLines {
            line_starts,
            suppressed,
        }
    }

    /// Whether the line of `position` is one a directive covers.
    fn is_suppressed(&self, position: i32) -> bool {
        if self.suppressed.is_empty() {
            return false;
        }
        let line = crate::scanner_util::compute_line_of_position(&self.line_starts, position);
        usize::try_from(line)
            .ok()
            .and_then(|line| self.suppressed.get(line))
            .copied()
            .unwrap_or(false)
    }
}

/// Whether the line at `pos` of `text` is blank or a line comment
/// (`isCommentOrBlankLine`).
fn is_comment_or_blank_line(text: &str, pos: usize) -> bool {
    let Some(rest) = text.as_bytes().get(pos..) else {
        return false;
    };
    let blanks = rest
        .iter()
        .take_while(|&&byte| byte == b' ' || byte == b'\t')
        .count();
    let rest = rest.get(blanks..).unwrap_or_default();
    rest.is_empty() || matches!(rest.first(), Some(b'\r' | b'\n')) || rest.starts_with(b"//")
}

/// The evolving variable's declaration of the error-typed `node` that reads
/// it (`read`, of the auto type) or is a member, an element or a call of
/// such a read (`v.a` of a `v` an object rest writes): where it is an
/// object rest's target, its error type is silent ([`Covering::add_recovered`]).
/// The chains' roots are kept in `roots` for every node of a chain walked
/// down: each chain is walked once, whatever nodes of it are asked.
fn rest_read(
    ast: &Ast,
    checker: &Checker<'_>,
    (node, read, auto_typed): (Node, Option<SymbolId>, bool),
    roots: &mut FxHashMap<Node, Node>,
) -> Option<Node> {
    if let Some(symbol) = read
        && auto_typed
    {
        let declaration = value_declaration(checker, symbol);
        return (!declaration.is_nil()).then_some(declaration);
    }
    let is_link = |node: Node| {
        matches!(
            node.kind(ast),
            SyntaxKind::PropertyAccessExpression
                | SyntaxKind::ElementAccessExpression
                | SyntaxKind::CallExpression
                | SyntaxKind::NonNullExpression
                | SyntaxKind::ParenthesizedExpression
        )
    };
    let mut walked = Vec::new();
    let mut root = node;
    while is_link(root) {
        if let Some(known) = roots.get(&root) {
            root = *known;
            break;
        }
        walked.push(root);
        root = root.expression(ast);
    }
    for link in walked {
        roots.insert(link, root);
    }
    if root == node || root.kind(ast) != SyntaxKind::Identifier {
        return None;
    }
    let facts = checker.typed_facts().expression(root)?;
    let auto = facts.declared.is_some_and(|declared| {
        declared == checker.auto_type || declared == checker.auto_array_type
    });
    if !auto || !checker.is_error_type(facts.ty) {
        return None;
    }
    let declaration = value_declaration(checker, facts.symbol?);
    (!declaration.is_nil()).then_some(declaration)
}

/// Of a condition `node` that guards a branch by a call of a type
/// predicate of a parameter (`if (isK(u)) …`, `isK(u) ? … : …`), the
/// call's callee, the declaration of the name the call passes
/// for the parameter, and the branch, where the checker narrows the name
/// to the predicate's type.
fn predicate_guard(ast: &Ast, checker: &mut Checker<'_>, node: Node) -> Option<(Node, Node, Node)> {
    let (condition, region) = match node.kind(ast) {
        SyntaxKind::IfStatement => (node.expression(ast), node.then_statement(ast)),
        SyntaxKind::ConditionalExpression => (node.condition(ast), node.when_true(ast)),
        // (Not `isK(u) && …`: the operator's refusal is its left
        // operand's, whose read of a type an error made covers it, D-620.)
        _ => return None,
    };
    let call = skip_parentheses(ast, condition);
    if call.kind(ast) != SyntaxKind::CallExpression || region.is_nil() {
        return None;
    }
    let signature = checker.typed_facts().expression(call)?.signature?;
    let predicate = checker.get_type_predicate_of_signature(signature);
    if predicate.is_nil() {
        return None;
    }
    let (kind, index) = {
        let predicate = checker.pred(predicate);
        (predicate.kind, predicate.parameter_index)
    };
    if kind != crate::prelude::TypePredicateKind::IDENTIFIER {
        return None;
    }
    let argument = call
        .arguments(ast)
        .iter()
        .nth(usize::try_from(index).ok()?)?;
    let argument = skip_parentheses(ast, argument);
    if argument.kind(ast) != SyntaxKind::Identifier {
        return None;
    }
    let symbol = checker.typed_facts().expression(argument)?.symbol?;
    let declaration = value_declaration(checker, symbol);
    (!declaration.is_nil()).then(|| {
        (
            skip_parentheses(ast, call.expression(ast)),
            declaration,
            region,
        )
    })
}

/// The nodes whose types are the declaration `node`'s own, asked where no
/// error decides it ([`Declared::own`]): its annotation (a variable's, a
/// parameter's, a property's; a function's or a method's written return
/// type, of what it returns; an alias's type), else its value (an
/// initializer, a property's, a shorthand's read); none of a declaration
/// typed by its context or its pattern.
fn own_questions(ast: &Ast, node: Node) -> Vec<Node> {
    let annotation = node.type_(ast);
    let written = (!annotation.is_nil()).then_some(annotation);
    let question = match node.kind(ast) {
        SyntaxKind::VariableDeclaration
        | SyntaxKind::Parameter
        | SyntaxKind::PropertyDeclaration => {
            written.or_else(|| Some(node.initializer(ast)).filter(|value| !value.is_nil()))
        }
        SyntaxKind::PropertyAssignment => {
            Some(node.initializer(ast)).filter(|value| !value.is_nil())
        }
        SyntaxKind::ShorthandPropertyAssignment => Some(node.name(ast)),
        SyntaxKind::PropertySignature
        | SyntaxKind::FunctionDeclaration
        | SyntaxKind::MethodDeclaration
        | SyntaxKind::MethodSignature
        | SyntaxKind::GetAccessor
        | SyntaxKind::SetAccessor
        | SyntaxKind::TypeAliasDeclaration => written,
        _ => None,
    };
    question.into_iter().collect()
}

/// A value that decides the type of declarations that do not hold it
/// ([`value_decided`]).
pub(super) struct Decided {
    pub(super) declarations: Vec<Node>,
    /// The values, children of the node that decides.
    pub(super) values: Vec<Node>,
    by: DecidedBy,
    /// The targets the node writes (an evolving variable's names an
    /// assignment writes): no reads.
    written: Vec<Node>,
    /// Whether the declarations are of evolving variables, whose reads are
    /// of the type their assignments give them where each is.
    evolving: bool,
    /// The evolving variables an object rest writes, of the error type
    /// whatever the value is (`getAssignedType` has no case for it).
    rests: Vec<Node>,
}

/// How a value of [`value_decided`] decides its declarations.
#[derive(Clone, Copy)]
enum DecidedBy {
    /// A `for…of` head's: its elements are the variables'.
    Iteration,
    /// An assignment's, of evolving variables, whose reads are of the type
    /// their assignments give them where each read is.
    Assignment,
    /// An evolving array's `push` or `unshift` arguments, or an element's
    /// assigned value, whose types its element type takes.
    ArrayOperation,
}

/// Where `node` holds values that decide the type of declarations that do
/// not hold them, those declarations and the values (I-458, I-481): a
/// `for…of` head's iterated value, of the variables its list declares or
/// of the evolving variables it assigns (a name, or one in a pattern);
/// the assigned value of an assignment (`=`, `&&=`, `||=`, `??=`) to an
/// evolving variable, or of a destructuring assignment to evolving
/// variables in its pattern; and an evolving array's operation
/// (`isEvolvingArrayOperationTarget`: `a.push(…)`, `a.unshift(…)`, the
/// arguments; `a[i] = v` of a number-like `i`, the value). An evolving
/// variable is one the checker types by its assignments (TypeScript's auto
/// type, `autoType` or `autoArrayType`: a `let` or `var` of no annotation
/// and no initializer, or one of `null` or `undefined` (`autoType`), or
/// a variable of `[]` (`autoArrayType`), not a pattern, not exported, not
/// ambient, not a catch clause's; `getTypeForVariableLikeDeclaration`),
/// as the check of its read recorded its declared type: the walk asks the
/// checker only whether an element's key is number-like.
pub(super) fn value_decided(ast: &Ast, checker: &mut Checker<'_>, node: Node) -> Option<Decided> {
    match node.kind(ast) {
        SyntaxKind::ForOfStatement => {
            let head = node.initializer(ast);
            let listed = head.kind(ast) == SyntaxKind::VariableDeclarationList;
            let (declarations, rests) = if listed {
                (
                    head.declarations(ast).nodes(ast).iter().collect(),
                    Vec::new(),
                )
            } else {
                // (The head's names are the elements' reads, typed as the
                // elements are: no target written.)
                let Targets {
                    declarations,
                    rests,
                    ..
                } = evolving_targets(ast, checker, head);
                if declarations.is_empty() && rests.is_empty() {
                    return None;
                }
                (declarations, rests)
            };
            Some(Decided {
                declarations,
                values: vec![node.expression(ast)],
                by: DecidedBy::Iteration,
                written: Vec::new(),
                evolving: !listed,
                rests,
            })
        }
        SyntaxKind::BinaryExpression => {
            let operator = node.operator_token(ast).kind(ast);
            let left = node.left(ast);
            let target = skip_parentheses(ast, left);
            let assigns = matches!(
                operator,
                SyntaxKind::EqualsToken
                    | SyntaxKind::AmpersandAmpersandEqualsToken
                    | SyntaxKind::BarBarEqualsToken
                    | SyntaxKind::QuestionQuestionEqualsToken
            );
            if !assigns {
                return None;
            }
            // (An element's assignment in parentheses, `(a[0]) = v`, is no
            // operation of the array: `isEvolvingArrayOperationTarget` takes
            // the element access as the assignment's own left operand.)
            if operator == SyntaxKind::EqualsToken
                && left.kind(ast) == SyntaxKind::ElementAccessExpression
            {
                let array = evolving_array(ast, checker, left.expression(ast))?;
                let key = checker
                    .typed_facts()
                    .expression(left.argument_expression(ast))?
                    .ty;
                if !checker.is_type_assignable_to_kind(key, TypeFlags::NUMBER_LIKE) {
                    return None;
                }
                return Some(Decided {
                    declarations: vec![array],
                    values: vec![node.right(ast)],
                    by: DecidedBy::ArrayOperation,
                    written: Vec::new(),
                    evolving: true,
                    rests: Vec::new(),
                });
            }
            // (A logical assignment's target is TypeScript's definite one:
            // typed by the declared type, as `=`'s. Of a pattern, the
            // pin's TS2364, the binder still assigns its names the value.)
            let Targets {
                declarations,
                written,
                defaults,
                rests,
            } = evolving_targets(ast, checker, target);
            let mut values = vec![node.right(ast)];
            values.extend(defaults);
            (!declarations.is_empty() || !rests.is_empty()).then(|| Decided {
                declarations,
                values,
                by: DecidedBy::Assignment,
                written,
                evolving: true,
                rests,
            })
        }
        SyntaxKind::CallExpression => {
            // (A callee in parentheses, `(a.push)(v)`, is no operation of
            // the array: `isEvolvingArrayOperationTarget` takes the call's
            // own callee; its receiver's parentheses, `(a).push`, are the
            // reference's, `getReferenceRoot`.)
            let callee = node.expression(ast);
            if callee.kind(ast) != SyntaxKind::PropertyAccessExpression {
                return None;
            }
            let name = callee.name(ast);
            let pushes = name.kind(ast) == SyntaxKind::Identifier
                && matches!(name.text(ast).as_ref(), "push" | "unshift");
            if !pushes {
                return None;
            }
            let array = evolving_array(ast, checker, callee.expression(ast))?;
            Some(Decided {
                declarations: vec![array],
                values: node.arguments(ast).iter().collect(),
                by: DecidedBy::ArrayOperation,
                written: Vec::new(),
                evolving: true,
                rests: Vec::new(),
            })
        }
        _ => None,
    }
}

/// The declaration of the evolving array `node` reads (in parentheses):
/// a name of TypeScript's auto array type ([`value_decided`]).
fn evolving_array(ast: &Ast, checker: &Checker<'_>, node: Node) -> Option<Node> {
    let name = skip_parentheses(ast, node);
    if name.kind(ast) != SyntaxKind::Identifier {
        return None;
    }
    let facts = checker.typed_facts().expression(name)?;
    let declaration = value_declaration(checker, facts.symbol?);
    (!declaration.is_nil()
        && declaration.kind(ast) == SyntaxKind::VariableDeclaration
        && facts.declared? == checker.auto_array_type)
        .then_some(declaration)
}

/// What an assignment target writes of evolving variables
/// ([`evolving_targets`]).
struct Targets {
    /// The declarations of the evolving variables it writes.
    declarations: Vec<Node>,
    /// The names that write them.
    written: Vec<Node>,
    /// The shorthands' defaults, which decide them too
    /// (`getAssignedTypeOfShorthandPropertyAssignment`).
    defaults: Vec<Node>,
    /// The declarations of the evolving variables an object rest writes, of
    /// the error type whatever the value is.
    rests: Vec<Node>,
}

/// The evolving variables ([`value_decided`]) that the assignment target
/// `target` writes ([`Targets`]): a name, or the names of an array or
/// object literal's pattern (an element, a property's value, a shorthand,
/// a spread or rest, a default's target), in parentheses. Linear in the
/// target's size.
fn evolving_targets(ast: &Ast, checker: &Checker<'_>, target: Node) -> Targets {
    let mut rests = Vec::new();
    let mut declarations = Vec::new();
    let mut written = Vec::new();
    let mut defaults = Vec::new();
    // The evolving variable's declaration a target name writes.
    let evolving_declaration = |node: Node| {
        let facts = checker.typed_facts().expression(node)?;
        let declaration = value_declaration(checker, facts.symbol?);
        (!declaration.is_nil()
            && declaration.kind(ast) == SyntaxKind::VariableDeclaration
            && facts.declared.is_some_and(|declared| {
                declared == checker.auto_type || declared == checker.auto_array_type
            }))
        .then_some(declaration)
    };
    let mut pending = vec![target];
    while let Some(node) = pending.pop() {
        let node = skip_parentheses(ast, node);
        match node.kind(ast) {
            SyntaxKind::Identifier => {
                if let Some(declaration) = evolving_declaration(node) {
                    declarations.push(declaration);
                    written.push(node);
                }
            }
            SyntaxKind::ArrayLiteralExpression => {
                pending.extend(node.elements(ast).iter());
            }
            SyntaxKind::ObjectLiteralExpression => {
                for property in node.properties(ast).iter() {
                    match property.kind(ast) {
                        SyntaxKind::PropertyAssignment => pending.push(property.initializer(ast)),
                        SyntaxKind::ShorthandPropertyAssignment => {
                            pending.push(property.name(ast));
                            let default = property.object_assignment_initializer(ast);
                            if !default.is_nil() {
                                defaults.push(default);
                            }
                        }
                        // An object rest's target is of the error type
                        // whatever the value is (`getAssignedType` has no
                        // case for it): written, decided by nothing (I-524).
                        SyntaxKind::SpreadAssignment => {
                            let rest = skip_parentheses(ast, property.expression(ast));
                            if rest.kind(ast) == SyntaxKind::Identifier
                                && let Some(declaration) = evolving_declaration(rest)
                            {
                                written.push(rest);
                                rests.push(declaration);
                            }
                        }
                        _ => {}
                    }
                }
            }
            SyntaxKind::SpreadElement => pending.push(node.expression(ast)),
            // A default's target (`[v = 1] = []`; its value is an
            // assignment of its own, which `value_decided` meets).
            SyntaxKind::BinaryExpression
                if node.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken =>
            {
                pending.push(node.left(ast));
            }
            _ => {}
        }
    }
    Targets {
        declarations,
        written,
        defaults,
        rests,
    }
}

/// The value declaration of the symbol `symbol` a read resolved to: of an
/// export's local (`export let v`, of no value declaration of its own),
/// the exported symbol's (`getExportSymbolOfValueSymbolIfExported`, I-489).
fn value_declaration(checker: &Checker<'_>, symbol: SymbolId) -> Node {
    let declaration = checker.sym(symbol).value_declaration;
    if !declaration.is_nil() {
        return declaration;
    }
    let exported = checker.get_export_symbol_of_value_symbol_if_exported(symbol);
    if exported.is_nil() {
        return Node::NIL;
    }
    checker.sym(exported).value_declaration
}

/// Adds the pseudo-declarations of the value `decided` of
/// [`value_decided`] at `walked`'s node: one of its reads, held as the
/// reads around it are (what its value reads, they did before), and one of
/// its errors, held as the errors around it are (in a body none: an error
/// there is no part of the function's type; under a node of a type of its
/// own none: no part of that type). Each decides `decided`'s declarations;
/// an assignment's targets are written, no reads.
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
    // (Its values are its own types, asked once.)
    declarations.set_part(held.reads, walked.part_of, decided.values.clone());
    declarations.set_part(held.errors, walked.part_of, Vec::new());
    for holder in [held.reads, held.errors] {
        declarations.note_decided(holder, decided.declarations.clone());
    }
    if decided.evolving {
        declarations.note_evolving(&decided.declarations);
    }
    written.extend(decided.written.iter().copied());
    held
}

/// Whether the checker's type `ty` of a value is `any` or its error type:
/// one an error may have made.
fn is_made_by_error(checker: &Checker<'_>, ty: TypeId) -> bool {
    checker.is_error_type(ty) || checker.ty(ty).flags.intersects(TypeFlags::ANY)
}

/// The most types [`holds_any`] reaches (pushed to its walk) before it
/// stops undecided.
const MAX_HELD_TYPES: usize = 512;

/// Whether the checker's type `ty` holds `any` or its error type, one an
/// error may have made ([`is_made_by_error`]): itself, a member of a union
/// or an intersection, a type argument of a reference (an array's or a
/// tuple's element, a generic instance's argument), and, of an anonymous
/// object type (an object literal's, a function type's), a property's
/// type, a call or construct signature's parameters and return type, an
/// index signature's value, and so a mapped type of no generic resolved
/// to its members (I-486, I-494). A declared interface's or class's
/// members are written, not made, and a generic type (a type parameter, a
/// generic mapped or a conditional type) is a leaf. `None` past
/// [`MAX_HELD_TYPES`] parts reached, each counted before it is asked for:
/// the walk is bounded whatever the type's size, and each type is
/// expanded once.
pub(crate) fn holds_any(checker: &mut Checker<'_>, ty: TypeId) -> Option<bool> {
    let mut seen: FxHashSet<TypeId> = FxHashSet::default();
    let mut walk = HeldWalk {
        pending: vec![ty],
        reached: 1,
    };
    while let Some(t) = walk.pending.pop() {
        if !seen.insert(t) {
            continue;
        }
        if is_made_by_error(checker, t) {
            return Some(true);
        }
        if let Some(data) = checker.ty(t).data.as_union_or_intersection_type() {
            let parts: Vec<TypeId> = data.types.iter().take(MAX_HELD_TYPES).copied().collect();
            for part in parts {
                walk.reach()?;
                walk.pending.push(part);
            }
        }
        let object_flags = checker.ty(t).object_flags;
        if object_flags.intersects(ObjectFlags::REFERENCE) {
            for part in checker.get_type_arguments(t).iter().copied() {
                walk.reach()?;
                walk.pending.push(part);
            }
            continue;
        }
        // An anonymous object type (an object literal's, a function type's)
        // and a mapped type of no generic (`Partial<{ a: any }>`, resolved
        // to its members) are made of their members.
        let anonymous = object_flags.intersects(ObjectFlags::ANONYMOUS);
        let resolved_mapped =
            object_flags.intersects(ObjectFlags::MAPPED) && !checker.is_generic_mapped_type(t);
        if !checker.ty(t).flags.intersects(TypeFlags::OBJECT) || !(anonymous || resolved_mapped) {
            continue;
        }
        for property in checker.get_properties_of_type(t).iter() {
            walk.reach()?;
            walk.pending.push(checker.get_type_of_symbol(*property));
        }
        for kind in [SignatureKind::CALL, SignatureKind::CONSTRUCT] {
            for signature in checker.get_signatures_of_type(t, kind).iter() {
                walk.reach()?;
                walk.pending
                    .push(checker.get_return_type_of_signature(*signature));
                let parameters = checker.sig(*signature).parameters.clone();
                for parameter in parameters {
                    walk.reach()?;
                    walk.pending.push(checker.get_type_of_symbol(parameter));
                }
            }
        }
        for info in checker.get_index_infos_of_type(t).iter() {
            walk.reach()?;
            walk.pending.push(checker.index_info(*info).value_type);
        }
    }
    Some(false)
}

/// The parts [`holds_any`] has yet to visit, and how many it has reached.
struct HeldWalk {
    pending: Vec<TypeId>,
    reached: usize,
}

impl HeldWalk {
    /// Counts one more part, before it is asked for: `None` past
    /// [`MAX_HELD_TYPES`].
    fn reach(&mut self) -> Option<()> {
        self.reached = self.reached.saturating_add(1);
        (self.reached <= MAX_HELD_TYPES).then_some(())
    }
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
    // (Of a union's signature, `(f ?? (() => [...5]))()` of an `f` of
    // `(() => number) | undefined`, each member's, I-492.)
    let members = match &checker.sig(signature).composite {
        Some(composite) if composite.is_union => composite.signatures.clone(),
        _ => vec![signature],
    };
    let unannotated = members.iter().any(|member| {
        let declaration = checker.sig(*member).declaration;
        !declaration.is_nil() && is_unannotated_function(ast, declaration)
    });
    if !unannotated {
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

/// Whether the generic signature the call `node` resolved an instance of
/// returns a type that holds its type parameters (`T`, `(keyof T)[]`):
/// its inferred type arguments, of its arguments, make the call's type;
/// of one of a type of its own (`symbol[]`) they make nothing of it.
fn returns_type_variables(checker: &mut Checker<'_>, node: Node) -> bool {
    let Some(signature) = checker
        .typed_facts()
        .expression(node)
        .and_then(|facts| facts.signature)
    else {
        return false;
    };
    let target = checker.sig(signature).target;
    if target.is_nil() {
        return false;
    }
    let returned = checker.get_return_type_of_signature(target);
    checker.could_contain_type_variables(returned)
}

/// The alias declaration of the script that the type reference `node`
/// names, as the check resolved it (the link `getTypeFromTypeReference`
/// keeps: the walk resolves nothing).
fn aliased_reference(ast: &Ast, checker: &Checker<'_>, node: Node) -> Option<Node> {
    if node.kind(ast) != SyntaxKind::TypeReference {
        return None;
    }
    let symbol = checker.symbol_node_links.try_get(node)?.resolved_symbol;
    if symbol.is_nil()
        || !checker
            .sym(symbol)
            .flags
            .intersects(SymbolFlags::TYPE_ALIAS)
    {
        return None;
    }
    checker
        .sym(symbol)
        .declarations
        .iter()
        .copied()
        .find(|declaration| declaration.kind(ast) == SyntaxKind::TypeAliasDeclaration)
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
/// whose body [`push_children`] reads apart; a type alias's whole, whose
/// reads (a type query's) decide it.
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
        | SyntaxKind::PropertySignature
        | SyntaxKind::TypeAliasDeclaration => Some(node.end(ast)),
        SyntaxKind::FunctionDeclaration
        | SyntaxKind::MethodDeclaration
        | SyntaxKind::MethodSignature
        | SyntaxKind::GetAccessor
        | SyntaxKind::SetAccessor => Some(node.end(ast)),
        _ => None,
    }
}

/// What an entry of [`Declarations`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EntryKind {
    /// A declaration (or a pseudo-declaration of the walk: a closure, a
    /// value that decides others).
    Declaration,
    /// A value part of its own, of its span; `twin` holds its reads where
    /// another holder does (a value that decides declarations, `Holders`):
    /// marked, the twin marks the part as one an error decides.
    Part {
        span: (u32, u32, u32),
        twin: Option<usize>,
    },
    /// An inferring call's argument (a holder of its errors), of its span
    /// ([`Covering::inferred_arguments`]).
    Argument { span: (u32, u32, u32) },
}

/// A declaration of [`Declarations`].
#[derive(Debug)]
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
    /// What it is: a declaration, a value part or an inferring call's
    /// argument.
    kind: EntryKind,
    /// The declaration (or part) whose type its own is a part of
    /// ([`Walked::part_of`]).
    parent: Option<usize>,
    /// The nodes whose types are its own (an expression's recorded type,
    /// a type node's), asked where no error decides it
    /// ([`Covering::own_parts`]).
    own: Vec<Node>,
    /// Whether it writes `any` in a part of its type.
    written_any: bool,
    /// Whether a class expression's value is a part of its type, which the
    /// lowering has no type of whatever its parts are.
    class_value: bool,
    /// Whether an error in a type node decides its type
    /// ([`Declarations::propagate`]'s writing marks).
    writing: bool,
    /// Whether an implicit `any`'s error is at its name: its type is the
    /// error's whole (TypeScript could type none of it), whatever its parts
    /// are ([`Covering::mixed`]).
    implicit_any: bool,
}

/// The declarations of a script a read may name, as a tree of what holds
/// what, and the reads that name each ([`Covering::add_recovered`]).
#[derive(Debug, Default)]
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
    /// The tests of type predicates in conditions: a read of the name one
    /// narrows in what it guards is of the type of the predicate, which an
    /// error may have made (`isK(u)` of a `u is keyof Nope`, I-524).
    guards: Vec<Guard>,
}

/// A read of [`Declarations`]: its span, the declaration that holds it, if
/// any, and whether the checker typed it `any` or with its error type.
#[derive(Debug)]
struct Read {
    span: (u32, u32, u32),
    around: Option<usize>,
    /// The declaration (or part) whose type the read is a part of
    /// ([`Walked::part_of`]).
    part_of: Option<usize>,
    /// Whether the read's own type flows into that part (the read is a part
    /// itself, a shorthand's value, a spread's operand, a type query's
    /// name), not what an operator makes of it (`v.n`, `typeof s`, `s ===
    /// s`).
    flows: bool,
    made: ReadMade,
}

/// Whether the checker typed a read [`Read`] `any` or with its error type
/// (`Made`), or else of which type, whose `any` (an evolving variable's
/// read of an `any` deeper, I-494) [`holds_any`] decides where it matters.
#[derive(Clone, Copy, Debug)]
enum ReadMade {
    Made,
    Asked(TypeId),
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
            kind: EntryKind::Declaration,
            parent: None,
            own: Vec::new(),
            written_any: false,
            class_value: false,
            writing: false,
            implicit_any: false,
        });
        if let (true, Some(owner)) = (element, around) {
            self.elements.entry(owner).or_default().push(index);
        }
        index
    }

    /// Adds the pseudo-declaration of the errors of the inferring call's
    /// argument `node`, of `span`, held by `around`; the index it has.
    fn add_argument(&mut self, node: Node, span: (u32, u32, u32), around: Option<usize>) -> usize {
        let index = self.add(node, Vec::new(), around, false, false);
        if let Some(entry) = self.entries.get_mut(index) {
            entry.kind = EntryKind::Argument { span };
        }
        index
    }

    /// Notes that the declaration `index`'s type is a part of `parent`'s,
    /// and the nodes whose types are its own.
    fn set_part(&mut self, index: usize, parent: Option<usize>, own: Vec<Node>) {
        if let Some(entry) = self.entries.get_mut(index) {
            entry.parent = parent;
            entry.own = own;
        }
    }

    /// Notes that the declaration `index` is the value part of `span`,
    /// whose reads its twin `reads` holds where it is not their holder.
    fn note_part_span(&mut self, index: usize, span: (u32, u32, u32), reads: Option<usize>) {
        if let Some(entry) = self.entries.get_mut(index) {
            entry.kind = EntryKind::Part { span, twin: reads };
        }
    }

    /// Notes that a class expression's value is a part of the declaration
    /// `index`'s type.
    fn note_class_value(&mut self, index: usize) {
        if let Some(entry) = self.entries.get_mut(index) {
            entry.class_value = true;
        }
    }

    /// Notes that the declaration `index` writes `any` in its type.
    fn note_written_any(&mut self, index: usize) {
        if let Some(entry) = self.entries.get_mut(index) {
            entry.written_any = true;
        }
    }

    /// Notes that the declaration `index` decides the types of the
    /// declarations `decided` too.
    fn note_decided(&mut self, index: usize, decided: Vec<Node>) {
        if let Some(entry) = self.entries.get_mut(index) {
            entry.decides = decided;
        }
    }

    /// Notes an error in a type node that decides the declaration
    /// `index`'s type ([`Declared::writing`]).
    fn note_writing_error(&mut self, index: usize) {
        if let Some(entry) = self.entries.get_mut(index) {
            entry.holds_error = true;
            entry.writing = true;
        }
    }

    /// Notes an implicit `any` at the name of the declaration `index`.
    fn note_implicit_any(&mut self, index: usize) {
        if let Some(entry) = self.entries.get_mut(index) {
            entry.implicit_any = true;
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
        (span, around, part_of): ((u32, u32, u32), Option<usize>, Option<usize>),
        (made, flows): (ReadMade, bool),
    ) {
        self.reads.entry(declaration).or_default().push(Read {
            span,
            around,
            part_of,
            flows,
            made,
        });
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
    ///
    /// An evolving variable's read is of a type an error made where the
    /// type the checker gave it holds an `any` ([`holds_any`]: an evolving
    /// array's `any[]`, an object's member, a function's return, I-494);
    /// past the walk's bound it is not, which leaves its refusal beside the
    /// error rather than hide one.
    fn tainted(&self, checker: &mut Checker<'_>, errors: &[(u32, u32, u32)]) -> Marks {
        let by_node = self.by_node();
        // (What an error in a type node decides, first: its evolving reads
        // are of a type the error made whatever they hold.)
        let writing_seeds = self
            .entries
            .iter()
            .enumerate()
            .filter_map(|(index, entry)| entry.writing.then_some(index))
            .collect();
        let writing = self
            .propagate(writing_seeds, &by_node, checker, (None, errors))
            .marked;
        let seeds = self
            .entries
            .iter()
            .enumerate()
            .filter_map(|(index, entry)| entry.holds_error.then_some(index))
            .collect();
        self.propagate(seeds, &by_node, checker, (Some(&writing), errors))
    }

    /// Each declaration by its node, as the declarations a value decides
    /// name them (an argument's holder of errors and a value part are
    /// none).
    fn by_node(&self) -> FxHashMap<Node, usize> {
        self.entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| entry.kind == EntryKind::Declaration)
            .map(|(index, entry)| (entry.node, index))
            .collect()
    }

    /// The spans of the reads of the declarations `work` marks, of those
    /// declarations and their names, and of the inferring calls' arguments
    /// it marks, sorted ([`Self::tainted`]): each declaration is marked
    /// once, so the work is linear.
    fn propagate(
        &self,
        work: Vec<usize>,
        by_node: &FxHashMap<Node, usize>,
        checker: &mut Checker<'_>,
        (writing, errors): (Option<&[bool]>, &[(u32, u32, u32)]),
    ) -> Marks {
        let mut marks = Marks {
            tainted: Vec::new(),
            declarations: Vec::new(),
            arguments: Vec::new(),
            marked: vec![false; self.entries.len()],
        };
        self.propagate_into(work, by_node, checker, writing, &mut marks);
        // The reads a predicate of a type an error made narrows, and what
        // they mark (`guarded_reads`).
        marks.tainted.sort_unstable();
        let guarded = self.guarded_reads(&marks.tainted, errors);
        if !guarded.is_empty() {
            let mut work = Vec::new();
            for (span, around) in guarded {
                marks.tainted.push(span);
                work.extend(around);
            }
            self.propagate_into(work, by_node, checker, writing, &mut marks);
        }
        for spans in [
            &mut marks.tainted,
            &mut marks.declarations,
            &mut marks.arguments,
        ] {
            spans.sort_unstable();
            spans.dedup();
        }
        marks
    }

    /// The reads narrowed by a predicate of a type an error made: of the
    /// name a guard's call tests (`isK(u)` of an `isK(u: unknown): u is
    /// keyof Nope`, whose callee's read is of `tainted`, sorted), in what
    /// the guard guards; each with what holds it. Each declaration's
    /// guarded places are merged, and each read is asked once of them: of
    /// the reads and guards' size and its logarithm.
    fn guarded_reads(
        &self,
        tainted: &[(u32, u32, u32)],
        errors: &[(u32, u32, u32)],
    ) -> Vec<((u32, u32, u32), Option<usize>)> {
        // (Where the error decides the predicate's type: an error, or a read
        // of a type an error made, inside the predicate it writes.)
        let taken: Vec<bool> = self
            .guards
            .iter()
            .map(|guard| {
                tainted.binary_search(&guard.callee).is_ok()
                    && guard.written.is_some_and(|(file, start, end)| {
                        Span::new(submilli_front_end::FileId(file), start, end).is_ok_and(|span| {
                            first_within(errors, span, None).is_some()
                                || first_within(tainted, span, None).is_some()
                        })
                    })
            })
            .collect();
        self.guarded_reads_of(&taken)
            .into_iter()
            .map(|read| (read.span, read.around))
            .collect()
    }

    /// The reads of the names the guards `taken` (by their indices) narrow,
    /// in what each guards ([`Self::guarded_reads`]).
    fn guarded_reads_of(&self, taken: &[bool]) -> Vec<&Read> {
        let mut regions: FxHashMap<Node, Vec<(u32, u32, u32)>> = FxHashMap::default();
        for (guard, _) in self.guards.iter().zip(taken).filter(|(_, taken)| **taken) {
            regions
                .entry(guard.declaration)
                .or_default()
                .push(guard.region);
        }
        let mut guarded = Vec::new();
        for (declaration, mut places) in regions {
            places.sort_unstable();
            let mut merged: Vec<(u32, u32, u32)> = Vec::with_capacity(places.len());
            for place in places {
                match merged.last_mut() {
                    Some(last) if last.0 == place.0 && place.1 <= last.2 => {
                        last.2 = last.2.max(place.2);
                    }
                    _ => merged.push(place),
                }
            }
            for read in self.reads.get(&declaration).into_iter().flatten() {
                let (file, start, end) = read.span;
                let at = merged.partition_point(|place| (place.0, place.1) <= (file, start));
                let inside = at
                    .checked_sub(1)
                    .and_then(|index| merged.get(index))
                    .is_some_and(|place| place.0 == file && end <= place.2);
                if inside {
                    guarded.push(read);
                }
            }
        }
        guarded
    }

    /// [`Self::propagate`]'s walk of `work`, into `marks`.
    fn propagate_into(
        &self,
        mut work: Vec<usize>,
        by_node: &FxHashMap<Node, usize>,
        checker: &mut Checker<'_>,
        writing: Option<&[bool]>,
        marks: &mut Marks,
    ) {
        let Marks {
            tainted,
            declarations,
            arguments,
            marked,
        } = marks;
        while let Some(index) = work.pop() {
            let (Some(mark), Some(entry)) = (marked.get_mut(index), self.entries.get(index)) else {
                continue;
            };
            if *mark {
                continue;
            }
            *mark = true;
            declarations.extend(entry.spans.iter().copied());
            work.extend(entry.around);
            if let EntryKind::Argument { span: argument } = entry.kind {
                arguments.push(argument);
                continue;
            }
            work.extend(
                entry
                    .decides
                    .iter()
                    .filter_map(|decided| by_node.get(decided).copied()),
            );
            work.extend(self.elements.get(&index).into_iter().flatten().copied());
            // (An evolving variable's reads, of the type its assignments give
            // them, are of a type an error made where it holds the error's
            // `any`, or where an error in a type node decides it: of the
            // writing marks' own run, any.)
            let written =
                writing.is_none_or(|writing| writing.get(index).copied().unwrap_or(false));
            let evolving = self.evolving.contains(&entry.node) && !written;
            for read in self.reads.get(&entry.node).into_iter().flatten() {
                let of_error = match read.made {
                    ReadMade::Made => true,
                    ReadMade::Asked(_) if !evolving => true,
                    ReadMade::Asked(ty) => holds_any(checker, ty) == Some(true),
                };
                if !of_error {
                    continue;
                }
                tainted.push(read.span);
                work.extend(read.around);
            }
        }
    }
}

/// A test of a type predicate in a condition ([`Declarations::guards`]):
/// the read of the callee, the declaration of the name it tests, and the
/// place where the name is narrowed (the branch the condition guards).
#[derive(Debug)]
struct Guard {
    callee: (u32, u32, u32),
    /// The span of the predicate its declaration writes (`u is T`), if
    /// it writes one.
    written: Option<(u32, u32, u32)>,
    declaration: Node,
    region: (u32, u32, u32),
}

/// What [`Declarations::propagate`] marks, each list of spans sorted.
struct Marks {
    /// The reads of a type an error made.
    tainted: Vec<(u32, u32, u32)>,
    /// The declarations that hold an error or such a read, and their
    /// names.
    declarations: Vec<(u32, u32, u32)>,
    /// The inferring calls' arguments whose type an error decides.
    arguments: Vec<(u32, u32, u32)>,
    /// Whether each declaration, by its index, is marked.
    marked: Vec<bool>,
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
