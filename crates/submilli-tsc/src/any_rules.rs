//! Row `any-ban` (the operator's O-04; PRF-015, D-880): `submilli` mode
//! rejects `any`, a rule of the layer after the check (D-231) over the
//! syntax and the recorded facts (D-156). STC0065, one error where an `any`
//! comes into the program:
//!
//! - **Written:** each `any` keyword of a type (`x: any`, `as any`, `f<any>`,
//!   `Map<string, any>`, `(x: any) => void`), at the keyword.
//! - **Made by the checker:** an expression TypeScript types with an `any`
//!   no written `any` and no error gave it, at the innermost such
//!   expression (one with no expression below it, at any depth, that holds
//!   an `any` or a finding: `fn(v.size)` of a narrowed `v` is `v`'s):
//!   - a read TypeScript narrows to a type of an `any` its declared type
//!     does not hold (`v instanceof Map` gives `Map<any, any>`, `x
//!     instanceof Box` gives `Box<any>`: the class's type arguments erased,
//!     I-035), of a name, a member or `this`;
//!   - a call of a value of no call signature (a `Function`), whose result
//!     TypeScript types `any`;
//!   - a read TypeScript makes while its variable's type is circular, in a
//!     default of the pattern that declares it (`const [s, t = id(s ||
//!     "d")] = …`, I-301), whose place it types `any` from it
//!     (`pattern_rules`), at the read; none where the place takes the
//!     variable's resolved type, or an error lies within the place;
//!   - a read or a call of a declaration of another file than the caller's
//!     (a package's) whose type holds `any`;
//!   - any other expression of an `any` none of those explains (`v!` of a
//!     variable TypeScript types by its assignments, which it reads with no
//!     error as `any` where the flow walk does not type it,
//!     `isAutomaticTypeInNonNull`);
//!   - a parameter's array pattern of no type, no initializer and no
//!     context whose type TypeScript makes with an `any` no error reports
//!     (`function f([]) {}`, `([,]) => 1`: an empty pattern's `Iterable`, an
//!     omitted element's `any`), at the pattern.
//!
//! What is not reported, being another error's or another finding's:
//!
//! - an `any` TypeScript makes for an error (its error type, an operand of
//!   an error, `{ ...nope }`, I-177): an expression the pin or another rule
//!   reports an error within (`errors`) is none of the rule's, and its
//!   uses hold the error's `any`;
//! - TypeScript's implicit `any`, its errors (TS7005, TS7006, TS7008, TS7031,
//!   TS7034, …, `strict` being one of `submilli` mode's options);
//! - an `any` that flows from another (an operand's, a read of a name of
//!   the caller's whose type holds one, a call of the caller's function
//!   that returns one, the contextual type's, a cast's written type);
//! - an `any` inside a construct the syntax gate rejected (a generator's
//!   `yield`, a `var`'s written type): the gate's error is the construct's
//!   one (`gate`), and the lowering takes it as an error of this rule
//!   ([`Found::hidden`]);
//! - a `!`'s and parentheses' value, their operand's;
//! - a namespace a member read reads through (`kit` of `kit.c`), whose
//!   type is its members': the read is the finding; a private name a brand
//!   check tests (`#x in o`), no value;
//! - a read of a variable TypeScript types by its assignments (`let v;`,
//!   `const a = []`), whose `any` is an assigned value's; and a logical
//!   assignment of one (`v ??= 1`, TypeScript's `any`) whose value is
//!   dropped (a statement, a comma's left operand, `void`'s operand), which
//!   the lowering writes at the slot's type;
//! - a `yield`'s value, TypeScript's implicit `any` of a generator of no
//!   return type (TS7057 where it is used) or its return type's;
//! - TypeScript's evolving markers (`let x;`'s and `const xs = []`'s
//!   declared types, `autoType` and `autoArrayType`), which are no `any`
//!   of a value (row `no-evolving-any`, INT-119).
//!
//! The lowering takes these errors as the cause of its refusals of a type
//! that holds `any` (`lowering::covering`): a use of such a value is the
//! error's, not a construct of its own (I-287, I-419).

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
use submilli_front_end::Severity;
use submilli_front_end::compiler_error::CompilerFailure;

use crate::ast::{
    Ast, get_source_file_of_node, get_this_parameter, is_class_like, is_function_like, is_static,
    skip_parentheses,
};
use crate::diagnostic::{Diagnostic, Stc};
use crate::gate::Gate;
use crate::pattern_rules::{CircularRead, Undecided};
use crate::prelude::{
    Checker, ExpressionFacts, Node, SymbolFlags, SymbolId, SyntaxKind, TypeData, TypeFlags, TypeId,
};
use crate::program::{CheckerPool, Program};
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::Files;
use crate::span_sets::Inners;

