//! The reads of a member a value may not have by its type, where
//! JavaScript may find one (PRF-007; D-271: no tree is both TypeScript's
//! type and JavaScript's value): rules of the layer after the check
//! (D-231), which only add their errors in `submilli` mode.
//!
//! **An optional property every object inherits** (row
//! `optional-inherited-member-type`, O-176, STC0094): `h.valueOf` of an
//! `h: { valueOf?: () => number }`, a name of `Object.prototype` that the
//! checker's `Object` does not declare, so that `{}` is a value of the type
//! whose read TypeScript types `undefined` and JavaScript answers with the
//! inherited function. So is the read of such a name off a union with an
//! object literal that lacks it (`(o || {}).hasOwnProperty`). Accepted: a
//! read TypeScript narrows to no `undefined` (after a write of such a
//! value; a test of the member is itself such a read), and a class's own declared field, which
//! every instance has.
//!
//! **A property with only a setter** (row `setter-only-read`, O-120,
//! STC0118; PRF-008): `o.w` of a `set w(v: number)` with no getter, which
//! TypeScript types by the setter's parameter and JavaScript reads as
//! `undefined`; so is the read of a compound assignment or an update
//! (`o.w += 1`). (Such a value at a type whose `w` reads is the strict
//! relation's error, `hook_member_variance`; at one a cast or a generic's
//! call makes, `setters`, by where the value comes from, `origins`.)
//!
//! **An object literal's type** (STC0093), which TypeScript takes to list
//! every property its value has:
//!
//! - `literal-normalized-member` (O-178): a member read off a union with a
//!   literal's type that lacks it (`(o || x).j`), typed `undefined` there,
//!   where the literal is not one the read's own expression makes (as its
//!   value, or as a member or an element of a value it makes), but one a
//!   variable or an evolving array holds as written: the object may have
//!   the member by then;
//! - `folded-literal-member` (O-297): such a member off the read's own
//!   literal, where an operand beside it has a type that does not list the
//!   member (`(o ?? {}).a` of an `o: { a: number } | {}`, an interface, an
//!   unbounded `T`): TypeScript folds that type into the literal's;
//! - `spread-normalized-member` (O-584; PRF-158): a member off a union of a
//!   type that lists it as optional and an object literal that does not,
//!   whose spread may hold it (`(o || { ...x }).b`): TypeScript folds the
//!   literal's type into the other. So is an element of a pattern, with a
//!   default or without. Not where a cast, an annotation or a context states
//!   the value's type: such a literal is a value of that type to TypeScript,
//!   whose behavior is kept (O-600), and so is a variable's that a union was
//!   folded for before it was read;
//! - of a pattern's defaulted element, which TypeScript types as the
//!   default where the literal lacks the property (`AllowMissing`):
//!   `literal-spread-member` (O-149), a property the literal's spread may
//!   hold (`const { b = 2 } = { ...x }`; not where the literal spreads
//!   literals written there alone, I-930); `literal-inherited-member`
//!   (O-148), a name every object inherits (`const { valueOf: v = 2 } =
//!   {}`); `literal-computed-key` (O-147), a key of a type with a member
//!   that is no literal and that no index signature reads (`const { [n]: v = 9 } = { 1: 5 }`);
//!   `held-literal-default` (O-296), a property of a literal that a variable
//!   or an evolving array holds (`const { b = 2 } = e[1]`), or of the
//!   pattern's own literal into whose type TypeScript folds another value
//!   that may hold it (`= c ? { a: 1 } : { ...x }`).
//!
//! A read is a property access, an element access by a key of literal
//! types, or an element of an object pattern: a declaration's, a
//! parameter's, an assignment's or a `for…of` head's, at any depth (not in
//! an assignment pattern's rest element). A pattern's parameter that its
//! default alone types is read by that type and by the default as written,
//! whose type TypeScript pads with the pattern's defaulted names. None where the pin reports an error
//! within the read. The lowering refuses the pattern forms too (STC0025,
//! `lowering/pattern_reads`), a defence the rule's error covers.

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

mod operands;
mod origins;
mod setters;

use rustc_hash::{FxHashMap, FxHashSet};
use std::rc::Rc;
use submilli_front_end::Span;
use submilli_front_end::compiler_error::CompilerFailure;

use crate::ast::Ast;
use crate::diagnostic::{Diagnostic, Stc};
use crate::prelude::{
    CheckMode, Checker, IterationUse, Node, ObjectFlags, SignatureId, SymbolFlags, SymbolId,
    SyntaxKind, TypeFlags, TypeId, try_get_property_name_text,
};
use crate::program::{CheckerPool, Program};
use crate::quoting::{quoted_source, shortened};
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::{Files, port_text, text_of};
use crate::span_sets::Inners;
use crate::type_parts::{recorded_type, union_members};
use operands::{Operand, Step};
use origins::{Extending, Origins, SetterNames};

/// The names every JavaScript object inherits from `Object.prototype`
/// (ECMA-262 §20.1.3 and Annex B.2.2), which a value read by name may hold
/// whatever its type declares.
pub(crate) const OBJECT_PROTOTYPE_NAMES: [&str; 12] = [
    "constructor",
    "hasOwnProperty",
    "isPrototypeOf",
    "propertyIsEnumerable",
    "toLocaleString",
    "toString",
    "valueOf",
    "__proto__",
    "__defineGetter__",
    "__defineSetter__",
    "__lookupGetter__",
    "__lookupSetter__",
];

/// How TypeScript reads a defaulted property of an object literal's value
/// ([`literal_miss`]).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum LiteralMiss {
    /// By its type: a value that is no object literal's, or has it.
    Present,
    /// As `undefined`, which the value has too.
    Missing,
    /// As `undefined`, a name every object inherits.
    Inherited,
    /// As `undefined`, of a literal with a spread, whose value may hold it.
    Spread,
}

/// How TypeScript reads the property `name` of a value of the checker's
/// type `value` where an element with a default asks it: as `undefined`
/// where every member of the type is an object literal's of no such
/// property and no index signature for it (`getPropertyTypeForIndexType`
/// with `AllowMissing`), and what JavaScript may find there. Shared with
/// the lowering (`lowering/pattern_reads`).
pub(crate) fn literal_miss(
    checker: &mut Checker<'_>,
    ast: &Ast,
    known: &mut SpreadNames,
    value: TypeId,
    name: &str,
) -> LiteralMiss {
    let name_text = port_text(name);
    let mut spread = false;
    for part in union_members(checker, value) {
        let flags = checker.ty(part).object_flags;
        if !flags.intersects(ObjectFlags::OBJECT_LITERAL)
            || !checker
                .get_property_of_type_exported(part, &name_text)
                .is_nil()
            || !checker
                .get_applicable_index_info_for_name(part, &name_text)
                .is_nil()
        {
            return LiteralMiss::Present;
        }
        spread = spread
            || (flags.intersects(ObjectFlags::CONTAINS_SPREAD)
                && literal_of(checker, ast, part)
                    .is_none_or(|literal| spread_may_hold(checker, ast, known, literal, name)));
    }
    if spread {
        LiteralMiss::Spread
    } else if OBJECT_PROTOTYPE_NAMES.contains(&name) {
        LiteralMiss::Inherited
    } else {
        LiteralMiss::Missing
    }
}

