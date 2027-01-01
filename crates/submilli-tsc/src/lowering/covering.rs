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
//! Row `any-ban`'s error (STC0065, PRF-015) counts as an implicit `any`'s:
//! at a written `any` in a type node, or at the expression where a made
//! `any` comes in (a narrowed read, `this` among them), whatever the type
//! that holds it. So does row `no-function-type`'s (STC0072, PRF-017), at
//! a read TypeScript narrows to `Function`.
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
//! A closure's parameter of no written type is of the type its context
//! gives it (`getContextuallyTypedParameterType`, [`contextual`](super::contextual)):
//! of a call, the callee and the arguments no context types, and the
//! closures before it ([`contextual_parameters`], I-533, I-525); of any
//! context, the parameter the contextual signature declares at its place,
//! and the type written around the closure where an instance makes its
//! `any` (`context_links`, I-548, I-551). Where one of them is of a type
//! an error made, so is the parameter's `any`.
//!
//! Parts of their own (I-524). A type is the error's only where the parts
//! the error made are all that refuse it. The walk links each declaration
//! and value part (a returned expression, an annotation, an unannotated
//! declaration's value, a value that decides declarations that do not hold
//! it, and their branches, [`branches`]) to the declaration or part whose
//! type it is a part of ([`Walked::part_of`]). One no error decides whose
//! own type is refused for itself (asked by the lowering, [`Covering::own_parts`];
//! a class expression's value is, whatever is asked)
//! makes what holds it, and the reads of that which flow into a type,
//! [`Mixed`]: a refusal of what holds such a part stays once the errors
//! are fixed, and no error inside covers it. So does a type written of a
//! shape the lowering has no form for whatever its parts are (a tuple of
//! a rest element, a constructor type, [`is_refused_shape`], I-528), also
//! under a type that keeps it (an array's element, a reference's or a
//! call's type argument, a bound, a heritage clause's, `built_types`,
//! I-548). A read of a mixed value for a type that holds no such part
//! (`ReturnType<typeof g>` of a `g` refused for a parameter) is not mixed
//! ([`Covering::uses`]).
//!
//! What gives a type a part no name in it declares (INT-116, D-1492): a
//! reference that leaves out a type argument is of the default its type
//! parameter writes ([`filled_defaults`]); a read of an `any` that an index
//! signature or a type parameter's bound writes is of that
//! ([`undeclared_sources`]); a conditional type the checker keeps undecided
//! is of both its branches. What a type drops is no part of it: a logical
//! operator's operand past one that decides it, a member of a union an
//! `unknown` absorbs, a call's parameters (its callee gives it its result
//! alone, [`Read::result_of`]). An `any` written in a construct the syntax
//! gate rejects is row `any-ban`'s error here though none is reported
//! ([`Covering::add_errors`], D-1495).
//!
//! What a read is narrowed to beside an error (INT-117, D-1596): a predicate
//! whose type an error made may guard one way to a read alone, or its call be a
//! member's, an element's or an assertion's. The checker's own walk is asked
//! what the other ways give ([`OtherWays`], [`GuardWalk`]); where that is of no
//! part refused for itself, the read's refusal is the error's. What an element
//! of a pattern takes of the value it is given is told by links
//! ([`PatternLinks`], D-1597).
//!
//! What it does not own: deciding what a construct is (the walk's), and
//! the errors themselves (the checks', reported as they are).

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::ops::Range;
use std::rc::Rc;

use submilli_front_end::compiler_error::CompilerFailure;
use submilli_front_end::{Severity, Span};

use crate::diagnostic::{Code, Diagnostic, Stc};

use crate::asserted::condition_asserted;
use crate::ast::Ast;
use crate::ast::{is_type_node, skip_parentheses};
use crate::prelude::{
    CheckMode, Checker, ElementFlags, FlowFlags, FlowNodeId, FlowState, LeftOutTests, Node,
    ObjectFlags, SignatureId, SignatureKind, SymbolFlags, SymbolId, SyntaxKind, TypeData,
    TypeFlags, TypeId,
};
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::Files;
use crate::type_parts::holds_part;
use rustc_hash::{FxHashMap, FxHashSet};

use super::alias_operators::skip_parenthesized_types;
use super::built_types::{Builder, BuiltTypes, is_prelude_alias, is_rest_tuple};
use super::contextual::{
    ContextLink, Contexts, Contextual, InstanceMemo, context_links, contextual_parameters,
    declared_arguments,
};
use super::evolving_reads::EvolvingReads;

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
#[derive(Clone, Debug, Default)]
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
    /// The spans of the calls of an `any` a circular read made
    /// (`pattern_rules::CircularReads::makes_call`), sorted.
    circular_calls: Vec<(u32, u32, u32)>,
    /// Those within no other, sorted.
    outer_circular_calls: Vec<(u32, u32, u32)>,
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
    /// The spans of the object literals' properties a later member writes
    /// again (`overwritten_members`), sorted: no part of the literal's
    /// type, holes of it (I-543).
    overwritten: Vec<(u32, u32, u32)>,
    /// The bodies of the script's functions, each with its function's
    /// span, sorted by start and then by the longest first: a body's
    /// statements are no part of the type of what holds the function
    /// ([`Mixed::is_within_outside`], I-541).
    bodies: Vec<((u32, u32, u32), (u32, u32, u32))>,
    /// Whether any error was reported, located or not: a tree with a
    /// placeholder is only made then.
    reported: bool,
    /// The walk's declarations, kept for the parts of their own
    /// ([`Self::own_parts`], [`Self::mixed`]).
    graph: Declarations,
    /// Whether each of `graph`'s declarations is marked (holds an error or
    /// a read of a type an error made).
    marked: Vec<bool>,
    /// What the forms the rules of features reported make
    /// (`feature_rules`): the classes whose constructor types their reads
    /// and type queries make (row `class-values`, STC0058), the tuples of
    /// a rest element their references are (row `tuple-rest`, STC0059).
    made: crate::feature_rules::Made,
    /// Whether row `arguments`' rule reported a read of the `arguments`
    /// object (STC0055, `function_rules`): what alone makes a type that
    /// holds its type (see [`Self::reports_arguments`]).
    arguments: bool,
}