/// The error of a written `any`.
const WRITTEN: &str = "The type 'any' is excluded from this language profile.";

/// The repair of a written `any`.
const WRITTEN_REPAIR: &str = "write the type the value holds: a concrete type, an interface, or `unknown`, which is narrowed before it is used";

/// The repair of a read TypeScript narrows to a type of an `any`.
const NARROWED_REPAIR: &str = "the test narrows to the type it names, and an `instanceof` test of a generic class names its type arguments `any`: declare the value with a type that holds the instance's type arguments (`Map<string, number> | string`), which the test then narrows to, and write no `any` in a type predicate";

/// The repair of a call of a value of no call signature.
const UNTYPED_CALL_REPAIR: &str =
    "give the value a function type (`(x: number) => string`) before calling it";

/// The repair of a read TypeScript makes while its variable's type is
/// circular.
const CIRCULAR_REPAIR: &str =
    "read the name after its declaration, or annotate the pattern with its type";

/// The repair of a parameter's pattern TypeScript types with an `any`.
const PATTERN_REPAIR: &str =
    "annotate the parameter with the type it holds (`([]: number[]) => …`)";

/// The repair of another `any` TypeScript makes.
const MADE_REPAIR: &str =
    "write the type the value holds: a concrete type, an interface, or `unknown`";

/// How an `any` came into the program.
enum Finding {
    /// An `any` keyword.
    Written,
    /// A read TypeScript narrows to the type (its text) of an `any`.
    Narrowed { read: String, ty: String },
    /// A call of a value of no call signature, of the type (its text).
    UntypedCall { callee: String },
    /// A read (its text) of a variable a pattern declares, in a default of
    /// the pattern, which TypeScript reads as `any` while the variable's
    /// type waits for the pattern's initializer, and whose place it types
    /// `any` from it (`pattern_rules`, I-301).
    Circular { read: String },
    /// An expression of the type (its text), of an `any` TypeScript makes
    /// otherwise, or a declaration of another file holds.
    Made { ty: String },
    /// A parameter's pattern of the type (its text), of an `any`
    /// TypeScript makes for it.
    Pattern { ty: String },
}

impl Finding {
    fn message(&self) -> String {
        match self {
            Finding::Written => WRITTEN.to_string(),
            Finding::Narrowed { read, ty } => format!(
                "TypeScript narrows '{read}' here to '{ty}', whose 'any' is excluded from this language profile."
            ),
            Finding::UntypedCall { callee } => format!(
                "TypeScript types this call 'any', as its callee's type '{callee}' has no call signature; 'any' is excluded from this language profile."
            ),
            Finding::Made { ty } => format!(
                "TypeScript types this expression '{ty}', whose 'any' is excluded from this language profile."
            ),
            Finding::Pattern { ty } => format!(
                "TypeScript types this parameter's pattern '{ty}', whose 'any' is excluded from this language profile."
            ),
            Finding::Circular { read } => format!(
                "TypeScript reads '{read}' here as 'any', its type waiting for the pattern's initializer where this default is checked, and types the expression its value reaches 'any' from it; 'any' is excluded from this language profile."
            ),
        }
    }

    const fn repair(&self) -> &'static str {
        match self {
            Finding::Written => WRITTEN_REPAIR,
            Finding::Narrowed { .. } => NARROWED_REPAIR,
            Finding::UntypedCall { .. } => UNTYPED_CALL_REPAIR,
            Finding::Made { .. } => MADE_REPAIR,
            Finding::Circular { .. } => CIRCULAR_REPAIR,
            Finding::Pattern { .. } => PATTERN_REPAIR,
        }
    }
}

/// A step of the walk of a source: a node entered (its children pushed
/// after it) or left (its children all walked).
enum Step {
    Enter(Node),
    Leave(Node),
}

/// What [`check`] finds.
#[derive(Default)]
pub(crate) struct Found {
    /// The errors of the rule.
    pub(crate) diagnostics: Vec<Diagnostic>,
    /// Those inside a construct the syntax gate rejected, never reported: the
    /// lowering's covering reads them (`feature_rules::Made`), as it runs
    /// without the gate's errors (D-859).
    pub(crate) hidden: Vec<Diagnostic>,
}