/// The names written in each object literal and in the literals it spreads,
/// read once; none of one that may hold others.
pub(crate) type SpreadNames = FxHashMap<Node, Option<FxHashSet<String>>>;

/// Whether the object literal `literal`, whose type does not list the
/// property `name`, may hold one a spread copied. Not where all it spreads
/// is literals written there, which write each property they have by a name
/// (I-930): a type that does not list one of these (a cast's) is of a
/// literal that writes `name`.
fn spread_may_hold(
    checker: &mut Checker<'_>,
    ast: &Ast,
    known: &mut SpreadNames,
    literal: Node,
    name: &str,
) -> bool {
    known
        .entry(literal)
        .or_insert_with(|| names_of_literals(checker, ast, literal))
        .as_ref()
        .is_none_or(|names| names.contains(name))
}

/// The names written in `literal` and in the literals it spreads; none where
/// it spreads another value, or a name of it is computed.
fn names_of_literals(
    checker: &mut Checker<'_>,
    ast: &Ast,
    literal: Node,
) -> Option<FxHashSet<String>> {
    let mut names = FxHashSet::default();
    let mut literals = vec![literal];
    while let Some(literal) = literals.pop() {
        if literal.kind(ast) != SyntaxKind::ObjectLiteralExpression {
            return None;
        }
        for property in literal.properties(ast).iter() {
            if property.kind(ast) != SyntaxKind::SpreadAssignment {
                let written = try_get_property_name_text(ast, property.name(ast))?;
                names.insert(text_of(&written));
                continue;
            }
            for value in operands::of_expression(checker, ast, property.expression(ast)) {
                match value {
                    Operand::Literal { node, .. } => literals.push(node),
                    Operand::Typed { .. } => return None,
                }
            }
        }
    }
    Some(names)
}

/// A rule of the module at a read.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Rule {
    ComputedKey,
    InheritedMember,
    SpreadMember,
    NormalizedMember,
    FoldedMember,
    HeldDefault,
    SpreadNormalized,
    OptionalInherited,
    SetterOnly,
}

impl Rule {
    const fn code(self) -> Stc {
        match self {
            Rule::SetterOnly => Stc::SetterOnlyRead,
            Rule::OptionalInherited => Stc::OptionalInheritedMember,
            _ => Stc::LiteralAbsentMember,
        }
    }

    /// Its row of `docs/divergences.md`.
    const fn row(self) -> &'static str {
        match self {
            Rule::ComputedKey => "literal-computed-key",
            Rule::InheritedMember => "literal-inherited-member",
            Rule::SpreadMember => "literal-spread-member",
            Rule::NormalizedMember => "literal-normalized-member",
            Rule::FoldedMember => "folded-literal-member",
            Rule::HeldDefault => "held-literal-default",
            Rule::SpreadNormalized => "spread-normalized-member",
            Rule::OptionalInherited => "optional-inherited-member-type",
            Rule::SetterOnly => "setter-only-read",
        }
    }

    const fn repair(self) -> &'static str {
        match self {
            Rule::SetterOnly => {
                "declare a getter of the name beside the setter, or read the value from where the setter stores it"
            }
            Rule::ComputedKey => {
                "give the literal a type with an index signature (`const r: Record<number, number> = …`), or use a key of a literal type"
            }
            Rule::InheritedMember => "use another name, or write the property in the literal",
            Rule::SpreadMember | Rule::SpreadNormalized => {
                "give the spread value a type that declares the property, or read the property off that value"
            }
            Rule::NormalizedMember => {
                "declare the variable that holds the literal with a type that has the property as optional (`let x: { k: number; j?: string }`)"
            }
            Rule::FoldedMember | Rule::HeldDefault => {
                "give the value a type that declares the property as optional (`let x: { k: number; j?: string }`), and read it off that"
            }
            Rule::OptionalInherited => "rename the property",
        }
    }
}

/// An error found: the read it is at, its rule and message, and the object
/// literal it is of, if one is named.
struct Found {
    at: Node,
    rule: Rule,
    message: String,
    literal: Option<Node>,
    /// The expressions that a value of a setter alone was followed through: an
    /// error at one of them is this one.
    through: Vec<Node>,
}

/// The STC0093, STC0094 and STC0118 errors of the caller's sources, in the caller's
/// order and by position in each, one for each read; none at a read the pin
/// reports an error within (`pin_errors`).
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
    let sources = crate::program::source_files(program);
    let mut rules = Rules {
        checker,
        ast,
        verdicts: FxHashMap::default(),
        spread_names: SpreadNames::default(),
        setters: FxHashMap::default(),
        held: FxHashMap::default(),
        calls: FxHashMap::default(),
        viewed: FxHashMap::default(),
        setter_names: SetterNames::of(ast, &sources),
        origins: FxHashMap::default(),
        extending: None,
        declared_below: FxHashMap::default(),
        joined: FxHashMap::default(),
        kept_below: FxHashMap::default(),
        sources,
        found: Vec::new(),
    };
    // (Where a value with a setter alone comes from is asked only where the
    // program declares one.)
    let has_setters = !rules.setter_names.is_empty();
    let mut by_root = Vec::new();
    for root in files.roots() {
        for_each_node(ast, root, |node| rules.read(root, node));
        if has_setters {
            for_each_node(ast, root, |node| rules.use_of_setter(node));
        }
        by_root.push((root, std::mem::take(&mut rules.found)));
    }
    let reported: FxHashSet<Node> = by_root
        .iter()
        .flat_map(|(_, found)| found.iter().map(|found| found.at))
        .collect();
    let mut diagnostics = Vec::new();
    for (root, all) in by_root {
        let mut placed: Vec<(Span, Found)> = Vec::new();
        for found in all {
            if found
                .through
                .iter()
                .any(|&node| node != found.at && reported.contains(&node))
            {
                continue;
            }
            let start = get_token_pos_of_node(ast, found.at, root, false);
            let span = files.span(root, start, found.at.end(ast))?;
            if !pin_errors.any_within(span) {
                placed.push((span, found));
            }
        }
        placed.sort_by_key(|(span, found)| (*span, found.rule));
        // (A parameter's element is read by its type and by its default.)
        placed.dedup_by_key(|(span, _)| *span);
        for (span, found) in placed {
            let mut diagnostic = Diagnostic::stc(found.rule.code(), span, found.message)
                .with_rule(found.rule.row())
                .with_note(found.rule.repair());
            if let Some(literal) = found.literal {
                let file = crate::ast::get_source_file_of_node(ast, literal);
                if files.is_source(file) {
                    let start = get_token_pos_of_node(ast, literal, file, false);
                    diagnostic = diagnostic.with_related(
                        files.span(file, start, literal.end(ast))?,
                        "the object literal, whose type does not list the property",
                    );
                }
            }
            diagnostics.push(diagnostic);
        }
    }
    Ok(diagnostics)
}