impl Covering {
    /// The errors among `diagnostics`: the checker's by their `TS` codes,
    /// and the checks' beside it (an STC code, of no checker code).
    pub(crate) fn of(diagnostics: &[Diagnostic]) -> Self {
        let mut reported = false;
        let mut spans = Vec::new();
        let mut elaborable = Vec::new();
        let mut implicit_any = Vec::new();
        let mut iteration = Vec::new();
        let mut nullish_calls = Vec::new();
        let mut not_nullish_calls = Vec::new();
        let mut not_conversions = Vec::new();
        let mut beside = Vec::new();
        let mut arguments = false;
        for diagnostic in diagnostics {
            if diagnostic.severity != Severity::Error {
                continue;
            }
            reported = true;
            arguments |= diagnostic.code == Code::Stc(Stc::ArgumentsObject);
            let span = diagnostic.span;
            if span.end <= span.start {
                continue;
            }
            let key = (span.file.0, span.start, span.end);
            spans.push(key);
            let code = diagnostic.code.ts();
            if code.is_none() {
                beside.push(key);
            }
            if !code.is_some_and(is_own_error_code) {
                elaborable.push(key);
            }
            // (Row `any-ban`'s error at an expression is of an `any` that
            // comes in there, as an implicit `any`'s: of the value it is
            // at, whatever type holds it, PRF-015; so is row
            // `no-function-type`'s at a read narrowed to `Function`,
            // PRF-017, and row `prototype-mutation`'s at a generic class's
            // `prototype`, which TypeScript types with `any`, PRF-009.)
            if code.is_some_and(is_implicit_any_code)
                || diagnostic.code == Code::Stc(Stc::AnyBan)
                || diagnostic.code == Code::Stc(Stc::FunctionType)
                || diagnostic.code == Code::Stc(Stc::PrototypeMutation)
            {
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
            circular_calls: Vec::new(),
            outer_circular_calls: Vec::new(),
            tainted: Vec::new(),
            tainted_declarations: Vec::new(),
            walked_signatures: Vec::new(),
            beside,
            type_nodes: Vec::new(),
            inferred_arguments: Vec::new(),
            overwritten: Vec::new(),
            bodies: Vec::new(),
            reported,
            graph: Declarations::default(),
            marked: Vec::new(),
            made: crate::feature_rules::Made::default(),
            arguments,
        }
    }

    /// Adds the errors `diagnostics`, of no checker code, beside those
    /// reported before the lowering: a check's of the lowering's own (row
    /// `missing-read-storage`'s rule, `stored_reads`), or row `any-ban`'s that
    /// the syntax gate's error hides (`any_rules::Found::hidden`). Before
    /// [`Self::add_recovered`], which finds what they all cover.
    pub(crate) fn add_errors(&mut self, diagnostics: &[Diagnostic]) {
        // (The lists `of` makes of errors of no checker code, merged.)
        // (Every field named: those `of` leaves empty, which
        // `add_recovered` fills, too, so a list it gains is merged.)
        let Covering {
            errors,
            elaborable,
            implicit_any,
            iteration,
            nullish_calls,
            not_nullish_calls,
            not_conversions,
            recovered: _,
            circular_calls: _,
            outer_circular_calls: _,
            tainted: _,
            tainted_declarations: _,
            walked_signatures: _,
            beside,
            type_nodes: _,
            inferred_arguments: _,
            overwritten: _,
            bodies: _,
            reported,
            graph: _,
            marked: _,
            made: _,
            arguments,
        } = Self::of(diagnostics);
        self.reported |= reported;
        self.arguments |= arguments;
        for (spans, more) in [
            (&mut self.errors, errors),
            (&mut self.elaborable, elaborable),
            (&mut self.implicit_any, implicit_any),
            (&mut self.iteration, iteration),
            (&mut self.nullish_calls, nullish_calls),
            (&mut self.not_nullish_calls, not_nullish_calls),
            (&mut self.not_conversions, not_conversions),
            (&mut self.beside, beside),
        ] {
            if more.is_empty() {
                continue;
            }
            spans.extend(more);
            spans.sort_unstable();
            spans.dedup();
        }
    }

    /// Adds the expressions of the files `roots` (a script's, or a
    /// package's modules) that the checker typed with its error type, and
    /// the reads of a name whose declaration holds an error or such a read
    /// (the module documentation), found by one walk of their syntax, in a
    /// program with an error (in one without, there are none to add). The
    /// files are walked into one graph of declarations, so a read in one
    /// module of a declaration of another that holds an error is marked
    /// (INT-007). The reads a declaration holds are found once, and each
    /// declaration is marked once: the work is linear in the files.
    ///
    /// # Errors
    ///
    /// An internal failure for a node whose range does not fit its file.
    pub(crate) fn add_recovered(
        &mut self,
        checker: &mut Checker<'_>,
        files: &Files<'_>,
        roots: &[Node],
    ) -> Result<(), CompilerFailure> {
        if !self.reported {
            return Ok(());
        }
        let ast = files.ast();
        let own_files: FxHashSet<Node> = roots.iter().copied().collect();
        // The file being walked and its token starts: the
        // walk is depth first, so each file's nodes are walked together,
        // after its root.
        let Some(&first) = roots.first() else {
            return Ok(());
        };
        let mut root = first;
        let mut starts = TokenStarts::default();
        // The key of each predicate's written type a guard names.
        let mut written_keys: FxHashMap<Node, (u32, u32, u32)> = FxHashMap::default();
        let mut declarations = Declarations::default();
        // The targets of evolving variables' assignments: written, no read.
        let mut written: FxHashSet<Node> = FxHashSet::default();
        // The closures whose bodies decide a call of a type of its own
        // (`closures_deciding`), each with the counting around the call and
        // the part the call is of: the closure's result is the call's
        // value (I-532).
        let mut closures: FxHashMap<Node, (Counting, Option<usize>)> = FxHashMap::default();
        // The arguments of the calls that infer their type arguments into
        // the type they return, parts of the call's type (I-532).
        let mut argument_parts: FxHashSet<Node> = FxHashSet::default();
        // What `type_argument_parts` reads of each call's target signature.
        let mut target_names: FxHashMap<SignatureId, Option<TargetNames>> = FxHashMap::default();
        // The binding elements of unannotated declarations' patterns, each
        // with the nodes of the value at its key.
        let mut links = PatternLinks::default();
        // The type predicates' calls met, by their nodes (`predicate_call`).
        let mut guard_calls: FxHashMap<Node, usize> = FxHashMap::default();
        let mut guard_classes: FxHashMap<(Option<Node>, Option<(u32, u32, u32)>), usize> =
            FxHashMap::default();
        // The values that decide declarations that do not hold them
        // (`value_decided`), each with its holders and place.
        let mut deciding: FxHashMap<Node, (Holders, Place)> = FxHashMap::default();
        // The reads of the error type of evolving variables, each with its
        // declaration, and the evolving variables an object rest writes:
        // those reads have no error for their root.
        let mut auto_recovered: Vec<((u32, u32, u32), Node)> = Vec::new();
        // The root of each member, element or call chain met, by its nodes:
        // each chain is walked down once (`rest_read`).
        let mut spine_roots: FxHashMap<Node, Node> = FxHashMap::default();
        let mut rest_targets: FxHashSet<Node> = FxHashSet::default();
        // The arguments of the inferring calls not walked yet
        // (`inferred_arguments`).
        let mut arguments: FxHashSet<Node> = FxHashSet::default();
        // The values a call's instance is made of that type its closures'
        // parameters (`contextual_parameters`), not walked yet, each with
        // the call's pseudo-declaration that decides those parameters.
        let mut contextual: FxHashMap<Node, usize> = FxHashMap::default();
        // (The answers `contextual_parameters` asks of types, kept for the
        // walk: many closures and calls of one declaration ask the same.)
        let mut instance_memo = InstanceMemo::default();
        // The parameters of no written type of the closures met, each with
        // what its context writes its type at, and the calls' links whose
        // instance their own context decides too (`contextual`): linked once
        // the walk has met them all (I-548, I-551).
        let mut context: Vec<ContextLink> = Vec::new();
        let mut context_hubs: Vec<(Node, usize)> = Vec::new();
        // (The arguments of the calls not walked yet, each with the
        // parameter its callee declares for it.)
        let mut argument_contexts: FxHashMap<Node, Node> = FxHashMap::default();
        // (What the types built of the types written in them keep of those:
        // `built_types`.)
        let mut built_types = BuiltTypes::default();
        let mut evolving_reads = EvolvingReads::default();
        // (What gives a read of each type an `any` no name declares, asked
        // once per type: `any_source`.)
        let mut undeclared: FxHashMap<TypeId, AnySource> = FxHashMap::default();
        // (The defaults each generic type of the script writes, read once per
        // type: `filled_defaults`.)
        let mut type_defaults: FxHashMap<SymbolId, Vec<WrittenDefault>> = FxHashMap::default();
        let mut reported_aliases = ReportedAliases::default();
        let mut pattern_values = PatternValues::default();
        // What of the object literals met a later member writes again.
        let mut overwritten = Overwritten::default();
        let mut pending: Vec<Walked> = roots
            .iter()
            .rev()
            .map(|&file| Walked {
                node: file,
                reads: None,
                errors: None,
                counting: Counting::Always,
                returns: None,
                place: Place::Other,
                called: false,
                part_of: None,
                result_of: None,
                part: false,
                split: false,
                in_alias: false,
                built: None,
                through: None,
                overloaded: false,
                contexts: Contexts::default(),
            })
            .collect();
        while let Some(mut walked) = pending.pop() {
            let node = walked.node;
            if node != root && own_files.contains(&node) {
                root = node;
                starts = TokenStarts::default();
            }
            declarations.note_function(ast, checker, node);
            declarations
                .any_writes
                .extend(any_write(ast, checker, node));
            if node.kind(ast) == SyntaxKind::ObjectLiteralExpression {
                overwritten_members(ast, checker, node, &mut overwritten);
            }
            // (A property a later one writes again is no part of the
            // literal's type: `{ a: s, ...{ a: f(1) } }` is `{ a: any }`,
            // I-543.)
            let is_overwritten = overwritten.members.remove(&node);
            // (So is a spread of such a property, but for the others it
            // gives: `{ ...{ a: s, b: 1 }, a: f(1) }`.)
            let kept = overwritten.spreads.remove(&node);
            let around_spread = walked.part_of.filter(|_| kept.is_some());
            if is_overwritten || kept.is_some() {
                walked.part_of = None;
            }
            let start = starts.of(ast, node, root);
            let span = files.span(root, start, node.end(ast).max(start))?;
            let key = (span.file.0, span.start, span.end);
            // (A type built of what is written here that no error in it may
            // have made.)
            if let Some(builder) = walked.built
                && built_types.is_made(ast, checker, node)
                && !built_types.decides(ast, checker, builder)
            {
                walked.reads = None;
                walked.errors = None;
            }
            if is_overwritten {
                self.overwritten.push(key);
            }
            for declaration in kept.into_iter().flatten() {
                declarations.note_read(
                    declaration,
                    Holding {
                        node,
                        span: key,
                        around: None,
                        part_of: around_spread,
                        result_of: None,
                        through: None,
                        calls: 0,
                    },
                    (ReadMade::Made, true, false),
                );
            }
            let (typed, read, auto_typed, narrowed) = match checker.typed_facts().expression(node) {
                Some(facts) => (
                    Some(facts.ty),
                    facts.symbol,
                    facts.declared.is_some_and(|declared| {
                        declared == checker.auto_type || declared == checker.auto_array_type
                    }),
                    // (An element access of a literal key, `o["a"]`, is recorded
                    // at the type the flow walk narrowed its property to.)
                    facts.narrowed_inside
                        || facts.declared.is_some_and(|declared| declared != facts.ty),
                ),
                None => (None, None, false, false),
            };
            // An expression of the error type is the error's: its root is an
            // error reported elsewhere (I-200), but for a read of an object
            // rest's evolving target, or a member or call of one (whose error
            // type, `({ ...v } = o)`, is silent: no error's, I-524). (A
            // suppression directive hides no error in `submilli` mode, row
            // `suppression-directives`.)
            if self.made.circular_reads.makes_call(node) {
                self.circular_calls.push(key);
            }
            if typed.is_some_and(|ty| checker.is_error_type(ty)) {
                match rest_read(ast, checker, (node, read, auto_typed), &mut spine_roots) {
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
                argument_parts.extend(type_argument_parts(ast, checker, &mut target_names, node));
            }
            // A closure's parameter of no written type that the call's
            // instance types is decided by what the instance is made of: the
            // callee (its receiver's type arguments) and the arguments no
            // context types (I-533, I-525).
            // (One pseudo-declaration of each closure's parameters, each
            // passing its marks to the next closure's: a closure's
            // parameters are of the values no context types and of the
            // closures before it.)
            // (A call that infers its type arguments infers them from its own
            // context too, `inferTypeArguments`: `id((t) => …)` of an
            // annotated variable, I-548.)
            // (So are they of a type parameter's default, where nothing is
            // inferred.)
            if let Some(declared) = argument_contexts.remove(&node) {
                walked.contexts.value = Some(declared);
            }
            let of_call = walked.contexts.value;
            argument_contexts.extend(declared_arguments(ast, checker, node, of_call));
            if let Some(found) = contextual_parameters(ast, checker, &mut instance_memo, node) {
                let mut written = found.defaults.clone();
                written.extend(walked.contexts.value.filter(|_| found.chained));
                if let Some(hub) = declarations.add_contextual(node, found, &mut contextual) {
                    context_hubs.extend(written.into_iter().map(|written| (written, hub)));
                }
            }
            if is_function_like(ast, node) {
                context.extend(context_links(
                    ast,
                    checker,
                    &mut instance_memo,
                    node,
                    walked.contexts.value,
                ));
            }
            // A function's body (its statements, or the expression it
            // returns), which [`Mixed::is_within_outside`] leaves out of the
            // type of what holds the function.
            if is_function_like(ast, node) {
                let body = node.body(ast);
                if !body.is_nil() {
                    let start = starts.of(ast, body, root);
                    let span = files.span(root, start, body.end(ast).max(start))?;
                    self.bodies.push(((span.file.0, span.start, span.end), key));
                }
            }
            if let Some(PredicateCall {
                declaration,
                argument,
                asserts,
                predicate,
                ty,
            }) = predicate_call(ast, checker, node)
            {
                // (The declaration of the signature called, whatever names
                // the function, `r.f(u)` of an `r = { f: isK }`, and the
                // predicate it writes, of the script's.)
                let predicate = predicate.filter(|predicate| {
                    own_files.contains(&crate::ast::get_source_file_of_node(ast, *predicate))
                });
                let written = predicate
                    .map(|predicate| predicate.type_(ast))
                    .filter(|written| {
                        !written.is_nil() && written.kind(ast) == SyntaxKind::TypePredicate
                    });
                // (Keyed in its own file: the predicate may be another
                // module's, once per predicate.)
                let written = match written {
                    Some(written) => Some(match written_keys.get(&written) {
                        Some(key) => *key,
                        None => {
                            let file = crate::ast::get_source_file_of_node(ast, written);
                            let start = get_token_pos_of_node(ast, written, file, false);
                            let span = files.span(file, start, written.end(ast).max(start))?;
                            let key = (span.file.0, span.start, span.end);
                            written_keys.insert(written, key);
                            key
                        }
                    }),
                    None => None,
                };
                let classes = guard_classes.len();
                let class = *guard_classes.entry((predicate, written)).or_insert(classes);
                let guard = Guard {
                    written,
                    declaration,
                    argument,
                    asserts,
                    class,
                    is_refused: super::built_types::holds_refused_shape(checker, ty) != Some(false),
                };
                guard_calls.insert(node, declarations.guards.len());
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
            if let Some((counting, part_of)) = closures.remove(&node) {
                walked.counting = counting;
                // (A closure that is a value too, `(v = () => 1)()`, decides
                // its variable by its parameters as well.)
                walked.called = decided_value.is_none();
                // (What it returns is the call's value: a part of what the
                // call is a part of, I-532.)
                if walked.called {
                    walked.part_of = part_of;
                }
            }
            // An inferring call's argument holds the errors that decide its
            // type, held as the errors around it are; it is a part of the
            // call's type, which its type arguments make (I-532).
            let inferring_argument = arguments.remove(&node);
            let argument_part = argument_parts.remove(&node);
            if inferring_argument {
                let entry = declarations.add_argument(node, key, walked.errors_around());
                walked.errors = Some(entry);
            }
            if argument_part {
                walked.part = true;
                // (Of a call in no part, it counts by its own value.)
                if walked.part_of.is_none() && walked.counting == Counting::Always {
                    walked.counting = Counting::Unmade;
                }
            } else if inferring_argument {
                // (One that makes nothing of the call's type is no part of
                // what holds the call: `[1 as any]` of a `y: any[]` of a
                // `k<T>(x: T, y: any[]): T`, I-543.)
                walked.part_of = None;
            }
            // (A contextual source's reads and errors pass to the call's
            // pseudo-declaration of the parameters it decides too, through
            // holders between it and those around it: what holds it holds
            // them as before.)
            if let Some(hub) = contextual.remove(&node) {
                let reads = declarations.add_source(node, walked.reads, hub);
                let errors = if walked.errors == walked.reads {
                    reads
                } else {
                    declarations.add_source(node, walked.errors, hub)
                };
                walked.reads = Some(reads);
                walked.errors = Some(errors);
            }
            // A value part of its own (a returned expression, an initializer,
            // a value that decides declarations that do not hold it, and their
            // branches): what decides it (its errors and reads) is held apart,
            // as the holders around it would hold it.
            // (Where its reads and its errors have holders of their own, a
            // value that decides declarations, each its own: a part's twin
            // holds its reads.)
            // (A literal or a cast in no part, an argument of a call of a
            // declared return type, is one of its own: it is refused for a
            // part of its own as the fixed program refuses it. A pattern an
            // assignment or a `for…of` writes is no value.)
            if walked.part_of.is_none()
                && !walked.part
                && decided_value.is_none()
                && matches!(
                    node.kind(ast),
                    SyntaxKind::ArrayLiteralExpression
                        | SyntaxKind::ObjectLiteralExpression
                        | SyntaxKind::AsExpression
                        | SyntaxKind::TypeAssertionExpression
                )
                && !written.contains(&node)
                && !crate::ast::is_assignment_target(ast, node)
            {
                walked = walked.of_own_errors();
                walked.part = true;
            }
            let parent = parent_of((ast, checker), &mut built_types, &walked, node);
            // (An object's written in a conditional is one where that keeps
            // it: `Exclude<{ a: symbol; b: X } | 1, number>`, I-2307.)
            walked.part |= parent.is_some()
                && node.kind(ast) == SyntaxKind::TypeLiteral
                && walked.built.is_some_and(|builder| builder.conditional);
            // (A type written in one another type is built of is a part of
            // that one where it keeps it; else nothing under it is told
            // apart, as at the base.)
            if walked.part && walked.built.is_some() && parent.is_none() {
                walked.part = false;
            }
            if walked.part || decided_value.is_some() {
                let part = declarations.add(node, Vec::new(), walked.errors, false, false);
                declarations.set_part(part, parent, vec![node]);
                declarations.set_through(part, walked.through);
                // (A part of nothing is refused at itself: it makes no node
                // around it mixed.)
                if parent.is_none() && decided_value.is_none() {
                    declarations.set_apart(part);
                }
                walked.built = None;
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
            // A class expression's value is a part of the type it is in
            // that no error makes, refused for itself: a constructor the
            // lowering has no type of whatever its parts are. (A written
            // `any` is row `any-ban`'s error, STC0065, which covers its
            // uses as an implicit `any`'s, PRF-015.)
            if let Some(holder) = walked.part_of {
                match node.kind(ast) {
                    SyntaxKind::ClassExpression if walked.built.is_none() => {
                        declarations.note_class_value(holder);
                    }
                    // (So is an array literal's of a pattern's context that
                    // spreads an array: a tuple of a rest element.)
                    SyntaxKind::ArrayLiteralExpression
                        if walked.split && is_rest_literal(ast, checker, node) =>
                    {
                        declarations.note_class_value(holder);
                    }
                    // A type written of a shape the lowering has no form for
                    // whatever its parts are is a part of its own, refused
                    // for itself whatever an error makes of its parts (I-528):
                    // what holds it stays refused once they are fixed.
                    // (One written in a type another is built of, where that
                    // one keeps it: `Array<new () => X>`, I-548.)
                    // (So is a `symbol` the error's `any` takes in, `[symbol |
                    // X, 1][0]`, I-2307.)
                    _ if (is_refused_shape(ast, checker, node)
                        || walked.built.is_some()
                            && node.kind(ast) == SyntaxKind::SymbolKeyword
                            && super::built_types::union_of_any(ast, checker, node) != node)
                        && parent_of((ast, checker), &mut built_types, &walked, node).is_some() =>
                    {
                        let shape = declarations.add(node, vec![key], None, false, false);
                        declarations.set_part(shape, Some(holder), Vec::new());
                        declarations.note_class_value(shape);
                    }
                    _ => {}
                }
            }
            let around = walked.counting;
            if typed.is_some() {
                let part_of = walked.part_of.filter(|_| walked.built.is_none());
                for closure in walked.enter_typed(ast, checker, made) {
                    closures.insert(closure, (around, part_of));
                }
            }
            // An immediately invoked closure's parameters of no written type
            // are of its arguments' types (`getContextuallyTypedParameterType`):
            // each group of arguments decides its parameters, as values that
            // decide a declaration that does not hold them, of no part of the
            // call's type (I-532).
            for (group, parameters) in invoked_parameters(ast, node) {
                let Some(&first) = group.first() else {
                    continue;
                };
                let held = Holders {
                    reads: declarations.add(first, Vec::new(), walked.reads, false, false),
                    errors: declarations.add(
                        first,
                        Vec::new(),
                        walked.errors_around(),
                        false,
                        false,
                    ),
                };
                declarations.set_part(held.reads, None, group.clone());
                for holder in [held.reads, held.errors] {
                    declarations.note_decided(holder, parameters.clone());
                }
                for argument in group {
                    deciding.insert(argument, (held, Place::Other));
                }
            }
            // (What reads the `any` an error is at in an index signature or in
            // a type parameter's bound, which no name in the read is of,
            // `r["a"]` of a `T extends R`, `o.length` of a `T extends any[] |
            // string`: that error's, I-761, I-768.)
            let sources = undeclared_sources(ast, checker, node);
            for source in sources.types {
                if !undeclared.contains_key(&source) {
                    let found = any_source(
                        (ast, checker),
                        (files, &own_files, &self.errors),
                        &mut reported_aliases,
                        source,
                    )?;
                    undeclared.insert(source, found);
                }
                let Some(found) = undeclared.get(&source) else {
                    continue;
                };
                if found.reported {
                    self.recovered.push(key);
                    if let Some(holder) = walked.errors {
                        declarations.note_error(holder);
                    }
                }
                for (bound, writes_any) in &found.bounds {
                    // (A type of a type parameter that holds no `any` told,
                    // `Record<keyof P, any>`, is made by one written alone.)
                    if sources.untold && !writes_any {
                        continue;
                    }
                    declarations.note_read(
                        *bound,
                        Holding::of((ast, checker), node, key, &walked),
                        (ReadMade::Made, false, false),
                    );
                }
            }
            // (A type query's receiver gives the query no type of its own:
            // where the member's type holds no `any`, no error made it,
            // `typeof q.b` of a `q = { a: f(1), b: s }`, I-543.)
            let query_receiver = is_query_receiver_of_own_type(ast, checker, node);
            if let (Some(symbol), Some(ty), false) =
                (read, typed, written.contains(&node) || query_receiver)
            {
                // (One of an import's name is of what it imports.)
                let symbol = if checker.sym(symbol).flags.intersects(SymbolFlags::ALIAS) {
                    checker.resolve_alias(symbol)
                } else {
                    symbol
                };
                let declaration = value_declaration(ast, checker, symbol);
                if !declaration.is_nil() {
                    // (Whether the read is of a type an error made is asked
                    // of an evolving variable's alone, once the walk knows
                    // them: `Declarations::tainted`.)
                    let read_made = if made {
                        ReadMade::Made
                    } else {
                        ReadMade::Asked(ty)
                    };
                    evolving_reads.note(ast, checker, node);
                    declarations.note_read(
                        declaration,
                        Holding::of((ast, checker), node, key, &walked),
                        (
                            read_made,
                            flows_into_part((ast, checker), &mut built_types, node, &walked),
                            narrowed,
                        ),
                    );
                }
            } else if let Some(alias) = aliased_reference(ast, checker, node).filter(|alias| {
                // (Of a conditional one, of the branch it takes.)
                !is_decided_conditional(ast, checker, node, *alias) || {
                    let ty = checker.get_type_from_type_node(node);
                    holds_any(checker, ty) != Some(false)
                }
            }) {
                // A type written through an alias of the script is of the
                // alias's type: the alias's reads (`type T = typeof v` of a
                // `v` an error typed, I-481) are its too.
                declarations.note_read(
                    alias,
                    Holding::of((ast, checker), node, key, &walked),
                    (
                        ReadMade::Made,
                        // (A branch taken of a part of its own is the
                        // alias's, which that part makes mixed.)
                        (!is_conditional_alias(ast, alias)
                            || is_decided_conditional(ast, checker, node, alias) && {
                                let ty = checker.get_type_from_type_node(node);
                                super::built_types::keeps_refused_shape(checker, ty)
                            })
                            && flows_into_part((ast, checker), &mut built_types, node, &walked),
                        false,
                    ),
                );
            } else if let Some(member) = indexed_member(ast, checker, node) {
                // A type's member read by its key (`I["a"]`) is of the
                // member's declaration, as a type query's is (I-548).
                declarations.note_read(
                    member,
                    Holding::of((ast, checker), node, key, &walked),
                    (
                        ReadMade::Made,
                        flows_into_part((ast, checker), &mut built_types, node, &walked),
                        false,
                    ),
                );
            } else if let Some(declaration) = queried_member(ast, checker, node).filter(|member| {
                !query_receiver && !is_member_of_inferred_receiver(ast, checker, node, *member)
            }) {
                // A type query's member (`typeof this.x`, `typeof o.p`) is of
                // the member's type: a read of its declaration (I-541).
                declarations.note_read(
                    declaration,
                    Holding::of((ast, checker), node, key, &walked),
                    (
                        ReadMade::Made,
                        flows_into_part((ast, checker), &mut built_types, node, &walked),
                        false,
                    ),
                );
            }
            // (An element with no declaration, `o[0]`, that a test narrows.)
            if narrowed
                && node.kind(ast) == SyntaxKind::ElementAccessExpression
                && let Some(ty) = typed
                && let Some(holder) = reference_holder(ast, checker, node)
                && holder.kind(ast) == SyntaxKind::Identifier
            {
                declarations.note_read(
                    holder,
                    Holding::of((ast, checker), node, key, &walked),
                    (
                        ReadMade::Asked(ty),
                        flows_into_part((ast, checker), &mut built_types, node, &walked),
                        true,
                    ),
                );
            }
            // (A reference that leaves out a type argument is of the type
            // parameter's default too: `A<O>` in the declaration of an
            // `interface A<O, C = any>`, which the fixed program lowers,
            // I-551.)
            for default in filled_defaults(
                (ast, checker),
                (files, &own_files, &self.errors),
                (&mut type_defaults, &mut reported_aliases),
                node,
            )? {
                // (One written through an alias of an error of its own, `C =
                // A` of a `type A = any`: that error's.)
                if default.reported {
                    self.recovered.push(key);
                    if let Some(holder) = walked.errors {
                        declarations.note_error(holder);
                    }
                }
                declarations.note_read(
                    default.written,
                    Holding::of((ast, checker), node, key, &walked),
                    (
                        ReadMade::Made,
                        // (A default refused for itself is refused where it
                        // is written, the root of what a reference makes of
                        // it; but a class's members are asked before its
                        // header, a reference in one first.)
                        is_in_class_of(ast, node, default.written)
                            && flows_into_part((ast, checker), &mut built_types, node, &walked),
                        false,
                    ),
                );
            }
            // (Resolved here for `branches`, which reads what is: an alias's
            // body no use of it asked is not yet.)
            if node.kind(ast) == SyntaxKind::ConditionalType {
                checker.get_type_from_type_node(node);
            }
            // (What builds a type of what is under `node`.)
            let builder = builds_type(ast, node)
                .then(|| built_types.builder(ast, checker, node, walked.built));
            // A call is refused for a type argument it writes, whatever its
            // own type is (`id<new () => X>(…)`, I-548): a part apart, of the
            // call alone, holds each its type does not keep.
            let type_arguments: FxHashMap<Node, usize> = if is_of_type_arguments(ast, node) {
                let apart = declarations.add_apart(node, key);
                let call = Builder::of(node);
                node.type_arguments(ast)
                    .iter()
                    .map(|argument| {
                        // (Where the call is no part itself, a spread's
                        // operand, what the part around it keeps.)
                        let whole = walked.part_of.filter(|part_of| {
                            let holder = if walked.split {
                                Some(call)
                            } else {
                                declarations.node_of(*part_of).map(Builder::of)
                            };
                            holder.is_some_and(|holder| {
                                built_types.keeps(ast, checker, holder, argument)
                            })
                        });
                        (argument, whole.unwrap_or(apart))
                    })
                    .collect()
            } else {
                FxHashMap::default()
            };
            let types = WrittenTypes {
                builder,
                arguments: type_arguments,
            };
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
            // (A `for…of` pattern over an array literal takes each element
            // apart as a declaration's pattern takes its value, I-543.)
            if node.kind(ast) == SyntaxKind::ForOfStatement {
                links.iterated((ast, checker), node);
            }
            if let Some(decided) = value_decided(ast, checker, node) {
                // (Where row `any-ban` reports the rest's pattern, whose `any`
                // the targets are of, their reads are of that error's, I-761.)
                if !decided.rests.is_empty() && !self.is_rest_reported(ast, files, root, node)? {
                    rest_targets.extend(decided.rests.iter().copied());
                }
                let held = add_decided(&mut declarations, &walked, &decided, &mut written);
                // (Each variable an object pattern writes is of the member of
                // the value at its key, `({ b } = this)`, I-551.)
                if matches!(decided.by, DecidedBy::Assignment) {
                    for (name, member) in written_member_reads(ast, checker, node) {
                        let start = starts.of(ast, name.name, root);
                        let span = files.span(root, start, name.name.end(ast).max(start))?;
                        let decides = declarations.add(node, Vec::new(), None, false, false);
                        declarations.note_decided(decides, vec![name.variable]);
                        declarations.note_read(
                            member,
                            Holding {
                                node: name.name,
                                span: (span.file.0, span.start, span.end),
                                around: Some(decides),
                                part_of: None,
                                result_of: None,
                                through: None,
                                calls: 0,
                            },
                            (ReadMade::Made, true, false),
                        );
                    }
                }
                let place = match decided.by {
                    DecidedBy::Iteration => Place::Iterated,
                    DecidedBy::Assignment | DecidedBy::ArrayOperation => Place::Other,
                };
                for value in &decided.values {
                    deciding.insert(*value, (held, place));
                }
                push_children((ast, &*checker), &walked, &types, None, &mut pending);
                continue;
            }
            let Some(until) = declared_until else {
                // A closure of no written return type is a pseudo-declaration
                // of the walk, held as the errors around it are: what decides
                // its type (what it returns, its parameters) marks it, and so
                // what holds it as before, and a value of it is of a type the
                // error made (an operand, `f ?? (() => [...5])`, I-491).
                if is_closure(ast, node) && node.type_(ast).is_nil() {
                    let closure = declarations.add(node, vec![key], walked.errors, false, false);
                    let parent = walked.part_of.filter(|_| walked.built.is_none());
                    declarations.set_part(closure, parent, vec![node]);
                    // (One of nothing, an argument of a call of a type of
                    // its own, makes no node around it mixed, whatever it
                    // holds.)
                    if parent.is_none() {
                        declarations.set_apart(closure);
                    }
                    walked.errors = Some(closure);
                    walked.part_of = Some(closure);
                }
                push_children((ast, &*checker), &walked, &types, None, &mut pending);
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
            let parent = parent_of((ast, checker), &mut built_types, &walked, node);
            declarations.set_part(entry, parent, own_questions(ast, node));
            // (So is a member of a type literal in no part: one an `unknown`
            // takes in, `{ s: symbol }[] | unknown`, I-2307.)
            if parent.is_none()
                && (is_closure(ast, node)
                    || walked.part_of.is_none()
                        && node.parent(ast).kind(ast) == SyntaxKind::TypeLiteral)
            {
                declarations.set_apart(entry);
            }
            // (An object pattern's element is of the member of the value at
            // its key, `const { b } = this`: a read of its declaration, as
            // `this.b` is, I-551.)
            if element && let Some(member) = pattern_values.element_member(ast, checker, node) {
                declarations.note_read(
                    member,
                    Holding {
                        node,
                        span: key,
                        around: Some(entry),
                        part_of: Some(entry),
                        result_of: None,
                        through: None,
                        calls: 0,
                    },
                    (ReadMade::Made, true, false),
                );
            }
            // (A rest of a pattern of `this` is of its class's other fields,
            // `const { m, ...r } = this`, I-2307.)
            for field in rest_fields_of_this(ast, node) {
                declarations.note_read(
                    field,
                    Holding {
                        node,
                        span: key,
                        around: Some(entry),
                        part_of: Some(entry),
                        result_of: None,
                        through: None,
                        calls: 0,
                    },
                    (ReadMade::Made, true, false),
                );
            }
            // (An unannotated declaration's pattern takes its value apart:
            // each of its elements is of the value's part at its key, I-532.)
            if matches!(
                node.kind(ast),
                SyntaxKind::VariableDeclaration | SyntaxKind::Parameter
            ) && node.type_(ast).is_nil()
            {
                links.declared((ast, checker), name, node.initializer(ast));
            }
            push_children(
                (ast, &*checker),
                &walked,
                &types,
                Some((entry, until)),
                &mut pending,
            );
        }
        links.absorb(ast, checker);
        declarations.link_patterns(&links);
        declarations.note_unreached(evolving_reads.unreached(ast, checker));
        declarations.link_contexts(&context, &context_hubs);
        declarations.guard_calls = guard_calls;
        declarations.guard_reads(ast, checker, roots);
        declarations.note_any_writes(ast, checker);
        self.recovered.extend(
            auto_recovered
                .into_iter()
                .filter(|(_, declaration)| !rest_targets.contains(declaration))
                .map(|(key, _)| key),
        );
        let marks = declarations.tainted((ast, checker), &self.errors);
        self.tainted = marks.tainted;
        self.tainted_declarations = marks.declarations;
        self.inferred_arguments = marks.arguments;
        self.marked = marks.marked;
        declarations.error_guards = marks.guards;
        self.graph = declarations;
        self.walked_signatures.sort_unstable();
        self.walked_signatures.dedup();
        // (A type node inside an expression inside a type node, a
        // parameter's type inside a function type, is within the outer one:
        // only the outermost are kept, which do not overlap.)
        self.type_nodes = outermost(std::mem::take(&mut self.type_nodes));
        self.recovered.sort_unstable();
        self.recovered.dedup();
        self.outer_circular_calls = outermost(self.circular_calls.clone());
        self.circular_calls.sort_unstable();
        self.overwritten.sort_unstable();
        self.overwritten.dedup();
        self.bodies
            .sort_unstable_by_key(|&((file, start, end), _)| (file, start, std::cmp::Reverse(end)));
        self.bodies.dedup();
        Ok(())
    }

    /// Whether an error lies within what the assignment or the `for…of`
    /// head `node` writes.
    fn is_rest_reported(
        &self,
        ast: &Ast,
        files: &Files<'_>,
        root: Node,
        node: Node,
    ) -> Result<bool, CompilerFailure> {
        let target = if node.kind(ast) == SyntaxKind::ForOfStatement {
            node.initializer(ast)
        } else {
            node.left(ast)
        };
        let start = get_token_pos_of_node(ast, target, root, false);
        let span = files.span(root, start, target.end(ast).max(start))?;
        Ok(first_within(&self.errors, span, None).is_some())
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

    /// Whether an error of the checks beside the checker (of no code: a
    /// rule's after the check, a gate's) is reported at exactly `span`.
    pub(crate) fn is_beside_at(&self, span: Span) -> bool {
        self.beside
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

    /// Whether `span` is of an object literal's property a later member
    /// writes again (`overwritten_members`), no part of the literal's
    /// type (I-543).
    pub(crate) fn is_overwritten(&self, span: Span) -> bool {
        self.overwritten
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

    /// Sets what the forms the rules of features reported make (D-867).
    pub(crate) fn set_made(&mut self, made: crate::feature_rules::Made) {
        self.made = made;
    }

    /// What the read `node` is, where TypeScript typed it `any` in a
    /// default of its own pattern and it is not sound (`pattern_rules`).
    pub(crate) fn circular_read(&self, node: Node) -> Option<crate::pattern_rules::CircularRead> {
        self.made.circular_reads.of(node)
    }

    /// Whether `node` is a circular read that is not sound, or on its
    /// value's way.
    pub(crate) fn is_on_circular_way(&self, node: Node) -> bool {
        self.made.circular_reads.is_on_way(node)
    }

    /// Whether the class `symbol`'s constructor type is made by a read or
    /// a type query row `class-values`' rule reported (STC0058): a refusal
    /// of a type that holds it far from the read (a function's inferred
    /// result, a call of it) is that error's. A class whose constructor
    /// type a form of no error makes (`this` in a static method) is not.
    pub(crate) fn is_made_class(&self, symbol: SymbolId) -> bool {
        self.made.classes.contains(&symbol)
    }

    /// Whether the tuple `t` of a rest element is a reference row
    /// `tuple-rest`'s rule reported (STC0059): a refusal of a type that
    /// holds it far from the reference (a use of an alias of it, a
    /// function's result) is that error's.
    pub(crate) fn is_made_rest_tuple(&self, t: TypeId) -> bool {
        self.made.rest_tuples.contains(&t)
    }

    /// Whether a form the rules of features reported makes anything.
    pub(crate) fn has_made(&self) -> bool {
        !self.made.classes.is_empty() || !self.made.rest_tuples.is_empty()
    }

    /// Whether row `arguments`' rule reported (STC0055): it reports every
    /// read of the `arguments` object, the only maker of a value of its
    /// type (`IArguments`, which no program can name, STC0027), so a
    /// refusal of a type that holds it (a function's inferred result, far
    /// from the read) is that error's.
    pub(crate) fn reports_arguments(&self) -> bool {
        self.arguments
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

    /// Whether a call of an `any` a circular read made lies within `span`,
    /// or around it: what infers an `any` from it (`new
    /// Set([s.toUpperCase()])`), and what the call gives one (the `q` of
    /// `[s].map((q) => q)`), have it from that read's error. Logarithmic in
    /// the calls.
    pub(crate) fn is_of_circular_call(&self, span: Span) -> bool {
        let calls = &self.outer_circular_calls;
        let after = calls.partition_point(|call| (call.0, call.1) <= (span.file.0, span.start));
        let around = after.checked_sub(1).and_then(|before| calls.get(before));
        around.is_some_and(|call| call.0 == span.file.0 && span.end <= call.2)
            || first_within(&self.circular_calls, span, None).is_some()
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

    /// Whether an error is reported within `span`.
    pub(crate) fn is_error_within(&self, span: Span) -> bool {
        first_within(&self.errors, span, None).is_some()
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
/// decides, refused for itself: a `symbol`), and of the
/// reads of them that flow into a type, sorted. A refusal of what holds
/// one stays once the program's errors are fixed: no error covers it.
#[derive(Debug, Default)]
pub(crate) struct Mixed {
    declarations: Vec<(u32, u32, u32)>,
    /// Those of a type around them (of a parent, [`Declared::parent`]),
    /// and the reads: what makes a type that holds them mixed too.
    within: Vec<(u32, u32, u32)>,
    /// The functions among the declarations, but those that are no part of
    /// what is around them ([`Declared::apart`]).
    functions: Vec<(u32, u32, u32)>,
    /// The script's function bodies, with their functions' spans
    /// ([`Covering::bodies`]).
    bodies: Vec<((u32, u32, u32), (u32, u32, u32))>,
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
    /// [`Covering::is_tainted_within_outside`] takes them) nor within the
    /// body of a function inside `span`: a body's statements are no part of
    /// the type of what holds the function, which holds what it returns
    /// and its parameters through the function itself (a closure's
    /// pseudo-declaration, a method), mixed where they are (I-541). Each
    /// body met first inside `span` is asked once, each nested one not at
    /// all: logarithmic in the bodies for each.
    pub(crate) fn is_within_outside(&self, span: Span, holes: &[Span]) -> bool {
        let file = span.file.0;
        let operands: Vec<(u32, u32)> = holes
            .iter()
            .filter(|hole| hole.file.0 == file)
            .map(|hole| (hole.start, hole.end))
            .collect();
        let in_hole = |(start, end): (u32, u32)| {
            hole_at(&operands, start).is_some_and(|(_, hole_end)| end <= hole_end)
        };
        // (A body is in an operand or none is in it: no two overlap.)
        let mut cut = operands.clone();
        let mut from = self.bodies.partition_point(|((body_file, start, _), _)| {
            (*body_file, *start) < (file, span.start)
        });
        while let Some(&((body_file, start, end), function)) = self.bodies.get(from) {
            if body_file != file || start > span.end {
                break;
            }
            // (The next body that is none of this one's.)
            let next = self
                .bodies
                .partition_point(|((body_file, body_start, _), _)| {
                    (*body_file, *body_start) < (file, end)
                })
                .max(from.saturating_add(1));
            if end <= span.end && !in_hole((start, end)) {
                if self.functions.binary_search(&function).is_ok() {
                    return true;
                }
                cut.push((start, end));
            }
            from = next;
        }
        cut.sort_unstable();
        any_within_outside_keys(&self.within, (file, span.start, span.end), &cut, false)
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
                    EntryKind::Declaration | EntryKind::Argument { .. } | EntryKind::Link => None,
                };
                !entry.own.is_empty() && !marked(*index) && !twin.is_some_and(marked)
            })
            .map(|(index, entry)| (index, entry.own.as_slice()))
    }

    /// The values of the parts an error decides, each with its part's index:
    /// a call among them ([`is_of_its_callee`]) may carry a part of its own
    /// of an argument's into its type through a callback (`tk({ a: f(1), b:
    /// s }, (p) => p)`), where no part of the walk is.
    pub(crate) fn decided_values(&self) -> impl Iterator<Item = (usize, Node)> + '_ {
        self.graph
            .entries
            .iter()
            .enumerate()
            .filter(|(index, _)| self.marked.get(*index).copied().unwrap_or(false))
            .flat_map(|(index, entry)| entry.own.iter().map(move |node| (index, *node)))
    }

    /// The reads of the parameters their context types ([`own_questions`]
    /// asks none of those; one of a default is of that too) that flow into a part, each with that part's
    /// index and its declaration: a part of the value the context is of (`p` of `[s].map((p) =>
    /// [p, f(1)])`) reaches it by the read alone.
    pub(crate) fn contextual_reads<'a>(
        &'a self,
        ast: &'a Ast,
    ) -> impl Iterator<Item = (usize, Node, Node)> + 'a {
        self.graph
            .reads
            .iter()
            .filter(|(declaration, _)| {
                declaration.kind(ast) == SyntaxKind::Parameter
                    && declaration.type_(ast).is_nil()
                    && declaration.initializer(ast).is_nil()
            })
            .flat_map(|(declaration, reads)| reads.iter().map(move |read| (*declaration, read)))
            .filter(|(_, read)| read.flows && read.through.is_none())
            .filter_map(|(declaration, read)| Some((read.part_of?, read.node, declaration)))
    }

    /// The nodes whose types the reads that flow into a part give it
    /// ([`Read::through`]), or a literal whose member is read
    /// ([`Declared::through`]): what [`Self::mixed`] asks whether they are
    /// of a type of no part refused for itself. Each with whether it is a
    /// call of a method of such a literal, whose `any` is what the closures
    /// passed to it return, not a part the literal's elements joined.
    pub(crate) fn uses<'a>(&'a self, ast: &'a Ast) -> impl Iterator<Item = (Node, bool)> + 'a {
        let reads = self.graph.reads.values().flatten();
        let read = reads
            .filter(|read| read.flows && read.part_of.is_some())
            .filter_map(|read| read.through)
            .map(|through| (through, false));
        let of_literals = self.graph.entries.iter().filter_map(|entry| {
            let through = entry.through?;
            Some((through, is_called_within(ast, entry.node, through)))
        });
        read.chain(of_literals)
    }

    /// What holds a part of its own refused for itself ([`Mixed`]): the
    /// declarations and parts `refused` (of [`Self::own_parts`]), and what
    /// their types are part of, through what
    /// holds them, the declarations they decide and their reads that flow
    /// into a type (a read in a body, a condition or a call's argument of a
    /// declared return type flows into none, nor one whose use is of a type
    /// of no such part, `clean`, of [`Self::uses`]). Each declaration is
    /// visited once: linear in the walk.
    pub(crate) fn mixed(&self, ast: &Ast, refused: &[usize], clean: &FxHashSet<Node>) -> Mixed {
        let graph = &self.graph;
        if graph.entries.is_empty() {
            return Mixed::default();
        }
        // The part the read `read` makes mixed.
        let flows = |read: &Read| {
            read.part_of
                .filter(|_| read.flows && !read.through.is_some_and(|used| clean.contains(&used)))
        };
        // (What is in a part apart, a call's type argument or the receiver of
        // a member of no such part, makes no node around that one mixed.)
        let apart = graph.apart(clean);
        let is_apart = |index: usize| apart.get(index).copied().unwrap_or(false);
        let by_node = graph.by_node();
        // (A call's callee gives the call its written return type: of a
        // function that writes one, the callee's read flows into what holds
        // the call through that type's part alone, not the parameters' parts
        // of their own, `{ v }` of a `v = k(f(1), [s])` of a `k<T>(x: T, y:
        // symbol[]): T`, I-543.)
        let returned = graph.returned_parts(ast);
        // (Of one that writes none, it gives it the type of what its body
        // returns, whose parts are the function's in its body: a part of its
        // parameters makes the function mixed and no call of it, `[g(null!)]`
        // of a `function g(v: symbol) { return f(1); }`, I-2216.)
        let mut results: FxHashSet<(Node, usize)> = FxHashSet::default();
        let mut work: Vec<usize> = refused.to_vec();
        work.extend(
            graph
                .entries
                .iter()
                .enumerate()
                .filter_map(|(index, entry)| entry.class_value.then_some(index)),
        );
        let mut seen = vec![false; graph.entries.len()];
        let mut linked_groups = vec![false; graph.link_groups.len()];
        let mut declarations = Vec::new();
        let mut within = Vec::new();
        let mut functions = Vec::new();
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
                // (Not one that a predicate of an error's type narrows too,
                // where that error made the part, `isK(u) && isS(u)` of a `u
                // is keyof Nope`: what `isS` leaves of the fixed type is not
                // known to be of its own.)
                let of_error: FxHashSet<Node> = graph
                    .guarded_reads_of(&graph.error_guards)
                    .into_iter()
                    .map(|read| read.node)
                    .collect();
                for read in graph.guarded_reads_of(&taken) {
                    if of_error.contains(&read.node) {
                        continue;
                    }
                    declarations.push(read.span);
                    if let Some(part_of) = flows(read) {
                        if !is_apart(part_of) {
                            within.push(read.span);
                        }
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
                EntryKind::Declaration | EntryKind::Link => None,
            };
            if *mark || entry.implicit_any {
                continue;
            }
            // (The function a part of whose result this is.)
            let returning = entry.parent.filter(|parent| {
                graph
                    .entries
                    .get(*parent)
                    .and_then(|function| inferring_body(ast, function.node))
                    .is_some_and(|body| body.pos(ast) <= entry.node.pos(ast))
            });
            if let Some(function) = returning {
                for read in graph.reads_of_result(ast, &returned, function, &mut results) {
                    if let Some(part_of) = read.part_of.or(read.result_of) {
                        if !is_apart(part_of) {
                            within.push(read.span);
                        }
                        work.push(part_of);
                    }
                }
            }
            *mark = true;
            declarations.extend(entry.spans.iter().copied());
            declarations.extend(part_span);
            if is_function_like(ast, entry.node) && !is_apart(index) {
                functions.extend(entry.spans.iter().copied());
            }
            for read in returned.callees.get(&index).into_iter().flatten() {
                if let Some(part_of) = read.part_of.or(read.result_of) {
                    if !is_apart(part_of) {
                        within.push(read.span);
                    }
                    work.push(part_of);
                }
            }
            if entry.parent.is_some() && !is_apart(index) {
                within.extend(entry.spans.iter().copied());
                within.extend(part_span);
            }
            if !entry.through.is_some_and(|used| clean.contains(&used)) {
                work.extend(entry.parent);
            }
            work.extend(
                entry
                    .decides
                    .iter()
                    .filter_map(|decided| by_node.get(decided).copied()),
            );
            graph.extend_linked(index, true, &mut linked_groups, &mut work);
            // (A use of an alias of the script is rooted at the alias's own
            // refusal, I-482, but one of a conditional's branch, which keeps
            // no name of the alias's.)
            // (Of the parts, a type parameter's default alone is read: by the
            // references that leave its argument out, `filled_defaults`.)
            if part_span.is_some() && !is_default_type(ast, entry.node)
                || (entry.node.kind(ast) == SyntaxKind::TypeAliasDeclaration
                    && !is_conditional_alias(ast, entry.node))
            {
                continue;
            }
            // (A read an error is at, TS7005 of an implicit `any`, is of
            // the type the error made.)
            // (A read refused itself is of the type too; one that flows into
            // a type makes it so.)
            for read in graph.reads.get(&entry.node).into_iter().flatten() {
                if self.errors.binary_search(&read.span).is_ok()
                    || graph.unreached.contains(&read.node)
                {
                    continue;
                }
                declarations.push(read.span);
                if read.calls > 0
                    && (returned.declarations.contains(&entry.node)
                        || inferring_body(ast, graph.function_of(ast, entry.node)).is_some())
                {
                    continue;
                }
                if let Some(part_of) = flows(read) {
                    if !is_apart(part_of) {
                        within.push(read.span);
                    }
                    work.push(part_of);
                }
            }
        }
        for spans in [&mut declarations, &mut within, &mut functions] {
            spans.sort_unstable();
            spans.dedup();
        }
        Mixed {
            declarations,
            within,
            functions,
            bodies: self.bodies.clone(),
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
    /// Of the callee of a call of a type its function declares or infers,
    /// where the call is a part: that part ([`Read::result_of`]).
    result_of: Option<usize>,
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
    /// What builds a type of the node, where an operator or a generic does
    /// (a type reference's arguments, `keyof`, a conditional, an indexed
    /// access): what is written there is a part of the type it is in only where that one keeps it
    /// ([`BuiltTypes::keeps`]: `Array<new () => X>` does, `ReturnType<(x:
    /// any) => number>`, `number`, does not).
    built: Option<Builder>,
    /// The member's read whose receiver the node is, a part of what that is
    /// in by the member's type alone ([`Declared::through`]).
    through: Option<Node>,
    /// Whether the node is a call of a type of its own whose callee has
    /// more than one signature (or none the walk knows), whose arguments
    /// pick the overload and so decide its type (`push_children`); the
    /// node's own, no child's.
    overloaded: bool,
    /// Where the contextual types of the node and of what its function
    /// returns are written ([`Contexts`]).
    contexts: Contexts,
}

/// The part `node`, walked as `walked`, is a part of: the one it is in,
/// where what builds a type of it, if anything does, keeps it.
fn parent_of(
    (ast, checker): (&Ast, &mut Checker<'_>),
    built_types: &mut BuiltTypes,
    walked: &Walked,
    node: Node,
) -> Option<usize> {
    let part_of = walked.part_of?;
    walked
        .built
        .is_none_or(|builder| built_types.keeps(ast, checker, builder, node))
        .then_some(part_of)
}

/// What the types written under a node of the walk are parts of
/// ([`push_children`]).
struct WrittenTypes {
    /// What builds a type of them, if `node` does ([`builds_type`]).
    builder: Option<Builder>,
    /// The type arguments a call writes, each with the part it is a part of.
    arguments: FxHashMap<Node, usize>,
}

/// Whether `node` reads a member of a value (`a.b`, `a[b]`).
fn is_member_access(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
    )
}

/// The outermost read or call of the chain whose receiver the member's read
/// `node` is (`[s].map(g)[0]`), whose type is all of the receiver's that is
/// a part of what holds the chain.
fn outermost_read(ast: &Ast, node: Node) -> Node {
    let mut outer = node;
    loop {
        let parent = outer.parent(ast);
        let wraps = matches!(
            parent.kind(ast),
            SyntaxKind::CallExpression
                | SyntaxKind::ParenthesizedExpression
                | SyntaxKind::NonNullExpression
        ) || is_member_access(ast, parent);
        if !wraps || parent.expression(ast) != outer {
            return outer;
        }
        outer = parent;
    }
}

/// Whether the chain from its receiver `node` out to `outer`
/// ([`outermost_read`]) calls a member.
fn is_called_within(ast: &Ast, node: Node, outer: Node) -> bool {
    let mut link = node;
    while link != outer {
        link = link.parent(ast);
        match link.kind(ast) {
            SyntaxKind::CallExpression => return true,
            SyntaxKind::SourceFile => return false,
            _ => {}
        }
    }
    false
}

/// Whether `node` is an arrow function or a function expression.
fn is_closure(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression
    )
}

/// Whether `node` is a call or a `new` that writes type arguments.
fn is_of_type_arguments(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::CallExpression | SyntaxKind::NewExpression
    ) && !node.type_arguments(ast).is_empty()
}

/// Whether the type operator or the generic `node` builds its type of its
/// operands ([`Walked::built`]; `branches` takes a mapped type's template
/// apart).
fn builds_type(ast: &Ast, node: Node) -> bool {
    matches!(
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
    )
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
    fn enter_typed(&mut self, ast: &Ast, checker: &mut Checker<'_>, made: bool) -> Vec<Node> {
        if !matches!(self.counting, Counting::Made | Counting::Unmade) {
            return Vec::new();
        }
        if made {
            self.counting = Counting::Made;
            return Vec::new();
        }
        if declares_its_type(ast, checker, self.node) {
            self.counting = Counting::Declared;
            self.overloaded = is_overloaded_call(ast, checker, self.node);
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
            result_of: None,
            part: false,
            split: false,
            in_alias: self.in_alias,
            built: self.built,
            through: None,
            overloaded: false,
            contexts: Contexts {
                value: None,
                ..self.contexts
            },
        }
    }

    /// `self`, a value that is a part of its own: the errors in it count for
    /// it by its value (a call in it of a declared return type closes its
    /// arguments off), and, where what is around it is of a type of its own
    /// (an argument of such a call, a condition), for it alone.
    fn of_own_errors(self) -> Walked {
        let errors = match self.counting {
            Counting::Declared => None,
            Counting::Always | Counting::Made | Counting::Unmade => self.errors,
        };
        let counting = match self.counting {
            Counting::Declared | Counting::Always => Counting::Unmade,
            Counting::Made | Counting::Unmade => self.counting,
        };
        Walked {
            counting,
            errors,
            ..self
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
/// alone, its parameters held by nothing (I-490). `types` says what the
/// types written under it are parts of.
fn push_children(
    (ast, checker): (&Ast, &Checker<'_>),
    walked: &Walked,
    types: &WrittenTypes,
    entry: Option<(usize, i32)>,
    pending: &mut Vec<Walked>,
) {
    let node = walked.node;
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
    // nothing of what is refused of them). (But of one the checker keeps
    // conditional: a use is of the branch it takes, under no name of the
    // alias's, `Cd<string>` of a `Cd<T> = T extends string ? { a: Nope } :
    // symbol`, I-2307.)
    let counting = if node.kind(ast) == SyntaxKind::TypeAliasDeclaration
        && !is_undecided_conditional(ast, checker, node.type_(ast))
    {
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
    let logical = node.kind(ast) == SyntaxKind::BinaryExpression
        && matches!(
            node.operator_token(ast).kind(ast),
            SyntaxKind::BarBarToken
                | SyntaxKind::AmpersandAmpersandToken
                | SyntaxKind::QuestionQuestionToken
        );
    let past_or = (logical && is_left_alone(ast, checker, node)).then(|| node.right(ast));
    let absorbed = is_absorbed(ast, checker, node);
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
    // (A call's argument decides nothing of the type the call declares:
    // its reads either, `k(f(1))` of a `k(x: any): symbol`, as a cast's
    // operand, I-543; but of a callee of overloads, where the arguments
    // pick the signature, `chooseOverload`. A set: each child asks once.)
    let held_arguments: FxHashSet<Node> = if unparted_all && !walked.overloaded {
        node.arguments(ast).iter().collect()
    } else {
        FxHashSet::default()
    };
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
    // The types a type built of others may keep whole: a reference's type
    // arguments, what `readonly` is written of.
    let kept: FxHashSet<Node> = match node.kind(ast) {
        SyntaxKind::TypeOperator if node.operator(ast) == SyntaxKind::ReadonlyKeyword => {
            std::iter::once(node.type_(ast)).collect()
        }
        _ if types.builder.is_some() => node.type_arguments(ast).iter().collect(),
        _ => FxHashSet::default(),
    };
    // A type written in an expression (a cast's, a `satisfies`'s), a
    // closure's written result and a type parameter's bound are types of
    // their own, whatever they are in: a shape of no lowering in one is
    // refused there (`<T extends [number, ...X[]]>`, I-548).
    let own_type = match node.kind(ast) {
        SyntaxKind::AsExpression
        | SyntaxKind::TypeAssertionExpression
        | SyntaxKind::SatisfiesExpression
            if !is_const_assertion(ast, node) =>
        {
            Some(node.type_(ast))
        }
        SyntaxKind::TypeParameter => Some(node.constraint(ast)),
        _ => None,
    };
    // (So is each type an interface or a class extends: `interface E extends
    // Box<new () => X>`.)
    let extended = node.kind(ast) == SyntaxKind::HeritageClause;
    let default = (node.kind(ast) == SyntaxKind::TypeParameter).then(|| node.default_type(ast));
    // A literal a member is read of is a value of its own, which holds a
    // part of its own whatever the member's type is (`[f(1), s].length`).
    let receiver = is_member_access(ast, node)
        .then(|| node.expression(ast))
        .filter(|receiver| {
            matches!(
                skip_parentheses(ast, *receiver).kind(ast),
                SyntaxKind::ArrayLiteralExpression | SyntaxKind::ObjectLiteralExpression
            )
        });
    // The branches of a value part, parts of it in turn (`branches`).
    // (A set: a literal or a type of many parts asks of each child once.)
    let branches: FxHashSet<Node> = if walked.split {
        branches(ast, checker, node).into_iter().collect()
    } else {
        FxHashSet::default()
    };
    // A declaration's annotation is a part of its type (a function's
    // written result, an alias's type), and an unannotated one's value.
    // (A binding element's default is a part of its type too, beside the
    // value at its key: `[a = s] = [f(1)]` is of `symbol` once fixed,
    // I-543.)
    let initializer = (entry.is_some()
        && matches!(
            node.kind(ast),
            SyntaxKind::VariableDeclaration
                | SyntaxKind::Parameter
                | SyntaxKind::PropertyDeclaration
                | SyntaxKind::PropertyAssignment
                | SyntaxKind::BindingElement
        ))
    .then(|| node.initializer(ast));
    let annotation = (entry.is_some() && annotated).then(|| node.type_(ast));
    node.for_each_child(ast, |child| {
        let mut pushed = if extended || Some(child) == own_type || Some(child) == default {
            // (A cast's written type is the cast's, a part of what the cast
            // is a part of. It is written, as an annotation is: what is in it
            // decides it whatever the cast is in.)
            let of_cast = walked.split && Some(child) != satisfied;
            // (A function's type is written with its bounds and defaults:
            // one refused for itself refuses the function, I-551.)
            // (Not one of `unknown`, which takes in what it is written of.)
            let of_function = node.kind(ast) == SyntaxKind::TypeParameter
                && walked.built.is_none()
                && is_function_like(ast, node.parent(ast))
                && !is_unknown(ast, checker, skip_parenthesized_types(ast, child));
            // (An alias's, an interface's or a class's bound and default
            // decide nothing of what it declares: an `any` one writes makes
            // no read of its name covered.)
            let of_declared_type = node.kind(ast) == SyntaxKind::TypeParameter
                && !is_function_like(ast, node.parent(ast));
            // (An alias's default is of what leaves out its argument alone,
            // `filled_defaults`: its errors are held by none around it.)
            let in_alias =
                of_declared_type && node.parent(ast).kind(ast) == SyntaxKind::TypeAliasDeclaration;
            let of_alias = in_alias && Some(child) == default;
            let (reads, errors) = if of_alias {
                (None, None)
            } else {
                (walked.reads, walked.errors)
            };
            Walked {
                counting: if of_alias {
                    Counting::Always
                } else if in_alias {
                    // (Nor of a conditional one, whose branches a use is of.)
                    Counting::Declared
                } else if of_declared_type {
                    walked.counting
                } else {
                    Counting::Always
                },
                part: true,
                part_of: walked.part_of.filter(|_| of_cast || of_function),
                built: None,
                reads,
                errors,
                ..walked.child(child)
            }
        } else if Some(child) == receiver {
            // (Of a member called, a part of what the call is a part of.)
            Walked {
                part: true,
                part_of: walked.part_of.or(walked.result_of),
                through: Some(outermost_read(ast, node)),
                ..walked.child(child).of_own_errors()
            }
        } else if let Some(part_of) = types.arguments.get(&child) {
            Walked {
                counting: Counting::Always,
                part: true,
                part_of: Some(*part_of),
                built: None,
                ..walked.child(child)
            }
        } else if Some(child) == comma_left {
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
                // (A branch of the literal, as an element is.)
                part: branches.contains(&child),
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
                part_of: Some(index),
                part: Some(child) == initializer || Some(child) == annotation,
                ..walked.child(child)
            }
        } else if Some(child) == unparted {
            // (A cast's operand decides nothing of the type it writes: its
            // reads either, `f(1) as number | symbol`, I-524. It is a value
            // part of its own, of no declaration: a literal of a part of its
            // own is refused for it as the fixed program refuses it, `[f(1),
            // s] as unknown[]`, I-543.)
            Walked {
                reads: None,
                errors: None,
                part: true,
                ..walked.unpart(child)
            }
        } else if held_arguments.contains(&child) {
            Walked {
                reads: None,
                ..walked.unpart(child)
            }
        } else if let Some(part_of) = called_for(ast, &walked, node, child)
            && unparted_all
        {
            Walked {
                result_of: Some(part_of),
                ..walked.unpart(child)
            }
        } else if unparted_all || Some(child) == satisfied {
            walked.unpart(child)
        } else if branches.contains(&child) {
            walked.part(child)
        } else if walked.split && Some(child) == past_or {
            // (The right operand of a `||` or a `??` that its left one alone
            // decides: `Map || f(1)` is a `Map`.)
            Walked {
                reads: None,
                errors: None,
                counting: Counting::Declared,
                ..walked.unpart(child)
            }
        } else if walked.split && (logical || absorbed)
            || absorbed && node.kind(ast) == SyntaxKind::UnionType
        {
            // (An operand of none of the operator's type, `id(o)` of an `id(o)
            // && x`: what it calls and reads is no part of it. So is a member
            // of a union an `unknown` absorbs.)
            walked.unpart(child)
        } else if types.builder.is_some() {
            Walked {
                built: types.builder,
                part: kept.contains(&child),
                ..walked.child(child)
            }
        } else {
            walked.child(child)
        };
        pushed.contexts = walked.contexts.child(ast, checker, node, child);
        pending.push(pushed);
        false
    });
}

/// Whether the type of `node`, a union of its parts' types, takes in all of
/// them for an `unknown` one: a union type written with an `unknown` or an
/// `any`, an array literal (no tuple) with an element of `unknown`, a
/// conditional with such a branch, or a `||` or `??` with such an operand (`u ??
/// Map` is of `{}`, which takes in the class too).
pub(super) fn is_absorbed(ast: &Ast, checker: &Checker<'_>, node: Node) -> bool {
    /// The operators of a chain asked, for each operator in it asks its own.
    const MAX_OPERANDS: usize = 1 << 6;
    let is_of_unknown = |value: Node| {
        checker
            .typed_facts()
            .expression(skip_parentheses(ast, value))
            .is_some_and(|facts| checker.ty(facts.ty).flags.intersects(TypeFlags::UNKNOWN))
    };
    match node.kind(ast) {
        SyntaxKind::UnionType => node.types(ast).nodes(ast).iter().any(|member| {
            // (An `any` written is an `unknown` once it is fixed.)
            let member = skip_parenthesized_types(ast, member);
            member.kind(ast) == SyntaxKind::AnyKeyword || is_unknown(ast, checker, member)
        }),
        SyntaxKind::ArrayLiteralExpression => {
            node.elements(ast).iter().any(is_of_unknown)
                && spread_type(ast, checker, node).is_some_and(|ty| !holds_tuple(checker, ty))
        }
        SyntaxKind::ConditionalExpression => {
            is_of_unknown(node.when_true(ast)) || is_of_unknown(node.when_false(ast))
        }
        SyntaxKind::BinaryExpression => {
            // (An error's `any` hides an operand of `unknown` in the left one of
            // a `||`, `f(1) || u || Map`; a `??` past one never nullish once
            // fixed gives none of the others.)
            let mut operator = node;
            for _ in 0..MAX_OPERANDS {
                if operator.kind(ast) != SyntaxKind::BinaryExpression {
                    return false;
                }
                let kind = operator.operator_token(ast).kind(ast);
                let or = kind == SyntaxKind::BarBarToken;
                if !or && (kind != SyntaxKind::QuestionQuestionToken || operator != node) {
                    return false;
                }
                // (Past a left one that is never falsy the right one is none.)
                if is_of_unknown(operator.left(ast))
                    || is_of_unknown(operator.right(ast)) && !is_left_alone(ast, checker, operator)
                {
                    return true;
                }
                if !or {
                    return false;
                }
                operator = skip_parentheses(ast, operator.left(ast));
            }
            false
        }
        _ => false,
    }
}

/// Whether the checker's type of the type node `written` is `unknown` (it
/// keeps none of a keyword).
fn is_unknown(ast: &Ast, checker: &Checker<'_>, written: Node) -> bool {
    written.kind(ast) == SyntaxKind::UnknownKeyword
        || is_of_flags(checker, written, TypeFlags::UNKNOWN)
}

/// Whether the checker's type of the type node `written` is of one of
/// `flags`.
pub(super) fn is_of_flags(checker: &Checker<'_>, written: Node, flags: TypeFlags) -> bool {
    checker
        .type_node_links
        .try_get(written)
        .map(|links| links.resolved_type)
        .is_some_and(|ty| !ty.is_nil() && checker.ty(ty).flags.intersects(flags))
}

/// The part the call `node`, walked as `walked`, is, or is called for in turn
/// (`h()` of an `h()()`), where `child` is its callee (or what parentheses
/// around that hold): what a name there declares gives it its result.
fn called_for(ast: &Ast, walked: &Walked, node: Node, child: Node) -> Option<usize> {
    let part_of = match node.kind(ast) {
        SyntaxKind::CallExpression => walked
            .part_of
            .filter(|_| walked.split)
            .or(walked.result_of)?,
        SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression => walked.result_of?,
        _ => return None,
    };
    (node.expression(ast) == child
        && matches!(
            child.kind(ast),
            SyntaxKind::Identifier
                | SyntaxKind::PropertyAccessExpression
                | SyntaxKind::CallExpression
                | SyntaxKind::ParenthesizedExpression
                | SyntaxKind::NonNullExpression
        ))
    .then_some(part_of)
}

/// Whether the read `node`, walked as `walked`, gives its own type to the
/// part it is in ([`Read::flows`]): it is the part itself, or a
/// shorthand's value, a spread's operand, a type query's name, the
/// receiver of an element read (an array's element is of each of its
/// parts), or a call's callee (what it returns may be of them).
fn flows_into_part(
    (ast, checker): (&Ast, &Checker<'_>),
    built_types: &mut BuiltTypes,
    node: Node,
    walked: &Walked,
) -> bool {
    // (Of a type the one built of it leaves out, `typeof o` of a
    // `Parameters<(p: number) => typeof o>`, it is no part, I-2216.)
    if let Some(builder) = walked
        .built
        .filter(|builder| is_type_node(ast, builder.node))
        && built_types.leaves_out(ast, checker, builder.node, node)
    {
        return false;
    }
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
pub(crate) fn is_const_assertion(ast: &Ast, node: Node) -> bool {
    let written = node.type_(ast);
    !written.is_nil()
        && written.kind(ast) == SyntaxKind::TypeReference
        && written.type_arguments(ast).is_empty()
        && {
            let name = written.type_name(ast);
            name.kind(ast) == SyntaxKind::Identifier && &*name.text(ast) == "const"
        }
}

/// Whether `node` is a `||` or a `??` of the type of its left operand, not one
/// an error made: past a left one that is never falsy, or never nullish, the
/// right one decides nothing.
pub(super) fn is_left_alone(ast: &Ast, checker: &Checker<'_>, node: Node) -> bool {
    if node.kind(ast) != SyntaxKind::BinaryExpression {
        return false;
    }
    let type_of = |value| {
        let facts = checker.typed_facts().expression(value);
        facts.map(|facts| facts.ty)
    };
    let Some(left) =
        type_of(skip_parentheses(ast, node.left(ast))).filter(|ty| !is_made_by_error(checker, *ty))
    else {
        return false;
    };
    match node.operator_token(ast).kind(ast) {
        SyntaxKind::BarBarToken => type_of(node) == Some(left),
        SyntaxKind::QuestionQuestionToken => !may_be_nullish(checker, left),
        _ => false,
    }
}

/// The children of the value part `node` whose types its own is made of
/// (its branches, each a part of it in turn): the expression in
/// parentheses or under a `const` assertion, a conditional's branches, a logical operator's operands
/// (of `&&` the right one: its left one's is a falsy part), a comma's or an
/// assignment's right operand, an array literal's elements (its element type's); of a
/// type node, the types it is written of.
pub(super) fn branches(ast: &Ast, checker: &Checker<'_>, node: Node) -> Vec<Node> {
    match node.kind(ast) {
        // (One with an `unknown` is of `unknown`, whatever else it is of.)
        SyntaxKind::UnionType
        | SyntaxKind::ArrayLiteralExpression
        | SyntaxKind::ConditionalExpression
        | SyntaxKind::BinaryExpression
            if is_absorbed(ast, checker, node) =>
        {
            Vec::new()
        }
        // (A `!`'s type and a `satisfies`'s are their operand's, the
        // former's but `null` and `undefined`, I-543.)
        SyntaxKind::ParenthesizedExpression
        | SyntaxKind::NonNullExpression
        | SyntaxKind::SatisfiesExpression => vec![node.expression(ast)],
        // (A `const` assertion's type is its operand's, at its literal
        // types, I-532.)
        SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression
            if is_const_assertion(ast, node) =>
        {
            vec![node.expression(ast)]
        }
        SyntaxKind::ConditionalExpression => vec![node.when_true(ast), node.when_false(ast)],
        SyntaxKind::BinaryExpression => match node.operator_token(ast).kind(ast) {
            // (Of `||`, the left one alone where the operator is of its type:
            // the right one is past a left one that is never falsy.)
            SyntaxKind::BarBarToken => {
                let left = node.left(ast);
                if is_left_alone(ast, checker, node) {
                    vec![left]
                } else {
                    vec![left, node.right(ast)]
                }
            }
            // (Of `??`, the right one where TypeScript's type of the operator
            // may hold it: past a left one that may be nullish, not one of
            // `any`, the error's, which a fixed program's is rarely.)
            SyntaxKind::QuestionQuestionToken => {
                let left = node.left(ast);
                let made = checker
                    .typed_facts()
                    .expression(skip_parentheses(ast, left))
                    .is_none_or(|facts| is_made_by_error(checker, facts.ty));
                if made || is_left_alone(ast, checker, node) {
                    vec![left]
                } else {
                    vec![left, node.right(ast)]
                }
            }
            // (An assignment's type is its value's, `[(o = c)]`, I-2216.)
            SyntaxKind::AmpersandAmpersandToken
            | SyntaxKind::CommaToken
            | SyntaxKind::EqualsToken => vec![node.right(ast)],
            _ => Vec::new(),
        },
        SyntaxKind::ArrayLiteralExpression => node.elements(ast).iter().collect(),
        // (A spread's elements are the literal's: of a literal spread, its
        // own, which a pattern's elements read, I-543.)
        SyntaxKind::SpreadElement => vec![node.expression(ast)],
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
        // (Of a conditional type the checker keeps undecided, of a type
        // parameter, both branches, and what it asks of, `{ p: symbol }
        // extends X ? 1 : 2`, I-2307; of one it decided beside an error, which
        // it takes once fixed is not known.)
        SyntaxKind::ConditionalType if is_of_flags(checker, node, TypeFlags::CONDITIONAL) => {
            vec![
                node.check_type(ast),
                node.extends_type(ast),
                node.true_type(ast),
                node.false_type(ast),
            ]
        }
        // (A predicate's type, which a guard narrows its name to; a closure's
        // written result, I-551.)
        SyntaxKind::MappedType
        | SyntaxKind::TypePredicate
        | SyntaxKind::ArrowFunction
        | SyntaxKind::FunctionExpression => Some(node.type_(ast))
            .filter(|template| !template.is_nil())
            .into_iter()
            .collect(),
        _ => Vec::new(),
    }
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
        let declaration = value_declaration(ast, checker, symbol);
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
    let declaration = value_declaration(ast, checker, facts.symbol?);
    (!declaration.is_nil()).then_some(declaration)
}

/// A call of a type predicate of a parameter ([`predicate_call`]).
struct PredicateCall {
    /// What the reference it passes for the parameter is a read of
    /// ([`reference_holder`]).
    declaration: Node,
    /// That reference.
    argument: Node,
    asserts: bool,
    /// The declaration of the signature called, if it has one.
    predicate: Option<Node>,
    /// The type it narrows to.
    ty: TypeId,
}

/// The call `node` of a type predicate of a parameter (`isK(u)` of an
/// `isK(x: unknown): x is K`, or of an assertion, `asserts x is K`), if it is
/// one: where the
/// checker's flow walk meets the call in a condition (a predicate's) or as
/// a statement (an assertion's), it narrows the reference's reads past it
/// to the predicate's type (I-530).
fn predicate_call(ast: &Ast, checker: &mut Checker<'_>, node: Node) -> Option<PredicateCall> {
    if node.kind(ast) != SyntaxKind::CallExpression {
        return None;
    }
    let signature = checker.typed_facts().expression(node)?.signature?;
    let predicate = checker.get_type_predicate_of_signature(signature);
    if predicate.is_nil() {
        return None;
    }
    let (kind, index, ty) = {
        let predicate = checker.pred(predicate);
        (predicate.kind, predicate.parameter_index, predicate.t)
    };
    if !matches!(
        kind,
        crate::prelude::TypePredicateKind::IDENTIFIER
            | crate::prelude::TypePredicateKind::ASSERTS_IDENTIFIER
    ) {
        return None;
    }
    let argument = node
        .arguments(ast)
        .iter()
        .nth(usize::try_from(index).ok()?)?;
    // (Through `!` too, as `isMatchingReference` takes it: `isK(u!)`,
    // I-543.)
    let mut argument = skip_parentheses(ast, argument);
    while argument.kind(ast) == SyntaxKind::NonNullExpression {
        argument = skip_parentheses(ast, argument.expression(ast));
    }
    let declaration = reference_holder(ast, checker, argument)?;
    let predicate = checker.sig(signature).declaration;
    // (An `asserts u` narrows to no type of its own.)
    (!ty.is_nil()).then(|| PredicateCall {
        declaration,
        argument,
        asserts: kind == crate::prelude::TypePredicateKind::ASSERTS_IDENTIFIER,
        predicate: (!predicate.is_nil()).then_some(predicate),
        ty,
    })
}

/// What the reads of the reference `node` are noted by ([`Declarations::reads`]):
/// the declaration of the name or the member it reads; of an element with none
/// (an array's or a tuple's, `o[0]`), the name of the variable or the parameter
/// it is an element in, which declares nothing itself: a read noted by it is
/// narrowed by the guards alone.
fn reference_holder(ast: &Ast, checker: &Checker<'_>, node: Node) -> Option<Node> {
    let declaration_of = |node: Node| {
        let symbol = checker.typed_facts().expression(node)?.symbol?;
        Some(value_declaration(ast, checker, symbol)).filter(|declaration| !declaration.is_nil())
    };
    if let Some(declaration) = declaration_of(node) {
        return Some(declaration);
    }
    if node.kind(ast) != SyntaxKind::ElementAccessExpression {
        return None;
    }
    let mut root = node;
    while is_member_access(ast, root)
        || matches!(
            root.kind(ast),
            SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression
        )
    {
        root = root.expression(ast);
    }
    let name = declaration_of(root)?.name(ast);
    (!name.is_nil() && name.kind(ast) == SyntaxKind::Identifier).then_some(name)
}

/// A key of the reference `node` and the depth of its chain: the names
/// and literal keys of the chain, through parentheses and `!`. The reads of
/// a declaration are grouped by it before they are compared
/// (`isMatchingReference`), so only reads of one key are: two references
/// that do not match but share a key (a name declared again in a block)
/// cost their comparison, charged by the depth, and two that match keyed
/// apart (a name written with an escape) a graph of each, of the same
/// result. Linear in the chain, which is the read's own text.
fn reference_key(ast: &Ast, node: Node) -> (String, usize) {
    let mut key = String::new();
    let mut depth = 0usize;
    let mut node = node;
    loop {
        depth = depth.saturating_add(1);
        match node.kind(ast) {
            SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression => {
                node = node.expression(ast);
            }
            SyntaxKind::PropertyAccessExpression => {
                key.push_str(&node.name(ast).text(ast));
                key.push('.');
                node = node.expression(ast);
            }
            SyntaxKind::ElementAccessExpression => {
                let argument = node.argument_expression(ast);
                if matches!(
                    argument.kind(ast),
                    SyntaxKind::Identifier
                        | SyntaxKind::StringLiteral
                        | SyntaxKind::NoSubstitutionTemplateLiteral
                        | SyntaxKind::NumericLiteral
                ) {
                    key.push_str(&argument.text(ast));
                }
                key.push('.');
                node = node.expression(ast);
            }
            SyntaxKind::Identifier => {
                key.push_str(&node.text(ast));
                break;
            }
            _ => break,
        }
    }
    (key, depth)
}

/// The name that the chain of the reference `node` begins with
/// ([`reference_key`]), if it begins with one: through a comma its right
/// operand's, as the checker matches references.
fn root_name(ast: &Ast, node: Node) -> Option<String> {
    let mut node = node;
    loop {
        node = match node.kind(ast) {
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::PropertyAccessExpression
            | SyntaxKind::ElementAccessExpression => node.expression(ast),
            SyntaxKind::BinaryExpression
                if node.operator_token(ast).kind(ast) == SyntaxKind::CommaToken =>
            {
                node.right(ast)
            }
            SyntaxKind::Identifier => return Some(node.text(ast).to_string()),
            _ => return None,
        };
    }
}

/// The most flow nodes, condition nodes and reference comparisons all of
/// [`Declarations::guard_reads`]' analyses visit: past it a read is guarded
/// by nothing (the base's: its refusal beside the error).
const MAX_FLOW_STEPS: usize = 1 << 23;

/// The most steps one reference's analysis ([`GuardWalk::group_guards`])
/// takes of [`MAX_FLOW_STEPS`]: past it that reference's reads are guarded
/// by nothing, and the others' analyses go on.
const MAX_GROUP_FLOW_STEPS: usize = 1 << 20;

/// A flow node of a reference's graph ([`GuardWalk::group_guards`]).
struct GuardNode {
    /// Whether the checker's walk ends at it with the reference's declared
    /// (or initial) type: an assignment of the reference or of what it is a
    /// member of, a start it does not go on from, unreachable code.
    terminal: bool,
    /// The classes of the guards that narrow the reference at it to their
    /// predicates' types whichever way the checker's narrowing takes
    /// ([`Narrowing`]), sorted.
    positive: Vec<usize>,
    /// The nodes whose antecedent it is (the walk goes on from them to it).
    successors: Vec<usize>,
}

/// The bits of a word of [`ClassSets`].
const WORD_BITS: usize = 64;

/// A set of classes, by their positions, at each node of a reference's graph
/// ([`GuardWalk::unguarded_classes`]): `words` words a node, one after the other.
struct ClassSets {
    words: usize,
    bits: Vec<u64>,
}

impl ClassSets {
    /// The empty set at each of `nodes` nodes.
    fn new(nodes: usize, words: usize) -> Self {
        Self {
            words,
            bits: vec![0; nodes.saturating_mul(words)],
        }
    }

    /// The words of the node `at`.
    fn span(&self, at: usize) -> Range<usize> {
        let start = at.saturating_mul(self.words);
        start..start.saturating_add(self.words)
    }

    /// The set at the node `at`.
    fn of(&self, at: usize) -> &[u64] {
        self.bits.get(self.span(at)).unwrap_or_default()
    }

    /// Puts the class at `position` into the set at `at`.
    fn insert(&mut self, at: usize, position: usize) {
        let span = self.span(at);
        if let Some(word) = self
            .bits
            .get_mut(span)
            .and_then(|set| set.get_mut(position / WORD_BITS))
        {
            *word |= class_bit(position);
        }
    }

    /// Puts `classes` but those of `without` into the set at `at`: whether it
    /// had not all of them.
    fn add(&mut self, at: usize, classes: &[u64], without: &[u64]) -> bool {
        let span = self.span(at);
        let set = self.bits.get_mut(span).unwrap_or_default();
        let mut grew = false;
        for ((word, classes), without) in set.iter_mut().zip(classes).zip(without) {
            let more = classes & !without & !*word;
            *word |= more;
            grew |= more != 0;
        }
        grew
    }
}

/// The words of a set of `count` classes.
fn words_of(count: usize) -> usize {
    count
        .saturating_add(WORD_BITS.saturating_sub(1))
        .checked_div(WORD_BITS)
        .unwrap_or_default()
}

/// The bit of the class at `position` in its word.
fn class_bit(position: usize) -> u64 {
    u32::try_from(position % WORD_BITS)
        .ok()
        .and_then(|bit| 1u64.checked_shl(bit))
        .unwrap_or_default()
}

/// Whether the class at `position` is in `set`.
fn is_in_set(set: &[u64], position: usize) -> bool {
    set.get(position / WORD_BITS)
        .is_some_and(|word| word & class_bit(position) != 0)
}

/// The set of the first `count` classes.
fn every_class(count: usize) -> Vec<u64> {
    (0..words_of(count))
        .map(|word| {
            let before = word.saturating_mul(WORD_BITS);
            (before..count.min(before.saturating_add(WORD_BITS)))
                .fold(0, |bits, position| bits | class_bit(position))
        })
        .collect()
}

/// What [`GuardWalk::group_guards`] finds of the reads of one reference.
struct GroupGuards {
    /// Each read's index into `sets`.
    slots: Vec<usize>,
    /// The classes of the guards that narrow it on every path.
    sets: Vec<Vec<usize>>,
    /// The flow nodes that narrow the reference by a class, each with its
    /// classes.
    narrowing: Vec<(FlowNodeId, Vec<usize>)>,
}

/// The reads of one reference that a guard narrows on some path
/// ([`Declarations::way_guarded`]).
#[derive(Clone, Debug)]
struct NarrowedGroup {
    declaration: Node,
    /// The function the checker's walks of them begin at.
    container: Node,
    /// The reads, by their indices among the declaration's.
    members: Vec<usize>,
    /// The flow nodes that narrow it by a class, each with its classes.
    narrowing: Vec<(FlowNodeId, Vec<usize>)>,
}

/// The reads of one reference whose walks begin at one function
/// ([`GuardWalk::group_reads`]).
struct ReadGroup {
    /// The first read, which the others match.
    rep: Node,
    /// The function the walks begin at ([`GuardWalk::flow_container`]).
    container: Node,
    /// The depth of `rep`'s chain ([`reference_key`]).
    depth: usize,
    /// The reads, by their indices among the declaration's.
    members: Vec<usize>,
}

/// What a condition's narrowing of a reference by predicates is made of
/// (the checker's `narrowType` of an expression assumed true or false),
/// each operand keyed by its node, its assumption and how many `const`
/// names it was read through ([`NarrowingKey`]).
enum Narrowing {
    /// Of no predicate's type (a comparison of no boolean literal, a
    /// truthiness test, a call assumed false).
    Unnarrowed,
    /// A predicate's call assumed true: of the classes of its guards.
    Call,
    /// As one operand's (parentheses, `!`, `satisfies`, a comma's or an
    /// assignment's right operand, the operand a boolean literal is
    /// compared with, an inlined `const` name).
    Same(NarrowingKey),
    /// Both narrowings in turn (`a && b` assumed true, `a || b` false).
    Both(NarrowingKey, NarrowingKey),
    /// The union of the first and of the other two in turn (`a && b`
    /// assumed false: `!a`, or `a` then `!b`; `a || b` true): of what each
    /// way narrows by.
    Either(NarrowingKey, (NarrowingKey, NarrowingKey)),
}

type NarrowingKey = (Node, bool, usize);

/// The walks of [`Declarations::guard_reads`], which share their budget and
/// the predicate calls found in each condition.
struct GuardWalk<'g> {
    /// The guards by their calls' nodes.
    calls: &'g FxHashMap<Node, usize>,
    guards: &'g [Guard],
    /// The guards of the predicate calls each condition holds, whatever they
    /// test ([`GuardWalk::tested_guards`]), kept per condition: one none of whose
    /// calls tests the reference's declaration narrows it by none.
    conditions: FxHashMap<Node, Rc<[usize]>>,
    /// The flow nodes, condition nodes and comparisons visited, of
    /// [`MAX_FLOW_STEPS`].
    steps: usize,
    /// Those of the current reference's analysis, of
    /// [`MAX_GROUP_FLOW_STEPS`].
    group_steps: usize,
    /// The names that the references of the analyses begin with: a write of
    /// another name is of none of them.
    names: FxHashSet<String>,
    /// Of each flow node passed that no analysis reads anything at
    /// ([`GuardWalk::idle_antecedent`]), the first one before it that is not
    /// such a node: each run of them is passed once for all the references.
    idle: FxHashMap<FlowNodeId, FlowNodeId>,
}

impl GuardWalk<'_> {
    /// Counts `count` more steps: `None` past [`MAX_FLOW_STEPS`] or the
    /// current reference's [`MAX_GROUP_FLOW_STEPS`].
    fn charge(&mut self, count: usize) -> Option<()> {
        self.steps = self.steps.saturating_add(count);
        self.group_steps = self.group_steps.saturating_add(count);
        (self.steps <= MAX_FLOW_STEPS && self.group_steps <= MAX_GROUP_FLOW_STEPS).then_some(())
    }

    /// Counts one more step of what the analyses share, of
    /// [`MAX_FLOW_STEPS`] alone.
    fn charge_shared(&mut self) -> Option<()> {
        self.steps = self.steps.saturating_add(1);
        (!self.spent()).then_some(())
    }

    /// Whether the budget of every analysis is spent.
    fn spent(&self) -> bool {
        self.steps > MAX_FLOW_STEPS
    }

    /// The flow node `flow`, or where it is one no analysis reads anything at,
    /// the first one before it that is not: a read at one is guarded as at the
    /// other, and a long body beside the tests is no part of each reference's
    /// graph (I-544). `None` past the budget.
    fn past_idle_nodes(
        &mut self,
        ast: &Ast,
        checker: &mut Checker<'_>,
        flow: FlowNodeId,
    ) -> Option<FlowNodeId> {
        let mut at = flow;
        let mut passed = Vec::new();
        loop {
            if let Some(known) = self.idle.get(&at) {
                at = *known;
                break;
            }
            self.charge_shared()?;
            let Some(before) = self.idle_antecedent(ast, checker, at)? else {
                break;
            };
            passed.push(at);
            at = before;
        }
        for idle in passed {
            self.idle.insert(idle, at);
        }
        Some(at)
    }

    /// The one antecedent of the flow node `flow` where no analysis
    /// ([`Self::group_guards`]) reads anything at it, of whatever reference: a
    /// write of a name that none begins with, a call that asserts nothing of
    /// a guard, a condition of no guard's call, a `switch`'s clause that tests
    /// its value, a label of one way. `Some(None)` of any other, and `None`
    /// past the budget.
    fn idle_antecedent(
        &mut self,
        ast: &Ast,
        checker: &mut Checker<'_>,
        flow: FlowNodeId,
    ) -> Option<Option<FlowNodeId>> {
        let data = flow.get_flow(ast);
        let flags = data.flags;
        let (is_idle, antecedent) = if flags.intersects(FlowFlags::ASSIGNMENT) {
            let other = written_name(ast, data.node)
                .is_some_and(|name| !self.names.contains(&*name.text(ast)));
            (other, data.antecedent)
        } else if flags.intersects(FlowFlags::CALL) {
            let asserts = self
                .calls
                .get(&data.node)
                .and_then(|index| self.guards.get(*index))
                .is_some_and(|guard| guard.asserts);
            let is_idle = !asserts && condition_asserted(checker, ast, data).is_none();
            (is_idle, data.antecedent)
        } else if flags.intersects(FlowFlags::SUBMILLI_LEFT_WAY) {
            (true, data.antecedent)
        } else if flags.intersects(FlowFlags::CONDITION) {
            let guards = self.tested_guards(ast, checker, data.node)?;
            (guards.is_empty(), data.antecedent)
        } else if flags.intersects(FlowFlags::SWITCH_CLAUSE) {
            (!is_switch_on_true(ast, flow), data.antecedent)
        } else if flags.intersects(FlowFlags::LOOP_LABEL) {
            (false, data.antecedent)
        } else if flags.intersects(FlowFlags::LABEL) {
            match data.antecedents.as_slice() {
                [antecedent] => (true, *antecedent),
                _ => (false, data.antecedent),
            }
        } else {
            let passes = FlowFlags::ARRAY_MUTATION | FlowFlags::REDUCE_LABEL;
            (flags.intersects(passes), data.antecedent)
        };
        Some((is_idle && !antecedent.is_nil()).then_some(antecedent))
    }

    /// The flow node `flow`, or where what is between says nothing of a
    /// reference of `declaration`, an earlier one: past the idle nodes
    /// ([`Self::past_idle_nodes`]), the conditions of guards of other
    /// declarations, and the labels whose ways all come from one node (an `if`
    /// of another declaration, with what is in it). `passed` holds the answers
    /// of the declaration's walks, so each node is passed once. `None` past
    /// the budget.
    fn past_others(
        &mut self,
        (ast, checker): (&Ast, &mut Checker<'_>),
        declaration: Node,
        passed: &mut FxHashMap<FlowNodeId, FlowNodeId>,
        flow: FlowNodeId,
    ) -> Option<FlowNodeId> {
        let flow = self.past_idle_nodes(ast, checker, flow)?;
        // (Each with how many of its ways are known, and the one node they all
        // come from so far. No way leads back to one that waits: a cycle has a
        // loop's label, which is passed by none.)
        let mut waiting: Vec<(FlowNodeId, usize, Option<FlowNodeId>)> = vec![(flow, 0, None)];
        while let Some((at, known, from)) = waiting.pop() {
            if passed.contains_key(&at) {
                continue;
            }
            let data = at.get_flow(ast);
            let flags = data.flags;
            let ways = if flags.intersects(FlowFlags::CONDITION) {
                let guards = self.tested_guards(ast, checker, data.node)?;
                // (One is its node's own step.)
                self.charge(guards.len().saturating_sub(1))?;
                let is_of_others = guards.iter().all(|index| {
                    self.guards
                        .get(*index)
                        .is_none_or(|guard| guard.declaration != declaration)
                });
                if is_of_others {
                    std::slice::from_ref(&data.antecedent)
                } else {
                    &[]
                }
            } else if flags.intersects(FlowFlags::LABEL) && !flags.intersects(FlowFlags::LOOP_LABEL)
            {
                data.antecedents.as_slice()
            } else {
                &[]
            };
            let answer = match ways.get(known).copied() {
                None => from.unwrap_or(at),
                Some(way) if way.is_nil() => at,
                Some(way) => {
                    let way = self.past_idle_nodes(ast, checker, way)?;
                    match passed.get(&way).copied() {
                        None => {
                            // (Each node waits once.)
                            self.charge(1)?;
                            waiting.extend([(at, known, from), (way, 0, None)]);
                            continue;
                        }
                        Some(one) if from.is_none_or(|from| from == one) => {
                            waiting.push((at, known.saturating_add(1), Some(one)));
                            continue;
                        }
                        Some(_) => at,
                    }
                }
            };
            // (Its ways past the one that is its own step.)
            self.charge(ways.len().saturating_sub(1))?;
            passed.insert(at, answer);
        }
        passed.get(&flow).copied()
    }

    /// The guards, by their indices, of the predicate calls that the condition
    /// `node` holds ([`condition_calls`]), read once per condition; `None` past
    /// the budget.
    fn tested_guards(
        &mut self,
        ast: &Ast,
        checker: &mut Checker<'_>,
        node: Node,
    ) -> Option<Rc<[usize]>> {
        if let Some(known) = self.conditions.get(&node) {
            return Some(Rc::clone(known));
        }
        let mut visited = 0usize;
        let calls = condition_calls(ast, checker, node, &mut || {
            visited = visited.saturating_add(1);
            visited <= MAX_GROUP_FLOW_STEPS
        });
        self.charge(visited)?;
        let tested: Rc<[usize]> = calls
            .iter()
            .filter_map(|call| self.calls.get(call).copied())
            .filter(|index| self.guards.get(*index).is_some_and(|guard| !guard.asserts))
            .collect();
        self.conditions.insert(node, Rc::clone(&tested));
        Some(tested)
    }

    /// The function at whose start the checker's walk of the read `read`
    /// begins (`flowContainer`, `checkIdentifier`): its own; of a name read
    /// in a closure (a function expression, an arrow, an object literal's
    /// or a class expression's method or accessor) of a constant (not an
    /// evolving array) or of a parameter or a mutable local past its last
    /// assignment, the functions around it up to its declaration's.
    fn flow_container(&mut self, ast: &Ast, checker: &mut Checker<'_>, read: Node) -> Option<Node> {
        let mut container = checker.get_control_flow_container(read);
        if read.kind(ast) != SyntaxKind::Identifier {
            return Some(container);
        }
        let Some((Some(symbol), declared)) = checker
            .typed_facts()
            .expression(read)
            .map(|facts| (facts.symbol, facts.declared))
        else {
            return Some(container);
        };
        let symbol = checker.get_export_symbol_of_value_symbol_if_exported(symbol);
        if symbol.is_nil() {
            return Some(container);
        }
        let declaration = checker.sym(symbol).value_declaration;
        if declaration.is_nil() {
            return Some(container);
        }
        let declaration_container = checker.get_control_flow_container(declaration);
        let evolving_array = declared == Some(checker.auto_array_type);
        while container != declaration_container
            && (crate::ast::is_function_expression_or_arrow_function(ast, container)
                || crate::ast::is_object_literal_or_class_expression_method_or_accessor(
                    ast, container,
                ))
            && (checker.is_constant_variable(symbol) && !evolving_array
                || checker.is_parameter_or_mutable_local_variable(symbol)
                    && checker.is_past_last_assignment(symbol, read))
        {
            self.charge(1)?;
            container = checker.get_control_flow_container(container);
        }
        Some(container)
    }

    /// The narrowed reads `reads` of a declaration (by their indices) in
    /// groups of one reference and flow container: by that container and
    /// the reference's key ([`reference_key`]), then by the reference
    /// (`isMatchingReference`), each comparison charged by the chains'
    /// depth. `None` past the budget.
    fn group_reads(
        &mut self,
        ast: &Ast,
        checker: &mut Checker<'_>,
        reads: &[Read],
    ) -> Option<Vec<ReadGroup>> {
        let mut groups: Vec<ReadGroup> = Vec::new();
        let mut by_key: FxHashMap<(Node, String), Vec<usize>> = FxHashMap::default();
        for (index, read) in reads.iter().enumerate() {
            if !read.narrowed || read.node.flow_node(ast).is_nil() {
                continue;
            }
            let container = self.flow_container(ast, checker, read.node)?;
            let (key, depth) = reference_key(ast, read.node);
            self.charge(depth)?;
            let candidates = by_key.entry((container, key)).or_default();
            let mut placed = false;
            for group in candidates.iter().copied() {
                let Some(group) = groups.get_mut(group) else {
                    continue;
                };
                self.charge(depth.min(group.depth))?;
                if checker.is_matching_reference(group.rep, read.node) {
                    group.members.push(index);
                    placed = true;
                    break;
                }
            }
            if !placed {
                candidates.push(groups.len());
                groups.push(ReadGroup {
                    rep: read.node,
                    container,
                    depth,
                    members: vec![index],
                });
            }
        }
        Some(groups)
    }

    /// Of the reads at the flow nodes `starts` of the reference `rep` (each
    /// a matching reference of it) of `declaration` whose walks begin at
    /// `container`, the classes of the guards that narrow each one to their
    /// predicates' types on every path back of the checker's walk
    /// (`getTypeAtFlowNode`): a read is guarded by a class where no path back
    /// from it reaches a terminal ([`GuardNode::terminal`]) but through a
    /// node that narrows it by that class. A path the class does not narrow
    /// joins the declared type in, which holds what the narrowing makes
    /// (`if (isK(u)) {}` then `u` is `unknown`), so a read of such a join is
    /// its declared type's (I-530). The graph is built once, back from all
    /// the reads, and not past a node that narrows by every class of `all`
    /// (the classes that test the declaration, sorted), nor made of
    /// the flow nodes that say nothing of the reference
    /// ([`Self::past_others`]); all the classes are then one pass forward
    /// from the terminals ([`Self::unguarded_classes`]). The classes are kept per flow node a read is at
    /// (reads at one node share them): each read's index into the sets,
    /// and the sets; and the nodes that narrow the reference by a class.
    /// `None` past the budget.
    fn group_guards(
        &mut self,
        ast: &Ast,
        checker: &mut Checker<'_>,
        (rep, container, declaration): (Node, Node, Node),
        (starts, all): (&[FlowNodeId], &[usize]),
    ) -> Option<GroupGuards> {
        self.group_steps = 0;
        // (The checker's walk of a member reference stops at its function's
        // start; of a name, it goes on there into the function around a
        // closure up to the flow container.)
        let member = matches!(
            rep.kind(ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        );
        // (A `const` name is inlined into a condition only of a constant
        // reference, `isConstantReference`.)
        let constant = checker.is_constant_reference(rep);
        let mut index: FxHashMap<FlowNodeId, usize> = FxHashMap::default();
        let mut nodes: Vec<GuardNode> = Vec::new();
        let mut pending: Vec<FlowNodeId> = Vec::new();
        let mut of =
            |flow: FlowNodeId, nodes: &mut Vec<GuardNode>, pending: &mut Vec<FlowNodeId>| {
                *index.entry(flow).or_insert_with(|| {
                    nodes.push(GuardNode {
                        terminal: false,
                        positive: Vec::new(),
                        successors: Vec::new(),
                    });
                    pending.push(flow);
                    nodes.len().saturating_sub(1)
                })
            };
        let mut reads: Vec<usize> = Vec::with_capacity(starts.len());
        let mut passed = FxHashMap::default();
        for start in starts {
            let start = self.past_others((ast, checker), declaration, &mut passed, *start)?;
            reads.push(of(start, &mut nodes, &mut pending));
        }
        let mut next: Vec<FlowNodeId> = Vec::new();
        let mut narrowing = Vec::new();
        while let Some(flow) = pending.pop() {
            let mut tests = false;
            self.charge(1)?;
            let at = of(flow, &mut nodes, &mut pending);
            let data = flow.get_flow(ast);
            let flags = data.flags;
            let mut terminal = false;
            let mut positive = Vec::new();
            next.clear();
            if flags.intersects(FlowFlags::ASSIGNMENT) {
                let target = data.node;
                if !target.is_nil()
                    && (checker.is_matching_reference(rep, target)
                        || checker.contains_matching_reference(rep, target))
                {
                    terminal = true;
                } else {
                    next.push(data.antecedent);
                }
            } else if flags.intersects(FlowFlags::CALL) {
                // (An assertion's call narrows where it is a statement; a
                // predicate's narrows only in a condition, that of an `if` or
                // the one that a call asserts.)
                positive = self.call_classes(checker, rep, data.node, true);
                if let Some(condition) = condition_asserted(checker, ast, data) {
                    let reference = (rep, declaration, constant);
                    let classes =
                        self.condition_classes(ast, checker, reference, condition, true)?;
                    tests = classes.is_some();
                    positive = classes.unwrap_or_default();
                }
                next.push(data.antecedent);
            } else if flags.intersects(FlowFlags::SUBMILLI_LEFT_WAY) {
                // (The way of a left operand that is falsy: no call of a
                // predicate it holds is shown to have been true.)
                next.push(data.antecedent);
            } else if flags.intersects(FlowFlags::CONDITION) {
                let assume = flags.intersects(FlowFlags::TRUE_CONDITION);
                let classes = self.condition_classes(
                    ast,
                    checker,
                    (rep, declaration, constant),
                    data.node,
                    assume,
                )?;
                tests = classes.is_some();
                positive = classes.unwrap_or_default();
                next.push(data.antecedent);
            } else if flags.intersects(FlowFlags::SWITCH_CLAUSE) {
                let classes =
                    self.clause_classes(ast, checker, (rep, declaration, constant), flow)?;
                tests = classes.is_some();
                positive = classes.unwrap_or_default();
                next.push(data.antecedent);
            } else if flags.intersects(FlowFlags::LABEL) {
                next.extend(data.antecedents.iter().copied());
            } else if flags.intersects(FlowFlags::ARRAY_MUTATION | FlowFlags::REDUCE_LABEL) {
                next.push(data.antecedent);
            } else if flags.intersects(FlowFlags::START) {
                let start = data.node;
                if !start.is_nil() && start != container && !member {
                    next.push(start.flow_node(ast));
                } else {
                    terminal = true;
                }
            } else {
                // (Unreachable code: the declared type.)
                terminal = true;
            }
            // (A node that narrows by every class that tests the declaration
            // ends each class's way back: what is behind it decides no read,
            // so the graph is not built past it. A read under its test is
            // decided there, whatever flow comes before.)
            let decides = !all.is_empty()
                && all
                    .iter()
                    .all(|class| positive.binary_search(class).is_ok());
            if decides {
                next.clear();
            } else if next.is_empty() {
                terminal = true;
            }
            for antecedent in next.iter().copied() {
                if antecedent.is_nil() {
                    terminal = true;
                    continue;
                }
                let antecedent =
                    self.past_others((ast, checker), declaration, &mut passed, antecedent)?;
                let before = of(antecedent, &mut nodes, &mut pending);
                if let Some(node) = nodes.get_mut(before) {
                    node.successors.push(at);
                }
            }
            if tests || !positive.is_empty() {
                narrowing.push((at, flow, positive.clone()));
            }
            if let Some(node) = nodes.get_mut(at) {
                node.terminal = terminal;
                node.positive = positive;
            }
        }
        let mut classes: Vec<usize> = nodes
            .iter()
            .flat_map(|node| node.positive.iter().copied())
            .collect();
        classes.sort_unstable();
        classes.dedup();
        // (The distinct nodes the reads are at, each read's among them.)
        let mut at_reads = reads.clone();
        at_reads.sort_unstable();
        at_reads.dedup();
        let slots: Vec<usize> = reads
            .iter()
            .map(|at| at_reads.binary_search(at).unwrap_or_default())
            .collect();
        let (narrowing, order) = self.in_flow_order(&nodes, narrowing)?;
        let reached = self.unguarded_classes(&nodes, &order, &classes)?;
        let mut guards = vec![Vec::new(); at_reads.len()];
        for (set, at) in guards.iter_mut().zip(&at_reads) {
            let unguarded = reached.of(*at);
            self.charge(unguarded.len())?;
            set.extend(
                classes
                    .iter()
                    .enumerate()
                    .filter(|(position, _)| !is_in_set(unguarded, *position))
                    .map(|(_, class)| *class),
            );
            self.charge(set.len())?;
        }
        Some(GroupGuards {
            slots,
            sets: guards,
            narrowing,
        })
    }

    /// The nodes `narrowing` of the graph `nodes` (each by its position there),
    /// those furthest from the reads first, and the place of each of `nodes` in
    /// that order: each after every one on a way to it, but round a loop. The
    /// reverse of the order in which a walk forward leaves the nodes, each walked
    /// once; of one narrowing node at most, whose classes every order finds in
    /// two passes, no order. `None` past the budget.
    fn in_flow_order(
        &mut self,
        nodes: &[GuardNode],
        mut narrowing: Vec<(usize, FlowNodeId, Vec<usize>)>,
    ) -> Option<(Vec<(FlowNodeId, Vec<usize>)>, Vec<usize>)> {
        let mut order = vec![0usize; nodes.len()];
        if narrowing.len() > 1 {
            let mut entered = vec![false; nodes.len()];
            let mut place = nodes.len();
            // (A terminal first: a walk from inside a loop would leave its
            // header before the nodes ahead of it.)
            let terminals =
                (0..nodes.len()).filter(|at| nodes.get(*at).is_some_and(|n| n.terminal));
            for root in terminals.chain(0..nodes.len()) {
                let mut walk = vec![(root, 0usize)];
                while let Some((at, edge)) = walk.pop() {
                    self.charge(1)?;
                    if edge == 0
                        && entered
                            .get_mut(at)
                            .is_none_or(|entered| std::mem::replace(entered, true))
                    {
                        continue;
                    }
                    let successors = nodes.get(at).map_or(&[][..], |node| &node.successors);
                    if let Some(successor) = successors.get(edge) {
                        walk.push((at, edge.saturating_add(1)));
                        walk.push((*successor, 0));
                    } else if let Some(order) = order.get_mut(at) {
                        place = place.saturating_sub(1);
                        *order = place;
                    }
                }
            }
            narrowing.sort_by_key(|(at, ..)| order.get(*at).copied());
        }
        let narrowing = narrowing
            .into_iter()
            .map(|(_, flow, classes)| (flow, classes))
            .collect();
        Some((narrowing, order))
    }

    /// At each of `nodes`, the classes of `classes`, by their positions, that
    /// some path from a terminal reaches it past no node that narrows by: those
    /// a read there is not guarded by. One pass forward from the terminals for all
    /// the classes, in the nodes' `order` ([`Self::in_flow_order`]), so that a
    /// node is gone on from once every way to it is walked, and again only round a
    /// loop: the classes' sets are words of bits, so a graph of many classes costs
    /// their count by its nodes over the word's bits. `None` past the budget.
    fn unguarded_classes(
        &mut self,
        nodes: &[GuardNode],
        order: &[usize],
        classes: &[usize],
    ) -> Option<ClassSets> {
        let words = words_of(classes.len());
        self.charge(nodes.len().saturating_mul(words.saturating_add(1)))?;
        let mut narrows = ClassSets::new(nodes.len(), words);
        let mut reached = ClassSets::new(nodes.len(), words);
        let mut work = BinaryHeap::new();
        let place = |at: usize| Reverse((order.get(at).copied(), at));
        let mut waits = vec![false; nodes.len()];
        let all = every_class(classes.len());
        for (at, node) in nodes.iter().enumerate() {
            for class in &node.positive {
                if let Ok(position) = classes.binary_search(class) {
                    narrows.insert(at, position);
                }
            }
            if node.terminal && reached.add(at, &all, narrows.of(at)) {
                work.push(place(at));
                if let Some(waits) = waits.get_mut(at) {
                    *waits = true;
                }
            }
        }
        while let Some(Reverse((_, at))) = work.pop() {
            if let Some(waits) = waits.get_mut(at) {
                *waits = false;
            }
            let Some(node) = nodes.get(at) else {
                continue;
            };
            let here = reached.of(at).to_vec();
            self.charge(node.successors.len().saturating_mul(words))?;
            for successor in node.successors.iter().copied() {
                if reached.add(successor, &here, narrows.of(successor))
                    && let Some(waits) = waits.get_mut(successor)
                    && !std::mem::replace(waits, true)
                {
                    work.push(place(successor));
                }
            }
        }
        Some(reached)
    }

    /// The classes of the guards of the call `call` whose reference is
    /// `rep`'s (`isMatchingReference`), of assertions (`asserts`, at a call's
    /// flow node) or of predicates (in a condition).
    fn call_classes(
        &self,
        checker: &mut Checker<'_>,
        rep: Node,
        call: Node,
        asserts: bool,
    ) -> Vec<usize> {
        let guard = self
            .calls
            .get(&call)
            .and_then(|index| self.guards.get(*index));
        match guard {
            Some(guard)
                if guard.asserts == asserts
                    && checker.is_matching_reference(rep, guard.argument) =>
            {
                vec![guard.class]
            }
            _ => Vec::new(),
        }
    }

    /// The classes the condition `node`, assumed `assume`, narrows the
    /// reference `rep` (of `declaration`) by on every way ([`Narrowing`]);
    /// `Some(None)` where no call it holds tests the declaration, which is
    /// asked once per condition, and `None` past the budget.
    fn condition_classes(
        &mut self,
        ast: &Ast,
        checker: &mut Checker<'_>,
        (rep, declaration, constant): (Node, Node, bool),
        node: Node,
        assume: bool,
    ) -> Option<Option<Vec<usize>>> {
        let guards = self.tested_guards(ast, checker, node)?;
        self.charge(guards.len())?;
        let tests = guards.iter().any(|index| {
            self.guards
                .get(*index)
                .is_some_and(|guard| guard.declaration == declaration)
        });
        if !tests {
            return Some(None);
        }
        self.narrowing_classes(ast, checker, (rep, constant), (node, assume, 0))
            .map(Some)
    }

    /// The classes a `switch (true)`'s clause flow node `flow` narrows the
    /// reference by ([`ClauseTests`]): of its clauses' tests assumed true, those
    /// of every one; `Some(None)` where no test of the `switch` read there
    /// tests the declaration ([`Self::condition_classes`]).
    fn clause_classes(
        &mut self,
        ast: &Ast,
        checker: &mut Checker<'_>,
        (rep, declaration, constant): (Node, Node, bool),
        flow: FlowNodeId,
    ) -> Option<Option<Vec<usize>>> {
        let mut classes: Option<Vec<usize>> = None;
        let mut tests = false;
        let clause = clause_tests(ast, flow);
        // (One assumed false is of no class: a predicate of an error's type
        // leaves what the fixed one does not where it is false.)
        for tested in clause.failed {
            self.charge(1)?;
            tests |= self
                .condition_classes(ast, checker, (rep, declaration, constant), tested, false)?
                .is_some();
        }
        for tested in clause.met {
            self.charge(1)?;
            let of_case =
                self.condition_classes(ast, checker, (rep, declaration, constant), tested, true)?;
            tests |= of_case.is_some();
            let of_case = of_case.unwrap_or_default();
            classes = Some(match classes {
                None => of_case,
                Some(classes) => intersection(&classes, &of_case),
            });
        }
        Some(tests.then(|| classes.unwrap_or_default()))
    }

    /// The classes the expression of `root` narrows the reference `rep` by
    /// on every way the checker's `narrowType` takes ([`Narrowing`]), each
    /// operand evaluated once: a work list, linear in the expression and
    /// the `const` names read through (at most [`MAX_INLINED_CONDITIONS`]
    /// deep).
    fn narrowing_classes(
        &mut self,
        ast: &Ast,
        checker: &mut Checker<'_>,
        (rep, constant): (Node, bool),
        root: NarrowingKey,
    ) -> Option<Vec<usize>> {
        let mut values: FxHashMap<NarrowingKey, Vec<usize>> = FxHashMap::default();
        let mut pending = vec![(root, false)];
        while let Some((key, expanded)) = pending.pop() {
            if values.contains_key(&key) {
                continue;
            }
            self.charge(1)?;
            let narrowing = narrowing_of(ast, checker, (rep, constant), key);
            let operands: Vec<NarrowingKey> = match &narrowing {
                Narrowing::Unnarrowed | Narrowing::Call => Vec::new(),
                Narrowing::Same(operand) => vec![*operand],
                Narrowing::Both(first, second) => vec![*first, *second],
                Narrowing::Either(first, (second, third)) => vec![*first, *second, *third],
            };
            let missing: Vec<NarrowingKey> = operands
                .iter()
                .copied()
                .filter(|operand| !values.contains_key(operand))
                .collect();
            if !missing.is_empty() && !expanded {
                pending.push((key, true));
                pending.extend(missing.into_iter().map(|operand| (operand, false)));
                continue;
            }
            let value_of =
                |operand: &NarrowingKey| values.get(operand).cloned().unwrap_or_default();
            let value = match &narrowing {
                Narrowing::Unnarrowed => Vec::new(),
                Narrowing::Call => self.call_classes(checker, rep, key.0, false),
                Narrowing::Same(operand) => value_of(operand),
                Narrowing::Both(first, second) => union(&value_of(first), &value_of(second)),
                Narrowing::Either(first, (second, third)) => intersection(
                    &value_of(first),
                    &union(&value_of(second), &value_of(third)),
                ),
            };
            values.insert(key, value);
        }
        Some(values.remove(&root).unwrap_or_default())
    }
}

/// What the checker narrows a reference by at the clause flow node of a
/// `switch (true)` (`narrowTypeBySwitchOnTrue`).
#[derive(Default)]
struct ClauseTests {
    /// The tests of the clauses before the node's, and after them where a
    /// default is among those: each assumed false in turn.
    failed: Vec<Node>,
    /// Those of the node's clauses, one of which was true: none with a default
    /// among them (or of the implied default), which narrows by no more.
    met: Vec<Node>,
}

/// Whether the clause flow node `flow` is of a `switch (true)`.
fn is_switch_on_true(ast: &Ast, flow: FlowNodeId) -> bool {
    let switch = flow
        .get_flow(ast)
        .as_flow_switch_clause_data(ast)
        .switch_statement;
    !switch.is_nil()
        && skip_parentheses(ast, switch.expression(ast)).kind(ast) == SyntaxKind::TrueKeyword
}

/// The name that the assignment flow node of `target` writes, where it writes
/// one and nothing else: a name assigned to, or declared with no pattern.
fn written_name(ast: &Ast, target: Node) -> Option<Node> {
    if target.is_nil() {
        return None;
    }
    let name = match target.kind(ast) {
        SyntaxKind::Identifier => target,
        SyntaxKind::VariableDeclaration | SyntaxKind::BindingElement => target.name(ast),
        _ => return None,
    };
    (!name.is_nil() && name.kind(ast) == SyntaxKind::Identifier).then_some(name)
}

/// The [`ClauseTests`] of the clause flow node `flow`: none of another
/// `switch`'s.
fn clause_tests(ast: &Ast, flow: FlowNodeId) -> ClauseTests {
    let clause = flow.get_flow(ast).as_flow_switch_clause_data(ast);
    let switch = clause.switch_statement;
    let mut tests = ClauseTests::default();
    if !is_switch_on_true(ast, flow) {
        return tests;
    }
    let from = usize::try_from(clause.clause_start).unwrap_or(0);
    let to = usize::try_from(clause.clause_end).unwrap_or(0);
    let mut after = Vec::new();
    let mut defaulted = from == to;
    for (index, case) in switch
        .case_block(ast)
        .clauses(ast)
        .nodes(ast)
        .iter()
        .enumerate()
    {
        let tested = case.expression(ast);
        if case.kind(ast) != SyntaxKind::CaseClause || tested.is_nil() {
            defaulted |= (from..to).contains(&index);
        } else if index < from {
            tests.failed.push(tested);
        } else if index < to {
            tests.met.push(tested);
        } else {
            after.push(tested);
        }
    }
    if defaulted {
        tests.met.clear();
        tests.failed.append(&mut after);
    }
    tests
}

/// What the operand `key` of a condition is made of ([`Narrowing`]), as the
/// checker's `narrowType` reads it of the reference `rep`.
fn narrowing_of(
    ast: &Ast,
    checker: &mut Checker<'_>,
    (rep, constant): (Node, bool),
    (node, assume, inlined): NarrowingKey,
) -> Narrowing {
    if node.is_nil() {
        return Narrowing::Unnarrowed;
    }
    match node.kind(ast) {
        SyntaxKind::ParenthesizedExpression
        | SyntaxKind::NonNullExpression
        | SyntaxKind::SatisfiesExpression => {
            Narrowing::Same((node.expression(ast), assume, inlined))
        }
        SyntaxKind::PrefixUnaryExpression if node.operator(ast) == SyntaxKind::ExclamationToken => {
            Narrowing::Same((node.operand(ast), !assume, inlined))
        }
        SyntaxKind::BinaryExpression => {
            let (left, right) = (node.left(ast), node.right(ast));
            match (node.operator_token(ast).kind(ast), assume) {
                (SyntaxKind::AmpersandAmpersandToken, true) => {
                    Narrowing::Both((left, true, inlined), (right, true, inlined))
                }
                (SyntaxKind::AmpersandAmpersandToken, false) => Narrowing::Either(
                    (left, false, inlined),
                    ((left, true, inlined), (right, false, inlined)),
                ),
                (SyntaxKind::BarBarToken, true) => Narrowing::Either(
                    (left, true, inlined),
                    ((left, false, inlined), (right, true, inlined)),
                ),
                (SyntaxKind::BarBarToken, false) => {
                    Narrowing::Both((left, false, inlined), (right, false, inlined))
                }
                (SyntaxKind::CommaToken, _) => Narrowing::Same((right, assume, inlined)),
                // (An assignment narrows by its value, then by its target's
                // truthiness.)
                (
                    SyntaxKind::EqualsToken
                    | SyntaxKind::BarBarEqualsToken
                    | SyntaxKind::AmpersandAmpersandEqualsToken
                    | SyntaxKind::QuestionQuestionEqualsToken,
                    _,
                ) => Narrowing::Same((right, assume, inlined)),
                (operator, _) => match boolean_comparison(ast, checker, rep, node, operator) {
                    Some((operand, same)) => Narrowing::Same((operand, assume == same, inlined)),
                    None => Narrowing::Unnarrowed,
                },
            }
        }
        SyntaxKind::CallExpression if assume => Narrowing::Call,
        SyntaxKind::Identifier
            if constant
                && inlined < MAX_INLINED_CONDITIONS
                && !checker.is_matching_reference(rep, node) =>
        {
            let initializer = inlined_initializer(ast, checker, node);
            if initializer.is_nil() {
                Narrowing::Unnarrowed
            } else {
                Narrowing::Same((initializer, assume, inlined.saturating_add(1)))
            }
        }
        _ => Narrowing::Unnarrowed,
    }
}

/// Of the equality `node` (of `operator`), the operand compared with a
/// boolean literal that the checker's `narrowTypeByBinaryExpression` narrows
/// by (`narrowTypeByBooleanComparison`: no access expression, after its
/// `typeof` and reference tests, which no predicate's call is), and whether
/// it is assumed as the comparison is (`isK(u) === true`, `!== false`) or
/// the other way. Each side is read as the checker reads it
/// (`getReferenceCandidate`: through parentheses, to an assignment's target
/// and a comma's right operand): `(b = isK(u)) === true` narrows by `b`.
fn boolean_comparison(
    ast: &Ast,
    checker: &mut Checker<'_>,
    rep: Node,
    node: Node,
    operator: SyntaxKind,
) -> Option<(Node, bool)> {
    let negated = match operator {
        SyntaxKind::EqualsEqualsToken | SyntaxKind::EqualsEqualsEqualsToken => false,
        SyntaxKind::ExclamationEqualsToken | SyntaxKind::ExclamationEqualsEqualsToken => true,
        _ => return None,
    };
    let left = checker.get_reference_candidate(node.left(ast));
    let right = checker.get_reference_candidate(node.right(ast));
    let boolean = |node: Node| {
        matches!(
            node.kind(ast),
            SyntaxKind::TrueKeyword | SyntaxKind::FalseKeyword
        )
    };
    let access = |node: Node| {
        matches!(
            node.kind(ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        )
    };
    let (operand, literal) = if boolean(right) && !access(left) {
        (left, right)
    } else if boolean(left) && !access(right) {
        (right, left)
    } else {
        return None;
    };
    // (A comparison of the reference itself narrows it by equality.)
    if checker.is_matching_reference(rep, left) || checker.is_matching_reference(rep, right) {
        return None;
    }
    let same = (literal.kind(ast) == SyntaxKind::TrueKeyword) != negated;
    Some((operand, same))
}

/// The initializer the checker's `narrowType` reads the name `node` of a
/// condition through: of a `const` of no written type and an initializer.
fn inlined_initializer(ast: &Ast, checker: &Checker<'_>, node: Node) -> Node {
    let declaration = checker
        .typed_facts()
        .expression(node)
        .and_then(|facts| facts.symbol)
        .map(|symbol| value_declaration(ast, checker, symbol))
        .unwrap_or(Node::NIL);
    if !declaration.is_nil()
        && declaration.kind(ast) == SyntaxKind::VariableDeclaration
        && declaration.type_(ast).is_nil()
        && crate::ast::is_var_const(ast, declaration)
    {
        declaration.initializer(ast)
    } else {
        Node::NIL
    }
}

/// The union of the sorted sets `a` and `b`, sorted.
fn union(a: &[usize], b: &[usize]) -> Vec<usize> {
    let mut all: Vec<usize> = a.iter().chain(b).copied().collect();
    all.sort_unstable();
    all.dedup();
    all
}

/// The classes of both sorted sets `a` and `b`.
fn intersection(a: &[usize], b: &[usize]) -> Vec<usize> {
    a.iter()
        .copied()
        .filter(|class| b.binary_search(class).is_ok())
        .collect()
}

/// The most flow walks [`OtherWays`] ask of the checker for a program: past it
/// a read narrowed on some ways is guarded by nothing (its refusal beside the
/// error).
const MAX_WAY_WALKS: usize = 1 << 12;

/// The most operands [`OtherWays::past_operand`] reads of one condition, and
/// how deep in each other: past either the condition ends no way.
const MAX_WAY_OPERANDS: usize = 1 << 10;
const MAX_WAY_DEPTH: usize = 64;

/// What a reference is on the ways to its reads that no guard of an error's
/// type takes: the checker's own walk of it, ended with the type the other
/// ways give at each node such a guard narrows it at (`never` where every way
/// does).
struct OtherWays<'g> {
    /// The guards by their calls' nodes.
    calls: &'g FxHashMap<Node, usize>,
    guards: &'g [Guard],
    /// Whether each guard is of an error's type.
    taken: &'g [bool],
    /// The function the checker's walks begin at.
    container: Node,
    /// The type at each flow node a walk ends at.
    ends: LeftOutTests,
    /// The program's walks so far, of [`MAX_WAY_WALKS`].
    walks: &'g mut usize,
}

impl OtherWays<'_> {
    /// The type of the reference `read`, `declared` before its tests, at the
    /// node `flow`.
    fn type_at(
        &mut self,
        checker: &mut Checker<'_>,
        (read, declared): (Node, TypeId),
        flow: FlowNodeId,
    ) -> Option<TypeId> {
        if *self.walks >= MAX_WAY_WALKS {
            return None;
        }
        *self.walks = self.walks.saturating_add(1);
        checker.begin_query();
        checker.swap_left_out_tests(&mut self.ends);
        let ty = checker.flow_type_of_tests(read, (declared, declared), self.container, flow);
        checker.swap_left_out_tests(&mut self.ends);
        ty
    }

    /// Ends the walks at the test `flow` that such a guard is a part of,
    /// beside another way of it (`const ok = typeof u === "string" || isK(u)`,
    /// two clauses of a `switch (true)`), with what the other one gives: whether
    /// it did.
    fn end_at_test(
        &mut self,
        (ast, checker): (&Ast, &mut Checker<'_>),
        (read, declared): (Node, TypeId),
        flow: FlowNodeId,
    ) -> bool {
        let data = flow.get_flow(ast);
        let (failed, tests, assume) = if data.flags.intersects(FlowFlags::SWITCH_CLAUSE) {
            let clause = clause_tests(ast, flow);
            (clause.failed, clause.met, true)
        } else if let Some(condition) = condition_asserted(checker, ast, data) {
            (Vec::new(), vec![condition], true)
        } else {
            let assume = data.flags.intersects(FlowFlags::TRUE_CONDITION);
            (Vec::new(), vec![data.node], assume)
        };
        let Some(mut before) = self.type_at(checker, (read, declared), data.antecedent) else {
            return false;
        };
        let mut walk = FlowState {
            reference: read,
            reference_kind: read.kind(ast),
            declared_type: declared,
            initial_type: declared,
            flow_container: self.container,
            ..FlowState::default()
        };
        let constant = checker.is_constant_reference(read);
        let mut read = OperandsRead::default();
        for test in failed {
            let key = (test, false, 0);
            let Some(ty) = self.past_operand(
                (ast, checker),
                (&mut walk, constant),
                before,
                key,
                &mut read,
            ) else {
                return false;
            };
            before = ty;
        }
        let mut past = Vec::new();
        for test in &tests {
            let key = (*test, assume, 0);
            let Some(ty) = self.past_operand(
                (ast, checker),
                (&mut walk, constant),
                before,
                key,
                &mut read,
            ) else {
                return false;
            };
            past.push(ty);
        }
        if read.taken {
            let ty = if tests.is_empty() {
                before
            } else {
                checker.get_union_type(&past)
            };
            self.ends.end_at(flow, ty);
        }
        read.taken
    }

    /// The type `before` of the reference past the operand `key` of a
    /// condition, on the ways that no guard of an error's type takes: the
    /// checker's `narrowType` of each operand it is made of ([`Narrowing`]).
    /// `None` past the bounds.
    fn past_operand<'c>(
        &self,
        (ast, checker): (&Ast, &mut Checker<'c>),
        (walk, constant): (&mut FlowState<'c>, bool),
        before: TypeId,
        key: NarrowingKey,
        read: &mut OperandsRead,
    ) -> Option<TypeId> {
        if checker.ty(before).flags.intersects(TypeFlags::NEVER) {
            return Some(before);
        }
        read.count = read.count.saturating_add(1);
        if read.count > MAX_WAY_OPERANDS || read.depth > MAX_WAY_DEPTH {
            return None;
        }
        let (node, assume, _) = key;
        // (What the fixed predicate leaves where it is false is not known: the
        // type before it.)
        if self.is_taken(checker, walk.reference, node) {
            read.taken = true;
            return Some(if assume { checker.never_type } else { before });
        }
        read.depth = read.depth.saturating_add(1);
        let ty = match narrowing_of(ast, checker, (walk.reference, constant), key) {
            Narrowing::Unnarrowed | Narrowing::Call => {
                checker.narrow_type(walk, before, node, assume)
            }
            Narrowing::Same(operand) => {
                self.past_operand((ast, checker), (walk, constant), before, operand, read)?
            }
            Narrowing::Both(first, second) => {
                let first =
                    self.past_operand((ast, checker), (walk, constant), before, first, read)?;
                self.past_operand((ast, checker), (walk, constant), first, second, read)?
            }
            Narrowing::Either(first, (second, third)) => {
                let first =
                    self.past_operand((ast, checker), (walk, constant), before, first, read)?;
                let second =
                    self.past_operand((ast, checker), (walk, constant), before, second, read)?;
                let third =
                    self.past_operand((ast, checker), (walk, constant), second, third, read)?;
                checker.get_union_type(&[first, third])
            }
        };
        read.depth = read.depth.saturating_sub(1);
        Some(ty)
    }

    /// Whether the call `call` is a guard of an error's type of the reference
    /// `reference`.
    fn is_taken(&self, checker: &mut Checker<'_>, reference: Node, call: Node) -> bool {
        self.calls.get(&call).is_some_and(|index| {
            self.taken.get(*index).copied().unwrap_or(false)
                && self.guards.get(*index).is_some_and(|guard| {
                    !guard.asserts && checker.is_matching_reference(reference, guard.argument)
                })
        })
    }
}

/// What [`OtherWays::past_operand`] read of one condition.
#[derive(Default)]
struct OperandsRead {
    count: usize,
    depth: usize,
    /// Whether a guard of an error's type is among it.
    taken: bool,
}

/// The type of the narrowed read `node` and the type it was before its tests:
/// of an element access of a literal key, its property's.
fn narrowed_types(checker: &mut Checker<'_>, node: Node) -> Option<(TypeId, TypeId)> {
    let facts = checker.typed_facts().expression(node).copied()?;
    let declared = match facts.symbol {
        Some(symbol) if facts.narrowed_inside => checker.get_type_of_symbol(symbol),
        _ => facts.declared?,
    };
    Some((facts.ty, declared))
}

/// Whether no part of `ty` is of a shape refused for itself, nor an `any`.
fn is_of_lowered_shape(checker: &mut Checker<'_>, ty: TypeId) -> bool {
    super::built_types::holds_refused_shape(checker, ty) == Some(false)
        && holds_any(checker, ty) == Some(false)
}

/// Whether `ty` is a union of a member of no shape refused for itself, but
/// `null` and `undefined`: what a value may narrow it to.
fn has_lowered_member(checker: &mut Checker<'_>, ty: TypeId) -> bool {
    let TypeData::Union(union) = &checker.ty(ty).data else {
        return false;
    };
    let members = union.union_or_intersection.types.to_vec();
    members.into_iter().any(|member| {
        !checker.ty(member).flags.intersects(TypeFlags::NULLABLE)
            && is_of_lowered_shape(checker, member)
    })
}

/// How deep a condition's names are read through their constant
/// initializers (the checker's `inlineLevel < 5`).
const MAX_INLINED_CONDITIONS: usize = 5;

/// The predicate calls the condition `node` may narrow a reference by as
/// the checker's `narrowType` reads it, whichever way it is assumed
/// ([`Narrowing`] decides how): through parentheses, `!`, `!` after an
/// expression and `satisfies`, both operands of `&&`, `||` and an equality
/// (a comparison with `true` or `false`), the right one of a comma and of
/// an assignment, and a name of a `const` of no written type and an
/// initializer (`const ok = isK(u)`, at most [`MAX_INLINED_CONDITIONS`]
/// deep). Each node is visited once at each depth of names read through
/// (an alias read by many conditions of an alias is searched once): at
/// most [`MAX_INLINED_CONDITIONS`] and one times. Each visit is counted by
/// `step`, which ends the search when it returns false.
fn condition_calls(
    ast: &Ast,
    checker: &Checker<'_>,
    node: Node,
    step: &mut dyn FnMut() -> bool,
) -> Vec<Node> {
    let mut calls = Vec::new();
    let mut pending = vec![(node, 0usize)];
    let mut visited: FxHashSet<(Node, usize)> = FxHashSet::default();
    while let Some((node, inlined)) = pending.pop() {
        if node.is_nil() || !visited.insert((node, inlined)) {
            continue;
        }
        if !step() {
            break;
        }
        match node.kind(ast) {
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::SatisfiesExpression => pending.push((node.expression(ast), inlined)),
            SyntaxKind::PrefixUnaryExpression
                if node.operator(ast) == SyntaxKind::ExclamationToken =>
            {
                pending.push((node.operand(ast), inlined));
            }
            SyntaxKind::BinaryExpression => match node.operator_token(ast).kind(ast) {
                SyntaxKind::AmpersandAmpersandToken | SyntaxKind::BarBarToken => {
                    pending.push((node.right(ast), inlined));
                    pending.push((node.left(ast), inlined));
                }
                SyntaxKind::CommaToken
                | SyntaxKind::EqualsToken
                | SyntaxKind::BarBarEqualsToken
                | SyntaxKind::AmpersandAmpersandEqualsToken
                | SyntaxKind::QuestionQuestionEqualsToken => {
                    pending.push((node.right(ast), inlined));
                }
                SyntaxKind::EqualsEqualsToken
                | SyntaxKind::EqualsEqualsEqualsToken
                | SyntaxKind::ExclamationEqualsToken
                | SyntaxKind::ExclamationEqualsEqualsToken => {
                    pending.push((node.right(ast), inlined));
                    pending.push((node.left(ast), inlined));
                }
                _ => {}
            },
            SyntaxKind::CallExpression => calls.push(node),
            SyntaxKind::Identifier if inlined < MAX_INLINED_CONDITIONS => {
                let initializer = inlined_initializer(ast, checker, node);
                if !initializer.is_nil() {
                    pending.push((initializer, inlined.saturating_add(1)));
                }
            }
            _ => {}
        }
    }
    calls
}

/// The most values the patterns of a program take apart
/// ([`PatternLinks`]), each as often as a pattern reaches it (a literal read
/// by name is reached by each of its readers): past it a pattern's elements
/// are of the whole value, as one of a value of no literal is.
const MAX_LINKED_VALUES: usize = 1 << 20;

/// The most names of variables followed to the literal that initializes the
/// last ([`taken_value`]).
const MAX_NAMED_VALUES: usize = 64;

/// The binding elements of the patterns met and the parts of the values they
/// take apart whose types make each one's own (I-532): an element is of every
/// source of every link that names it ([`Declarations::link_patterns`]).
#[derive(Default)]
struct PatternLinks {
    links: Vec<PatternLink>,
    /// The elements a pattern's default gives no type of what holds the
    /// pattern: of a value the pattern only reads.
    apart: Vec<Node>,
    /// The values taken so far, of [`MAX_LINKED_VALUES`].
    taken: usize,
}

/// Binding elements, each of the types of all of `sources`.
struct PatternLink {
    elements: Vec<Node>,
    sources: Vec<Node>,
    /// Whether a part of its own of those is the elements' too
    /// ([`LinkGroup::mixes`]).
    mixes: bool,
}

/// Patterns that each take apart a value of the union of `values`.
struct Taking {
    patterns: Vec<Node>,
    values: Vec<Node>,
}

/// The values an array pattern reads by an index: the one at it below
/// `spread`, each from `spread` on past it.
struct Positions {
    values: Vec<Node>,
    spread: usize,
    /// Whether what is at `spread` is of any length (an array's elements):
    /// else an index past it names nothing.
    variadic: bool,
}

impl PatternLinks {
    /// Links the elements of `pattern`, the name of an unannotated
    /// declaration, to the parts of its initializer `value`.
    fn declared(&mut self, (ast, checker): (&Ast, &Checker<'_>), pattern: Node, value: Node) {
        if pattern.is_nil() || value.is_nil() || !is_binding_pattern(ast, pattern) {
            return;
        }
        // (A literal takes the types of the defaults of the elements it has
        // no value for, `padTupleType`; any other value none.)
        if matches!(
            literal_value(ast, value).kind(ast),
            SyntaxKind::Identifier
                | SyntaxKind::ThisKeyword
                | SyntaxKind::CallExpression
                | SyntaxKind::NewExpression
                | SyntaxKind::PropertyAccessExpression
                | SyntaxKind::ElementAccessExpression
        ) {
            self.read_only(ast, pattern);
        }
        self.link(
            (ast, checker),
            Taking {
                patterns: vec![pattern],
                values: vec![value],
            },
        );
    }

    /// Links the elements of the pattern the `for…of` `statement` declares to
    /// the parts of the values it iterates.
    fn iterated(&mut self, (ast, checker): (&Ast, &Checker<'_>), statement: Node) {
        let head = statement.initializer(ast);
        if head.is_nil() || head.kind(ast) != SyntaxKind::VariableDeclarationList {
            return;
        }
        let declarations = head.declarations(ast).nodes(ast);
        let (Some(declaration), 1) = (declarations.first(), declarations.len()) else {
            return;
        };
        let iterated = statement.expression(ast);
        let pattern = declaration.name(ast);
        if pattern.is_nil() || iterated.is_nil() || !is_binding_pattern(ast, pattern) {
            return;
        }
        self.read_only(ast, pattern);
        let Some(positions) = self.positions((ast, checker), iterated) else {
            return;
        };
        if let Some(values) = self.each_value((ast, checker), positions.values)
            && !values.is_empty()
        {
            self.link(
                (ast, checker),
                Taking {
                    patterns: vec![pattern],
                    values,
                },
            );
        }
    }

    /// Takes each element of a default of `unknown` (`[a = s as unknown]`) out of
    /// what a part of its own mixes: it is of `unknown` once an error's `any` is
    /// fixed, which takes in the type of any value.
    fn absorb(&mut self, ast: &Ast, checker: &Checker<'_>) {
        let is_unknown = |element: &Node| {
            let default = element.initializer(ast);
            !default.is_nil()
                && checker
                    .typed_facts()
                    .expression(skip_parentheses(ast, default))
                    .is_some_and(|facts| checker.ty(facts.ty).flags.intersects(TypeFlags::UNKNOWN))
        };
        let mut absorbed = Vec::new();
        for link in &mut self.links {
            let elements: Vec<Node> = link
                .elements
                .extract_if(.., |element| is_unknown(element))
                .collect();
            if !elements.is_empty() {
                absorbed.push(PatternLink {
                    elements,
                    sources: link.sources.clone(),
                    mixes: false,
                });
            }
        }
        self.links.append(&mut absorbed);
    }

    /// Notes that the elements of `pattern` give no type of theirs to what
    /// declares it.
    fn read_only(&mut self, ast: &Ast, pattern: Node) {
        self.apart.extend(pattern.elements(ast).iter());
    }

    /// Counts `count` values taken: `None` past [`MAX_LINKED_VALUES`].
    fn charge(&mut self, count: usize) -> Option<()> {
        self.taken = self.taken.saturating_add(count).saturating_add(1);
        (self.taken <= MAX_LINKED_VALUES).then_some(())
    }

    /// The values an array pattern takes from `value` by their indexes: the
    /// elements of the array literal it is or names, or the element types of
    /// the array or tuple type its variable is annotated with. `None` of any
    /// other value.
    fn positions(
        &mut self,
        (ast, checker): (&Ast, &Checker<'_>),
        value: Node,
    ) -> Option<Positions> {
        let value = taken_value(ast, checker, value);
        match value.kind(ast) {
            SyntaxKind::ArrayLiteralExpression => {
                let values = self.spread_elements((ast, checker), value)?;
                // (An array, not a tuple: each index is of each element,
                // `a` of `for (const [a] of [[f(1), 1], [f(1), s]])` is of
                // `number | symbol` once fixed, I-543.)
                if !spread_type(ast, checker, value).is_some_and(|ty| holds_tuple(checker, ty)) {
                    return Some(Positions {
                        values,
                        spread: 0,
                        variadic: true,
                    });
                }
                let spread = values
                    .iter()
                    .position(|value| value.kind(ast) == SyntaxKind::SpreadElement)
                    .unwrap_or(values.len());
                // (A spread the checker types as no tuple, an array or
                // another iterable, is a variadic `...T[]` of the literal's
                // type, `checkArrayLiteral`: an index past it is of each
                // element from it on. A tuple's spread is positional, of
                // elements the walk does not count, and so is a union of
                // which a member is a tuple, `createNormalizedTupleType`
                // taking it per member: past it an index names nothing.)
                let variadic = values
                    .get(spread)
                    .and_then(|element| spread_type(ast, checker, element.expression(ast)))
                    .is_some_and(|ty| !holds_tuple(checker, ty));
                Some(Positions {
                    values,
                    spread,
                    variadic,
                })
            }
            SyntaxKind::ArrayType => {
                self.charge(1)?;
                Some(Positions {
                    values: vec![value.element_type(ast)],
                    spread: 0,
                    variadic: true,
                })
            }
            SyntaxKind::TupleType => {
                let values = written_elements(ast, value)?;
                self.charge(values.len())?;
                Some(Positions {
                    spread: values.len(),
                    values,
                    variadic: false,
                })
            }
            _ => None,
        }
    }

    /// The elements of the array literal `literal` at their indexes: a spread
    /// the checker typed as a tuple of required elements is the elements of
    /// the literal or the tuple type it is or names, as the checker's tuple of
    /// the outer literal is (`[...[s], f(1)]` of a pattern's context is `[s,
    /// f(1)]`, I-543); where it is of none, itself at each of its indexes. A
    /// spread of anything else (an array, whose elements are a variadic
    /// `...any[]`) stays, past which an index names no element.
    fn spread_elements(
        &mut self,
        (ast, checker): (&Ast, &Checker<'_>),
        literal: Node,
    ) -> Option<Vec<Node>> {
        let mut values = Vec::new();
        let mut pending: Vec<Node> = literal.elements(ast).iter().rev().collect();
        self.charge(pending.len())?;
        while let Some(element) = pending.pop() {
            if element.kind(ast) != SyntaxKind::SpreadElement || element.expression(ast).is_nil() {
                values.push(element);
                continue;
            }
            let Some(count) = spread_type(ast, checker, element.expression(ast))
                .and_then(|ty| required_tuple_length(checker, ty))
            else {
                values.push(element);
                continue;
            };
            self.charge(count)?;
            let spread = taken_value(ast, checker, element.expression(ast));
            let inner = match spread.kind(ast) {
                SyntaxKind::ArrayLiteralExpression => {
                    Some(spread.elements(ast).iter().collect::<Vec<Node>>())
                }
                SyntaxKind::TupleType => written_elements(ast, spread),
                _ => None,
            };
            match inner {
                // (A literal that spreads others has more elements than it
                // writes.)
                Some(inner)
                    if inner.len() == count
                        || inner
                            .iter()
                            .any(|inner| inner.kind(ast) == SyntaxKind::SpreadElement) =>
                {
                    pending.extend(inner.into_iter().rev());
                }
                _ => values.extend(std::iter::repeat_n(element, count)),
            }
        }
        Some(values)
    }

    /// `values`, each spread among them as the values it spreads: `None`
    /// where one is of no literal and no annotation.
    fn each_value(
        &mut self,
        (ast, checker): (&Ast, &Checker<'_>),
        values: Vec<Node>,
    ) -> Option<Vec<Node>> {
        let mut each = Vec::with_capacity(values.len());
        let mut pending = values;
        pending.reverse();
        while let Some(value) = pending.pop() {
            if value.kind(ast) != SyntaxKind::SpreadElement {
                each.push(value);
                continue;
            }
            let mut spread = self
                .positions((ast, checker), value.expression(ast))?
                .values;
            // (A tuple of no literal, which `positions` left as it is.)
            if spread.contains(&value) {
                return None;
            }
            spread.reverse();
            pending.extend(spread);
        }
        Some(each)
    }

    /// Links the elements of `taking`'s patterns, and of those they nest, to
    /// the parts of its values that make their types. An element some value
    /// does not (a key a spread or a computed name may write, an index past
    /// its elements, a value of no literal) stays the whole value's. A work
    /// list: the patterns that take one part apart are linked together, so it
    /// is linear in the patterns and in the values it reaches, which
    /// [`MAX_LINKED_VALUES`] bounds.
    fn link(&mut self, (ast, checker): (&Ast, &Checker<'_>), taking: Taking) {
        let mut pending = vec![taking];
        while let Some(Taking { patterns, values }) = pending.pop() {
            let (arrays, objects): (Vec<Node>, Vec<Node>) = patterns
                .into_iter()
                .partition(|pattern| pattern.kind(ast) == SyntaxKind::ArrayBindingPattern);
            if !arrays.is_empty() {
                self.link_arrays((ast, checker), &arrays, &values, &mut pending);
            }
            if !objects.is_empty() {
                self.link_objects(ast, checker, &objects, &values, &mut pending);
            }
        }
    }

    /// [`Self::link`] of array patterns: an element the value at its index, a
    /// rest each value from it.
    fn link_arrays(
        &mut self,
        (ast, checker): (&Ast, &Checker<'_>),
        patterns: &[Node],
        values: &[Node],
        pending: &mut Vec<Taking>,
    ) {
        let mut rows = Vec::with_capacity(values.len());
        for value in values {
            match self.positions((ast, checker), *value) {
                Some(positions) => rows.push(positions),
                None => return,
            }
        }
        // The elements of each index, and the rests from it, of every pattern
        // (a rest's own pattern takes the values on from its index).
        let mut at: Vec<Vec<Node>> = Vec::new();
        let mut rests: std::collections::BTreeMap<usize, Vec<Node>> =
            std::collections::BTreeMap::new();
        for pattern in patterns {
            let mut elements: Vec<(usize, Node)> =
                pattern.elements(ast).iter().enumerate().collect();
            elements.reverse();
            while let Some((index, element)) = elements.pop() {
                if at.len() <= index {
                    at.resize_with(index.saturating_add(1), Vec::new);
                }
                // (A hole is an element of no name.)
                if element.kind(ast) != SyntaxKind::BindingElement || element.name(ast).is_nil() {
                    continue;
                }
                if element.dot_dot_dot_token(ast).is_nil() {
                    if let Some(at) = at.get_mut(index) {
                        at.push(element);
                    }
                    continue;
                }
                rests.entry(index).or_default().push(element);
                let name = element.name(ast);
                if name.kind(ast) == SyntaxKind::ArrayBindingPattern {
                    let nested: Vec<Node> = name.elements(ast).iter().collect();
                    elements.extend(
                        nested
                            .into_iter()
                            .enumerate()
                            .rev()
                            .map(|(inner, element)| (index.saturating_add(inner), element)),
                    );
                }
            }
        }
        // An index past the elements of a value of a counted number of them
        // is of none.
        let limit = rows
            .iter()
            .filter(|row| !row.variadic)
            .map(|row| row.spread)
            .min()
            .unwrap_or(usize::MAX)
            .min(at.len());
        at.truncate(limit);
        // Below a value's spread, an index is of its own part of it; from it
        // on, of each part from it: the values that spread at one index are
        // of one link.
        let mut own: Vec<Vec<Node>> = vec![Vec::new(); limit];
        let mut from: std::collections::BTreeMap<usize, Vec<Node>> =
            std::collections::BTreeMap::new();
        for row in &rows {
            for (own, value) in own.iter_mut().zip(row.values.iter().take(row.spread)) {
                own.push(*value);
            }
            if row.variadic && row.spread < limit {
                let past = row.values.get(row.spread..).unwrap_or_default();
                from.entry(row.spread).or_default().extend(past);
            }
        }
        let whole = own.iter().all(Vec::is_empty) && from.len() == 1;
        for (spread, sources) in from {
            let elements: Vec<Node> = at.iter().skip(spread).flatten().copied().collect();
            if self.charge(elements.len()).is_none() {
                return;
            }
            // (A pattern is taken with every part of its value or none.)
            let nested = (whole || rows.len() == 1).then_some(&mut *pending);
            self.add((ast, checker), elements, sources, nested);
        }
        for (elements, sources) in at.into_iter().zip(own) {
            let nested = (sources.len() == rows.len()).then_some(&mut *pending);
            self.add((ast, checker), elements, sources, nested);
        }
        // (A rest is of what the next one is of, and of the values between:
        // more than one is an error, TS2462.)
        let mut later: Option<(usize, Node)> = None;
        for (index, elements) in rests.into_iter().rev() {
            // (Past a spread of elements the walk does not count, a rest is
            // of none it knows.)
            if rows.iter().any(|row| !row.variadic && index > row.spread) {
                continue;
            }
            let until = later.map_or(usize::MAX, |(until, _)| until);
            let mut sources: Vec<Node> = rows
                .iter()
                .flat_map(|row| {
                    // (Past a spread a rest is of each value from it.)
                    let clamp = |index: usize| index.min(row.spread);
                    // (The next one is of those already: each rest past the
                    // spread names it alone.)
                    let end = if later.is_none() {
                        row.values.len()
                    } else {
                        clamp(until)
                    };
                    row.values.get(clamp(index)..end).unwrap_or_default()
                })
                .copied()
                .collect();
            sources.extend(later.map(|(_, element)| element));
            if self.charge(sources.len()).is_none() {
                return;
            }
            later = elements.first().map(|first| (index, *first));
            self.links.push(PatternLink {
                elements,
                sources,
                mixes: true,
            });
        }
    }

    /// [`Self::link`] of object patterns: an element each property of its key,
    /// a rest every property of no other element's key.
    fn link_objects(
        &mut self,
        ast: &Ast,
        checker: &Checker<'_>,
        patterns: &[Node],
        values: &[Node],
        pending: &mut Vec<Taking>,
    ) {
        let mut rows = Vec::with_capacity(values.len());
        for value in values {
            let value = taken_value(ast, checker, *value);
            if value.kind(ast) != SyntaxKind::ObjectLiteralExpression
                || self.charge(value.properties(ast).len()).is_none()
            {
                return;
            }
            rows.push(Properties::of(ast, value));
        }
        // The elements of each key, in the order first met.
        let mut keys: FxHashMap<String, usize> = FxHashMap::default();
        let mut of_keys: Vec<(String, Vec<Node>)> = Vec::new();
        for pattern in patterns {
            let elements: Vec<Node> = pattern
                .elements(ast)
                .iter()
                .filter(|element| element.kind(ast) == SyntaxKind::BindingElement)
                .collect();
            let (rests, named): (Vec<Node>, Vec<Node>) = elements
                .into_iter()
                .partition(|element| !element.dot_dot_dot_token(ast).is_nil());
            let mut names: FxHashSet<String> = FxHashSet::default();
            let mut told = true;
            for element in named {
                let Some(key) = element_key(ast, element) else {
                    told = false;
                    continue;
                };
                names.insert(key.clone());
                let at = *keys.entry(key.clone()).or_insert_with(|| {
                    of_keys.push((key, Vec::new()));
                    of_keys.len().saturating_sub(1)
                });
                if let Some((_, elements)) = of_keys.get_mut(at) {
                    elements.push(element);
                }
            }
            // (A computed key of no literal may name any.)
            if rests.is_empty() || !told || rows.iter().any(|row| row.spread) {
                continue;
            }
            let mut sources = Vec::new();
            for row in &rows {
                if self.charge(row.order.len()).is_none() {
                    return;
                }
                sources.extend(
                    row.order
                        .iter()
                        .filter(|(key, _)| !names.contains(key))
                        .map(|(_, property)| *property),
                );
            }
            self.links.push(PatternLink {
                elements: rests,
                sources,
                mixes: true,
            });
        }
        for (key, elements) in of_keys {
            let found: Option<Vec<&Vec<Node>>> =
                rows.iter().map(|row| row.keys.get(&key)).collect();
            let Some(found) = found else {
                continue;
            };
            let sources: Vec<Node> = found.into_iter().flatten().copied().collect();
            let values: Option<Vec<Node>> = sources
                .iter()
                .map(|source| {
                    (source.kind(ast) == SyntaxKind::PropertyAssignment)
                        .then(|| source.initializer(ast))
                })
                .collect();
            self.nest(ast, &elements, values, pending);
            self.links.push(PatternLink {
                elements,
                sources,
                mixes: true,
            });
        }
    }

    /// Adds to `pending` the patterns `elements` name, each of `values`, and
    /// of its default, if it has one, whose value may be that. (Each default
    /// is of one pattern alone, which takes the values again.)
    fn nest(
        &mut self,
        ast: &Ast,
        elements: &[Node],
        values: Option<Vec<Node>>,
        pending: &mut Vec<Taking>,
    ) {
        let Some(values) = values.filter(|values| !values.is_empty()) else {
            return;
        };
        let (mut patterns, mut defaulted) = (Vec::new(), Vec::new());
        for element in elements {
            let name = element.name(ast);
            if !is_binding_pattern(ast, name) {
                continue;
            }
            let default = element.initializer(ast);
            if default.is_nil() {
                patterns.push(name);
            } else {
                defaulted.push((name, default));
            }
        }
        for (pattern, default) in defaulted {
            if self.charge(values.len()).is_none() {
                return;
            }
            let mut values = values.clone();
            values.push(default);
            pending.push(Taking {
                patterns: vec![pattern],
                values,
            });
        }
        if !patterns.is_empty() {
            pending.push(Taking { patterns, values });
        }
    }

    /// Links `elements` to `sources`, and, with `pending`, the patterns they
    /// name to the values those are.
    fn add(
        &mut self,
        (ast, checker): (&Ast, &Checker<'_>),
        elements: Vec<Node>,
        sources: Vec<Node>,
        pending: Option<&mut Vec<Taking>>,
    ) {
        if elements.is_empty() || sources.is_empty() {
            return;
        }
        if let Some(pending) = pending
            && elements
                .iter()
                .any(|element| is_binding_pattern(ast, element.name(ast)))
        {
            let values = self.each_value((ast, checker), sources.clone());
            self.nest(ast, &elements, values, pending);
        }
        self.links.push(PatternLink {
            elements,
            sources,
            mixes: true,
        });
    }
}

/// The properties of an object literal by their keys, past the last spread or
/// key the walk cannot read before them (which may write any).
struct Properties {
    keys: FxHashMap<String, Vec<Node>>,
    order: Vec<(String, Node)>,
    /// Whether such a spread or key, or an accessor, is among them.
    spread: bool,
}

impl Properties {
    fn of(ast: &Ast, literal: Node) -> Self {
        let mut properties = Properties {
            keys: FxHashMap::default(),
            order: Vec::new(),
            spread: false,
        };
        for property in literal.properties(ast).iter() {
            let key = match property.kind(ast) {
                SyntaxKind::SpreadAssignment => None,
                _ => static_key(ast, property.name(ast)),
            };
            match (key, property.kind(ast)) {
                (
                    Some(key),
                    SyntaxKind::PropertyAssignment
                    | SyntaxKind::ShorthandPropertyAssignment
                    | SyntaxKind::MethodDeclaration,
                ) => {
                    properties
                        .keys
                        .entry(key.clone())
                        .or_default()
                        .push(property);
                    properties.order.push((key, property));
                }
                // (An accessor's key is linked to nothing.)
                (Some(key), _) => {
                    properties.keys.remove(&key);
                    properties.spread = true;
                }
                (None, _) => {
                    properties.keys.clear();
                    properties.spread = true;
                }
            }
        }
        properties
    }
}

/// Whether `node` is a binding pattern.
fn is_binding_pattern(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::ArrayBindingPattern | SyntaxKind::ObjectBindingPattern
    )
}

/// What a pattern takes apart where its value is `value`: the literal it is
/// ([`literal_value`]), or that initializes the variable of no written type it
/// names (through at most [`MAX_NAMED_VALUES`] names), or the array or tuple
/// type the variable or the parameter it names is annotated with; else the
/// value itself.
pub(super) fn taken_value(ast: &Ast, checker: &Checker<'_>, value: Node) -> Node {
    let mut value = literal_value(ast, value);
    for _ in 0..MAX_NAMED_VALUES {
        if value.kind(ast) != SyntaxKind::Identifier {
            return value;
        }
        let Some(symbol) = checker
            .typed_facts()
            .expression(value)
            .and_then(|facts| facts.symbol)
        else {
            return value;
        };
        let declaration = value_declaration(ast, checker, symbol);
        if declaration.is_nil()
            || !matches!(
                declaration.kind(ast),
                SyntaxKind::VariableDeclaration | SyntaxKind::Parameter
            )
            || (declaration.kind(ast) == SyntaxKind::Parameter
                && !declaration.dot_dot_dot_token(ast).is_nil())
        {
            return value;
        }
        let written = declaration.type_(ast);
        if !written.is_nil() {
            let mut written = skip_parenthesized_types(ast, written);
            if written.kind(ast) == SyntaxKind::TypeOperator
                && written.operator(ast) == SyntaxKind::ReadonlyKeyword
            {
                written = skip_parenthesized_types(ast, written.type_(ast));
            }
            return if matches!(
                written.kind(ast),
                SyntaxKind::ArrayType | SyntaxKind::TupleType
            ) {
                written
            } else {
                value
            };
        }
        let initializer = declaration.initializer(ast);
        if initializer.is_nil() || declaration.kind(ast) == SyntaxKind::Parameter {
            return value;
        }
        value = literal_value(ast, initializer);
    }
    value
}

/// The types the tuple type `tuple` writes, each at its index: `None` of one
/// of an optional or a rest element.
fn written_elements(ast: &Ast, tuple: Node) -> Option<Vec<Node>> {
    tuple
        .elements(ast)
        .iter()
        .map(|element| match element.kind(ast) {
            SyntaxKind::OptionalType | SyntaxKind::RestType => None,
            SyntaxKind::NamedTupleMember
                if !element.question_token(ast).is_nil()
                    || !element.dot_dot_dot_token(ast).is_nil() =>
            {
                None
            }
            _ => Some(element),
        })
        .collect()
}

/// What of the object literals met a later member writes again, which
/// TypeScript's type of the literal does not keep (`checkObjectLiteral`,
/// `getSpreadType`).
#[derive(Default)]
struct Overwritten {
    /// The properties, methods and accessors: no part of the literal's type,
    /// holes of it.
    members: FxHashSet<Node>,
    /// The spreads some property of which is written again, each with the
    /// declarations of those the literal's type keeps: its parts by those
    /// alone.
    spreads: FxHashMap<Node, Vec<Node>>,
}

/// Adds to `overwritten` the members of the object literal `literal` that a
/// later one writes again: a property, a method or an accessor of a key
/// (`static_key`) a later property, method or getter of that key writes, and
/// one before a spread whose property of its name in the checker's type of the
/// literal is declared by no node of it (the spread's replaced it: not an
/// optional one, which `getSpreadType` makes a union of both, nor one of a
/// generic spread, an intersection of both, nor a class's method or accessor,
/// which `isSpreadableProperty` leaves out); and a spread one of whose
/// properties is so. A computed key of no literal is written by none and
/// writes none. One property query per key: linear in the literal, the
/// properties of what it spreads and the declarations of its keys.
fn overwritten_members(
    ast: &Ast,
    checker: &mut Checker<'_>,
    literal: Node,
    overwritten: &mut Overwritten,
) {
    let members: Vec<Node> = literal.properties(ast).iter().collect();
    let literal_type = checker
        .typed_facts()
        .expression(literal)
        .map(|facts| facts.ty);
    let mut later: FxHashSet<String> = FxHashSet::default();
    let mut spread_later = false;
    for (index, member) in members.iter().copied().enumerate().rev() {
        match member.kind(ast) {
            SyntaxKind::SpreadAssignment => {
                if index.saturating_add(1) < members.len()
                    && let Some(kept) = kept_of_spread(ast, checker, literal_type, member)
                {
                    overwritten.spreads.insert(member, kept);
                }
                spread_later = true;
            }
            SyntaxKind::PropertyAssignment
            | SyntaxKind::ShorthandPropertyAssignment
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::GetAccessor => {
                let Some(key) = static_key(ast, member.name(ast)) else {
                    continue;
                };
                if !later.insert(key)
                    || spread_later && is_replaced_by_spread(checker, literal_type, member)
                {
                    overwritten.members.insert(member);
                }
            }
            _ => {}
        }
    }
}

/// The declarations of the properties the object spread `spread` gives the
/// checker's type `literal_type` of its literal, where a later member writes
/// another of its properties again: `None` where it gives each, or what it
/// spreads is of no object type whose properties are all declared.
fn kept_of_spread(
    ast: &Ast,
    checker: &mut Checker<'_>,
    literal_type: Option<TypeId>,
    spread: Node,
) -> Option<Vec<Node>> {
    let literal_type = literal_type?;
    let ty = spread_type(ast, checker, spread.expression(ast))?;
    if !checker.ty(ty).flags.intersects(TypeFlags::OBJECT) {
        return None;
    }
    let mut kept = Vec::new();
    let mut dropped = false;
    for property in checker.get_properties_of_type(ty).to_vec() {
        let (name, declarations) = {
            let property = checker.sym(property);
            (property.name.clone(), property.declarations.to_vec())
        };
        let given = checker.get_property_of_type(literal_type, &name);
        if declarations.is_empty() || given.is_nil() {
            return None;
        }
        let gives = checker
            .sym(given)
            .declarations
            .iter()
            .any(|declaration| declarations.contains(declaration));
        if gives {
            kept.extend(declarations);
        } else {
            dropped = true;
        }
    }
    dropped.then_some(kept)
}

/// Whether the checker's type `literal_type` of an object literal has a
/// property of the name of the literal's member `property` that `property`
/// declares none of (a later spread's, [`overwritten_members`]).
fn is_replaced_by_spread(
    checker: &mut Checker<'_>,
    literal_type: Option<TypeId>,
    property: Node,
) -> bool {
    let Some(ty) = literal_type else {
        return false;
    };
    let symbol = checker.get_symbol_of_declaration(property);
    if symbol.is_nil() {
        return false;
    }
    let name = checker.sym(symbol).name.clone();
    let kept = checker.get_property_of_type(ty, &name);
    !kept.is_nil()
        && !checker
            .sym(kept)
            .declarations
            .iter()
            .any(|declaration| *declaration == property)
}

/// Whether `ty` is a tuple or a union of which a member is one.
fn holds_tuple(checker: &Checker<'_>, ty: TypeId) -> bool {
    match &checker.ty(ty).data {
        TypeData::Union(union) => union
            .union_or_intersection
            .types
            .iter()
            .any(|member| checker.is_tuple_type(*member)),
        _ => checker.is_tuple_type(ty),
    }
}

/// The checker's type of the expression `node`, if it recorded one.
pub(super) fn spread_type(ast: &Ast, checker: &Checker<'_>, node: Node) -> Option<TypeId> {
    if node.is_nil() {
        return None;
    }
    checker
        .typed_facts()
        .expression(skip_parentheses(ast, node))
        .map(|facts| facts.ty)
}

/// How many elements the tuple `ty` has, each required: `None` of any other
/// type.
fn required_tuple_length(checker: &Checker<'_>, ty: TypeId) -> Option<usize> {
    let TypeData::TypeReference(reference) = &checker.ty(ty).data else {
        return None;
    };
    let TypeData::Tuple(tuple) = &checker.ty(reference.object.target).data else {
        return None;
    };
    tuple
        .element_infos
        .iter()
        .all(|info| info.flags.intersects(ElementFlags::REQUIRED))
        .then_some(tuple.element_infos.len())
}

/// The literal a value is, out of parentheses, `const` assertions and
/// `satisfies` (whose types are their operand's).
pub(super) fn literal_value(ast: &Ast, mut value: Node) -> Node {
    loop {
        value = skip_parentheses(ast, value);
        let operand = match value.kind(ast) {
            SyntaxKind::SatisfiesExpression => value.expression(ast),
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression
                if is_const_assertion(ast, value) =>
            {
                value.expression(ast)
            }
            _ => return value,
        };
        value = operand;
    }
}

/// The key a property name writes of itself (an identifier's, a private
/// name's, a string's or a number's text, of a computed one of a string or
/// a number too), `None` of any other computed one.
pub(super) fn static_key(ast: &Ast, name: Node) -> Option<String> {
    let name = if !name.is_nil() && name.kind(ast) == SyntaxKind::ComputedPropertyName {
        let written = skip_parentheses(ast, name.expression(ast));
        if !matches!(
            written.kind(ast),
            SyntaxKind::StringLiteral | SyntaxKind::NumericLiteral
        ) {
            return None;
        }
        written
    } else {
        name
    };
    (!name.is_nil()
        && matches!(
            name.kind(ast),
            SyntaxKind::Identifier
                | SyntaxKind::PrivateIdentifier
                | SyntaxKind::StringLiteral
                | SyntaxKind::NumericLiteral
        ))
    .then(|| name.text(ast).to_string())
}

/// The key an object pattern's element `element` reads: its property name
/// where it writes one (`a: x`), else its name (`a`); `None` of a computed
/// one.
pub(super) fn element_key(ast: &Ast, element: Node) -> Option<String> {
    let property = element.property_name(ast);
    if property.is_nil() {
        static_key(ast, element.name(ast))
    } else {
        static_key(ast, property)
    }
}

/// Of a call `node` of an immediately invoked closure, the arguments that
/// decide its parameters of no written type, which TypeScript types by
/// them (`getContextuallyTypedParameterType`), in groups of the arguments
/// and the parameters they decide. The arguments are the checker's
/// effective ones (`getEffectiveCallArguments`): an array literal spread
/// into the call is a tuple, one argument per element. A parameter is
/// decided by the argument at its index, a rest parameter by every one from
/// it. Past a spread of any other value (which may be a tuple of any
/// length), an index names no one argument: the parameters there are
/// decided together by every argument from it. Each argument node is of
/// one group at most; linear in the arguments and the parameters.
fn invoked_parameters(ast: &Ast, node: Node) -> Vec<(Vec<Node>, Vec<Node>)> {
    if node.kind(ast) != SyntaxKind::CallExpression {
        return Vec::new();
    }
    let function = skip_parentheses(ast, node.expression(ast));
    if !matches!(
        function.kind(ast),
        SyntaxKind::FunctionExpression | SyntaxKind::ArrowFunction
    ) {
        return Vec::new();
    }
    // (TypeScript types the parameters by the arguments whether the call
    // resolves or not: an argument too many decides nothing.) The effective
    // arguments, each its node, up to the first spread of no
    // array literal of no spread (`uncertain`), and every node from it.
    let mut positions: Vec<Node> = Vec::new();
    let mut uncertain: Option<usize> = None;
    for argument in node.arguments(ast).iter() {
        if uncertain.is_none() && argument.kind(ast) == SyntaxKind::SpreadElement {
            let spread = skip_parentheses(ast, argument.expression(ast));
            if spread.kind(ast) == SyntaxKind::ArrayLiteralExpression
                && spread
                    .elements(ast)
                    .iter()
                    .all(|element| element.kind(ast) != SyntaxKind::SpreadElement)
            {
                positions.extend(spread.elements(ast).iter());
                continue;
            }
            uncertain = Some(positions.len());
        }
        positions.push(argument);
    }
    let uncertain = uncertain.unwrap_or(positions.len());
    let mut decided: Vec<(Vec<Node>, Vec<Node>)> = Vec::new();
    let mut tail: Vec<Node> = Vec::new();
    for (index, parameter) in function.parameters(ast).iter().enumerate() {
        if !parameter.type_(ast).is_nil() {
            continue;
        }
        if index >= uncertain {
            tail.push(parameter);
        } else if !parameter.dot_dot_dot_token(ast).is_nil() {
            let rest = positions.get(index..).unwrap_or_default().to_vec();
            decided.push((rest, vec![parameter]));
        } else if let Some(argument) = positions.get(index) {
            decided.push((vec![*argument], vec![parameter]));
        }
    }
    let from_uncertain = positions.get(uncertain..).unwrap_or_default();
    if !tail.is_empty() && !from_uncertain.is_empty() {
        decided.push((from_uncertain.to_vec(), tail));
    }
    decided
}

/// The declaration of the member a qualified name in a type query reads
/// (`typeof this.x`, `typeof o.p`), as the check resolved it (the link
/// `checkPropertyAccessExpressionOrQualifiedName` keeps): its type is the
/// query's.
fn queried_member(ast: &Ast, checker: &Checker<'_>, node: Node) -> Option<Node> {
    if node.kind(ast) != SyntaxKind::QualifiedName {
        return None;
    }
    let mut around = node.parent(ast);
    while !around.is_nil() && around.kind(ast) == SyntaxKind::QualifiedName {
        around = around.parent(ast);
    }
    if around.is_nil() || around.kind(ast) != SyntaxKind::TypeQuery {
        return None;
    }
    let symbol = checker.symbol_node_links.try_get(node)?.resolved_symbol;
    if symbol.is_nil() {
        return None;
    }
    let declaration = value_declaration(ast, checker, symbol);
    (!declaration.is_nil()).then_some(declaration)
}

/// The declaration of the member an indexed access type reads by a literal
/// key of an interface or a class it names (`I["a"]`, `I["a"]["b"]`); an
/// alias's is a read of the alias ([`aliased_reference`]), a type literal's
/// a part written there.
fn indexed_member(ast: &Ast, checker: &mut Checker<'_>, node: Node) -> Option<Node> {
    if node.kind(ast) != SyntaxKind::IndexedAccessType {
        return None;
    }
    let object = skip_parenthesized_types(ast, node.object_type(ast));
    let mut named = object;
    while named.kind(ast) == SyntaxKind::IndexedAccessType {
        named = skip_parenthesized_types(ast, named.object_type(ast));
    }
    if named.kind(ast) != SyntaxKind::TypeReference
        || aliased_reference(ast, checker, named).is_some()
    {
        return None;
    }
    let index = skip_parenthesized_types(ast, node.index_type(ast));
    if index.kind(ast) != SyntaxKind::LiteralType {
        return None;
    }
    let key = index.literal(ast);
    if !matches!(
        key.kind(ast),
        SyntaxKind::StringLiteral | SyntaxKind::NumericLiteral
    ) {
        return None;
    }
    let holder = checker.get_type_from_type_node(object);
    let name = ast.names.find(key.text(ast))?;
    let symbol = checker.get_property_of_type(holder, &name);
    if symbol.is_nil() {
        return None;
    }
    let declaration = value_declaration(ast, checker, symbol);
    (!declaration.is_nil()).then_some(declaration)
}

/// The value declaration of the first name of the qualified name `name`
/// (`q` of `q.r.b`), if it resolves to one.
fn first_name_declaration(ast: &Ast, checker: &Checker<'_>, name: Node) -> Option<Node> {
    let mut first = name;
    while first.kind(ast) == SyntaxKind::QualifiedName {
        first = first.left(ast);
    }
    checker
        .symbol_node_links
        .try_get(first)
        .map(|links| links.resolved_symbol)
        .filter(|symbol| !symbol.is_nil())
        .map(|symbol| value_declaration(ast, checker, symbol))
        .filter(|declaration| !declaration.is_nil())
}

/// Whether the declaration `member` lies in the declaration `receiver`.
fn lies_in(ast: &Ast, member: Node, receiver: Node) -> bool {
    member.pos(ast) >= receiver.pos(ast)
        && member.end(ast) <= receiver.end(ast)
        && crate::ast::get_source_file_of_node(ast, receiver)
            == crate::ast::get_source_file_of_node(ast, member)
}

/// How many aliases (`q = p`, `q2 = q.r`) [`is_member_of_inferred_receiver`]
/// follows from a type query's receiver to the value it is of; past them the
/// member read stays, as at the base.
const MAX_RECEIVER_ALIASES: usize = 64;

/// Whether the type query's qualified name `name` reads its member `member`
/// through a first name whose type the error may pick: the member is of
/// whatever that type is, its read no part of its own (the receiver's read
/// is the query's, as at the base). The receiver is followed through a
/// binding to its declaration and through aliases (`q = p`, `q2 = q.r`) to
/// the value they are of. The member read stays where that declaration
/// holds the member (`b` of a `q = { a: f(1), b: s }`), where its type is
/// written (an annotation, a cast's), where the value is a call or a `new`
/// whose arguments pick nothing (one signature, no type argument inferred)
/// of a declaration that holds the member (`b` of a `g() { return { a:
/// f(1), b: s }; }`), where it is a tagged template (whose arguments the
/// walk does not hold, as at the base, I-553), where it is of no
/// declaration the walk knows, and past [`MAX_RECEIVER_ALIASES`] aliases
/// (as at the base). Of a call whose overload or inferred type arguments
/// an error may pick (`b` of an interface `A` of a `q = k2(f(1))`), of an
/// unannotated parameter, of a `for…of` variable, of an element read and
/// of every other value, the member read is the receiver's.
fn is_member_of_inferred_receiver(
    ast: &Ast,
    checker: &mut Checker<'_>,
    name: Node,
    member: Node,
) -> bool {
    let Some(mut receiver) = first_name_declaration(ast, checker, name) else {
        return false;
    };
    // (The receiver's declaration and one per alias.)
    for _ in 0..=MAX_RECEIVER_ALIASES {
        let declaration = crate::ast::get_root_declaration(ast, receiver);
        if declaration.is_nil() || lies_in(ast, member, declaration) {
            return false;
        }
        match declaration.kind(ast) {
            SyntaxKind::VariableDeclaration | SyntaxKind::Parameter
                if declaration.type_(ast).is_nil() => {}
            _ => return false,
        }
        let initializer = declaration.initializer(ast);
        if initializer.is_nil() {
            // (A parameter's type is its callee's context, a `for…of`
            // variable's the iterated value's.)
            return true;
        }
        let value = skip_parentheses(ast, initializer);
        match value.kind(ast) {
            SyntaxKind::CallExpression | SyntaxKind::NewExpression => {
                if is_overloaded_call(ast, checker, value)
                    || infers_type_arguments(ast, checker, value)
                {
                    return true;
                }
                return !checker
                    .typed_facts()
                    .expression(value)
                    .and_then(|facts| facts.signature)
                    .map(|signature| checker.sig(signature).declaration)
                    .is_some_and(|declaration| {
                        !declaration.is_nil() && lies_in(ast, member, declaration)
                    });
            }
            SyntaxKind::TaggedTemplateExpression => return false,
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression
                if !is_const_assertion(ast, value) =>
            {
                return false;
            }
            SyntaxKind::Identifier | SyntaxKind::PropertyAccessExpression => {
                let mut first = value;
                while first.kind(ast) == SyntaxKind::PropertyAccessExpression {
                    first = skip_parentheses(ast, first.expression(ast));
                }
                let Some(aliased) = checker
                    .symbol_node_links
                    .try_get(first)
                    .map(|links| links.resolved_symbol)
                    .filter(|symbol| !symbol.is_nil())
                    .map(|symbol| value_declaration(ast, checker, symbol))
                    .filter(|aliased| !aliased.is_nil())
                else {
                    return false;
                };
                receiver = aliased;
            }
            _ => return true,
        }
    }
    false
}

/// Whether `node` is the receiver of a type query's member (`q` of
/// `typeof q.b`, `q.b` of `typeof q.b.c`) whose type holds no `any` and
/// whose declaration lies in the value of the query's first name's
/// declaration (`b: s` of a `q = { a: f(1), b: s }`): the query is of the
/// member's type alone, which no error in the receiver's other members
/// made (I-543). A member declared elsewhere (an interface's, of a
/// receiver whose type an overload or a conditional type picks by the
/// error) stays of the receiver's read.
fn is_query_receiver_of_own_type(ast: &Ast, checker: &mut Checker<'_>, node: Node) -> bool {
    let parent = node.parent(ast);
    if parent.is_nil() || parent.kind(ast) != SyntaxKind::QualifiedName || parent.left(ast) != node
    {
        return false;
    }
    let mut name = parent;
    let mut query = name.parent(ast);
    while !query.is_nil() && query.kind(ast) == SyntaxKind::QualifiedName {
        name = query;
        query = name.parent(ast);
    }
    if query.is_nil() || query.kind(ast) != SyntaxKind::TypeQuery {
        return false;
    }
    let (Some(receiver), Some(member)) = (
        first_name_declaration(ast, checker, name),
        queried_member(ast, checker, name),
    ) else {
        return false;
    };
    if !lies_in(ast, member, receiver) {
        return false;
    }
    let ty = checker.get_type_from_type_node(query);
    holds_any(checker, ty) == Some(false)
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
    let declaration = value_declaration(ast, checker, facts.symbol?);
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
    let mut pending = vec![target];
    while let Some(node) = pending.pop() {
        let node = skip_parentheses(ast, node);
        match node.kind(ast) {
            SyntaxKind::Identifier => {
                if let Some(declaration) = evolving_declaration(ast, checker, node) {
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
                                && let Some(declaration) = evolving_declaration(ast, checker, rest)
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

/// The types of [`undeclared_sources`].
#[derive(Default)]
struct UndeclaredSources {
    types: Vec<TypeId>,
    /// Whether the read's type is of a type parameter and holds no `any`
    /// told: whether one makes it, its source's bound says.
    untold: bool,
}

/// The types the read `node`, whose type holds an `any` (or a type
/// parameter's, which may), may take it of with no name of the read
/// declaring it ([`any_source`]): a member's or an element's receiver's,
/// and the declared one a read in a constraint position puts the bound in
/// for (`getNarrowableTypeForReference`).
fn undeclared_sources(ast: &Ast, checker: &mut Checker<'_>, node: Node) -> UndeclaredSources {
    let access = matches!(
        node.kind(ast),
        SyntaxKind::ElementAccessExpression | SyntaxKind::PropertyAccessExpression
    );
    if !access && node.kind(ast) != SyntaxKind::Identifier {
        return UndeclaredSources::default();
    }
    let Some(facts) = checker.typed_facts().expression(node).copied() else {
        return UndeclaredSources::default();
    };
    let mut sources = Vec::new();
    if access {
        let receiver = skip_parentheses(ast, node.expression(ast));
        sources.extend(
            checker
                .typed_facts()
                .expression(receiver)
                .map(|facts| facts.ty),
        );
    }
    sources.extend(facts.declared.filter(|declared| *declared != facts.ty));
    // (A receiver of a type parameter is lowered as a value of its bound,
    // `r` of the `r.length` of a `T extends any[]`: the bound's `any` alone
    // refuses it, where the type itself names none.)
    if is_receiver(ast, node)
        && checker
            .ty(facts.ty)
            .flags
            .intersects(TypeFlags::TYPE_PARAMETER)
    {
        sources.push(facts.ty);
        return UndeclaredSources {
            types: sources,
            untold: false,
        };
    }
    // (A type of a type parameter, `Record<keyof P, any>`, is no part's.)
    let untold = holds_any(checker, facts.ty) != Some(true);
    if untold && !checker.could_contain_type_variables(facts.ty) {
        return UndeclaredSources::default();
    }
    UndeclaredSources {
        types: sources,
        untold,
    }
}

/// Whether `node` is what a member or element access reads a member of, in
/// parentheses or not.
fn is_receiver(ast: &Ast, node: Node) -> bool {
    let mut read = node;
    while read.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
        read = read.parent(ast);
    }
    let access = read.parent(ast);
    matches!(
        access.kind(ast),
        SyntaxKind::ElementAccessExpression | SyntaxKind::PropertyAccessExpression
    ) && access.expression(ast) == read
}

/// What gives a read of a type an `any` no name in the read declares.
struct AnySource {
    /// Whether an error is in the declaration of an index signature of it.
    reported: bool,
    /// The written bounds of the type parameter it is (or is an element of,
    /// `T[K]`) and of the one that is bounded by, but one that names a type
    /// parameter alone; each with whether it writes the keyword `any`.
    bounds: Vec<(Node, bool)>,
}

/// What gives a read of the type `source` an `any` ([`AnySource`]), of the
/// caller's files.
fn any_source(
    (ast, checker): (&Ast, &mut Checker<'_>),
    (files, own_files, errors): (&Files<'_>, &FxHashSet<Node>, &[(u32, u32, u32)]),
    aliases: &mut ReportedAliases,
    source: TypeId,
) -> Result<AnySource, CompilerFailure> {
    let mut bounds = Vec::new();
    let mut seen = FxHashSet::default();
    let mut part = source;
    while seen.insert(part) {
        if let TypeData::IndexedAccess(access) = &checker.ty(part).data {
            part = access.object_type;
            continue;
        }
        if !checker.ty(part).flags.intersects(TypeFlags::TYPE_PARAMETER) {
            break;
        }
        let bound = checker.get_constraint_of_type_parameter(part);
        if bound.is_nil() {
            break;
        }
        let symbol = checker.ty(part).symbol;
        // (A bound that is a type parameter alone writes nothing: its own.)
        if !symbol.is_nil()
            && !checker
                .ty(bound)
                .flags
                .intersects(TypeFlags::TYPE_PARAMETER)
        {
            let declarations = checker.sym(symbol).declarations.iter();
            bounds.extend(
                declarations
                    // (A class's `this` is declared by the class.)
                    .filter(|declaration| declaration.kind(ast) == SyntaxKind::TypeParameter)
                    .map(|declaration| declaration.constraint(ast))
                    .filter(|written| !written.is_nil())
                    .map(|written| (written, writes_any(ast, written))),
            );
        }
        part = bound;
    }
    let mut reported = false;
    for (bound, _) in &bounds {
        reported |= aliases.are_named_in((ast, checker), (files, own_files, errors), *bound)?;
    }
    let apparent = checker.get_reduced_apparent_type(source);
    let infos = checker.get_index_infos_of_type(apparent);
    for info in infos.iter() {
        let declaration = checker.index_info(*info).declaration;
        if declaration.is_nil() {
            continue;
        }
        let file = crate::ast::get_source_file_of_node(ast, declaration);
        if !own_files.contains(&file) {
            continue;
        }
        let start = get_token_pos_of_node(ast, declaration, file, false);
        let span = files.span(file, start, declaration.end(ast).max(start))?;
        reported |= first_within(errors, span, None).is_some();
    }
    Ok(AnySource { reported, bounds })
}

/// Whether the type `written` writes the keyword `any`: once down its nodes.
fn writes_any(ast: &Ast, written: Node) -> bool {
    let mut pending = vec![written];
    while let Some(node) = pending.pop() {
        if node.kind(ast) == SyntaxKind::AnyKeyword {
            return true;
        }
        node.for_each_child(ast, |child| {
            pending.push(child);
            false
        });
    }
    false
}

/// The type aliases of the caller's files that an error is in the declaration
/// of, or in that of an alias they name, itself or through others (`B` of a
/// `type A = any; type B = A[]`): found once, when first asked. Linear in the
/// files.
#[derive(Default)]
struct ReportedAliases {
    found: Option<FxHashSet<Node>>,
}

impl ReportedAliases {
    /// Whether the type node `written` names one of them. Linear in it.
    fn are_named_in(
        &mut self,
        (ast, checker): (&Ast, &Checker<'_>),
        (files, own_files, errors): (&Files<'_>, &FxHashSet<Node>, &[(u32, u32, u32)]),
        written: Node,
    ) -> Result<bool, CompilerFailure> {
        let found = match self.found.take() {
            Some(found) => found,
            None => reported_aliases((ast, checker), files, own_files, errors)?,
        };
        let found = self.found.insert(found);
        let mut pending = vec![written];
        while let Some(node) = pending.pop() {
            if aliased_reference(ast, checker, node).is_some_and(|alias| found.contains(&alias)) {
                return Ok(true);
            }
            node.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
        }
        Ok(false)
    }
}

/// The aliases [`ReportedAliases`] keeps.
fn reported_aliases(
    (ast, checker): (&Ast, &Checker<'_>),
    files: &Files<'_>,
    own_files: &FxHashSet<Node>,
    errors: &[(u32, u32, u32)],
) -> Result<FxHashSet<Node>, CompilerFailure> {
    let mut found = FxHashSet::default();
    // (The aliases that name each.)
    let mut naming: FxHashMap<Node, Vec<Node>> = FxHashMap::default();
    let mut reached = Vec::new();
    for file in own_files.iter().copied() {
        let mut pending = vec![(file, None)];
        while let Some((node, mut around)) = pending.pop() {
            if node.kind(ast) == SyntaxKind::TypeAliasDeclaration {
                around = Some(node);
                let start = get_token_pos_of_node(ast, node, file, false);
                let span = files.span(file, start, node.end(ast).max(start))?;
                if first_within(errors, span, None).is_some() {
                    reached.push(node);
                }
            } else if let Some(around) = around
                && let Some(alias) = aliased_reference(ast, checker, node)
            {
                naming.entry(alias).or_default().push(around);
            }
            node.for_each_child(ast, |child| {
                pending.push((child, around));
                false
            });
        }
    }
    while let Some(alias) = reached.pop() {
        if found.insert(alias) {
            reached.extend(naming.remove(&alias).unwrap_or_default());
        }
    }
    Ok(found)
}

/// The type of what each object pattern takes apart, by the declaration or
/// the element whose name the pattern is, as the walk met it from the
/// outermost: the checker types each pattern around one again for each
/// (I-554).
#[derive(Default)]
struct PatternValues {
    types: FxHashMap<Node, TypeId>,
}

impl PatternValues {
    /// The member an object pattern's element `element` reads by a key
    /// written in it (no rest, no array's element), by its declaration in a
    /// class or an interface: where the value is an object literal's, its own
    /// part at the key decides the element ([`PatternLinks`]).
    fn element_member(
        &mut self,
        ast: &Ast,
        checker: &mut Checker<'_>,
        element: Node,
    ) -> Option<Node> {
        let symbol = self.element_symbol(ast, checker, element)?;
        declared_member(ast, checker, symbol)
    }

    /// The property the object pattern's element `element` reads.
    fn element_symbol(
        &mut self,
        ast: &Ast,
        checker: &mut Checker<'_>,
        element: Node,
    ) -> Option<SymbolId> {
        if element.parent(ast).kind(ast) != SyntaxKind::ObjectBindingPattern
            || element.dot_dot_dot_token(ast).is_some()
        {
            return None;
        }
        let key = element_key(ast, element)?;
        let value = self.value(ast, checker, element.parent(ast).parent(ast));
        let symbol = member_at(ast, checker, value, &key)?;
        // (The value of the pattern `element` holds; a default's type is
        // joined to it, which the checker does.)
        if element.name(ast).kind(ast) == SyntaxKind::ObjectBindingPattern
            && element.initializer(ast).is_nil()
        {
            let inner = checker.get_type_of_symbol(symbol);
            self.types.insert(element, inner);
        }
        Some(symbol)
    }

    /// The type of what the pattern that names `holder` takes apart.
    fn value(&mut self, ast: &Ast, checker: &mut Checker<'_>, holder: Node) -> TypeId {
        if let Some(value) = self.types.get(&holder) {
            return *value;
        }
        let value = checker.get_type_for_binding_element_parent(holder, CheckMode::NORMAL);
        self.types.insert(holder, value);
        value
    }
}

/// The fields of the class around the rest element `element` of an object
/// pattern whose value is `this`, that the pattern's other elements do not
/// name: linear in the class's members, for each such rest.
fn rest_fields_of_this(ast: &Ast, element: Node) -> Vec<Node> {
    if element.kind(ast) != SyntaxKind::BindingElement
        || element.dot_dot_dot_token(ast).is_nil()
        || element.parent(ast).kind(ast) != SyntaxKind::ObjectBindingPattern
    {
        return Vec::new();
    }
    let pattern = element.parent(ast);
    let holder = pattern.parent(ast);
    let value = holder.initializer(ast);
    if holder.kind(ast) != SyntaxKind::VariableDeclaration
        || value.is_nil()
        || skip_parentheses(ast, value).kind(ast) != SyntaxKind::ThisKeyword
    {
        return Vec::new();
    }
    let class = crate::ast::get_this_container(ast, holder, false, false).parent(ast);
    if class.is_nil() || !crate::ast::is_class_like(ast, class) {
        return Vec::new();
    }
    let named: FxHashSet<String> = pattern
        .elements(ast)
        .iter()
        .filter_map(|element| element_key(ast, element))
        .collect();
    class
        .members(ast)
        .iter()
        .filter(|member| {
            member.kind(ast) == SyntaxKind::PropertyDeclaration
                && !crate::ast::is_static(ast, *member)
                && static_key(ast, member.name(ast)).is_none_or(|key| !named.contains(&key))
        })
        .collect()
}

/// The property `key` of the type `value`, if it has one.
fn member_at(ast: &Ast, checker: &mut Checker<'_>, value: TypeId, key: &str) -> Option<SymbolId> {
    if value.is_nil() {
        return None;
    }
    let symbol = checker.get_property_of_type(value, &ast.names.intern(key));
    (!symbol.is_nil()).then_some(symbol)
}

/// The declaration of the member `symbol` in a class or an interface.
fn declared_member(ast: &Ast, checker: &Checker<'_>, symbol: SymbolId) -> Option<Node> {
    let declaration = value_declaration(ast, checker, symbol);
    (!declaration.is_nil()
        && matches!(
            declaration.kind(ast),
            SyntaxKind::PropertyDeclaration
                | SyntaxKind::GetAccessor
                | SyntaxKind::SetAccessor
                | SyntaxKind::Parameter
                | SyntaxKind::PropertySignature
                | SyntaxKind::MethodDeclaration
                | SyntaxKind::MethodSignature
        ))
    .then_some(declaration)
}

/// A name of an assignment's pattern that writes an evolving variable, with
/// the variable's declaration.
struct WrittenName {
    name: Node,
    variable: Node,
}

/// The evolving variables the object pattern of the assignment `node`
/// writes, each with the declaration of the innermost member of a class or
/// an interface of the assigned value it is of ([`PatternValues::element_member`]), a
/// nested pattern's of the member it takes apart. Linear in the pattern.
fn written_member_reads(
    ast: &Ast,
    checker: &mut Checker<'_>,
    node: Node,
) -> Vec<(WrittenName, Node)> {
    let mut reads = Vec::new();
    let target = skip_parentheses(ast, node.left(ast));
    if target.kind(ast) != SyntaxKind::ObjectLiteralExpression {
        return reads;
    }
    let value = checker
        .typed_facts()
        .expression(skip_parentheses(ast, node.right(ast)))
        .map(|facts| facts.ty);
    let mut pending = vec![(target, value, None)];
    while let Some((target, value, around)) = pending.pop() {
        for property in target.properties(ast).iter() {
            let written = match property.kind(ast) {
                SyntaxKind::PropertyAssignment => property.initializer(ast),
                SyntaxKind::ShorthandPropertyAssignment => property.name(ast),
                _ => continue,
            };
            // (A default's target, `{ b: x = 1 }`.)
            let mut written = skip_parentheses(ast, written);
            if written.kind(ast) == SyntaxKind::BinaryExpression
                && written.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
            {
                written = skip_parentheses(ast, written.left(ast));
            }
            let symbol = match (value, static_key(ast, property.name(ast))) {
                (Some(value), Some(key)) => member_at(ast, checker, value, &key),
                _ => None,
            };
            let member = symbol
                .and_then(|symbol| declared_member(ast, checker, symbol))
                .or(around);
            if written.kind(ast) == SyntaxKind::ObjectLiteralExpression {
                let inner = symbol.map(|symbol| checker.get_type_of_symbol(symbol));
                pending.push((written, inner, member));
                continue;
            }
            let Some(member) = member else {
                continue;
            };
            if written.kind(ast) == SyntaxKind::Identifier
                && let Some(variable) = evolving_declaration(ast, checker, written)
            {
                let name = WrittenName {
                    name: written,
                    variable,
                };
                reads.push((name, member));
            }
        }
    }
    reads
}

/// The declaration of the evolving variable the assignment target's name
/// `name` writes.
pub(super) fn evolving_declaration(ast: &Ast, checker: &Checker<'_>, name: Node) -> Option<Node> {
    let facts = checker.typed_facts().expression(name)?;
    let declaration = value_declaration(ast, checker, facts.symbol?);
    (!declaration.is_nil()
        && declaration.kind(ast) == SyntaxKind::VariableDeclaration
        && facts.declared.is_some_and(|declared| {
            declared == checker.auto_type || declared == checker.auto_array_type
        }))
    .then_some(declaration)
}

/// Whether the type `written` is one the checker keeps conditional, of a type
/// parameter.
fn is_undecided_conditional(ast: &Ast, checker: &Checker<'_>, written: Node) -> bool {
    let written = skip_parenthesized_types(ast, written);
    written.kind(ast) == SyntaxKind::ConditionalType
        && is_of_flags(checker, written, TypeFlags::CONDITIONAL)
}

/// Whether the reference `node` to the alias declared at `alias` is of a
/// conditional type the check decided, of the branch it takes alone.
pub(super) fn is_decided_conditional(
    ast: &Ast,
    checker: &Checker<'_>,
    node: Node,
    alias: Node,
) -> bool {
    is_conditional_alias(ast, alias) && !is_of_flags(checker, node, TypeFlags::CONDITIONAL)
}

/// Whether the alias declared at `alias` is written as a conditional type.
fn is_conditional_alias(ast: &Ast, alias: Node) -> bool {
    skip_parenthesized_types(ast, alias.type_(ast)).kind(ast) == SyntaxKind::ConditionalType
}

/// The value declaration of the symbol `symbol` a read resolved to: of an
/// export's local (`export let v`, of no value declaration of its own),
/// the exported symbol's (`getExportSymbolOfValueSymbolIfExported`, I-489);
/// of an accessor property whose first half is a setter of no written
/// parameter type, its getter, which types the property
/// (`getTypeOfAccessors`: the getter's annotation, else the setter's
/// parameter's, else the getter's body).
pub(super) fn value_declaration(ast: &Ast, checker: &Checker<'_>, symbol: SymbolId) -> Node {
    let declaration = checker.sym(symbol).value_declaration;
    if !declaration.is_nil() {
        if is_untyped_setter(ast, declaration)
            && let Some(getter) = checker
                .sym(symbol)
                .declarations
                .iter()
                .copied()
                .find(|declaration| declaration.kind(ast) == SyntaxKind::GetAccessor)
        {
            return getter;
        }
        return declaration;
    }
    let exported = checker.get_export_symbol_of_value_symbol_if_exported(symbol);
    if exported.is_nil() {
        return Node::NIL;
    }
    checker.sym(exported).value_declaration
}

/// Whether `member` is a setter whose parameter has no written type: the
/// checker types it by its getter's result.
pub(super) fn is_untyped_setter(ast: &Ast, member: Node) -> bool {
    member.kind(ast) == SyntaxKind::SetAccessor
        && member
            .parameters(ast)
            .iter()
            .next()
            .is_some_and(|parameter| parameter.type_(ast).is_nil())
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
pub(crate) fn is_made_by_error(checker: &Checker<'_>, ty: TypeId) -> bool {
    checker.is_error_type(ty) || checker.ty(ty).flags.intersects(TypeFlags::ANY)
}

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
    holds_part(checker, ty, is_made_by_error)
}

/// [`holds_any`], or the global type `Function`, which its ban leaves as the
/// type of what is written with it.
pub(super) fn holds_any_or_banned(checker: &mut Checker<'_>, ty: TypeId) -> Option<bool> {
    holds_part(checker, ty, |checker, part| {
        is_made_by_error(checker, part) || part == checker.global_function_type
    })
}

/// Whether the checker's type `ty` holds its error type, the parts walked
/// as [`holds_any`] walks them (`None` past [`MAX_HELD_TYPES`]): `[nope]`'s
/// `error[]` of a `nope` the pin reports, which a program of no errors
/// reads as `any[]` (I-543).
pub(crate) fn holds_error_type(checker: &mut Checker<'_>, ty: TypeId) -> Option<bool> {
    holds_part(checker, ty, |checker, t| checker.is_error_type(t))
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
            // (A call of a closure that returns a closure: what that one
            // returns, through the closure called, is this call's value,
            // `(() => () => v)()()`, I-543.)
            SyntaxKind::CallExpression => {
                let inner = skip_parentheses(ast, value.expression(ast));
                if matches!(
                    inner.kind(ast),
                    SyntaxKind::FunctionExpression | SyntaxKind::ArrowFunction
                ) && is_unannotated_function(ast, inner)
                {
                    closures.push(inner);
                }
            }
            _ => {}
        }
    }
    closures
}

/// Whether the type node `node` writes a shape the lowering has no form
/// for whatever its parts are, as `alias_roots`' walk reads one (D-626
/// (4)): a tuple of a rest element ([`has_rest_element`]), a
/// constructor type, a type literal of a construct signature or of a call
/// signature beside other members ([`is_callable_literal`]; a function
/// type is one call signature alone), and a `this` parameter (O-60). (A literal
/// of a generic member the runtime calls itself, `toString`, is asked of
/// its type, the walk's own question, D-339.)
fn is_refused_shape(ast: &Ast, checker: &mut Checker<'_>, node: Node) -> bool {
    match node.kind(ast) {
        SyntaxKind::ConstructorType => true,
        SyntaxKind::Parameter => crate::ast::is_this_parameter(ast, node),
        SyntaxKind::TypeLiteral => is_callable_literal(ast, node),
        SyntaxKind::TupleType => has_rest_element(checker, node),
        _ => false,
    }
}

/// Whether the checker's tuple of the tuple type `node` is of a form the
/// lowering has no tuple for ([`is_rest_tuple`]: `[S, ...number[]]`); a
/// spread of a tuple of fixed elements (`[...T0, ...T0]`) is none, and so is
/// a tuple the checker reads as an array (`[...number[]]`) or as an error
/// (`[...number]`).
pub(super) fn has_rest_element(checker: &mut Checker<'_>, node: Node) -> bool {
    let ty = checker.get_type_from_type_node(node);
    is_rest_tuple(checker, ty)
}

/// Whether the checker typed the array literal `node` as a tuple of a rest
/// element ([`is_rest_tuple`]) that a spread of an array makes, not one of the
/// error's type.
fn is_rest_literal(ast: &Ast, checker: &Checker<'_>, node: Node) -> bool {
    spread_type(ast, checker, node).is_some_and(|ty| is_rest_tuple(checker, ty))
        && node.elements(ast).iter().any(|element| {
            element.kind(ast) == SyntaxKind::SpreadElement
                && spread_type(ast, checker, element.expression(ast))
                    .is_some_and(|ty| !is_made_by_error(checker, ty) && !holds_tuple(checker, ty))
        })
}

/// Whether the type literal `node` has a construct signature, or a call
/// signature beside other members: a shape the lowering has no form for
/// whatever its parts are (D-626 (4); a function type is one call
/// signature alone).
pub(super) fn is_callable_literal(ast: &Ast, node: Node) -> bool {
    let members = node.members(ast);
    let calls = members
        .iter()
        .filter(|member| member.kind(ast) == SyntaxKind::CallSignature)
        .count();
    let constructs = members
        .iter()
        .any(|member| member.kind(ast) == SyntaxKind::ConstructSignature);
    constructs || (calls > 0 && members.len() > 1)
}

/// Whether `node` is a function of no written return type.
fn is_unannotated_function(ast: &Ast, node: Node) -> bool {
    is_function_like(ast, node) && node.type_(ast).is_nil()
}

/// Whether `node` is of a type of its own, which an error inside it does
/// not make: a call or a `new` at its signature's declared return type
/// (not one whose type arguments the checker infers from the arguments,
/// [`infers_type_arguments`], into the type it returns,
/// [`returns_type_variables`]: `m(f(1), [s])` of an `m<U>(x: U, y: T[]):
/// T[]` of a `B<symbol>` is of `symbol[]`, I-543), a tagged template's, a
/// cast's.
fn declares_its_type(ast: &Ast, checker: &mut Checker<'_>, node: Node) -> bool {
    match node.kind(ast) {
        SyntaxKind::CallExpression
        | SyntaxKind::NewExpression
        | SyntaxKind::TaggedTemplateExpression => {
            !infers_type_arguments(ast, checker, node) || !returns_type_variables(checker, node)
        }
        // (A `const` assertion's is its operand's.)
        SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression => {
            !is_const_assertion(ast, node)
        }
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

/// Whether the call `node` is of a type its callee declares or a callback
/// gives it ([`Covering::decided_values`]): it writes no type arguments and
/// is of a callee of one signature (else an error may have picked the
/// overload its type is of).
pub(super) fn is_of_its_callee(ast: &Ast, checker: &mut Checker<'_>, node: Node) -> bool {
    let call = skip_parentheses(ast, node);
    call.kind(ast) == SyntaxKind::CallExpression
        && call.type_arguments(ast).is_empty()
        && !is_overloaded_call(ast, checker, call)
}

/// Whether the call or `new` `node` is of a callee whose type has other
/// than one signature of its kind (call, or construct of a `new`), whose
/// arguments pick the one the checker resolves (`chooseOverload`); a
/// callee of no recorded type is so too. (A tagged template has no
/// arguments the walk holds: none asked.)
fn is_overloaded_call(ast: &Ast, checker: &mut Checker<'_>, node: Node) -> bool {
    let (callee, kind) = match node.kind(ast) {
        SyntaxKind::CallExpression => (node.expression(ast), SignatureKind::CALL),
        SyntaxKind::NewExpression => (node.expression(ast), SignatureKind::CONSTRUCT),
        _ => return false,
    };
    let Some(ty) = checker
        .typed_facts()
        .expression(skip_parentheses(ast, callee))
        .map(|facts| facts.ty)
    else {
        return true;
    };
    checker.get_signatures_of_type(ty, kind).len() != 1
}

/// The arguments of the inferring call `node` ([`infers_type_arguments`],
/// [`returns_type_variables`]) that make its type (I-532): those whose
/// parameters' written types name a type parameter that the return type of
/// the signature's declaration names, of which the inferred type
/// arguments are; an argument of a parameter of a type of its own (`y:
/// symbol[]` of a `k<T>(x: T, y: symbol[]): T`) makes nothing of it, nor
/// one of no parameter, nor one of a type parameter inferred `any` (of the
/// error, which swallows the other candidates: `s` of `Array.of(f(1), s)`)
/// whose own type holds no `any`. Where the return type names none or a
/// parameter writes no type, and from a spread argument on, each argument is
/// one.
fn type_argument_parts(
    ast: &Ast,
    checker: &mut Checker<'_>,
    names: &mut FxHashMap<SignatureId, Option<TargetNames>>,
    node: Node,
) -> Vec<Node> {
    let arguments: Vec<Node> = node.arguments(ast).iter().collect();
    let Some(signature) = checker
        .typed_facts()
        .expression(node)
        .and_then(|facts| facts.signature)
    else {
        return arguments;
    };
    let target = checker.sig(signature).target;
    if target.is_nil() {
        return arguments;
    }
    // (Each declaration's type nodes are walked once, at its first call.)
    let Some(target_names) = names
        .entry(target)
        .or_insert_with(|| TargetNames::of(ast, checker, target))
        .as_ref()
    else {
        return arguments;
    };
    // (Each with whether it was inferred `any`, the error's, which swallows
    // every other candidate: an argument of its parameter makes nothing of
    // it but where its own type holds the `any`. Asked once per call, of
    // the type parameters an argument's parameter names.)
    let mapper = checker.sig(signature).mapper;
    let mut swallowed: FxHashMap<usize, bool> = FxHashMap::default();
    // (Of each parameter met: whether it names a type parameter not
    // swallowed, and whether it names any.)
    let mut of_parameter: FxHashMap<usize, (bool, bool)> = FxHashMap::default();
    let mut parts = Vec::new();
    for (index, argument) in arguments.iter().copied().enumerate() {
        if argument.kind(ast) == SyntaxKind::SpreadElement {
            parts.extend(arguments.iter().skip(index).copied());
            break;
        }
        let parameter = match target_names.rest {
            Some(rest) if index >= rest => rest,
            _ if index < target_names.parameters.len() => index,
            _ => continue,
        };
        let Some(named) = target_names.parameters.get(parameter) else {
            continue;
        };
        let Some(named) = named else {
            // (A parameter of no written type.)
            parts.push(argument);
            continue;
        };
        let (unswallowed, any) = *of_parameter.entry(parameter).or_insert_with(|| {
            let unswallowed = named.iter().any(|named| {
                !*swallowed.entry(*named).or_insert_with(|| {
                    !mapper.is_nil()
                        && target_names.named.get(*named).is_some_and(|parameter| {
                            let inferred = checker.instantiate_type(*parameter, mapper);
                            is_made_by_error(checker, inferred)
                        })
                })
            });
            (unswallowed, !named.is_empty())
        });
        let makes = unswallowed
            || any
                && checker
                    .typed_facts()
                    .expression(argument)
                    .map(|facts| facts.ty)
                    .is_none_or(|ty| holds_any(checker, ty) != Some(false));
        if makes {
            parts.push(argument);
        }
    }
    parts
}

/// What [`type_argument_parts`] reads of a call's target signature, once
/// per signature: the type parameters its declaration's written return
/// type names, and of each parameter the ones its written type names.
struct TargetNames {
    /// The type parameters the return type names (none: a
    /// signature [`type_argument_parts`] takes every argument of).
    named: Vec<TypeId>,
    /// The index of a rest parameter, the last.
    rest: Option<usize>,
    /// Of each parameter, the indices of [`Self::named`] its written type
    /// names (`None`: no written type).
    parameters: Vec<Option<Vec<usize>>>,
}

impl TargetNames {
    /// `None` where the target has no declaration or its return type names no
    /// type parameter.
    fn of(ast: &Ast, checker: &mut Checker<'_>, target: SignatureId) -> Option<Self> {
        let declaration = checker.sig(target).declaration;
        if declaration.is_nil() {
            return None;
        }
        let returned = declaration.type_(ast);
        let type_parameters = checker.sig(target).type_parameters.clone();
        let named: Vec<TypeId> = if returned.is_nil() {
            // (The type inferred of its body, asked of each: one of too many
            // parts holds it.)
            let returned = checker.get_return_type_of_signature(target);
            type_parameters
                .into_iter()
                .filter(|parameter| {
                    holds_part(checker, returned, |_, part| part == *parameter) != Some(false)
                })
                .collect()
        } else {
            type_parameters
                .into_iter()
                .filter(|parameter| {
                    checker.is_type_parameter_possibly_referenced(*parameter, returned)
                })
                .collect()
        };
        if named.is_empty() {
            return None;
        }
        let symbols = checker.sig(target).parameters.clone();
        let declarations: Vec<Node> = symbols
            .iter()
            .map(|symbol| checker.sym(*symbol).value_declaration)
            .collect();
        let rest = declarations
            .last()
            .filter(|last| !last.is_nil() && !last.dot_dot_dot_token(ast).is_nil())
            .map(|_| declarations.len().saturating_sub(1));
        let parameters = declarations
            .iter()
            .map(|declaration| {
                let written = if declaration.is_nil() {
                    Node::NIL
                } else {
                    declaration.type_(ast)
                };
                if written.is_nil() {
                    return None;
                }
                Some(
                    named
                        .iter()
                        .enumerate()
                        .filter(|(_, parameter)| {
                            checker.is_type_parameter_possibly_referenced(**parameter, written)
                        })
                        .map(|(index, _)| index)
                        .collect(),
                )
            })
            .collect();
        Some(Self {
            named,
            rest,
            parameters,
        })
    }
}

/// Whether `node` is the default a type parameter writes.
fn is_default_type(ast: &Ast, node: Node) -> bool {
    let parameter = node.parent(ast);
    parameter.is_some()
        && parameter.kind(ast) == SyntaxKind::TypeParameter
        && parameter.default_type(ast) == node
}

/// The default a type parameter of a type of the caller's files writes.
#[derive(Clone, Copy)]
struct WrittenDefault {
    /// The place of the type parameter among its type's.
    place: usize,
    written: Node,
    /// Whether an error is in the declaration of an alias it names
    /// ([`ReportedAliases`]).
    reported: bool,
}

/// Whether `node` is in the class whose type parameter writes the default
/// `default`.
fn is_in_class_of(ast: &Ast, node: Node, default: Node) -> bool {
    let class = default.parent(ast).parent(ast);
    let mut around = node;
    while !around.is_nil() && around != class {
        around = around.parent(ast);
    }
    !around.is_nil() && around.kind(ast) == SyntaxKind::ClassDeclaration
}

/// The defaults of the type parameters that the reference `node` to a type of
/// the caller's files gives no argument, but one that its type, what an
/// alias makes of it, drops or an alias's body does not name. `declared`
/// keeps those of each type.
fn filled_defaults(
    (ast, checker): (&Ast, &mut Checker<'_>),
    (files, own_files, errors): (&Files<'_>, &FxHashSet<Node>, &[(u32, u32, u32)]),
    (declared, aliases): (
        &mut FxHashMap<SymbolId, Vec<WrittenDefault>>,
        &mut ReportedAliases,
    ),
    node: Node,
) -> Result<Vec<WrittenDefault>, CompilerFailure> {
    let name = match node.kind(ast) {
        SyntaxKind::TypeReference => node.type_name(ast),
        SyntaxKind::ExpressionWithTypeArguments => node.expression(ast),
        _ => return Ok(Vec::new()),
    };
    let symbol = checker.get_symbol_at_location_exported(name);
    if symbol.is_nil() {
        return Ok(Vec::new());
    }
    if !declared.contains_key(&symbol) {
        let defaults =
            written_defaults((ast, checker), (files, own_files, errors), aliases, symbol)?;
        declared.insert(symbol, defaults);
    }
    let given = node.type_arguments(ast).len();
    let defaults: Vec<WrittenDefault> = declared
        .get(&symbol)
        .into_iter()
        .flatten()
        .filter(|default| default.place >= given)
        .copied()
        .collect();
    if defaults.is_empty() || is_left_out_of_conditional(ast, checker, node) {
        return Ok(Vec::new());
    }
    // (A reference to an alias of no name kept, `A<number>` of a `type A<O, C
    // = any> = O`, is of what the alias makes of its arguments alone.)
    let ty = checker.get_type_from_type_node(node);
    let named = !checker
        .sym(symbol)
        .flags
        .intersects(SymbolFlags::TYPE_ALIAS)
        || checker.ty(ty).alias.is_some();
    if !named && holds_any(checker, ty) == Some(false) {
        return Ok(Vec::new());
    }
    Ok(defaults)
}

/// Whether the type `node` is written in a conditional type the check
/// decided, of no `any`, which no error makes: in what it asks of (`J` of `J extends number ? 1 :
/// symbol`), or in the branch it does not take.
fn is_left_out_of_conditional(ast: &Ast, checker: &mut Checker<'_>, node: Node) -> bool {
    let mut around = node.parent(ast);
    while !around.is_nil() && is_type_node(ast, around) {
        if around.kind(ast) == SyntaxKind::ConditionalType {
            let ty = checker.get_type_from_type_node(around);
            if !checker.ty(ty).flags.intersects(TypeFlags::CONDITIONAL)
                && holds_any(checker, ty) == Some(false)
            {
                return true;
            }
        }
        around = around.parent(ast);
    }
    false
}

/// The defaults the declarations of the type `symbol` in the caller's files
/// write: of a merged interface, for each type parameter that of the first
/// declaration that writes one, which the checker takes.
fn written_defaults(
    (ast, checker): (&Ast, &Checker<'_>),
    (files, own_files, errors): (&Files<'_>, &FxHashSet<Node>, &[(u32, u32, u32)]),
    aliases: &mut ReportedAliases,
    symbol: SymbolId,
) -> Result<Vec<WrittenDefault>, CompilerFailure> {
    let mut taken = FxHashSet::default();
    let mut defaults = Vec::new();
    for declaration in checker.sym(symbol).declarations.iter().copied() {
        if !matches!(
            declaration.kind(ast),
            SyntaxKind::InterfaceDeclaration
                | SyntaxKind::ClassDeclaration
                | SyntaxKind::TypeAliasDeclaration
        ) || !own_files.contains(&crate::ast::get_source_file_of_node(ast, declaration))
        {
            continue;
        }
        // (One an alias's body does not name decides nothing of a reference:
        // `J` of a `type J<O = symbol> = { a: number }`.)
        let named = (declaration.kind(ast) == SyntaxKind::TypeAliasDeclaration)
            .then(|| super::built_types::names_of_alias(ast, declaration));
        for (place, parameter) in declaration.type_parameters(ast).iter().enumerate() {
            let written = parameter.default_type(ast);
            if written.is_nil()
                || !taken.insert(place)
                || named
                    .as_ref()
                    .is_some_and(|named| !named.contains(&*parameter.name(ast).text(ast)))
            {
                continue;
            }
            let reported =
                aliases.are_named_in((ast, checker), (files, own_files, errors), written)?;
            defaults.push(WrittenDefault {
                place,
                written,
                reported,
            });
        }
    }
    Ok(defaults)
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
pub(super) fn is_function_like(ast: &Ast, node: Node) -> bool {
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
    /// A link of contextual parameters ([`contextual_parameters`]): a
    /// call's pseudo-declaration of the parameters its closures' context
    /// decides, or a source's holder that passes its marks to one. No
    /// value names it: out of [`Declarations::by_node`], whose call or
    /// source node is a declaration's or a part's own.
    Link,
}

/// A declaration of [`Declarations`].
#[derive(Clone, Debug)]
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
    /// Whether it refuses its own node alone ([`Declarations::add_apart`]).
    apart: bool,
    /// The member's read it is the receiver of, whose type is all of it that
    /// is a part of its parent's.
    through: Option<Node>,
    /// The pseudo-declaration its marks pass to beside the one around it
    /// ([`contextual_parameters`], I-533): of a holder of a contextual
    /// source's reads or errors, the one that decides the first closure's
    /// parameters (of a closure, the next one's); of that, the next
    /// closure's.
    hub: Option<usize>,
}

/// The declarations of a script a read may name, as a tree of what holds
/// what, and the reads that name each ([`Covering::add_recovered`]).
#[derive(Clone, Debug, Default)]
struct Declarations {
    /// Each declaration, by its index.
    entries: Vec<Declared>,
    /// The reads of evolving variables that no part refused for itself
    /// reaches ([`EvolvingReads`]).
    unreached: FxHashSet<Node>,
    /// What each declaration met that is of a function by a name or a written
    /// type is of ([`named_function`]).
    functions: FxHashMap<Node, Node>,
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
    /// The parameters of no written type a closure's context types, by its
    /// written type or a call's instance ([`context_links`],
    /// [`contextual_parameters`]).
    contextual: FxHashSet<Node>,
    /// The calls of type predicates: a read the checker narrowed by one is
    /// of the type of the predicate, which an error may have made (`isK(u)`
    /// of a `u is keyof Nope`, I-524, I-530).
    guards: Vec<Guard>,
    /// The reads a guard narrows ([`Self::guard_reads`]), each by its
    /// declaration and its index among the declaration's reads.
    guarded: Vec<(Node, usize)>,
    /// The sets of classes the guarded reads are guarded by
    /// ([`Read::guards`]), each kept once for the reads at one flow node.
    guard_sets: Vec<Vec<usize>>,
    /// The references a guard narrows on some path ([`Self::way_guarded`]).
    narrowed: Vec<NarrowedGroup>,
    /// The writes of an `any` to a declaration of a written type, each by the
    /// node its flow node names ([`Self::note_any_writes`]).
    any_writes: Vec<(Node, Node)>,
    /// The reads whose type is the declared one for such a write alone, each
    /// by its declaration and its index among the declaration's reads.
    of_any_write: Vec<(Node, usize)>,
    /// Whether each guard narrows to a type of a shape refused for itself
    /// that an error made ([`Guard::is_refused`]).
    error_guards: Vec<bool>,
    /// The guards by their calls' nodes.
    guard_calls: FxHashMap<Node, usize>,
    /// The groups ([`Self::link_groups`]) of binding elements of a pattern
    /// each part of the pattern's value makes the type of ([`PatternLinks`]),
    /// by the part's index: an element so linked is no element of its
    /// declaration's (`elements`).
    keyed: FxHashMap<usize, Vec<usize>>,
    /// The declarations of each link, by its index.
    link_groups: Vec<LinkGroup>,
}

/// The declarations the same parts make the types of: the binding elements
/// of a key of a pattern ([`PatternLinks`]), or a contextual parameter
/// ([`context_links`]).
#[derive(Clone, Debug)]
struct LinkGroup {
    declarations: Vec<usize>,
    /// Whether a part of its own of those parts is theirs too
    /// ([`ContextLink::mixes`]).
    mixes: bool,
}

/// The functions of a written return type, by their declarations, whose return
/// type the walk met as a part ([`Declarations::returned_parts`]); and, by that
/// part's index, the reads of each that are a call's callee: what the call's
/// type is a part of is mixed with the return type, not the function
/// ([`Covering::mixed`]).
#[derive(Default)]
struct Returned<'a> {
    declarations: FxHashSet<Node>,
    callees: FxHashMap<usize, Vec<&'a Read>>,
    /// The declarations read, by the function each is of
    /// ([`Declarations::function_of`]).
    of: FxHashMap<Node, Vec<Node>>,
}

/// The return type the function `function` ([`Declarations::function_of`])
/// writes, `calls` calls of it in ([`calls_of`]), if it writes one and has a
/// body or is a function type: one of neither is an overload's signature (the
/// first, a function's value declaration, whose call's type the arguments pick,
/// `chooseOverload`) or an ambient one, as at the base.
fn written_return_type(ast: &Ast, function: Node, calls: usize) -> Option<Node> {
    let is_type = function.kind(ast) == SyntaxKind::FunctionType;
    if !is_type && (!is_function_like(ast, function) || function.body(ast).is_nil()) {
        return None;
    }
    let mut written = function.type_(ast);
    for _ in 1..calls {
        if written.is_nil() {
            return None;
        }
        let inner = skip_parenthesized_types(ast, written);
        if inner.kind(ast) != SyntaxKind::FunctionType {
            return None;
        }
        written = inner.type_(ast);
    }
    (!written.is_nil()).then_some(written)
}

/// The function whose type the declaration `declaration` is of: of a variable,
/// a property or a field of no written type that a function expression or an
/// arrow function initializes, that one (`const g = (v: symbol) => f(1)`); else
/// `declaration` itself.
fn declared_function(ast: &Ast, declaration: Node) -> Node {
    let value = match declaration.kind(ast) {
        SyntaxKind::VariableDeclaration | SyntaxKind::PropertyDeclaration
            if declaration.type_(ast).is_nil() =>
        {
            declaration.initializer(ast)
        }
        SyntaxKind::PropertyAssignment => declaration.initializer(ast),
        _ => return declaration,
    };
    if value.is_nil() {
        return declaration;
    }
    let value = skip_parentheses(ast, value);
    if is_function_like(ast, value) {
        value
    } else {
        declaration
    }
}

/// The body of the function `declaration` declares, whose return type
/// TypeScript infers of it: of one that writes none.
fn inferring_body(ast: &Ast, declaration: Node) -> Option<Node> {
    if !is_function_like(ast, declaration) || !declaration.type_(ast).is_nil() {
        return None;
    }
    let body = declaration.body(ast);
    (!body.is_nil()).then_some(body)
}

/// How many calls in a row the read `node` is the callee of (`g(v)`, one;
/// `h()()`, two), or one where it is the function the prelude's `ReturnType` is
/// of (`ReturnType<typeof g>`): what holds it is of the type so many of them
/// return alone. None of another read.
fn calls_of(ast: &Ast, checker: &Checker<'_>, node: Node) -> usize {
    let mut calls = 0usize;
    let mut callee = node;
    while calls < MAX_CALLS {
        let parent = callee.parent(ast);
        match parent.kind(ast) {
            SyntaxKind::CallExpression if parent.expression(ast) == callee => {
                calls = calls.saturating_add(1);
            }
            SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression => {}
            SyntaxKind::TypeQuery if calls == 0 && parent.expr_name(ast) == node => {
                let mut holder = parent.parent(ast);
                while holder.kind(ast) == SyntaxKind::ParenthesizedType {
                    holder = holder.parent(ast);
                }
                return usize::from(is_prelude_alias(ast, checker, holder, "ReturnType"));
            }
            _ => return calls,
        }
        callee = parent;
    }
    calls
}

/// The most calls in a row [`calls_of`] counts, and the deepest a function
/// that functions return is told by ([`Covering::mixed`]).
const MAX_CALLS: usize = 8;

/// The write of an `any` that `node` is, of a variable or a parameter of a
/// written type, by the node its flow node names (the declaration, or the name
/// assigned), and that declaration.
fn any_write(ast: &Ast, checker: &Checker<'_>, node: Node) -> Option<(Node, Node)> {
    let (written, value, declaration) = match node.kind(ast) {
        SyntaxKind::VariableDeclaration => (node, node.initializer(ast), node),
        SyntaxKind::BinaryExpression
            if node.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
                && node.left(ast).kind(ast) == SyntaxKind::Identifier =>
        {
            let name = node.left(ast);
            let symbol = checker.typed_facts().expression(name)?.symbol?;
            (
                name,
                node.right(ast),
                value_declaration(ast, checker, symbol),
            )
        }
        _ => return None,
    };
    if value.is_nil()
        || declaration.is_nil()
        || !matches!(
            declaration.kind(ast),
            SyntaxKind::VariableDeclaration | SyntaxKind::Parameter
        )
        || declaration.type_(ast).is_nil()
    {
        return None;
    }
    let ty = checker.typed_facts().expression(value)?.ty;
    is_made_by_error(checker, ty).then_some((written, declaration))
}

/// The function or the function type that the declaration `node` is of by a
/// name or by its written type, not itself ([`declared_function`] is of its
/// value): of `const k = k3`, `k3`'s declaration; of `k: <T>(x: T) => T`, that
/// type.
fn named_function(ast: &Ast, checker: &Checker<'_>, node: Node) -> Option<Node> {
    if !matches!(
        node.kind(ast),
        SyntaxKind::VariableDeclaration
            | SyntaxKind::Parameter
            | SyntaxKind::PropertyDeclaration
            | SyntaxKind::PropertySignature
    ) {
        return None;
    }
    let written = node.type_(ast);
    if !written.is_nil() {
        let written = skip_parenthesized_types(ast, written);
        return (written.kind(ast) == SyntaxKind::FunctionType).then_some(written);
    }
    let value = node.initializer(ast);
    if value.is_nil() || node.kind(ast) == SyntaxKind::Parameter {
        return None;
    }
    let value = skip_parentheses(ast, value);
    if !matches!(
        value.kind(ast),
        SyntaxKind::Identifier | SyntaxKind::PropertyAccessExpression
    ) {
        return None;
    }
    let symbol = checker.typed_facts().expression(value)?.symbol?;
    let declaration = value_declaration(ast, checker, symbol);
    (!declaration.is_nil() && declaration != node).then_some(declaration)
}

/// A read of [`Declarations`]: its span, the declaration that holds it, if
/// any, and whether the checker typed it `any` or with its error type.
#[derive(Clone, Debug)]
struct Read {
    /// The read itself (a name, a member access).
    node: Node,
    span: (u32, u32, u32),
    around: Option<usize>,
    /// The declaration (or part) whose type the read is a part of
    /// ([`Walked::part_of`]).
    part_of: Option<usize>,
    /// Of a call's callee where nothing it is of but its result is a part of
    /// the call's type (`g` of `[g(null!)]`): the call's part.
    result_of: Option<usize>,
    /// Whether the read's own type flows into that part (the read is a part
    /// itself, a shorthand's value, a spread's operand, a type query's
    /// name), not what an operator makes of it (`v.n`, `typeof s`, `s ===
    /// s`).
    flows: bool,
    /// How many times what the read is a part of calls it ([`calls_of`]):
    /// that takes of its type its return type alone, or that one's in turn
    /// (`h()()`).
    calls: usize,
    /// What the read's type reaches that part through, whose type is then
    /// what the part is made of (`ReturnType<typeof g>` of a `g(v: new () =>
    /// number): number`, `c[0]`): the outermost type built of it
    /// ([`Walked::built`]), or the element access or the call it is the
    /// receiver or the callee of (I-548).
    through: Option<Node>,
    made: ReadMade,
    /// Whether the checker narrowed it (its type is not its declared one).
    narrowed: bool,
    /// The classes of the guards ([`Guard::class`]) that narrow it on every
    /// path of the checker's walk of its flow ([`GuardWalk::group_guards`]),
    /// by their index in [`Declarations::guard_sets`] (none: no class).
    guards: Option<usize>,
}

/// Where a read is ([`Declarations::note_read`]): the fields of [`Read`]
/// its walk gives.
struct Holding {
    node: Node,
    span: (u32, u32, u32),
    around: Option<usize>,
    part_of: Option<usize>,
    result_of: Option<usize>,
    through: Option<Node>,
    calls: usize,
}

impl Holding {
    /// Where the read `node`, of `span`, walked as `walked`, is.
    fn of(
        (ast, checker): (&Ast, &Checker<'_>),
        node: Node,
        span: (u32, u32, u32),
        walked: &Walked,
    ) -> Self {
        let parent = node.parent(ast);
        let through = walked.built.map(|builder| builder.node).or_else(|| {
            (matches!(
                parent.kind(ast),
                SyntaxKind::ElementAccessExpression
                    | SyntaxKind::CallExpression
                    | SyntaxKind::TypeQuery
            ))
            .then_some(parent)
        });
        Holding {
            node,
            span,
            around: walked.reads,
            part_of: walked.part_of,
            result_of: walked.result_of,
            through,
            calls: calls_of(ast, checker, node),
        }
    }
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
            class_value: false,
            writing: false,
            implicit_any: false,
            apart: false,
            through: None,
            hub: None,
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

    /// Adds the pseudo-declaration of a contextual source `node`'s reads or
    /// errors, held by `around`, whose marks pass to `hub` too; the index
    /// it has.
    fn add_source(&mut self, node: Node, around: Option<usize>, hub: usize) -> usize {
        let index = self.add_link(node, around);
        self.pass_marks(index, hub);
        index
    }

    /// Adds a part of the node `node`, of `span`, that is a part of nothing
    /// around it: what refuses it refuses `node` alone. The index it has.
    fn add_apart(&mut self, node: Node, span: (u32, u32, u32)) -> usize {
        let index = self.add(node, Vec::new(), None, false, false);
        self.note_part_span(index, span, None);
        self.set_apart(index);
        index
    }

    /// Notes that what refuses the part `index` refuses its node alone.
    fn set_apart(&mut self, index: usize) {
        if let Some(entry) = self.entries.get_mut(index) {
            entry.apart = true;
        }
    }

    /// Makes the entry `index` no part of what holds it.
    fn detach(&mut self, index: usize) {
        if let Some(entry) = self.entries.get_mut(index) {
            entry.apart = true;
            entry.parent = None;
        }
    }

    /// The node of the entry `index`.
    fn node_of(&self, index: usize) -> Option<Node> {
        self.entries.get(index).map(|entry| entry.node)
    }

    /// Notes that the part `index` is the receiver of the member's read
    /// `through`, if of one ([`Declared::through`]).
    fn set_through(&mut self, index: usize, through: Option<Node>) {
        if let Some(entry) = self.entries.get_mut(index) {
            entry.through = through;
        }
    }

    /// Whether each entry is a part, through what holds it, of one that
    /// refuses its own node alone ([`Self::add_apart`]), or a receiver whose
    /// member, among `clean`, is of no part refused for itself: a parent's
    /// index is below its parts'.
    fn apart(&self, clean: &FxHashSet<Node>) -> Vec<bool> {
        let mut apart: Vec<bool> = Vec::with_capacity(self.entries.len());
        for entry in &self.entries {
            let of_parent = entry
                .parent
                .and_then(|parent| apart.get(parent).copied())
                .unwrap_or(false);
            let of_clean = entry.through.is_some_and(|used| clean.contains(&used));
            apart.push(entry.apart || of_clean || of_parent);
        }
        apart
    }

    /// Adds a link of contextual parameters ([`EntryKind::Link`]) at
    /// `node`, held by `around`; the index it has.
    fn add_link(&mut self, node: Node, around: Option<usize>) -> usize {
        let index = self.add(node, Vec::new(), around, false, false);
        if let Some(entry) = self.entries.get_mut(index) {
            entry.kind = EntryKind::Link;
        }
        index
    }

    /// Adds the pseudo-declarations of the call `node`'s contextual
    /// parameters `found` ([`contextual_parameters`]), one per closure,
    /// each deciding its parameters, and notes in `hubs` the hub each
    /// source's marks pass to: the call's sources' the first closure's,
    /// and, where the call infers its type arguments, each closure's the
    /// next one's (one hub of every closure where it does not: none is
    /// typed by another). The first hub.
    fn add_contextual(
        &mut self,
        node: Node,
        found: Contextual,
        hubs: &mut FxHashMap<Node, usize>,
    ) -> Option<usize> {
        let Contextual {
            sources: values,
            closures,
            chained,
            defaults: _,
        } = found;
        self.contextual.extend(
            closures
                .iter()
                .flat_map(|(_, parameters)| parameters.iter().copied()),
        );
        if !chained {
            let hub = self.add_link(node, None);
            let parameters = closures.into_iter().flat_map(|(_, parameters)| parameters);
            self.note_decided(hub, parameters.collect());
            for value in values {
                hubs.insert(value, hub);
            }
            return Some(hub);
        }
        let mut first = None;
        let mut before: Option<(Node, usize)> = None;
        for (closure, parameters) in closures {
            let hub = self.add_link(node, None);
            self.note_decided(hub, parameters);
            if let Some((previous, previous_hub)) = before {
                self.pass_marks(previous_hub, hub);
                hubs.insert(previous, hub);
            }
            first.get_or_insert(hub);
            before = Some((closure, hub));
        }
        if let Some(first) = first {
            for value in values {
                hubs.insert(value, first);
            }
        }
        first
    }

    /// Notes that the marks of `index` pass to `hub` too.
    fn pass_marks(&mut self, index: usize, hub: usize) {
        if let Some(entry) = self.entries.get_mut(index) {
            entry.hub = Some(hub);
        }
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

    /// Notes the function the declaration `node` is of by a name
    /// ([`named_function`]).
    fn note_function(&mut self, ast: &Ast, checker: &Checker<'_>, node: Node) {
        if let Some(function) = named_function(ast, checker, node) {
            self.functions.insert(node, function);
        }
    }

    /// Notes the read at `span`, held by `around`, of the name whose value
    /// declaration is `declaration`, `made` where the checker typed it
    /// `any` or with its error type.
    fn note_read(
        &mut self,
        declaration: Node,
        Holding {
            node,
            span,
            around,
            part_of,
            result_of,
            through,
            calls,
        }: Holding,
        (made, flows, narrowed): (ReadMade, bool, bool),
    ) {
        self.reads.entry(declaration).or_default().push(Read {
            node,
            span,
            around,
            part_of,
            result_of,
            through,
            flows,
            calls,
            made,
            narrowed,
            guards: None,
        });
    }

    /// Notes the reads `unreached` ([`EvolvingReads::unreached`]): none is
    /// of a part of its declaration.
    fn note_unreached(&mut self, unreached: FxHashSet<Node>) {
        for read in self.reads.values_mut().flatten() {
            read.flows &= !unreached.contains(&read.node);
        }
        self.unreached = unreached;
    }

    /// Adds to `work` the declarations the part `index` makes the type of
    /// ([`Self::keyed`]), each group once in a walk (`expanded`, of
    /// [`Self::link_groups`]); where the walk is of parts of their own
    /// (`mixing`), of the groups that take them.
    fn extend_linked(
        &self,
        index: usize,
        mixing: bool,
        expanded: &mut [bool],
        work: &mut Vec<usize>,
    ) {
        for group in self.keyed.get(&index).into_iter().flatten() {
            if let (Some(done), Some(linked)) =
                (expanded.get_mut(*group), self.link_groups.get(*group))
                && !*done
                && (linked.mixes || !mixing)
            {
                *done = true;
                work.extend(linked.declarations.iter().copied());
            }
        }
    }

    /// The value parts by their nodes: a part with a twin holds its reads
    /// there, so each is the part's.
    fn parts_by_node(&self) -> FxHashMap<Node, Vec<usize>> {
        let mut parts: FxHashMap<Node, Vec<usize>> = FxHashMap::default();
        for (index, entry) in self.entries.iter().enumerate() {
            if let EntryKind::Part { twin, .. } = entry.kind {
                let of_node = parts.entry(entry.node).or_default();
                of_node.push(index);
                of_node.extend(twin);
            }
        }
        parts
    }

    /// Links each parameter of `links` to what types it ([`context_links`])
    /// and each call's links `hubs` to where the call's own context is
    /// written: marked, each marks it. A source the walk met as no
    /// declaration and no part (another file's) marks nothing.
    fn link_contexts(&mut self, links: &[ContextLink], hubs: &[(Node, usize)]) {
        if links.is_empty() && hubs.is_empty() {
            return;
        }
        let by_node = self.by_node();
        let parts = self.parts_by_node();
        self.contextual
            .extend(links.iter().map(|link| link.parameter));
        let of_links = links.iter().filter_map(|link| {
            let parameter = by_node.get(&link.parameter).copied()?;
            Some((parameter, link.sources.as_slice(), link.mixes))
        });
        let of_hubs = hubs
            .iter()
            .map(|(context, hub)| (*hub, std::slice::from_ref(context), false));
        for (declaration, sources, mixes) in of_links.chain(of_hubs) {
            let group = self.link_groups.len();
            self.link_groups.push(LinkGroup {
                declarations: vec![declaration],
                mixes,
            });
            for source in sources {
                let declared = by_node.get(source).into_iter();
                for holder in declared.chain(parts.get(source).into_iter().flatten()) {
                    self.keyed.entry(*holder).or_default().push(group);
                }
            }
        }
    }

    /// Links each binding element of `links` to the parts of the value whose
    /// types make its own: marked or mixed, each marks it; it is no element of
    /// its declaration's then, which an error elsewhere in the value marks
    /// (I-532), nor is it a part of what declares it, whose type is its
    /// value's. An element some part of which the walk met as none (a value of
    /// no part) is left as it was. The elements of one link are one group
    /// ([`Self::link_groups`]) that its parts point at: linear in the links.
    fn link_patterns(&mut self, links: &PatternLinks) {
        let by_node = self.by_node();
        for element in &links.apart {
            if let Some(index) = by_node.get(element) {
                self.detach(*index);
            }
        }
        if links.links.is_empty() {
            return;
        }
        let parts = self.parts_by_node();
        let is_met = |source: &Node| by_node.contains_key(source) || parts.contains_key(source);
        let unmet: FxHashSet<Node> = links
            .links
            .iter()
            .filter(|link| !link.sources.iter().all(is_met))
            .flat_map(|link| link.elements.iter().copied())
            .collect();
        let mut linked: FxHashSet<usize> = FxHashSet::default();
        for link in &links.links {
            let elements: Vec<usize> = link
                .elements
                .iter()
                .filter(|element| !unmet.contains(element))
                .filter_map(|element| by_node.get(element).copied())
                .collect();
            if elements.is_empty() {
                continue;
            }
            // (A value that decides declarations is a part too, whose
            // marks reach its part before its holders: each is the link's,
            // I-543.)
            let mut holders = Vec::new();
            for source in &link.sources {
                holders.extend(by_node.get(source).copied());
                holders.extend(parts.get(source).into_iter().flatten().copied());
            }
            let group = self.link_groups.len();
            holders.sort_unstable();
            holders.dedup();
            for holder in holders {
                self.keyed.entry(holder).or_default().push(group);
            }
            linked.extend(elements.iter().copied());
            self.link_groups.push(LinkGroup {
                declarations: elements,
                mixes: link.mixes,
            });
        }
        for element in &linked {
            self.detach(*element);
        }
        for elements in self.elements.values_mut() {
            elements.retain(|element| !linked.contains(element));
        }
    }

    /// Notes, of each read the checker narrowed of a declaration a guard
    /// tests, the classes of the guards that narrow it on every path of the
    /// checker's walk of its flow ([`GuardWalk::group_guards`], I-530). The
    /// reads of one reference whose walks begin at one function share one
    /// graph, each of a share ([`MAX_GROUP_FLOW_STEPS`]) of one budget
    /// ([`MAX_FLOW_STEPS`]); past either a read is guarded by nothing (the
    /// base's: its refusal beside the error).
    fn guard_reads(&mut self, ast: &Ast, checker: &mut Checker<'_>, roots: &[Node]) {
        if self.guards.is_empty() {
            return;
        }
        // (The classes of the guards that test each declaration, sorted, in
        // one pass over the guards.)
        let mut tested: FxHashMap<Node, Vec<usize>> = FxHashMap::default();
        for guard in &self.guards {
            tested
                .entry(guard.declaration)
                .or_default()
                .push(guard.class);
        }
        let mut declarations: Vec<(Node, Vec<usize>)> = tested.into_iter().collect();
        // (In source order, a package's by its files' order: the budget is
        // spent the same way each time.)
        let file_order: FxHashMap<Node, usize> = roots
            .iter()
            .enumerate()
            .map(|(index, root)| (*root, index))
            .collect();
        declarations.sort_unstable_by_key(|(declaration, _)| {
            let file = crate::ast::get_source_file_of_node(ast, *declaration);
            (
                file_order.get(&file).copied().unwrap_or(usize::MAX),
                declaration.pos(ast),
                *declaration,
            )
        });
        let mut walk = GuardWalk {
            calls: &self.guard_calls,
            guards: &self.guards,
            conditions: FxHashMap::default(),
            steps: 0,
            group_steps: 0,
            names: declarations
                .iter()
                .filter_map(|(declaration, _)| self.reads.get(declaration))
                .flatten()
                .filter(|read| read.narrowed)
                .filter_map(|read| root_name(ast, read.node))
                .collect(),
            idle: FxHashMap::default(),
        };
        let mut guarded = Vec::new();
        let mut guard_sets = Vec::new();
        let mut narrowed = Vec::new();
        'declarations: for (declaration, mut all) in declarations {
            let Some(reads) = self.reads.get_mut(&declaration) else {
                continue;
            };
            all.sort_unstable();
            all.dedup();
            walk.group_steps = 0;
            // (Each group: a reference, the function its walks begin at and
            // the reads of it; by that function and the reference's key,
            // then by the reference.)
            let Some(groups) = walk.group_reads(ast, checker, reads) else {
                // (Past the declaration's share: its reads are guarded by
                // nothing.)
                if walk.spent() {
                    break 'declarations;
                }
                continue;
            };
            for ReadGroup {
                rep,
                container,
                members,
                ..
            } in groups
            {
                let starts: Vec<FlowNodeId> = members
                    .iter()
                    .filter_map(|index| reads.get(*index))
                    .map(|read| read.node.flow_node(ast))
                    .collect();
                let Some(GroupGuards {
                    slots,
                    sets,
                    narrowing,
                }) =
                    walk.group_guards(ast, checker, (rep, container, declaration), (&starts, &all))
                else {
                    // (Past this reference's share its reads are guarded by
                    // nothing; the others go on until the whole is spent.)
                    if walk.spent() {
                        break 'declarations;
                    }
                    continue;
                };
                if !narrowing.is_empty() {
                    narrowed.push(NarrowedGroup {
                        declaration,
                        container,
                        members: members.clone(),
                        narrowing,
                    });
                }
                // (Each nonempty set kept once, its reads pointing at it.)
                let ids: Vec<Option<usize>> = sets
                    .into_iter()
                    .map(|set| {
                        (!set.is_empty()).then(|| {
                            guard_sets.push(set);
                            guard_sets.len().saturating_sub(1)
                        })
                    })
                    .collect();
                for (index, slot) in members.into_iter().zip(slots) {
                    let id = ids.get(slot).copied().flatten();
                    if let Some(read) = reads.get_mut(index) {
                        if id.is_some() {
                            guarded.push((declaration, index));
                        }
                        read.guards = id;
                    }
                }
            }
        }
        self.guarded = guarded;
        self.guard_sets = guard_sets;
        self.narrowed = narrowed;
    }

    /// Notes the reads of a declaration of a written type that are of a part
    /// refused for itself for a write of an `any` alone, which an error made:
    /// what the other ways to them give is of none, and the fixed program's
    /// value may leave that part out (`[v]` of a `const v: symbol | number =
    /// f(1)`, a `number[]` once `f(1)` is one, I-2307). None is of a part of
    /// its declaration. The flow nodes of the writes' files are read once, and
    /// each flow node a read is at is walked once for each function its walks
    /// begin at, of the ways' budget ([`MAX_WAY_WALKS`]).
    fn note_any_writes(&mut self, ast: &Ast, checker: &mut Checker<'_>) {
        if self.any_writes.is_empty() {
            return;
        }
        let of_node: FxHashMap<Node, Node> = self.any_writes.iter().copied().collect();
        let mut files: Vec<usize> = of_node.keys().map(|node| node.file_index()).collect();
        files.sort_unstable();
        files.dedup();
        let mut writes: FxHashMap<Node, Vec<FlowNodeId>> = FxHashMap::default();
        for file in files {
            let nodes = crate::ast::loaded_file(ast, file).flow_nodes.get();
            for (index, flow) in nodes.into_iter().flatten().enumerate() {
                if flow.flags.intersects(FlowFlags::ASSIGNMENT)
                    && let Some(declaration) = of_node.get(&flow.node)
                {
                    writes
                        .entry(*declaration)
                        .or_default()
                        .push(FlowNodeId::new(file, index));
                }
            }
        }
        let (calls, guards) = (FxHashMap::default(), Vec::new());
        let mut walk = GuardWalk {
            calls: &calls,
            guards: &guards,
            conditions: FxHashMap::default(),
            steps: 0,
            group_steps: 0,
            names: FxHashSet::default(),
            idle: FxHashMap::default(),
        };
        let mut walks = 0usize;
        let mut found = Vec::new();
        let mut unreached = FxHashSet::default();
        for (_, declaration) in &self.any_writes {
            // (Each declaration once.)
            let Some(writes) = writes.remove(declaration) else {
                continue;
            };
            let mut groups: Vec<(Node, Vec<(usize, Node, TypeId)>)> = Vec::new();
            let mut by_container: FxHashMap<Node, usize> = FxHashMap::default();
            for (index, read) in self
                .reads
                .get(declaration)
                .into_iter()
                .flatten()
                .enumerate()
            {
                let Some((ty, declared)) = narrowed_types(checker, read.node) else {
                    continue;
                };
                if !has_lowered_member(checker, ty) || is_of_lowered_shape(checker, ty) {
                    continue;
                }
                walk.group_steps = 0;
                let Some(container) = walk.flow_container(ast, checker, read.node) else {
                    continue;
                };
                let group = *by_container.entry(container).or_insert_with(|| {
                    groups.push((container, Vec::new()));
                    groups.len().saturating_sub(1)
                });
                if let Some((_, members)) = groups.get_mut(group) {
                    members.push((index, read.node, declared));
                }
            }
            for (container, members) in groups {
                let nothing = FxHashSet::default();
                let mut ways = OtherWays {
                    calls: &calls,
                    guards: &guards,
                    taken: &[],
                    container,
                    ends: LeftOutTests::new(ast, &nothing, false, &nothing, FxHashMap::default()),
                    walks: &mut walks,
                };
                *ways.walks = ways.walks.saturating_add(writes.len());
                if *ways.walks >= MAX_WAY_WALKS {
                    break;
                }
                for write in &writes {
                    ways.ends.end_at(*write, checker.never_type);
                }
                let mut answers: FxHashMap<(FlowNodeId, TypeId), bool> = FxHashMap::default();
                for (index, node, declared) in members {
                    let flow = node.flow_node(ast);
                    let answer = match answers.get(&(flow, declared)) {
                        Some(answer) => *answer,
                        None => {
                            let others = ways.type_at(checker, (node, declared), flow);
                            let answer = others.is_some_and(|ty| is_of_lowered_shape(checker, ty));
                            answers.insert((flow, declared), answer);
                            answer
                        }
                    };
                    if answer {
                        found.push((*declaration, index));
                        unreached.insert(node);
                    }
                }
            }
        }
        for (declaration, index) in &found {
            if let Some(read) = self
                .reads
                .get_mut(declaration)
                .and_then(|reads| reads.get_mut(*index))
            {
                read.flows = false;
            }
        }
        self.unreached.extend(unreached);
        self.of_any_write = found;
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
    fn tainted(
        &self,
        (ast, checker): (&Ast, &mut Checker<'_>),
        errors: &[(u32, u32, u32)],
    ) -> Marks {
        let by_node = self.by_node();
        // (What an error in a type node decides, first: its evolving reads
        // are of a type the error made whatever they hold.)
        let writing_seeds = self
            .entries
            .iter()
            .enumerate()
            .filter_map(|(index, entry)| entry.writing.then_some(index))
            .collect();
        let mut ways = AskedWays::default();
        let writing = self
            .propagate(
                (writing_seeds, &by_node),
                (ast, checker),
                (None, errors),
                &mut ways,
            )
            .marked;
        let seeds = self
            .entries
            .iter()
            .enumerate()
            .filter_map(|(index, entry)| entry.holds_error.then_some(index))
            .collect();
        self.propagate(
            (seeds, &by_node),
            (ast, checker),
            (Some(&writing), errors),
            &mut ways,
        )
    }

    /// The function whose type the declaration `declaration` is of, through
    /// the names of others (at most [`MAX_NAMED_VALUES`]), or the function type
    /// it is written with ([`declared_function`], [`named_function`]); else
    /// itself.
    fn function_of(&self, ast: &Ast, declaration: Node) -> Node {
        let mut named = declaration;
        for _ in 0..MAX_NAMED_VALUES {
            let function = declared_function(ast, named);
            if function != named || is_function_like(ast, function) {
                return function;
            }
            match self.functions.get(&named) {
                Some(next) if next.kind(ast) == SyntaxKind::FunctionType => return *next,
                Some(next) => named = *next,
                None => return declaration,
            }
        }
        declaration
    }

    /// The reads that call the function of the entry `function`, of no written
    /// return type, for a result a part of which is one refused for itself:
    /// of its own declarations, and, where it is what another function
    /// returns, of that one's by a call of its call (`h()()`), at most
    /// [`MAX_CALLS`] deep. Each function is told once of each depth
    /// (`results`): linear in the reads, for each.
    fn reads_of_result<'a>(
        &'a self,
        ast: &Ast,
        returned: &Returned<'_>,
        function: usize,
        results: &mut FxHashSet<(Node, usize)>,
    ) -> Vec<&'a Read> {
        let mut found = Vec::new();
        let mut pending = vec![(function, 1usize)];
        while let Some((index, depth)) = pending.pop() {
            let Some(function) = self.entries.get(index).map(|entry| entry.node) else {
                continue;
            };
            if depth > MAX_CALLS || !results.insert((function, depth)) {
                continue;
            }
            let mut value_of = |part: usize, depth: usize| {
                if let Some(outer) = self.returned_by(ast, part) {
                    pending.push((outer, depth.saturating_add(1)));
                }
            };
            value_of(index, depth);
            let declarations = returned.of.get(&function).into_iter().flatten();
            for read in declarations
                .filter_map(|declaration| self.reads.get(declaration))
                .flatten()
                .filter(|read| read.flows)
            {
                let Some(left) = depth.checked_sub(read.calls) else {
                    continue;
                };
                if read.calls > 0 {
                    found.push(read);
                }
                if left > 0
                    && let Some(part_of) = read.part_of.or(read.result_of)
                {
                    value_of(part_of, left);
                }
            }
        }
        found
    }

    /// The entry of the function of no written return type that returns the
    /// value of the entry `part` itself, not a value it is in: through the
    /// parts of one value alone, a conditional's branches among them.
    fn returned_by(&self, ast: &Ast, part: usize) -> Option<usize> {
        let value = self.entries.get(part)?.node;
        let mut index = part;
        for _ in 0..MAX_NAMED_VALUES {
            let entry = self.entries.get(index)?;
            let parent = entry.parent?;
            let around = self.entries.get(parent)?.node;
            if inferring_body(ast, around).is_some_and(|body| {
                around != value
                    && body.pos(ast) <= value.pos(ast)
                    && value.end(ast) <= body.end(ast)
            }) {
                return Some(parent);
            }
            if around != value
                && !matches!(
                    around.kind(ast),
                    SyntaxKind::ParenthesizedExpression | SyntaxKind::ConditionalExpression
                )
            {
                return None;
            }
            index = parent;
        }
        None
    }

    /// The functions of a written return type the walk met as a part
    /// ([`Returned`]), and the reads of each as a call's callee, by that
    /// part's index: linear in the reads.
    fn returned_parts(&self, ast: &Ast) -> Returned<'_> {
        let mut parts: FxHashMap<Node, usize> = FxHashMap::default();
        for (index, entry) in self.entries.iter().enumerate() {
            if matches!(entry.kind, EntryKind::Part { .. }) {
                parts.entry(entry.node).or_insert(index);
            }
        }
        let mut returned = Returned::default();
        for (declaration, reads) in &self.reads {
            let function = self.function_of(ast, *declaration);
            returned.of.entry(function).or_default().push(*declaration);
            let part_of = |calls| {
                written_return_type(ast, function, calls)
                    .and_then(|written| parts.get(&written).copied())
            };
            if part_of(1).is_none() {
                continue;
            }
            returned.declarations.insert(*declaration);
            for read in reads.iter().filter(|read| read.flows && read.calls > 0) {
                if let Some(part) = part_of(read.calls) {
                    returned.callees.entry(part).or_default().push(read);
                }
            }
        }
        returned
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
    fn propagate<'d>(
        &'d self,
        (work, by_node): (Vec<usize>, &FxHashMap<Node, usize>),
        (ast, checker): (&Ast, &mut Checker<'_>),
        (writing, errors): (Option<&[bool]>, &[(u32, u32, u32)]),
        ways: &mut AskedWays<'d>,
    ) -> Marks {
        let mut marks = Marks {
            tainted: Vec::new(),
            declarations: Vec::new(),
            arguments: Vec::new(),
            marked: vec![false; self.entries.len()],
            guards: Vec::new(),
        };
        self.propagate_into(work, by_node, checker, writing, &mut marks);
        // The reads a predicate of a type an error made narrows, and what
        // they mark ([`Self::guarded_reads_of`], [`Self::way_guarded`]).
        marks.tainted.sort_unstable();
        let taken = self.guards_of_error(&marks.tainted, errors);
        let mut guarded = self.guarded_reads_of(&taken);
        if ways.taken != taken {
            ways.found = self.way_guarded((ast, checker), &taken);
            ways.taken.clone_from(&taken);
        }
        guarded.extend(ways.found.iter().copied());
        // (One whose value is of a refused shape before the guard keeps it in
        // whatever the predicate's type is: `isB(o) && isK(o)` of a `b is new
        // () => number`.)
        let mut kept: FxHashMap<TypeId, bool> = FxHashMap::default();
        guarded.retain(|read| {
            let Some(facts) = checker.typed_facts().expression(read.node) else {
                return true;
            };
            let ty = facts.ty;
            !*kept
                .entry(ty)
                .or_insert_with(|| super::built_types::is_of_refused_objects(checker, ty))
        });
        guarded.extend(
            self.of_any_write
                .iter()
                .filter_map(|(declaration, index)| self.reads.get(declaration)?.get(*index)),
        );
        if !guarded.is_empty() {
            let mut work = Vec::new();
            for read in guarded {
                marks.tainted.push(read.span);
                work.extend(read.around);
            }
            self.propagate_into(work, by_node, checker, writing, &mut marks);
        }
        marks.guards = self
            .guards
            .iter()
            .zip(taken)
            .map(|(guard, taken)| taken && guard.is_refused)
            .collect();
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

    /// Whether each guard narrows to a type an error made (`isK(u)` of an
    /// `isK(u: unknown): u is keyof Nope`): an error, or a read of a type an
    /// error made (of `tainted`, sorted), is inside the predicate written.
    fn guards_of_error(
        &self,
        tainted: &[(u32, u32, u32)],
        errors: &[(u32, u32, u32)],
    ) -> Vec<bool> {
        self.guards
            .iter()
            .map(|guard| {
                guard.written.is_some_and(|(file, start, end)| {
                    Span::new(submilli_front_end::FileId(file), start, end).is_ok_and(|span| {
                        first_within(errors, span, None).is_some()
                            || first_within(tainted, span, None).is_some()
                    })
                })
            })
            .collect()
    }

    /// Whether each class of guards has one among `taken` (by the guards'
    /// indices).
    fn classes_of(&self, taken: &[bool]) -> Vec<bool> {
        let mut classes: Vec<bool> = Vec::new();
        for (guard, taken) in self.guards.iter().zip(taken) {
            if classes.len() <= guard.class {
                classes.resize(guard.class.saturating_add(1), false);
            }
            if let Some(class) = classes.get_mut(guard.class) {
                *class |= *taken;
            }
        }
        classes
    }

    /// The reads that a guard `taken`, of a type an error made, narrows on
    /// some of the paths to them (`typeof u === "string" || isK(u)`; past a
    /// `finally`, whose label the guards' own graph takes no way out of) and
    /// that what the other paths give is of no shape refused for itself,
    /// where the read's type is: the error made that part
    /// ([`OtherWays`]). One walk for each flow node a read is at.
    fn way_guarded(&self, (ast, checker): (&Ast, &mut Checker<'_>), taken: &[bool]) -> Vec<&Read> {
        let mut found = Vec::new();
        if !taken.contains(&true) {
            return found;
        }
        let classes = self.classes_of(taken);
        let is_taken = |class: &usize| classes.get(*class).copied().unwrap_or(false);
        let mut walks = 0usize;
        for group in &self.narrowed {
            let Some(reads) = self.reads.get(&group.declaration) else {
                continue;
            };
            // (One narrowed so on every path is `guarded_reads_of`'s; one of a
            // type that lowers is refused for nothing; and one of no type, past
            // the checker's own limit of a walk, is that error's.)
            let mut asked = Vec::new();
            for read in group.members.iter().filter_map(|index| reads.get(*index)) {
                let is_guarded = read
                    .guards
                    .and_then(|set| self.guard_sets.get(set))
                    .is_some_and(|set| set.iter().any(is_taken));
                if !is_guarded
                    && let Some((ty, declared)) = narrowed_types(checker, read.node)
                    && !is_made_by_error(checker, ty)
                    && !is_of_lowered_shape(checker, ty)
                {
                    asked.push((read, declared));
                }
            }
            let Some((first, declared)) = asked.first().map(|(read, ty)| (read.node, *ty)) else {
                continue;
            };
            let nothing = FxHashSet::default();
            let mut ways = OtherWays {
                calls: &self.guard_calls,
                guards: &self.guards,
                taken,
                container: group.container,
                ends: LeftOutTests::new(ast, &nothing, false, &nothing, FxHashMap::default()),
                walks: &mut walks,
            };
            let mut ended = false;
            // (Those furthest from the reads first, their order: a later one is
            // asked past them.)
            for (flow, classes) in &group.narrowing {
                if classes.iter().any(is_taken) {
                    ways.ends.end_at(*flow, checker.never_type);
                    ended = true;
                } else {
                    ended |= ways.end_at_test((ast, checker), (first, declared), *flow);
                }
            }
            if !ended {
                continue;
            }
            let mut answers: FxHashMap<(FlowNodeId, TypeId), bool> = FxHashMap::default();
            for (read, declared) in asked {
                let flow = read.node.flow_node(ast);
                let is_of_guard = match answers.get(&(flow, declared)) {
                    Some(answer) => *answer,
                    None => {
                        let others = ways.type_at(checker, (read.node, declared), flow);
                        let answer = others.is_some_and(|ty| is_of_lowered_shape(checker, ty));
                        answers.insert((flow, declared), answer);
                        answer
                    }
                };
                if is_of_guard {
                    found.push(read);
                }
            }
        }
        found
    }

    /// The reads the guards `taken` (by their indices) narrow on every path.
    fn guarded_reads_of(&self, taken: &[bool]) -> Vec<&Read> {
        let classes = self.classes_of(taken);
        // (Each set asked once, of the classes taken.)
        let sets: Vec<bool> = self
            .guard_sets
            .iter()
            .map(|set| {
                set.iter()
                    .any(|class| classes.get(*class).copied().unwrap_or(false))
            })
            .collect();
        self.guarded
            .iter()
            .filter_map(|(declaration, index)| self.reads.get(declaration)?.get(*index))
            .filter(|read| {
                read.guards
                    .is_some_and(|set| sets.get(set).copied().unwrap_or(false))
            })
            .collect()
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
            guards: _,
        } = marks;
        let mut linked_groups = vec![false; self.link_groups.len()];
        while let Some(index) = work.pop() {
            let (Some(mark), Some(entry)) = (marked.get_mut(index), self.entries.get(index)) else {
                continue;
            };
            if *mark {
                continue;
            }
            *mark = true;
            declarations.extend(entry.spans.iter().copied());
            // (A closure's parameter its context types writes no type: it is
            // itself where the error's is, as a read of one is.)
            if entry.kind == EntryKind::Declaration && self.contextual.contains(&entry.node) {
                tainted.extend(entry.spans.last().copied());
            }
            work.extend(entry.around);
            work.extend(entry.hub);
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
            self.extend_linked(index, false, &mut linked_groups, &mut work);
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
                    // (A class's own value holds the `any` its declaration
                    // writes, `typeof Map`: no error's.)
                    ReadMade::Asked(ty) => {
                        !super::built_types::is_class_value(checker, ty)
                            && holds_any(checker, ty) == Some(true)
                    }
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

/// The reads [`Declarations::way_guarded`] found of the guards `taken`, for the
/// next time they are the same.
#[derive(Default)]
struct AskedWays<'d> {
    taken: Vec<bool>,
    found: Vec<&'d Read>,
}

/// A call of a type predicate ([`Declarations::guards`]): what the reference
/// it tests is a read of ([`reference_holder`]) and that reference (the
/// argument the predicate names).
#[derive(Clone, Debug)]
struct Guard {
    /// The span of the predicate its declaration writes (`u is T`), if
    /// it writes one.
    written: Option<(u32, u32, u32)>,
    declaration: Node,
    argument: Node,
    /// Whether the predicate asserts (`asserts u is K`): it narrows at its
    /// call's flow node, a statement, and not in a condition, as a
    /// predicate's narrows only there.
    asserts: bool,
    /// The guards of one predicate's declaration and written type are of
    /// one class: a read is noted guarded by the class, and a class taken
    /// where one of its guards is ([`Declarations::guarded_reads_of`]),
    /// which keeps a graph's analyses and a read's guards linear in the
    /// classes, not the calls (the reads of one predicate's name are of one
    /// type).
    class: usize,
    /// Whether the type it narrows to holds a shape of no lowering, which an
    /// error made where one decides it (`keyof Nope`, a `symbol` among its
    /// members).
    is_refused: bool,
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
    /// [`Declarations::error_guards`].
    guards: Vec<bool>,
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
    let holes: Vec<(u32, u32)> = holes
        .iter()
        .filter(|hole| hole.file.0 == file)
        .map(|hole| (hole.start, hole.end))
        .collect();
    any_within_outside_keys(sorted, (file, span.start, span.end), &holes, at_holes)
}

/// The hole of `holes` (sorted by start, none overlapping) that starts
/// last at or before `start`: the only one that may hold what starts there.
fn hole_at(holes: &[(u32, u32)], start: u32) -> Option<(u32, u32)> {
    let index = holes.partition_point(|(hole_start, _)| *hole_start <= start);
    index
        .checked_sub(1)
        .and_then(|before| holes.get(before))
        .copied()
}

/// [`any_within_outside`] of the span `(file, start, end)`, with `holes`
/// of that file (sorted by start, none overlapping).
fn any_within_outside_keys(
    sorted: &[(u32, u32, u32)],
    (file, span_start, span_end): (u32, u32, u32),
    holes: &[(u32, u32)],
    at_holes: bool,
) -> bool {
    let outside = |(_, start, end): &(u32, u32, u32)| {
        !hole_at(holes, *start).is_some_and(|(hole_start, hole_end)| {
            *end <= hole_end && !(at_holes && (hole_start, hole_end) == (*start, *end))
        })
    };
    let from = sorted.partition_point(|key| *key < (file, span_start, 0));
    sorted
        .get(from..)
        .into_iter()
        .flatten()
        .take_while(|(key_file, start, _)| *key_file == file && *start <= span_end)
        .any(|key| key.2 <= span_end && outside(key))
}

/// Those of `spans` within no other, sorted.
fn outermost(mut spans: Vec<(u32, u32, u32)>) -> Vec<(u32, u32, u32)> {
    spans.sort_unstable_by_key(|&(file, start, end)| (file, start, std::cmp::Reverse(end)));
    let mut outermost: Vec<(u32, u32, u32)> = Vec::with_capacity(spans.len());
    for span in spans {
        let within = outermost
            .last()
            .is_some_and(|last| last.0 == span.0 && span.2 <= last.2);
        if !within {
            outermost.push(span);
        }
    }
    outermost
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
        Diagnostic::stc(
            crate::diagnostic::Stc::NotLowered,
            Span::new(FileId(file), start, end).unwrap(),
            String::new(),
        )
    }

    fn span(file: u32, start: u32, end: u32) -> Span {
        Span::new(FileId(file), start, end).unwrap()
    }

    #[test]
    fn an_error_covers_what_holds_it_and_is_at_its_own_span() {
        let covering = Covering::of(&[error(0, 10, 14), error(0, 30, 31)]);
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
        let covering = Covering::of(&[error(0, 20, 22), error(0, 40, 41)]);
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
        let covering = Covering::of(&[error(0, 20, 22)]);
        assert!(!covering.is_within_but_not(span(0, 10, 30), span(0, 18, 30)));
        assert!(covering.is_within_but_not(span(0, 10, 30), span(0, 23, 30)));
    }

    #[test]
    fn a_warning_or_an_error_of_no_extent_covers_nothing() {
        let mut warning = error(0, 10, 14);
        warning.severity = Severity::Warning;
        let covering = Covering::of(&[warning]);
        assert!(!covering.has_errors());
        assert!(!covering.is_within(span(0, 0, 100)));
        let covering = Covering::of(&[error(0, 0, 0)]);
        assert!(covering.has_errors());
        assert!(!covering.is_within(span(0, 0, 100)));
    }
}