/// The errors of row `any-ban` over the caller's sources, by position in
/// each, in the caller's order of the files; none where an error of
/// `reported` (the pin's and the other rules') lies within its expression.
///
/// # Errors
///
/// An internal failure when a finding's range is outside its file.
pub(crate) fn check(
    program: &Program,
    pool: &mut CheckerPool<'_>,
    files: &Files<'_>,
    gate: &Gate,
    reported: &[Diagnostic],
) -> Result<Found, CompilerFailure> {
    let ast = program.ast();
    let errors = Inners::new(
        reported
            .iter()
            .filter(|diagnostic| diagnostic.severity == Severity::Error)
            .map(|diagnostic| diagnostic.span)
            .collect(),
    );
    // (The rule's questions one question, as `feature_rules` asks its: the
    // count of instantiations the previous rules left is no part of it,
    // and a question past the limit is undecided, no `any`. A budget per
    // expression would let each expression's walk run to the limit. The
    // one exception: a circular read, `pattern_rules::circular_read_place`,
    // asks each step of its place's chain with a budget of its own, as the
    // rule of row `circular-pattern-read` asks it of the same read, and the
    // walk goes on with the budget its last step left: one budget a step
    // of such reads, each a read of a pattern's name in its own default,
    // bounded by the source's nesting.)
    let checker = pool.checker();
    checker.begin_query();
    let mut rule = Rule {
        ast,
        checker,
        files,
        holds: FxHashMap::default(),
        of_sources: FxHashMap::default(),
        bound_to_any: FxHashMap::default(),
        places: crate::pattern_rules::Places::default(),
    };
    let mut anys = Found::default();
    for root in files.roots() {
        let mut found: Vec<(i32, i32, Finding)> = Vec::new();
        // (Each node's frame: whether a recorded expression below it holds
        // an `any`, so that the innermost one is the finding. An explicit
        // stack: a source nests as deep as the parser allows.)
        let mut below: Vec<bool> = Vec::new();
        // (The expressions whose value is dropped, decided top down.)
        let mut dropped: FxHashSet<Node> = FxHashSet::default();
        // (The nodes a circular read's value goes through to its place,
        // `pattern_rules`: of the read's type, its finding or none.)
        let mut circular: FxHashSet<Node> = FxHashSet::default();
        let mut stack = vec![Step::Enter(root)];
        while let Some(step) = stack.pop() {
            match step {
                Step::Enter(node) => {
                    below.push(false);
                    note_dropped(ast, node, &mut dropped);
                    stack.push(Step::Leave(node));
                    let mut children = Vec::new();
                    node.for_each_child(ast, |child| {
                        children.push(child);
                        false
                    });
                    stack.extend(children.into_iter().rev().map(Step::Enter));
                    if node.kind(ast) == SyntaxKind::AnyKeyword {
                        let start = get_token_pos_of_node(ast, node, root, false);
                        found.push((start, node.end(ast), Finding::Written));
                    }
                }
                Step::Leave(node) => {
                    let held_below = below.pop().unwrap_or(false);
                    // (A written `any` is the finding of what holds it:
                    // `new Map<string, any>()`'s type is its written type
                    // argument's.)
                    if node.kind(ast) == SyntaxKind::AnyKeyword {
                        if let Some(parent) = below.last_mut() {
                            *parent = true;
                        }
                        continue;
                    }
                    if !held_below && let Some(ty) = rule.pattern_any(node) {
                        let start = get_token_pos_of_node(ast, node, root, false);
                        let span = files.span(root, start, node.end(ast))?;
                        if !errors.any_within(span) {
                            let pattern = node.name(ast);
                            let pattern_start = get_token_pos_of_node(ast, pattern, root, false);
                            let ty = rule.checker.type_to_string(ty);
                            found.push((pattern_start, pattern.end(ast), Finding::Pattern { ty }));
                        }
                        if let Some(parent) = below.last_mut() {
                            *parent = true;
                        }
                        continue;
                    }
                    let Some(facts) = rule.checker.typed_facts().expression(node).copied() else {
                        if held_below && let Some(parent) = below.last_mut() {
                            *parent = true;
                        }
                        continue;
                    };
                    // (A namespace a member read reads through, and a
                    // private name a brand check tests (`#x in o`, typed
                    // `any` by `checkPrivateIdentifierExpression`), are no
                    // values of their own.)
                    if rule.is_namespace_receiver(node, &facts)
                        || node.kind(ast) == SyntaxKind::PrivateIdentifier
                    {
                        continue;
                    }
                    // (A circular read: its finding where its place is
                    // `any`, the nodes on the way none of their own.)
                    if circular.contains(&node) {
                        if held_below && let Some(parent) = below.last_mut() {
                            *parent = true;
                        }
                        continue;
                    }
                    if let Some((read, chain)) = rule.circular_read(node, &facts) {
                        // (The place its value reaches, the parent of the
                        // last node it goes through: an error within it,
                        // TypeScript's of the read's `any` there, `o[s]`'s
                        // TS7053, is the finding.)
                        let place = chain.last().copied().unwrap_or(node).parent(ast);
                        circular.extend(chain);
                        if read == CircularRead::Undecided(Undecided::AnyTyped) {
                            let start = get_token_pos_of_node(ast, node, root, false);
                            let place_start = get_token_pos_of_node(ast, place, root, false);
                            let place_span = files.span(root, place_start, place.end(ast))?;
                            if !errors.any_within(place_span) {
                                found.push((
                                    start,
                                    node.end(ast),
                                    Finding::Circular {
                                        read: crate::quoting::quoted_source(ast, root, node),
                                    },
                                ));
                            }
                            if let Some(parent) = below.last_mut() {
                                *parent = true;
                            }
                        }
                        continue;
                    }
                    let holds = rule.holds_any(facts.ty);
                    if holds && !held_below {
                        let start = get_token_pos_of_node(ast, node, root, false);
                        let span = files.span(root, start, node.end(ast))?;
                        if !errors.any_within(span)
                            && !(dropped.contains(&node) && rule.is_evolving_logical_write(node))
                            && let Some(finding) = rule.origin(root, node, &facts)
                        {
                            found.push((start, node.end(ast), finding));
                        }
                    }
                    if (holds || held_below)
                        && let Some(parent) = below.last_mut()
                    {
                        *parent = true;
                    }
                }
            }
        }
        found.sort_unstable_by_key(|(start, end, _)| (*start, *end));
        for (start, end, finding) in found {
            // (Inside a construct the syntax gate rejected, the gate's
            // error is the construct's one: a `yield`'s value of a
            // generator, a written `any` of a `var`'s.)
            let span = files.span(root, start, end)?;
            let into = if gate.holds_construct(span) {
                &mut anys.hidden
            } else {
                &mut anys.diagnostics
            };
            into.push(
                Diagnostic::stc(Stc::AnyBan, span, finding.message()).with_note(finding.repair()),
            );
        }
    }
    Ok(anys)
}