/// Calls `visit` with each node of the source `root`, by an explicit stack:
/// a source nests as deep as the parser allows.
fn for_each_node(ast: &Ast, root: Node, mut visit: impl FnMut(Node)) {
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        node.for_each_child(ast, |child| {
            stack.push(child);
            false
        });
        visit(node);
    }
}

/// What the members of a receiver's type say of a name.
#[derive(Default)]
struct Verdict {
    /// One declares it with a setter alone.
    setter_only: bool,
    /// One declares it as optional, or is an object literal's type without
    /// it in a union, where every object inherits it.
    inherited: bool,
    /// The object literals, of a union's members, whose types lack it.
    literals: Vec<Node>,
}

/// The object literals that an expression makes where its own value, or a
/// value in it, may be one: read when first asked.
#[derive(Default)]
struct Made {
    pending: Vec<Node>,
    literals: FxHashSet<Node>,
    /// The literals that are also a type of a value the expression reads
    /// (a variable's, a call's): held, whoever made them.
    held: FxHashSet<Node>,
    /// The types of those values, each read once.
    read: FxHashSet<TypeId>,
}

impl Made {
    /// The literals `expression` makes.
    fn by(expression: Node) -> Self {
        Self {
            pending: vec![expression],
            ..Self::default()
        }
    }

    fn has(&mut self, checker: &Checker<'_>, ast: &Ast, literal: Node) -> bool {
        while let Some(at) = self.pending.pop() {
            match at.kind(ast) {
                SyntaxKind::ParenthesizedExpression
                | SyntaxKind::NonNullExpression
                | SyntaxKind::SatisfiesExpression
                | SyntaxKind::AsExpression
                | SyntaxKind::TypeAssertionExpression
                | SyntaxKind::SpreadElement
                | SyntaxKind::SpreadAssignment => self.pending.push(at.expression(ast)),
                // (A member or an element of a value: of one the
                // expression makes, or read off another.)
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                    let of = crate::prelude::skip_parentheses(ast, at.expression(ast));
                    if matches!(
                        of.kind(ast),
                        SyntaxKind::Identifier
                            | SyntaxKind::ThisKeyword
                            | SyntaxKind::CallExpression
                            | SyntaxKind::NewExpression
                    ) {
                        self.reads(checker, ast, at);
                    } else {
                        self.pending.push(of);
                    }
                }
                SyntaxKind::ConditionalExpression => {
                    self.pending.push(at.when_true(ast));
                    self.pending.push(at.when_false(ast));
                }
                SyntaxKind::BinaryExpression => match at.operator_token(ast).kind(ast) {
                    SyntaxKind::BarBarToken
                    | SyntaxKind::QuestionQuestionToken
                    | SyntaxKind::BarBarEqualsToken
                    | SyntaxKind::QuestionQuestionEqualsToken => {
                        self.pending.push(at.left(ast));
                        self.pending.push(at.right(ast));
                    }
                    SyntaxKind::AmpersandAmpersandToken
                    | SyntaxKind::CommaToken
                    | SyntaxKind::EqualsToken
                    | SyntaxKind::AmpersandAmpersandEqualsToken => {
                        self.pending.push(at.right(ast));
                    }
                    _ => {}
                },
                SyntaxKind::ObjectLiteralExpression => {
                    if self.literals.insert(at) {
                        self.pending.extend(at.properties(ast).iter());
                    }
                }
                SyntaxKind::PropertyAssignment => self.pending.push(at.initializer(ast)),
                SyntaxKind::ArrayLiteralExpression => {
                    self.pending.extend(at.elements(ast).iter());
                }
                _ => self.reads(checker, ast, at),
            }
        }
        self.literals.contains(&literal) && !self.held.contains(&literal)
    }

    /// Adds the literals that the value of `at`, which the expression
    /// reads, may be.
    fn reads(&mut self, checker: &Checker<'_>, ast: &Ast, at: Node) {
        let Some(ty) = recorded_type(checker, at).filter(|ty| self.read.insert(*ty)) else {
            return;
        };
        self.held.extend(
            union_members(checker, ty)
                .into_iter()
                .filter_map(|member| literal_of(checker, ast, member)),
        );
    }
}

/// The object literal whose type `member` is.
fn literal_of(checker: &Checker<'_>, ast: &Ast, member: TypeId) -> Option<Node> {
    let symbol = checker.ty(member).symbol;
    if symbol.is_nil() {
        return None;
    }
    checker
        .sym(symbol)
        .declarations
        .first()
        .copied()
        .filter(|declaration| declaration.kind(ast) == SyntaxKind::ObjectLiteralExpression)
}

/// The values the reads of one expression are of, asked when first needed.
enum Values {
    /// Those `expression` gives.
    Of(Node),
    Read(Rc<Vec<Operand>>),
}

/// The types of the value a pattern takes apart: the checker's, first, and
/// of a parameter's pattern also those of the defaults as written.
type Receivers = Vec<TypeId>;

/// The element of a pattern: its name, what it binds and its default.
struct Element {
    node: Node,
    /// The name node of the property it reads; none of an array's.
    name: Option<Node>,
    target: Node,
    default: Option<Node>,
}

/// The rules' state over one program.
struct Rules<'r, 'c, 'a> {
    checker: &'r mut Checker<'c>,
    ast: &'a Ast,
    /// What each receiver's type says of each name, asked once.
    verdicts: FxHashMap<(TypeId, String), Rc<Verdict>>,
    /// The names each literal a pattern reads spreads.
    spread_names: SpreadNames,
    /// What the parameters of each function hold of each of its type
    /// parameters, asked once.
    held: FxHashMap<(SignatureId, TypeId), setters::Holds>,
    /// The names each type has a setter alone of, asked once.
    setters: FxHashMap<TypeId, setters::Names>,
    /// The names the value of each call, and of each `const` one
    /// initializes, has a setter alone of, asked once.
    calls: FxHashMap<Node, setters::Names>,
    viewed: FxHashMap<SymbolId, setters::Names>,
    /// The names of the setters the program declares.
    setter_names: SetterNames,
    /// Where each value asked about comes from, `None` of one not told.
    origins: FxHashMap<Node, Option<Rc<Origins>>>,
    /// The classes that extend another by the names of their members, read
    /// when first asked; and the members asked for one so named below them.
    extending: Option<Extending>,
    declared_below: FxHashMap<Node, bool>,
    /// The values that each receiver of an access joins, asked once
    /// ([`Self::joined`]).
    joined: FxHashMap<Node, Option<Rc<Vec<Operand>>>>,
    /// The names a type has a setter alone of in each class below it too.
    kept_below: FxHashMap<TypeId, setters::Names>,
    /// The files of the program.
    sources: Vec<Node>,
    found: Vec<Found>,
}