/// Notes in `dropped` the operands of `node` whose value is dropped: a
/// statement's expression, a `for` head's initializer and incrementor, a
/// comma's left operand (and both of a dropped comma), `void`'s operand,
/// and what a dropped parenthesized expression holds (the lowering's
/// `lower_dropped`).
fn note_dropped(ast: &Ast, node: Node, dropped: &mut FxHashSet<Node>) {
    match node.kind(ast) {
        SyntaxKind::ExpressionStatement | SyntaxKind::VoidExpression => {
            dropped.insert(node.expression(ast));
        }
        // (A `for` head's initializer, when an expression, and its
        // incrementor.)
        SyntaxKind::ForStatement => {
            dropped.insert(node.initializer(ast));
            dropped.insert(node.incrementor(ast));
        }
        SyntaxKind::ParenthesizedExpression if dropped.contains(&node) => {
            dropped.insert(node.expression(ast));
        }
        SyntaxKind::BinaryExpression
            if node.operator_token(ast).kind(ast) == SyntaxKind::CommaToken =>
        {
            dropped.insert(node.left(ast));
            if dropped.contains(&node) {
                dropped.insert(node.right(ast));
            }
        }
        _ => {}
    }
}

/// The rule's state over the program: what it asked the checker, each once.
struct Rule<'r, 'c> {
    ast: &'r Ast,
    checker: &'r mut Checker<'c>,
    files: &'r Files<'r>,
    /// Whether a type holds `any` ([`Rule::holds_any`]).
    holds: FxHashMap<TypeId, bool>,
    /// Whether a symbol is declared in one of the caller's files.
    of_sources: FxHashMap<SymbolId, bool>,
    /// Whether a type parameter is bound to a written `any`
    /// ([`Rule::is_bound_to_written_any`]), asked once per type: a bound is
    /// as long as its declaration, and read at each use.
    bound_to_any: FxHashMap<TypeId, bool>,
    /// What the places of circular reads share (`pattern_rules`).
    places: crate::pattern_rules::Places,
}

impl Rule<'_, '_> {
    /// Whether a part of the checker's type `ty` is `any` (TypeScript's
    /// `any`, not its error type nor its evolving markers), the parts
    /// walked as the lowering's covering walks them (`type_parts`); not
    /// where the walk stops undecided, past its bound.
    fn holds_any(&mut self, ty: TypeId) -> bool {
        if let Some(holds) = self.holds.get(&ty) {
            return *holds;
        }
        // (Not through a class's `prototype`, the instance with its type
        // arguments `any`: a read of it is row `prototype-mutation`'s error.)
        let holds = crate::type_parts::holds_part_but(
            self.checker,
            ty,
            |checker, part| part == checker.any_type,
            |checker, property| {
                checker
                    .sym(property)
                    .flags
                    .intersects(SymbolFlags::PROTOTYPE)
            },
        ) == Some(true);
        self.holds.insert(ty, holds);
        holds
    }