impl Rules<'_, '_, '_> {
    /// Adds the errors of the reads that `node`, of the source `root`, is.
    fn read(&mut self, root: Node, node: Node) {
        let ast = self.ast;
        match node.kind(ast) {
            SyntaxKind::CallExpression if !self.setter_names.is_empty() => {
                self.call_of_setter(node);
            }
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression
                if !self.setter_names.is_empty() =>
            {
                self.cast_of_setter(node);
            }
            SyntaxKind::PropertyAccessExpression => {
                let name = node.name(ast);
                if name.kind(ast) == SyntaxKind::Identifier {
                    let name = crate::sources::text_of(name.text(ast));
                    self.access(root, node, &[name]);
                }
            }
            SyntaxKind::ElementAccessExpression => {
                let key = node.argument_expression(ast);
                if let Some(key) = recorded_type(self.checker, key) {
                    let names = self.literal_names(key);
                    self.access(root, node, &names);
                }
            }
            SyntaxKind::VariableDeclaration | SyntaxKind::Parameter => {
                self.binding(root, node);
            }
            SyntaxKind::BinaryExpression
                if node.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken =>
            {
                let pattern = crate::prelude::skip_parentheses(ast, node.left(ast));
                if is_assignment_pattern(ast, pattern)
                    && let Some(value) = recorded_type(self.checker, node.right(ast))
                {
                    let values = Values::Of(node.right(ast));
                    self.assignment(root, pattern, value, (Made::by(node.right(ast)), values));
                }
            }
            SyntaxKind::ForOfStatement => {
                let pattern = crate::prelude::skip_parentheses(ast, node.initializer(ast));
                if is_assignment_pattern(ast, pattern)
                    && let Some(value) = self.iterated(node.expression(ast))
                {
                    let values = self.iterated_values(node.expression(ast));
                    self.assignment(
                        root,
                        pattern,
                        value,
                        (Made::by(node.expression(ast)), values),
                    );
                }
            }
            _ => {}
        }
    }

    /// The type of the values a `for…of` over `expression` gives.
    fn iterated(&mut self, expression: Node) -> Option<TypeId> {
        let ty = recorded_type(self.checker, expression)?;
        let ty = self.checker.get_non_nullable_type(ty);
        let undefined = self.checker.undefined_type;
        let iterated = self.checker.get_iterated_type_or_element_type(
            IterationUse::FOR_OF,
            ty,
            undefined,
            Node::NIL,
            false,
        );
        (!iterated.is_nil()).then_some(iterated)
    }

    /// The values a `for…of` over `expression` gives.
    fn iterated_values(&mut self, expression: Node) -> Values {
        let mut iterated = Values::Of(expression);
        self.values_read(&mut iterated, &[Step::Iterated], None)
    }

    /// The values that `steps` each read of `values`, with those of `default`.
    fn values_read(
        &mut self,
        values: &mut Values,
        steps: &[Step],
        default: Option<Node>,
    ) -> Values {
        let values = self.values(values);
        Values::Read(Rc::new(operands::read_of(
            self.checker,
            self.ast,
            &values,
            steps,
            default,
        )))
    }

    /// The names the members of the key type `key` that are literals name
    /// (of a type parameter, its bound's).
    fn literal_names(&mut self, key: TypeId) -> Vec<String> {
        let mut key = key;
        if self
            .checker
            .ty(key)
            .flags
            .intersects(TypeFlags::INSTANTIABLE)
        {
            let constraint = self.checker.get_base_constraint_of_type_exported(key);
            if !constraint.is_nil() {
                key = constraint;
            }
        }
        let literal = TypeFlags::STRING_LITERAL | TypeFlags::NUMBER_LITERAL;
        union_members(self.checker, key)
            .into_iter()
            .filter(|member| self.checker.ty(*member).flags.intersects(literal))
            .map(|member| {
                crate::sources::literal_text(&self.checker.get_property_name_from_type(member))
            })
            .collect()
    }

    /// Adds the error of the access `node` that reads a member of one of
    /// the names `names`.
    fn access(&mut self, root: Node, node: Node, names: &[String]) {
        let ast = self.ast;
        let receiver = node.expression(ast);
        let (Some(ty), Some(facts)) = (
            recorded_type(self.checker, receiver),
            self.checker.typed_facts().expression(node).copied(),
        ) else {
            return;
        };
        let mut made = Made::by(receiver);
        let mut values = Values::Of(receiver);
        for name in names {
            let verdict = self.verdict(ty, name);
            let literal = made.first_not_made(self.checker, ast, &verdict);
            let folded = if literal.is_none() {
                self.folded(&verdict, &mut values, name)
            } else {
                None
            };
            let plain =
                !verdict.setter_only && !verdict.inherited && literal.is_none() && folded.is_none();
            let spread = if plain {
                let joined = self.joined(receiver);
                joined.and_then(|values| self.unlisted_spread(&values, name))
            } else {
                None
            };
            if plain && spread.is_none() {
                continue;
            }
            if is_written_only(ast, node) {
                return;
            }
            if let Some(literal) = spread {
                self.spread_normalized(node, name, literal);
                return;
            }
            if verdict.setter_only {
                self.setter_only(node, name);
                return;
            }
            if verdict.inherited {
                if !self.is_narrowed_to_present(facts.ty) {
                    self.optional_inherited(node, name);
                    return;
                }
            } else if let Some(beside) = folded {
                self.folded_member(node, name, beside);
                return;
            } else {
                let text = quoted_source(ast, root, receiver);
                self.normalized(node, name, &format!("`{text}`"), literal);
                return;
            }
        }
    }

    /// Whether the type `ty` of a read holds no `undefined`, though the
    /// property is optional: TypeScript narrowed it. (An indexed access,
    /// `H[K]`, is read by its constraint, the types of the properties `K`
    /// may name.)
    fn is_narrowed_to_present(&mut self, ty: TypeId) -> bool {
        let absent = TypeFlags::UNDEFINED | TypeFlags::ANY_OR_UNKNOWN;
        for member in union_members(self.checker, ty) {
            let flags = self.checker.ty(member).flags;
            if flags.intersects(absent) {
                return false;
            }
            if flags.intersects(TypeFlags::INDEXED_ACCESS) {
                self.checker.begin_query();
                let read = self.checker.get_base_constraint_of_type_exported(member);
                if read.is_nil()
                    || union_members(self.checker, read)
                        .into_iter()
                        .any(|part| self.checker.ty(part).flags.intersects(absent))
                {
                    return false;
                }
            }
        }
        true
    }

    fn setter_only(&mut self, at: Node, name: &str) {
        let name = shortened(name);
        self.found.push(Found {
            at,
            rule: Rule::SetterOnly,
            message: format!("property `{name}` is write-only (no getter)"),
            literal: None,
            through: Vec::new(),
        });
    }

    /// [`Self::setter_only`] of a value followed through `through`.
    fn setter_only_through(&mut self, at: Node, name: &str, through: &[Node]) {
        self.setter_only(at, name);
        if let Some(found) = self.found.last_mut() {
            found.through = through.to_vec();
        }
    }

    fn optional_inherited(&mut self, at: Node, name: &str) {
        let name = shortened(name);
        self.found.push(Found {
            at,
            rule: Rule::OptionalInherited,
            message: format!(
                "`{name}` of a value that may have no own property of the name, which JavaScript reads from `Object.prototype`"
            ),
            literal: None,
            through: Vec::new(),
        });
    }

    fn normalized(&mut self, at: Node, name: &str, of: &str, literal: Option<Node>) {
        let name = shortened(name);
        self.found.push(Found {
            at,
            rule: Rule::NormalizedMember,
            message: format!(
                "TypeScript types `{name}` of {of} as `undefined` where it is an object literal written without the property, but the object may have been given a `{name}` since"
            ),
            literal,
            through: Vec::new(),
        });
    }

    fn folded_member(&mut self, at: Node, name: &str, beside: TypeId) {
        let name = shortened(name);
        let beside = shortened(&self.checker.type_to_string(beside));
        self.found.push(Found {
            at,
            rule: Rule::FoldedMember,
            message: format!(
                "TypeScript types `{name}` by the object literal written here, which lacks it, but the value may be one of the type `{beside}` instead, which does not list `{name}` and may hold any"
            ),
            literal: None,
            through: Vec::new(),
        });
    }

    /// The type of a value beside the literals of `verdict`, all made by the
    /// read's own expression of the values `values`, which does not list
    /// `name` and is no object literal's (row `folded-literal-member`).
    fn folded(&mut self, verdict: &Verdict, values: &mut Values, name: &str) -> Option<TypeId> {
        if verdict.literals.is_empty() || verdict.setter_only || verdict.inherited {
            return None;
        }
        let values = self.values(values);
        let name = port_text(name);
        values.iter().find_map(|value| {
            let Operand::Typed { ty, read } = *value else {
                return None;
            };
            let lists = read.is_some_and(|read| {
                self.checker
                    .ty(read)
                    .object_flags
                    .intersects(ObjectFlags::OBJECT_LITERAL)
                    || self.lists(read, &name)
            });
            (!lists).then_some(ty)
        })
    }

    /// The operands of `values`, read once.
    fn values(&mut self, values: &mut Values) -> Rc<Vec<Operand>> {
        let read = match values {
            Values::Read(read) => return Rc::clone(read),
            Values::Of(expression) => {
                Rc::new(operands::of_expression(self.checker, self.ast, *expression))
            }
        };
        *values = Values::Read(Rc::clone(&read));
        read
    }

    /// Whether the type `ty` says what its property `name` (as the checker
    /// names it) holds.
    fn lists(&mut self, ty: TypeId, name: &str) -> bool {
        !self
            .checker
            .get_property_of_type_exported(ty, name)
            .is_nil()
            || !self
                .checker
                .get_applicable_index_info_for_name(ty, name)
                .is_nil()
    }

    /// What the members of the receiver's type `receiver` say of `name`
    /// (see the module), asked once.
    fn verdict(&mut self, receiver: TypeId, name: &str) -> Rc<Verdict> {
        let key = (receiver, name.to_string());
        if let Some(known) = self.verdicts.get(&key) {
            return Rc::clone(known);
        }
        let verdict = Rc::new(self.read_verdict(receiver, name));
        self.verdicts.insert(key, Rc::clone(&verdict));
        verdict
    }

    /// [`Self::verdict`], not asked before.
    fn read_verdict(&mut self, receiver: TypeId, name: &str) -> Verdict {
        self.checker.begin_query();
        let mut verdict = Verdict::default();
        let inherited_name = self.is_undeclared_inherited(name);
        let members = self.object_members(receiver);
        let in_union = members.len() > 1;
        let name_text = port_text(name);
        for &member in &members {
            if self.is_setter_only(member, &name_text) {
                verdict.setter_only = true;
                return verdict;
            }
        }
        if !inherited_name && !in_union {
            return verdict;
        }
        for member in members {
            let flags = self.checker.ty(member).object_flags;
            if !inherited_name && !flags.intersects(ObjectFlags::OBJECT_LITERAL) {
                continue;
            }
            let property = self
                .checker
                .get_property_of_type_exported(member, &name_text);
            if !property.is_nil() {
                verdict.inherited |= inherited_name
                    && self
                        .checker
                        .sym(property)
                        .flags
                        .intersects(SymbolFlags::OPTIONAL)
                    && !self.is_own_field(member, property);
                continue;
            }
            // (A literal of a spread that lacks the property makes the
            // union's read the pin's TS2339, or is folded into a member that
            // lists it: `unlisted_spread`.)
            if !in_union
                || !flags.intersects(ObjectFlags::OBJECT_LITERAL)
                || flags.intersects(ObjectFlags::CONTAINS_SPREAD)
                || !self
                    .checker
                    .get_applicable_index_info_for_name(member, &name_text)
                    .is_nil()
            {
                continue;
            }
            if inherited_name {
                verdict.inherited = true;
            } else if let Some(literal) = literal_of(self.checker, self.ast, member) {
                verdict.literals.push(literal);
            }
        }
        verdict
    }

    /// Whether the object type `member` declares `name` with a setter and no
    /// getter, whose read gives `undefined` (of an intersection, each part
    /// that has the name does); not a setter that hides an inherited getter,
    /// which `class_rules` rejects, nor an abstract one below one, which
    /// answers the read.
    fn is_setter_only(&mut self, member: TypeId, name: &str) -> bool {
        let ty = self.checker.ty(member);
        let parts = if ty.flags.intersects(TypeFlags::INTERSECTION) {
            ty.types().to_vec()
        } else {
            vec![member]
        };
        let mut setter_only = false;
        for part in parts {
            let property = self.checker.get_property_of_type_exported(part, name);
            if property.is_nil() {
                continue;
            }
            let flags = self.checker.sym(property).flags;
            if !flags.intersects(SymbolFlags::SET_ACCESSOR)
                || flags.intersects(SymbolFlags::GET_ACCESSOR | SymbolFlags::PROPERTY)
                || crate::class_rules::setter_reads_elsewhere(self.checker, self.ast, property)
            {
                return false;
            }
            setter_only = true;
        }
        setter_only
    }

    /// Whether every object inherits `name` from `Object.prototype` and the
    /// checker's `Object` does not declare it.
    fn is_undeclared_inherited(&mut self, name: &str) -> bool {
        let object = self.checker.global_object_type;
        OBJECT_PROTOTYPE_NAMES.contains(&name)
            && self
                .checker
                .get_property_of_type_exported(object, name)
                .is_nil()
    }

    /// The object types a value of `receiver` may be: a union's members and
    /// those of a type variable's base constraint, each once and as the
    /// checker reads a member off it, without `null` and `undefined`.
    fn object_members(&mut self, receiver: TypeId) -> Vec<TypeId> {
        let mut seen: FxHashSet<TypeId> = FxHashSet::default();
        let mut members = Vec::new();
        let mut pending = vec![receiver];
        while let Some(at) = pending.pop() {
            if !seen.insert(at) {
                continue;
            }
            let flags = self.checker.ty(at).flags;
            if flags.intersects(TypeFlags::UNION) {
                pending.extend(self.checker.ty(at).types().iter().rev());
            } else if flags.intersects(TypeFlags::INSTANTIABLE) {
                let constraint = self.checker.get_base_constraint_of_type_exported(at);
                if !constraint.is_nil() {
                    pending.push(constraint);
                }
            } else if !flags.intersects(TypeFlags::NULLABLE) {
                members.push(at);
            }
        }
        members
    }

    /// Whether `property`, a member of the type `member`, is a field that a
    /// class of `member` declares: every instance has it, `undefined` where
    /// nothing was assigned.
    fn is_own_field(&self, member: TypeId, property: SymbolId) -> bool {
        let ast = self.ast;
        let ty = self.checker.ty(member);
        let class = ty.object_flags.intersects(ObjectFlags::CLASS)
            || (ty.object_flags.intersects(ObjectFlags::REFERENCE)
                && self
                    .checker
                    .ty(ty.target())
                    .object_flags
                    .intersects(ObjectFlags::CLASS));
        class
            && self
                .checker
                .sym(property)
                .declarations
                .iter()
                .any(|declaration| {
                    matches!(
                        declaration.kind(ast),
                        SyntaxKind::PropertyDeclaration | SyntaxKind::Parameter
                    )
                })
    }

    /// Adds the errors of the binding pattern of `declaration`, a
    /// variable's or a parameter's.
    fn binding(&mut self, root: Node, declaration: Node) {
        let ast = self.ast;
        let pattern = declaration.name(ast);
        if !is_binding_pattern(ast, pattern) {
            return;
        }
        let parameter = declaration.kind(ast) == SyntaxKind::Parameter;
        // (A signature of no body, an interface's or an overload's, reads
        // nothing.)
        if parameter && declaration.parent(ast).body(ast).is_nil() {
            return;
        }
        let mut made = Made::default();
        let mut values = Values::Read(Rc::default());
        let initializer = Some(declaration.initializer(ast)).filter(|node| node.is_some());
        // (Where an annotation or a context types the parameter, the defaults
        // are values of that type.)
        self.checker.begin_query();
        let typed_by_default = parameter
            && declaration.type_(ast).is_nil()
            && self
                .checker
                .get_contextually_typed_parameter_type(declaration)
                .is_nil();
        // Whether the values as written type the pattern.
        let is_inferred = if parameter {
            typed_by_default
        } else {
            declaration.type_(ast).is_nil()
        };
        let mut receivers = Receivers::new();
        if let Some(initializer) = initializer {
            made.pending.push(initializer);
            values = Values::Of(initializer);
            // (No type: a file the checker does not check.)
            let Some(written) = recorded_type(self.checker, initializer) else {
                return;
            };
            if typed_by_default {
                receivers.push(written);
            }
        } else if let Some(iterated) = iterated_by(ast, declaration) {
            made.pending.push(iterated);
            values = self.iterated_values(iterated);
        }
        self.checker.begin_query();
        let ty = self
            .checker
            .get_type_for_binding_element_parent(declaration, CheckMode::NORMAL);
        if !ty.is_nil() {
            receivers.push(ty);
        }
        let mut stack = vec![(pattern, receivers, values)];
        while let Some((pattern, receivers, mut values)) = stack.pop() {
            for (index, element) in binding_elements(ast, pattern).into_iter().enumerate() {
                let Some(element) = element else { continue };
                if element.name.is_some() {
                    let made = (&mut made, &mut values);
                    self.element(root, &element, &receivers, made, is_inferred);
                }
                if !is_binding_pattern(ast, element.target) {
                    continue;
                }
                let mut inner = Receivers::new();
                if typed_by_default {
                    // (What the defaults as written give, unpadded.)
                    for &receiver in receivers.iter().rev().skip(1) {
                        inner.extend(self.element_type(&element, index, receiver));
                    }
                    if let Some(default) = element.default {
                        inner.extend(recorded_type(self.checker, default));
                    }
                }
                made.pending.extend(element.default);
                let ty = self
                    .checker
                    .get_type_for_binding_element_parent(element.node, CheckMode::NORMAL);
                if !ty.is_nil() {
                    inner.push(ty);
                }
                let steps = self.steps(&element, index);
                let values = self.values_read(&mut values, &steps, element.default);
                stack.push((element.target, inner, values));
            }
        }
    }

    /// What the element `element`, the `index`th of its pattern, may read.
    fn steps(&mut self, element: &Element, index: usize) -> Vec<Step> {
        let Some(name) = element.name else {
            return vec![Step::Element(index)];
        };
        let key = self.checker.get_literal_type_from_property_name(name);
        let names = self.literal_names(key);
        names.into_iter().map(Step::Property).collect()
    }

    /// Adds the errors of the assignment pattern `pattern` of a value of
    /// the type `value`, in an expression that makes the literals `made` and
    /// gives the values `values`.
    fn assignment(
        &mut self,
        root: Node,
        pattern: Node,
        value: TypeId,
        (mut made, values): (Made, Values),
    ) {
        let ast = self.ast;
        self.checker.begin_query();
        let mut stack = vec![(pattern, vec![value], values)];
        while let Some((pattern, receivers, mut values)) = stack.pop() {
            for (index, element) in assignment_elements(ast, pattern).into_iter().enumerate() {
                let Some(element) = element else { continue };
                if element.name.is_some() {
                    let made = (&mut made, &mut values);
                    self.element(root, &element, &receivers, made, true);
                }
                if !is_assignment_pattern(ast, element.target) {
                    continue;
                }
                // The checker takes a nested pattern's default apart by
                // itself, then the element's value.
                let mut inner = Receivers::new();
                for &receiver in &receivers {
                    inner.extend(self.element_type(&element, index, receiver));
                }
                if let Some(default) = element.default {
                    inner.extend(recorded_type(self.checker, default));
                    made.pending.push(default);
                }
                let steps = self.steps(&element, index);
                let values = self.values_read(&mut values, &steps, element.default);
                stack.push((element.target, inner, values));
            }
        }
    }

    /// The type of the value that the element `element`, the `index`th of
    /// its pattern, takes of a value of `receiver`, without the `undefined`
    /// its default replaces.
    fn element_type(
        &mut self,
        element: &Element,
        index: usize,
        receiver: TypeId,
    ) -> Option<TypeId> {
        let ty = match element.name {
            Some(name) => self
                .checker
                .get_type_of_destructured_property(receiver, name),
            None => self
                .checker
                .get_type_of_destructured_array_element(receiver, i32::try_from(index).ok()?),
        };
        if ty.is_nil() || self.checker.is_error_type(ty) {
            return None;
        }
        Some(self.checker.get_non_undefined_type(ty))
    }

    /// Adds the error of the element `element` of an object pattern of a
    /// value of the types `receivers`, whose expression makes the literals
    /// `made` and gives the values `values`, and types the pattern where
    /// `is_inferred`.
    fn element(
        &mut self,
        root: Node,
        element: &Element,
        receivers: &[TypeId],
        (made, values): (&mut Made, &mut Values),
        is_inferred: bool,
    ) {
        let Some(name) = element.name else { return };
        self.checker.begin_query();
        let key = self.checker.get_literal_type_from_property_name(name);
        let names = self.literal_names(key);
        for &receiver in receivers {
            if element.default.is_some()
                && let Some((rule, message)) = self.defaulted(root, name, receiver, key, &names)
            {
                self.found.push(Found {
                    at: name,
                    rule,
                    message,
                    literal: None,
                    through: Vec::new(),
                });
                return;
            }
            for text in &names {
                let verdict = self.verdict(receiver, text);
                if verdict.setter_only {
                    self.setter_only(name, text);
                    return;
                }
                if verdict.inherited {
                    if !self.is_element_narrowed(element, receiver) {
                        self.optional_inherited(name, text);
                        return;
                    }
                } else if let Some(literal) = made.first_not_made(self.checker, self.ast, &verdict)
                {
                    self.normalized(name, text, "this value", Some(literal));
                    return;
                } else if let Some(beside) = self.folded(&verdict, values, text) {
                    self.folded_member(name, text, beside);
                    return;
                }
            }
            if element.default.is_some() {
                for text in &names {
                    if self.held_default(name, receiver, text, (made, values)) {
                        return;
                    }
                }
            }
        }
        if !is_inferred {
            return;
        }
        let values = self.values(values);
        for text in &names {
            if let Some(literal) = self.unlisted_spread(&values, text) {
                self.spread_normalized(name, text, literal);
                return;
            }
        }
    }

    /// Adds the error of the defaulted element at `at`, which reads the
    /// property `name` of a value of `receiver`, where that is an object
    /// literal's type that lacks it and the value may have it by then (row
    /// `held-literal-default`): the literal is held, or another value of the
    /// expression may stand for it.
    fn held_default(
        &mut self,
        at: Node,
        receiver: TypeId,
        name: &str,
        (made, values): (&mut Made, &mut Values),
    ) -> bool {
        if literal_miss(
            self.checker,
            self.ast,
            &mut self.spread_names,
            receiver,
            name,
        ) != LiteralMiss::Missing
        {
            return false;
        }
        let held = union_members(self.checker, receiver)
            .into_iter()
            .filter_map(|member| literal_of(self.checker, self.ast, member))
            .find(|literal| !made.has(self.checker, self.ast, *literal));
        let shown = shortened(name);
        let message = if held.is_some() {
            format!(
                "TypeScript types `{shown}` by its default alone, as this object literal's type does not list it, but the object may have been given a `{shown}` since"
            )
        } else {
            let Some(other) = self.may_hold(values, name) else {
                return false;
            };
            let other = shortened(&self.checker.type_to_string(other));
            format!(
                "TypeScript types `{shown}` by its default alone, as an object literal written here does not list it, but the value may be one of the type `{other}` instead, which may hold a `{shown}`"
            )
        };
        self.found.push(Found {
            at,
            rule: Rule::HeldDefault,
            message,
            literal: held,
            through: Vec::new(),
        });
        true
    }

    /// Whether `literal` is an object literal with a spread whose value may
    /// hold a property `name` that the literal's type does not list
    /// ([`spread_may_hold`]).
    fn spread_of_literal_holds(&mut self, literal: Node, name: &str) -> bool {
        let ast = self.ast;
        literal.kind(ast) == SyntaxKind::ObjectLiteralExpression
            && literal
                .properties(ast)
                .iter()
                .any(|property| property.kind(ast) == SyntaxKind::SpreadAssignment)
            && spread_may_hold(self.checker, ast, &mut self.spread_names, literal, name)
    }

    /// The object literal among `values` whose spread may hold a property
    /// `name` that its type does not list, which TypeScript folds into the
    /// type beside it that does (row `spread-normalized-member`). None where
    /// a cast states a type of it. (One that a variable holds is row
    /// `optional-member-width`'s, at the join.)
    fn unlisted_spread(&mut self, values: &[Operand], name: &str) -> Option<Node> {
        let listed = port_text(name);
        values.iter().find_map(|value| {
            let Operand::Literal {
                node,
                stated: false,
            } = *value
            else {
                return None;
            };
            let ty = recorded_type(self.checker, node)?;
            (!self.lists(ty, &listed) && self.spread_of_literal_holds(node, name)).then_some(node)
        })
    }

    /// The values that the receiver `receiver` of an access gives, where it
    /// is an expression that may join several: none of a variable, a call or
    /// `this`, nor of what is read off one, whose value is of its type.
    fn joined(&mut self, receiver: Node) -> Option<Rc<Vec<Operand>>> {
        let ast = self.ast;
        // The accesses from the receiver down to one known or to what the
        // chain starts at.
        let mut accesses = Vec::new();
        let mut at = through_marks(ast, receiver);
        let mut values = loop {
            if let Some(known) = self.joined.get(&at) {
                break known.clone();
            }
            match at.kind(ast) {
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                    accesses.push(at);
                    at = through_marks(ast, at.expression(ast));
                }
                SyntaxKind::ConditionalExpression
                | SyntaxKind::BinaryExpression
                | SyntaxKind::ObjectLiteralExpression
                | SyntaxKind::ArrayLiteralExpression
                | SyntaxKind::AsExpression
                | SyntaxKind::TypeAssertionExpression => {
                    let values = Rc::new(operands::of_expression(self.checker, ast, at));
                    self.joined.insert(at, Some(Rc::clone(&values)));
                    break Some(values);
                }
                _ => break None,
            }
        };
        for access in accesses.into_iter().rev() {
            values = values
                .zip(operands::step_read(ast, access))
                .map(|(of, step)| {
                    Rc::new(operands::read_of(self.checker, ast, &of, &[step], None))
                });
            self.joined.insert(access, values.clone());
        }
        values
    }

    /// Adds the error of the read at `at` of the member `name` off a value
    /// that may be `literal` ([`Self::unlisted_spread`]).
    fn spread_normalized(&mut self, at: Node, name: &str, literal: Node) {
        let name = shortened(name);
        self.found.push(Found {
            at,
            rule: Rule::SpreadNormalized,
            message: format!(
                "TypeScript types `{name}` by the type beside an object literal that does not list it, but the value may be that literal, whose spread may hold a `{name}` of any type"
            ),
            literal: Some(literal),
            through: Vec::new(),
        });
    }

    /// The type of one of `values` that may hold a property `name`: any but
    /// an object literal written with neither the property nor a spread.
    fn may_hold(&mut self, values: &mut Values, name: &str) -> Option<TypeId> {
        let values = self.values(values);
        let listed = port_text(name);
        values.iter().find_map(|value| match *value {
            Operand::Typed { ty, .. } => Some(ty),
            Operand::Literal { node, .. } => {
                let ty = recorded_type(self.checker, node)?;
                let spreads = self.spread_of_literal_holds(node, name);
                (spreads || self.lists(ty, &listed)).then_some(ty)
            }
        })
    }

    /// Whether TypeScript narrows the property `element` reads of a value
    /// of `receiver` to no `undefined`, after a write of it.
    fn is_element_narrowed(&mut self, element: &Element, receiver: TypeId) -> bool {
        let Some(name) = element.name else {
            return false;
        };
        let declared = self
            .checker
            .get_type_of_destructured_property(receiver, name);
        if declared.is_nil() || self.checker.is_error_type(declared) {
            return false;
        }
        let narrowed = self
            .checker
            .get_flow_type_of_destructuring(element.node, declared);
        self.is_narrowed_to_present(narrowed)
    }

    /// The rule and message of a defaulted element by the key `name` (of
    /// the type `key`, whose literals are `names`) of a value of
    /// `receiver`, an object literal's type, which TypeScript types by the
    /// default alone where JavaScript may find a property.
    fn defaulted(
        &mut self,
        root: Node,
        name: Node,
        receiver: TypeId,
        key: TypeId,
        names: &[String],
    ) -> Option<(Rule, String)> {
        for text in names {
            let name = shortened(text);
            match literal_miss(
                self.checker,
                self.ast,
                &mut self.spread_names,
                receiver,
                text,
            ) {
                LiteralMiss::Spread => {
                    return Some((
                        Rule::SpreadMember,
                        format!(
                            "TypeScript types `{name}` by its default alone, as this object literal's type does not list it, but the value the literal spreads may hold a `{name}`"
                        ),
                    ));
                }
                LiteralMiss::Inherited => {
                    return Some((
                        Rule::InheritedMember,
                        format!(
                            "TypeScript types `{name}` by its default alone, as this object literal's type does not list it, but JavaScript reads the `{name}` every object inherits from `Object.prototype`"
                        ),
                    ));
                }
                LiteralMiss::Present | LiteralMiss::Missing => {}
            }
        }
        if self.checker.is_generic_index_type(key)
            || self.checker.is_error_type(key)
            || !self
                .checker
                .ty(receiver)
                .object_flags
                .intersects(ObjectFlags::OBJECT_LITERAL)
        {
            return None;
        }
        let literal = TypeFlags::STRING_LITERAL | TypeFlags::NUMBER_LITERAL;
        let unread = union_members(self.checker, key)
            .into_iter()
            .filter(|member| !self.checker.ty(*member).flags.intersects(literal))
            .collect::<Vec<_>>()
            .into_iter()
            .find(|member| {
                self.checker
                    .get_applicable_index_info(receiver, *member)
                    .is_nil()
            })?;
        let text = quoted_source(self.ast, root, name);
        let ty = shortened(&self.checker.type_to_string(unread));
        Some((
            Rule::ComputedKey,
            format!(
                "TypeScript types `{text}` by its default alone, as no index signature of this object literal reads a key of the type `{ty}`, but the literal may have the property the key names"
            ),
        ))
    }
}

impl Made {
    /// The first of the literals of `verdict` that is none of these.
    fn first_not_made(
        &mut self,
        checker: &Checker<'_>,
        ast: &Ast,
        verdict: &Verdict,
    ) -> Option<Node> {
        verdict
            .literals
            .iter()
            .copied()
            .find(|literal| !self.has(checker, ast, *literal))
    }
}

/// Whether the access `node` is written and not read, or removed: the
/// target of `=`, of a destructuring (its rest too, which the pin's
/// `accessKind` counts as read) or of a loop's head, or the operand of
/// `delete`, through parentheses, `!` and casts.
fn is_written_only(ast: &Ast, node: Node) -> bool {
    let mut at = node;
    let mut parent = node.parent(ast);
    // Whether `at` is no more the access but the pattern it is a target in.
    let mut in_pattern = false;
    loop {
        match parent.kind(ast) {
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::AsExpression
            | SyntaxKind::TypeAssertionExpression
            | SyntaxKind::SatisfiesExpression => {}
            SyntaxKind::SpreadElement
            | SyntaxKind::SpreadAssignment
            | SyntaxKind::ArrayLiteralExpression
            | SyntaxKind::ObjectLiteralExpression => in_pattern = true,
            SyntaxKind::PropertyAssignment if parent.initializer(ast) == at => in_pattern = true,
            _ => break,
        }
        at = parent;
        parent = parent.parent(ast);
    }
    (parent.kind(ast) == SyntaxKind::DeleteExpression && !in_pattern)
        || crate::ast::is_write_only_access(ast, at)
}