    /// Of a parameter `node` whose name is a pattern, of no type, no
    /// initializer and no contextual signature: its type, where it holds
    /// an `any` (an empty array pattern's `Iterable<any>`, an omitted
    /// element's `any`, in an object pattern's element too, `{ a: [] }`,
    /// I-768, which TypeScript reports no error of; a name's is its
    /// TS7031).
    fn pattern_any(&mut self, node: Node) -> Option<TypeId> {
        let ast = self.ast;
        if node.kind(ast) != SyntaxKind::Parameter
            || !matches!(
                node.name(ast).kind(ast),
                SyntaxKind::ArrayBindingPattern | SyntaxKind::ObjectBindingPattern
            )
            || node.type_(ast).is_some()
            || node.initializer(ast).is_some()
        {
            return None;
        }
        let symbol = node.symbol(ast);
        if symbol.is_nil() {
            return None;
        }
        let function = node.parent(ast);
        if self
            .checker
            .get_contextual_signature_for_function_like_declaration(function)
            .is_some()
        {
            return None;
        }
        let ty = self.checker.get_type_of_symbol(symbol);
        self.holds_any(ty).then_some(ty)
    }

    /// Of a read the check made while its variable's type was circular, in
    /// a default of the pattern that declares it
    /// ([`crate::pattern_rules::circular_read_place`]): what its place is,
    /// and the nodes its value goes through to it (the read left out).
    fn circular_read(
        &mut self,
        node: Node,
        facts: &ExpressionFacts,
    ) -> Option<(CircularRead, Vec<Node>)> {
        if node.kind(self.ast) != SyntaxKind::Identifier || facts.declared.is_some() {
            return None;
        }
        // (Of an export's local, its export symbol, whose declaration the
        // pattern's binding is, as the lowering reads it, I-197.)
        let symbol = self
            .checker
            .get_export_symbol_of_value_symbol_if_exported(facts.symbol?);
        let (read, retyped) = crate::pattern_rules::circular_read_place(
            self.checker,
            self.ast,
            node,
            symbol,
            facts.ty,
            &mut self.places,
        )?;
        let chain = retyped
            .iter()
            .filter(|retyped| !retyped.read)
            .map(|retyped| retyped.node)
            .collect();
        Some((read, chain))
    }

    /// Whether `node` is a logical assignment (`??=`, `||=`, `&&=`) of a
    /// variable TypeScript types by its assignments (its target read at
    /// the evolving marker `autoType`), whose `any` TypeScript gives the
    /// assignment's value: where the value is dropped, the lowering writes
    /// the slot's (`lower_dropped`, I-481), and no `any` flows.
    fn is_evolving_logical_write(&self, node: Node) -> bool {
        let ast = self.ast;
        if node.kind(ast) != SyntaxKind::BinaryExpression
            || !matches!(
                node.operator_token(ast).kind(ast),
                SyntaxKind::QuestionQuestionEqualsToken
                    | SyntaxKind::BarBarEqualsToken
                    | SyntaxKind::AmpersandAmpersandEqualsToken
            )
        {
            return false;
        }
        let target = skip_parentheses(ast, node.left(ast));
        self.checker
            .typed_facts()
            .expression(target)
            .is_some_and(|facts| facts.ty == self.checker.auto_type)
    }

    /// Whether `node`, recorded with `facts`, is the receiver of a member
    /// read that names a namespace (a namespace import, a `namespace`):
    /// its type is the namespace's members', of which the read reads one.
    fn is_namespace_receiver(&mut self, node: Node, facts: &ExpressionFacts) -> bool {
        let ast = self.ast;
        let parent = node.parent(ast);
        if parent.is_nil()
            || !matches!(
                parent.kind(ast),
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
            )
            || parent.expression(ast) != node
        {
            return false;
        }
        let Some(symbol) = facts.symbol else {
            return false;
        };
        let target = if self
            .checker
            .sym(symbol)
            .flags
            .intersects(SymbolFlags::ALIAS)
        {
            self.checker.resolve_alias(symbol)
        } else {
            symbol
        };
        self.checker
            .sym(target)
            .flags
            .intersects(SymbolFlags::VALUE_MODULE | SymbolFlags::NAMESPACE_MODULE)
    }

    /// Whether `symbol`, without the import that names it, is declared in
    /// one of the caller's files.
    fn of_sources(&mut self, symbol: SymbolId) -> bool {
        if let Some(of_sources) = self.of_sources.get(&symbol) {
            return *of_sources;
        }
        let local = self
            .checker
            .get_export_symbol_of_value_symbol_if_exported(symbol);
        let target = if self.checker.sym(local).flags.intersects(SymbolFlags::ALIAS) {
            self.checker.resolve_alias(local)
        } else {
            local
        };
        let of_sources = self.is_in_sources(&self.checker.sym(target).declarations.clone());
        self.of_sources.insert(symbol, of_sources);
        of_sources
    }

    /// Whether one of `declarations` is in one of the caller's files.
    fn is_in_sources(&self, declarations: &[Node]) -> bool {
        declarations.iter().any(|declaration| {
            self.files
                .is_source(get_source_file_of_node(self.ast, *declaration))
        })
    }

    /// The finding of `node` of the source `root`, an expression recorded
    /// with `facts` whose type holds an `any` none of its recorded operands
    /// holds, where no error lies within it: how TypeScript made the
    /// `any`, or none where it flows from a declaration or a context of the
    /// caller's (reported there, or TypeScript's implicit `any` error).
    fn origin(&mut self, root: Node, node: Node, facts: &ExpressionFacts) -> Option<Finding> {
        let ast = self.ast;
        // (A type its context gave it: the context's `any`, of a written
        // type or of another expression.)
        if facts
            .contextual
            .is_some_and(|contextual| self.holds_any(contextual))
        {
            return None;
        }
        // (A narrowing in a constraint position puts the bound in for the
        // type parameter: the `any` written there is no narrowing's, I-768.)
        let narrowed_to = facts.ty;
        let narrowed = |rule: &mut Self, declared: Option<TypeId>| {
            declared.is_some_and(|declared| {
                !rule.holds_any(declared)
                    && (!rule.is_bound_to_written_any(declared)
                        || rule.is_narrowed_to_another_any(declared, narrowed_to))
            })
        };
        match node.kind(ast) {
            SyntaxKind::Identifier => {
                // (A variable TypeScript types by its assignments, its
                // declared type an evolving marker: its `any` is an
                // assigned value's, reported there or an error's.)
                // Not where the read is unreachable: there the flow walk
                // gives the declared marker back, which TypeScript reads as
                // `any` with no error (`getFlowTypeOfReference`,
                // `convertAutoToAny`).
                // Nor under a `!`, which TypeScript reads with `undefined`
                // as its initial type and, where the flow walk does not
                // type it, as `any` with no error
                // (`isAutomaticTypeInNonNull`).
                if facts.declared.is_some_and(|declared| {
                    declared == self.checker.auto_type || declared == self.checker.auto_array_type
                }) {
                    let flow = node.flow_node(ast);
                    if node.parent(ast).kind(ast) != SyntaxKind::NonNullExpression
                        && (flow.is_nil() || self.checker.is_reachable_flow_node(flow))
                    {
                        return None;
                    }
                    return Some(self.made(facts.ty));
                }
                if narrowed(self, facts.declared) {
                    return Some(self.narrowed(root, node, facts.ty));
                }
                match facts.symbol {
                    Some(symbol) if self.of_sources(symbol) => None,
                    _ => Some(self.made(facts.ty)),
                }
            }
            SyntaxKind::ThisKeyword => {
                let declared = declared_this(self.ast, self.checker, node);
                if narrowed(self, declared) {
                    return Some(self.narrowed(root, node, facts.ty));
                }
                None
            }
            SyntaxKind::SuperKeyword => None,
            // (The value a generator's caller resumes it with: of a
            // generator of no return type, TypeScript's implicit `any`, its
            // error TS7057 where the value is used; else its return type's,
            // of a declaration of the caller's or an error.)
            SyntaxKind::YieldExpression => None,
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                // (An element access whose key names a property, narrowed
                // inside the indexed access, records the narrowed type as
                // its declared one: the property's is the one before.)
                let declared = match facts.symbol {
                    Some(symbol) if facts.narrowed_inside => {
                        Some(self.checker.get_type_of_symbol(symbol))
                    }
                    _ => facts.declared,
                };
                if narrowed(self, declared) {
                    return Some(self.narrowed(root, node, facts.ty));
                }
                match facts.symbol {
                    Some(symbol) if self.of_sources(symbol) => None,
                    _ if self.reads_bound_to_written_any(node) => None,
                    Some(_) => Some(self.made(facts.ty)),
                    None if self.reads_index_of_sources(node) => None,
                    None => Some(self.made(facts.ty)),
                }
            }
            SyntaxKind::CallExpression
            | SyntaxKind::NewExpression
            | SyntaxKind::TaggedTemplateExpression
            | SyntaxKind::Decorator => {
                let Some(signature) = facts.signature else {
                    return Some(self.made(facts.ty));
                };
                let declaration = self.checker.sig(signature).declaration;
                // (A type argument written, an alias of `any` too, is the
                // written one's, I-768.)
                if node
                    .type_arguments(ast)
                    .iter()
                    .any(|argument| self.writes_any(argument))
                {
                    return None;
                }
                if declaration.is_nil() {
                    let callee = if node.kind(ast) == SyntaxKind::TaggedTemplateExpression {
                        node.tag(ast)
                    } else {
                        node.expression(ast)
                    };
                    let callee_type = self
                        .checker
                        .typed_facts()
                        .expression(callee)
                        .map(|callee| callee.ty);
                    // (The default constructor of a class of the sources: its
                    // type parameters' defaults, or its base's, I-768.)
                    if node.kind(ast) == SyntaxKind::NewExpression
                        && let Some(callee_type) = callee_type
                        && self.is_class_of_sources(callee_type)
                    {
                        return None;
                    }
                    return Some(match callee_type {
                        Some(callee_type) => Finding::UntypedCall {
                            callee: self.checker.type_to_string(callee_type),
                        },
                        None => self.made(facts.ty),
                    });
                }
                if self.is_in_sources(&[declaration]) {
                    return None;
                }
                Some(self.made(facts.ty))
            }
            // (A function's type is its parameters' and its body's: its
            // context's, written ones' or its returns'; a cast's is its
            // written type's; a `!`'s and parentheses' their operand's,
            // which makes no `any` of its own.)
            SyntaxKind::AsExpression
            | SyntaxKind::TypeAssertionExpression
            | SyntaxKind::SatisfiesExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::ParenthesizedExpression => None,
            _ if is_function_like(ast, node) => None,
            _ => Some(self.made(facts.ty)),
        }
    }

    /// Whether the receiver of the member or element access `node` is of a
    /// type parameter bound to an `any` written in the caller's files.
    fn reads_bound_to_written_any(&mut self, node: Node) -> bool {
        let receiver = node.expression(self.ast);
        self.checker
            .typed_facts()
            .expression(receiver)
            .map(|facts| facts.ty)
            .is_some_and(|ty| self.is_bound_to_written_any(ty))
    }

    /// Whether `ty` is a type parameter of the caller's files (or the
    /// element of one by a key, `T[K]`) whose bound, or the bound of the
    /// type parameter that is, writes an `any` ([`Self::writes_any`]). Kept
    /// for each type parameter on the way, all of one answer.
    fn is_bound_to_written_any(&mut self, ty: TypeId) -> bool {
        let mut next = Some(ty);
        let mut seen = Vec::new();
        let mut bound = false;
        while let Some(ty) = next.take() {
            if let Some(kept) = self.bound_to_any.get(&ty) {
                bound = *kept;
                break;
            }
            // (Of none until told: a bound met again inside itself.)
            self.bound_to_any.insert(ty, false);
            seen.push(ty);
            if self.writes_any_bound(ty) {
                bound = true;
                break;
            }
            next = self.bounding_type(ty);
        }
        if bound {
            self.bound_to_any
                .extend(seen.into_iter().map(|ty| (ty, true)));
        }
        bound
    }

    /// Whether `ty`, what a read of the type parameter `declared` is narrowed
    /// to, holds an `any` its bound does not give it (`T & Map<any, any>` of a
    /// `T extends any[]`).
    fn is_narrowed_to_another_any(&mut self, declared: TypeId, ty: TypeId) -> bool {
        let bound = self.bounding_type(declared);
        let TypeData::Intersection(intersection) = &self.checker.ty(ty).data else {
            return false;
        };
        let parts = intersection.union_or_intersection.types.to_vec();
        parts
            .into_iter()
            .any(|part| part != declared && Some(part) != bound && self.holds_any(part))
    }

    /// The type a read of the type `ty` is bound by: the object's of an
    /// element by a key, the bound of a type parameter.
    fn bounding_type(&mut self, ty: TypeId) -> Option<TypeId> {
        if let TypeData::IndexedAccess(access) = &self.checker.ty(ty).data {
            return Some(access.object_type);
        }
        if !self
            .checker
            .ty(ty)
            .flags
            .intersects(TypeFlags::TYPE_PARAMETER)
        {
            return None;
        }
        let bound = self.checker.get_constraint_of_type_parameter(ty);
        (!bound.is_nil()).then_some(bound)
    }

    /// Whether `ty` is a type parameter declared in the caller's files with
    /// a bound that writes an `any`.
    fn writes_any_bound(&mut self, ty: TypeId) -> bool {
        let ast = self.ast;
        let declared = self.checker.ty(ty);
        if !declared.flags.intersects(TypeFlags::TYPE_PARAMETER) || declared.symbol.is_nil() {
            return false;
        }
        let declarations = self.checker.sym(declared.symbol).declarations.clone();
        self.is_in_sources(&declarations)
            && declarations.iter().any(|declaration| {
                // (A class's `this` is declared by the class.)
                declaration.kind(ast) == SyntaxKind::TypeParameter && {
                    let written = declaration.constraint(ast);
                    written.is_some() && self.writes_any(written)
                }
            })
    }

    /// Whether the type node `written`, of the caller's files, writes an
    /// `any`: the keyword, or a reference to a declaration of theirs of a
    /// type that holds one (`A` of `type A = any`), whose own keyword is
    /// reported. Each node once.
    fn writes_any(&mut self, written: Node) -> bool {
        let ast = self.ast;
        let mut pending = vec![written];
        while let Some(node) = pending.pop() {
            if node.kind(ast) == SyntaxKind::AnyKeyword {
                return true;
            }
            if node.kind(ast) == SyntaxKind::TypeReference {
                let symbol = self
                    .checker
                    .get_symbol_at_location_exported(node.type_name(ast));
                if symbol.is_some() && self.of_sources(symbol) {
                    let ty = self.checker.get_type_from_type_node(node);
                    if self.holds_any(ty) {
                        return true;
                    }
                }
            }
            node.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
        }
        false
    }

    /// Whether `ty` is the value of a class of the caller's files.
    fn is_class_of_sources(&mut self, ty: TypeId) -> bool {
        let symbol = self.checker.ty(ty).symbol;
        symbol.is_some()
            && self
                .checker
                .sym(symbol)
                .flags
                .intersects(SymbolFlags::CLASS)
            && self.of_sources(symbol)
    }

    /// Whether the element access `node` of no member reads an index
    /// signature declared in one of the caller's files (its `any` the
    /// written one's).
    fn reads_index_of_sources(&mut self, node: Node) -> bool {
        let receiver = node.expression(self.ast);
        let Some(receiver) = self.checker.typed_facts().expression(receiver).copied() else {
            return false;
        };
        let apparent = self.checker.get_apparent_type(receiver.ty);
        let declarations: Vec<Node> = self
            .checker
            .get_index_infos_of_type(apparent)
            .iter()
            .map(|info| self.checker.index_info(*info).declaration)
            .filter(|declaration| declaration.is_some())
            .collect();
        self.is_in_sources(&declarations)
    }

    fn narrowed(&mut self, root: Node, node: Node, ty: TypeId) -> Finding {
        Finding::Narrowed {
            read: crate::quoting::quoted_source(self.ast, root, node),
            ty: self.checker.type_to_string(ty),
        }
    }

    fn made(&mut self, ty: TypeId) -> Finding {
        Finding::Made {
            ty: self.checker.type_to_string(ty),
        }
    }
}