/// `node` without the parentheses, `!` and `satisfies` around it.
fn through_marks(ast: &Ast, node: Node) -> Node {
    let mut at = node;
    while matches!(
        at.kind(ast),
        SyntaxKind::ParenthesizedExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::SatisfiesExpression
    ) {
        at = at.expression(ast);
    }
    at
}

/// The expression whose values the loop declares `declaration` of.
fn iterated_by(ast: &Ast, declaration: Node) -> Option<Node> {
    let statement = declaration.parent(ast).parent(ast);
    (statement.is_some() && statement.kind(ast) == SyntaxKind::ForOfStatement)
        .then(|| statement.expression(ast))
}

fn is_binding_pattern(ast: &Ast, node: Node) -> bool {
    node.is_some()
        && matches!(
            node.kind(ast),
            SyntaxKind::ObjectBindingPattern | SyntaxKind::ArrayBindingPattern
        )
}

fn is_assignment_pattern(ast: &Ast, node: Node) -> bool {
    node.is_some()
        && matches!(
            node.kind(ast),
            SyntaxKind::ObjectLiteralExpression | SyntaxKind::ArrayLiteralExpression
        )
}

/// The elements of the binding pattern `pattern` by their places, `None`
/// of an omitted one; a rest element reads no property by a name.
fn binding_elements(ast: &Ast, pattern: Node) -> Vec<Option<Element>> {
    let object = pattern.kind(ast) == SyntaxKind::ObjectBindingPattern;
    pattern
        .elements(ast)
        .iter()
        .map(|node| {
            let target = node.name(ast);
            if target.is_nil() {
                return None;
            }
            let rest = node.dot_dot_dot_token(ast).is_some();
            Some(Element {
                node,
                name: (object && !rest).then(|| node.property_name_or_name(ast)),
                target,
                default: Some(node.initializer(ast)).filter(|node| node.is_some()),
            })
        })
        .collect()
}

/// The elements of the assignment pattern `pattern` by their places,
/// `None` of an omitted or a rest one.
fn assignment_elements(ast: &Ast, pattern: Node) -> Vec<Option<Element>> {
    // A target and its default, `target = default`.
    let split = |value: Node| {
        if value.kind(ast) == SyntaxKind::BinaryExpression
            && value.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
        {
            (value.left(ast), Some(value.right(ast)))
        } else {
            (value, None)
        }
    };
    if pattern.kind(ast) == SyntaxKind::ArrayLiteralExpression {
        return pattern
            .elements(ast)
            .iter()
            .map(|node| {
                if matches!(
                    node.kind(ast),
                    SyntaxKind::OmittedExpression | SyntaxKind::SpreadElement
                ) {
                    return None;
                }
                let (target, default) = split(node);
                Some(Element {
                    node,
                    name: None,
                    target: crate::prelude::skip_parentheses(ast, target),
                    default,
                })
            })
            .collect();
    }
    pattern
        .properties(ast)
        .iter()
        .map(|node| match node.kind(ast) {
            SyntaxKind::PropertyAssignment => {
                let (target, default) = split(node.initializer(ast));
                Some(Element {
                    node,
                    name: Some(node.name(ast)),
                    target: crate::prelude::skip_parentheses(ast, target),
                    default,
                })
            }
            SyntaxKind::ShorthandPropertyAssignment => Some(Element {
                node,
                name: Some(node.name(ast)),
                target: node.name(ast),
                default: Some(node.object_assignment_initializer(ast))
                    .filter(|node| node.is_some()),
            }),
            _ => None,
        })
        .collect()
}