/// The type of `this` at `node` before the flow narrows it
/// (`tryGetThisTypeAtEx` without `getFlowTypeOfReference`): a function's
/// `this` parameter's or, of none, its context's (an object literal's
/// method: the literal's, or its `ThisType`), a class member's instance
/// (its `this` type) or, of a static member, the class; none elsewhere
/// (a module's top level, `undefined`).
pub(crate) fn declared_this(ast: &Ast, checker: &mut Checker<'_>, node: Node) -> Option<TypeId> {
    let container = checker.get_this_container(node, false, false);
    if container.is_nil() {
        return None;
    }
    if is_function_like(ast, container)
        && (!checker.is_in_parameter_initializer_before_containing_function(node)
            || get_this_parameter(ast, container).is_some())
    {
        let signature = checker.get_signature_from_declaration(container);
        let mut this_type = checker.get_this_type_of_signature(signature);
        if this_type.is_nil() {
            this_type = checker.get_contextual_this_parameter_type(container);
        }
        if this_type.is_some() {
            return Some(this_type);
        }
    }
    let class = container.parent(ast);
    if class.is_nil() || !is_class_like(ast, class) {
        return None;
    }
    let symbol = checker.get_symbol_of_declaration(class);
    if symbol.is_nil() {
        return None;
    }
    let ty = if is_static(ast, container) {
        checker.get_type_of_symbol(symbol)
    } else {
        let declared = checker.get_declared_type_of_symbol(symbol);
        match checker.ty(declared).data.as_interface_type() {
            Some(interface) => interface.this_type,
            None => return None,
        }
    };
    ty.is_some().then_some(ty)
}
