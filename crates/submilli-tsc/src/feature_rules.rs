//! The forms of the Cargo features (`docs/divergences.md` §3) that only the
//! checker tells, rules of the layer after the check (D-231; PRF-013,
//! D-856), which only add their errors in `submilli` mode. A form of a
//! feature that is off is an error of the feature's code, with the gate's
//! note that this build has the feature off and the row's repair; a form of
//! a feature that is on is let through, its token given to the gate
//! ([`crate::gate::Gate::add_lifted`]) so that the lowering's refusal of it
//! says the runtime does not run it yet (D-859), as the gate's own forms'.
//!
//! - **`intersections`** (O-50, STC0056): a written intersection type the
//!   checker types as an intersection with a member that is no object type
//!   (`string & { __brand: "Id" }`, `T & U` of type parameters), or as a
//!   union of such (`("on" | "off") & { __brand: "S" }`, distributed), at
//!   the outermost such type; one of object types alone is one object type,
//!   lowered without the feature. An intersection the checker makes of no
//!   written one (`NonNullable<T>` of the prelude) is lowered (D-866).
//! - **`enum-forms`** (O-66, STC0057): an enum of number and string members
//!   by the checker's values (the lowering's criterion, `is_mixed_enum`),
//!   once, at the name of its first declaration, which its refusal holds;
//!   and a reverse mapping, an element access of an enum's object by a key
//!   of a number type or of a numeric name that names no member (`E[0]`,
//!   `E[E.A]`, `E[e]` of an `e: E`, `E["0"]`), at the
//!   access: its refusal at the enum's name (`the enum E as a value`) is
//!   covered where this error is at the access around it.
//! - **`class-values`** (O-64, STC0058): a class of the script or of a
//!   package read as a value (`const K = C`, `f(C)`, `[C]`, `typeof C` as
//!   an operand), at the read: not where it is used by its name (the
//!   callee of `new` or of a call (the pin's TS2348), the receiver of a
//!   member, the right operand of `instanceof`, a class's heritage,
//!   through parentheses and `!`; an exported class read in its module is
//!   the export's), and
//!   not a class of the prelude, whose value INT-071 lowers where its place
//!   takes it (D-866); and a type query (`typeof C`, `typeof k` of a `k`
//!   that holds a class) whose type holds a class's constructor type,
//!   where the type it is written in holds it too (`InstanceType<typeof
//!   C>` does not), at the query. PRF-001's gate rejects the written
//!   construct signatures and constructor types (STC0051).
//! - **`tuple-rest`** (O-65, STC0059): a written reference with type
//!   arguments whose type the checker makes a tuple of a rest element by
//!   instantiation (`Parameters<typeof f>` of a function with a rest
//!   parameter), where the type it is written in holds it (`Parameters<
//!   typeof f>[0]` does not), at the outermost of nested ones; not one of
//!   an alias whose own type is such a tuple, nor one whose type arguments
//!   write a rest tuple, whose written tuple is the gate's (STC0052). A rest tuple of no written reference (a value's inferred
//!   type, an instance of a generic declaration that binds a variadic
//!   element to an array) stays the lowering's refusal of the row, with
//!   its note (D-866).
//!
//! - **`record-keys`** (O-46, STC0090): a written reference of the prelude's
//!   `Record` type, itself, through an alias or as a homomorphic mapped
//!   type of it (`Partial<Record<K, V>>` by an alias), whose key rests on a
//!   type parameter (`Record<K, number>`, `Record<keyof T, V>`), at the
//!   outermost of nested ones; not in an alias's or an interface's
//!   declaration by its own type parameter, which each use resolves.
//!
//! - **`intrinsic-values`** (O-97, STC0024; PRF-009): `JSON.parse`,
//!   `JSON.stringify`, `assert` or `BigInt.fromString` read as a value, at
//!   the read: not the callee of a call (through parentheses and `!`).
//!
//! Each skips a form the pin reports an error within (that error is the
//! form's), and each walk asks the checker once per node; a type's parts
//! are walked within [`crate::type_parts::holds_part`]'s bound, and a type
//! past it is taken as holding none (no error: the lowering's refusal, if
//! any, stays).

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
use submilli_front_end::Span;
use submilli_front_end::compiler_error::CompilerFailure;

use crate::ast::{Ast, skip_parentheses};
use crate::diagnostic::{Diagnostic, Stc};
use crate::features::{Feature, Features};
use crate::global_scope::{GlobalScope, LIBRARY_DIRECTORY};
use crate::namespace_rules::global_value;
use crate::prelude::{
    Checker, ElementFlags, LiteralValue, Node, ObjectFlags, SymbolFlags, SymbolId, SyntaxKind,
    TypeData, TypeFlags, TypeId,
};
use crate::program::{CheckerPool, Program};
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::Files;
use crate::span_sets::Inners;

/// What the rules give: the errors of the forms of features that are off,
/// the tokens of those of features that are on, and what the reported
/// forms make.
pub(crate) struct Findings {
    pub(crate) diagnostics: Vec<Diagnostic>,
    pub(crate) lifted: Vec<(Feature, Span)>,
    pub(crate) made: Made,
}

/// What the forms the rules reported make, which the lowering's covering
/// reads (D-867): a refusal far from the form, of a type that holds what
/// it made (a function's inferred result, a use of an alias), is the
/// form's error's.
#[derive(Clone, Debug, Default)]
pub(crate) struct Made {
    /// The classes whose constructor type a reported read or type query
    /// holds (row `class-values`).
    pub(crate) classes: FxHashSet<SymbolId>,
    /// The tuples of a rest element a reported reference is (row
    /// `tuple-rest`).
    pub(crate) rest_tuples: FxHashSet<TypeId>,
    /// Row `any-ban`'s errors inside a construct the syntax gate rejected,
    /// which stand for no diagnostic (`any_rules::Found::hidden`): a use of a
    /// `var x: any` is that `any`'s, as one of a `let`'s is (I-761).
    pub(crate) hidden_anys: Vec<Diagnostic>,
    /// The reads in a pattern's defaults that are not sound (rows
    /// `circular-pattern-read` and `any-ban`), whose errors cover their
    /// refusals.
    pub(crate) circular_reads: crate::pattern_rules::CircularReads,
}

/// A form found in a file: its range, its rule, the node its error is at
/// and the node of its token.
struct Placed {
    start: i32,
    end: i32,
    rule: Rule,
    at: Node,
    token: Node,
}

/// A rule of the module.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Rule {
    Intersection,
    MixedEnum,
    ReverseMapping,
    ClassValue,
    ConstructorType,
    TupleRest,
    RecordKey,
    IntrinsicValue,
}

impl Rule {
    const ALL: [Rule; 8] = [
        Rule::Intersection,
        Rule::MixedEnum,
        Rule::ReverseMapping,
        Rule::ClassValue,
        Rule::ConstructorType,
        Rule::TupleRest,
        Rule::RecordKey,
        Rule::IntrinsicValue,
    ];

    const fn feature(self) -> Feature {
        match self {
            Rule::Intersection => Feature::Intersections,
            Rule::MixedEnum | Rule::ReverseMapping => Feature::EnumForms,
            Rule::ClassValue | Rule::ConstructorType => Feature::ClassValues,
            Rule::TupleRest => Feature::TupleRest,
            Rule::RecordKey => Feature::RecordKeys,
            Rule::IntrinsicValue => Feature::IntrinsicValues,
        }
    }

    const fn code(self) -> Stc {
        match self {
            Rule::Intersection => Stc::Intersections,
            Rule::MixedEnum | Rule::ReverseMapping => Stc::EnumForms,
            Rule::ClassValue | Rule::ConstructorType => Stc::ClassValues,
            Rule::TupleRest => Stc::InstantiatedTupleRest,
            Rule::RecordKey => Stc::RecordKeys,
            Rule::IntrinsicValue => Stc::IntrinsicAsValue,
        }
    }

    const fn message(self) -> &'static str {
        match self {
            Rule::Intersection => {
                "Intersections of types that are not all object types are deferred in this language profile."
            }
            Rule::MixedEnum => {
                "Enums of number and string members are deferred in this language profile."
            }
            Rule::ReverseMapping => {
                "Reverse mappings of enums are deferred in this language profile."
            }
            Rule::ClassValue => "Classes read as values are deferred in this language profile.",
            Rule::ConstructorType => {
                "Construct signatures and constructor types are deferred in this language profile."
            }
            Rule::TupleRest => {
                "Rest elements in tuple types are deferred in this language profile."
            }
            Rule::RecordKey => {
                "`Record` keys that rest on a type parameter are deferred in this language profile."
            }
            Rule::IntrinsicValue => {
                "Compiler intrinsics read as values are deferred in this language profile."
            }
        }
    }

    const fn repair(self) -> &'static str {
        match self {
            Rule::Intersection => {
                "write one object type of the members of both, or keep a branded value in an object (`{ id: string }`)"
            }
            Rule::MixedEnum => "give every member a number, or every member a string",
            Rule::ReverseMapping => {
                "read a member by its name (`E.A`), or keep a `Map` from the values to their names"
            }
            Rule::ClassValue => {
                "pass a factory function (`() => new C()`), or use the class by its name (`new C()`, `C.member`)"
            }
            Rule::ConstructorType => "pass a factory function",
            Rule::TupleRest => "use an object with an array field",
            Rule::RecordKey => {
                "write a key type the declaration knows (`string`, `number`, a union of literals), or use a `Map<K, V>`"
            }
            Rule::IntrinsicValue => {
                "call it directly, or pass a function that calls it (`(text) => JSON.parse(text)`)"
            }
        }
    }
}

/// A form found: its rule, the node its error is at, and the node of its
/// token where its feature is on (what the lowering's refusal holds).
struct Found {
    rule: Rule,
    at: Node,
    token: Node,
}

/// The errors and tokens of the forms of the features in the caller's
/// sources, in the caller's order and by position in each, with
/// `features` on; none where the pin reports an error (`pin_errors`)
/// within the form's node, and no rest tuple a reference makes of a
/// written one the gate rejected (`gate_errors`).
///
/// # Errors
///
/// An internal failure when a form's range is outside its file.
pub(crate) fn check(
    program: &Program,
    pool: &mut CheckerPool<'_>,
    files: &Files<'_>,
    scope: &GlobalScope<'_>,
    features: Features,
    pin_errors: &Inners,
    gate_errors: &Inners,
) -> Result<Findings, CompilerFailure> {
    let mut findings = Findings {
        diagnostics: Vec::new(),
        lifted: Vec::new(),
        made: Made::default(),
    };
    // (A feature that is on and that the lowering lowers needs no token.)
    let active: Vec<Rule> = Rule::ALL
        .into_iter()
        .filter(|rule| !features.has(rule.feature()) || !crate::gate::is_lowered(rule.feature()))
        .collect();
    // (No build reaches it yet: some features of these rules lower none of
    // their forms, so with any set another rule is active. It saves the
    // walk once every feature lowers.)
    if active.is_empty() {
        return Ok(findings);
    }
    let ast = program.ast();
    let prelude: FxHashSet<Node> = scope
        .files()
        .iter()
        .enumerate()
        .filter(|(index, _)| !scope.is_package_file(*index))
        .filter_map(|(_, file)| {
            let path = format!("{LIBRARY_DIRECTORY}/{}", file.name);
            let file = crate::program::get_source_file(program, &path);
            // (A defence: every file the scope renders is a source file of
            // the program, `global_scope`.)
            file.is_some().then_some(file)
        })
        .collect();
    let checker = pool.checker();
    checker.begin_query();
    let intrinsics = if active.contains(&Rule::IntrinsicValue) {
        intrinsics(checker)
    } else {
        Vec::new()
    };
    let mut rules = Rules {
        checker,
        ast,
        files,
        gate_errors,
        active,
        prelude,
        intrinsics,
        enums: FxHashMap::default(),
        classes: FxHashMap::default(),
        holds: FxHashMap::default(),
    };
    for root in files.roots() {
        let mut found: Vec<Placed> = Vec::new();
        // An explicit stack: a source nests as deep as the parser allows.
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
            let Some(Found { rule, at, token }) = rules.found(node) else {
                continue;
            };
            let start = get_token_pos_of_node(ast, at, root, false);
            if pin_errors.any_within(files.span(root, start, at.end(ast))?) {
                continue;
            }
            found.push(Placed {
                start,
                end: at.end(ast),
                rule,
                at,
                token,
            });
        }
        found.sort_unstable_by_key(|placed| (placed.start, placed.end, placed.rule));
        for Placed {
            start,
            end,
            rule,
            at,
            token,
        } in found
        {
            let feature = rule.feature();
            if features.has(feature) {
                let start = get_token_pos_of_node(ast, token, root, false);
                findings
                    .lifted
                    .push((feature, files.span(root, start, token.end(ast))?));
                continue;
            }
            rules.note_made(rule, at, &mut findings.made);
            let mut diagnostic =
                Diagnostic::stc(rule.code(), files.span(root, start, end)?, rule.message());
            if rule == Rule::TupleRest {
                let text = crate::quoting::quoted_source(ast, root, at);
                diagnostic = diagnostic.with_note(format!(
                    "the checker makes `{text}` a tuple of a rest element by instantiation"
                ));
            }
            findings.diagnostics.push(
                diagnostic
                    .with_note(crate::gate::feature_off_note(feature))
                    .with_note(rule.repair()),
            );
        }
    }
    Ok(findings)
}

/// The rules' state over one program.
struct Rules<'r, 'c, 'a> {
    checker: &'r mut Checker<'c>,
    ast: &'a Ast,
    files: &'r Files<'a>,
    /// The spans of the syntax gate's errors.
    gate_errors: &'r Inners,
    /// The rules to run: of the features off, and of those on whose
    /// construct the lowering refuses.
    active: Vec<Rule>,
    /// The syntax trees of the prelude's rendered files.
    prelude: FxHashSet<Node>,
    /// The compiler's intrinsics (`intrinsics`), where their rule runs.
    intrinsics: Vec<SymbolId>,
    /// The enums asked about, by symbol, each once: the declaration its
    /// error is at (its first in the caller's files), or none where it is
    /// of one kind of member.
    enums: FxHashMap<SymbolId, Option<Node>>,
    /// The classes asked about, by symbol: whether one is the script's or
    /// a package's (not the prelude's).
    classes: FxHashMap<SymbolId, bool>,
    /// The types asked about, by the rule that asks: whether one holds
    /// a part of the rule's (`None`: past the walk's bound).
    holds: FxHashMap<(Rule, TypeId), Option<bool>>,
}

impl Rules<'_, '_, '_> {
    /// The form at `node`, if any.
    fn found(&mut self, node: Node) -> Option<Found> {
        let ast = self.ast;
        let rule = match node.kind(ast) {
            // (Two rules ask of a type reference, neither of the other's.)
            SyntaxKind::TypeReference
                if self.active.contains(&Rule::RecordKey) && self.is_record_key(node) =>
            {
                Rule::RecordKey
            }
            // (A read of an intrinsic is none of a class or an enum.)
            SyntaxKind::Identifier
            | SyntaxKind::PropertyAccessExpression
            | SyntaxKind::ElementAccessExpression
                if self.active.contains(&Rule::IntrinsicValue) && self.is_intrinsic_value(node) =>
            {
                Rule::IntrinsicValue
            }
            SyntaxKind::IntersectionType => Rule::Intersection,
            SyntaxKind::EnumDeclaration => Rule::MixedEnum,
            SyntaxKind::ElementAccessExpression => Rule::ReverseMapping,
            SyntaxKind::Identifier | SyntaxKind::PropertyAccessExpression => Rule::ClassValue,
            SyntaxKind::TypeQuery => Rule::ConstructorType,
            SyntaxKind::TypeReference => Rule::TupleRest,
            _ => return None,
        };
        if !self.active.contains(&rule) {
            return None;
        }
        let at = match rule {
            Rule::Intersection => self.is_intersection(node).then_some(node),
            Rule::MixedEnum => self.mixed_enum(node).map(|first| first.name(ast)),
            Rule::ReverseMapping => self.is_reverse_mapping(node).then_some(node),
            Rule::ClassValue => self.is_class_value(node).then_some(node),
            Rule::ConstructorType => self.is_constructor_type(node).then_some(node),
            Rule::TupleRest => self.is_tuple_rest(node).then_some(node),
            Rule::RecordKey | Rule::IntrinsicValue => Some(node),
        }?;
        // (A reverse mapping's refusal is at the enum's name, its receiver.)
        let token = match rule {
            Rule::ReverseMapping => skip_parentheses(ast, node.expression(ast)),
            _ => at,
        };
        Some(Found { rule, at, token })
    }

    /// Whether the intersection type `node` is typed as an intersection
    /// with a member that is no object type, and is not a member of an
    /// intersection type that is (the outermost).
    fn is_intersection(&mut self, node: Node) -> bool {
        let ast = self.ast;
        if !self.is_unobject_intersection(node) {
            return false;
        }
        let mut outer = node.parent(ast);
        while outer.kind(ast) == SyntaxKind::ParenthesizedType {
            outer = outer.parent(ast);
        }
        !(outer.kind(ast) == SyntaxKind::IntersectionType && self.is_unobject_intersection(outer))
    }

    /// Whether the checker types the type node `node` as an intersection
    /// with a member that is no object type, or as a union of one: the
    /// checker distributes an intersection over a union member (`("on" |
    /// "off") & { __brand: "S" }` is `("on" & { __brand: "S" }) | ("off" &
    /// { __brand: "S" })`, `E & { t: 1 }` of an enum `E` of literal
    /// members, `boolean & { t: 1 }`).
    fn is_unobject_intersection(&mut self, node: Node) -> bool {
        let ty = self.checker.get_type_from_type_node(node);
        let checker = &*self.checker;
        if checker.ty(ty).flags.intersects(TypeFlags::UNION) {
            return checker
                .ty(ty)
                .data
                .as_union_or_intersection_type()
                .is_some_and(|data| {
                    data.types
                        .iter()
                        .any(|member| is_unobject_intersection_type(checker, *member))
                });
        }
        is_unobject_intersection_type(checker, ty)
    }

    /// The first declaration in the caller's files of the enum the
    /// declaration `node` declares, where `node` is it and the enum is of
    /// number and string members.
    fn mixed_enum(&mut self, node: Node) -> Option<Node> {
        let symbol = self.checker.get_symbol_of_declaration_exported(node);
        // (A defence: the binder gives every enum declaration a symbol.)
        if symbol.is_nil() {
            return None;
        }
        let first = match self.enums.get(&symbol) {
            Some(first) => *first,
            None => {
                let ast = self.ast;
                let files = self.files;
                let declarations: Vec<Node> = self
                    .checker
                    .sym(symbol)
                    .declarations
                    .iter()
                    .copied()
                    // (Of the caller's files, a defence: the prelude and
                    // the packages declare no enum the caller's merges
                    // with.)
                    .filter(|declaration| {
                        declaration.kind(ast) == SyntaxKind::EnumDeclaration
                            && files
                                .is_source(crate::ast::get_source_file_of_node(ast, *declaration))
                    })
                    .collect();
                let first = declarations.first().copied().filter(|_| {
                    crate::enum_values::is_mixed_enum(ast, self.checker, &declarations)
                });
                self.enums.insert(symbol, first);
                first
            }
        };
        first.filter(|first| *first == node)
    }

    /// Whether the element access `node` reads an enum's object by a key
    /// of a number type that names no member: a reverse mapping.
    fn is_reverse_mapping(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let key = node.argument_expression(ast);
        // (A defence: an element access of no key is a syntax error, and a
        // program of one is checked by no rule of the layer.)
        if key.is_nil() {
            return false;
        }
        let facts = self.checker.typed_facts();
        let names_no_member = facts
            .expression(node)
            .is_some_and(|access| access.symbol.is_none());
        let key_type = facts
            .expression(skip_parentheses(ast, key))
            .map(|facts| facts.ty);
        let receiver = facts
            .expression(skip_parentheses(ast, node.expression(ast)))
            .and_then(|facts| facts.symbol);
        let (true, Some(key_type), Some(receiver)) = (names_no_member, key_type, receiver) else {
            return false;
        };
        let receiver = self.target(receiver);
        self.checker
            .sym(receiver)
            .flags
            .intersects(SymbolFlags::ENUM)
            && is_number_like(self.checker, key_type)
    }

    /// Whether the identifier or the property access `node` reads a class
    /// of the script or of a package as a value, not by its name.
    fn is_class_value(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let parent = node.parent(ast);
        if matches!(
            parent.kind(ast),
            SyntaxKind::TypeQuery | SyntaxKind::QualifiedName
        ) {
            return false;
        }
        let Some(symbol) = self
            .checker
            .typed_facts()
            .expression(node)
            .and_then(|facts| facts.symbol)
        else {
            return false;
        };
        let symbol = self.target(symbol);
        if !self
            .checker
            .sym(symbol)
            .flags
            .intersects(SymbolFlags::CLASS)
        {
            return false;
        }
        !is_by_name(ast, node) && self.is_own_class(symbol)
    }

    /// Whether the identifier or the access `node` reads a compiler
    /// intrinsic as a value: not as the callee of a call.
    fn is_intrinsic_value(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let is_intrinsic = self
            .checker
            .typed_facts()
            .expression(node)
            .and_then(|facts| facts.symbol)
            .is_some_and(|symbol| self.intrinsics.contains(&symbol));
        if !is_intrinsic {
            return false;
        }
        let (inner, outer) = wrapped(ast, node);
        !(outer.kind(ast) == SyntaxKind::CallExpression && outer.expression(ast) == inner)
    }

    /// Whether the class `symbol` is the script's or a package's: it has a
    /// declaration outside the prelude's files.
    fn is_own_class(&mut self, symbol: SymbolId) -> bool {
        if let Some(own) = self.classes.get(&symbol) {
            return *own;
        }
        let ast = self.ast;
        let own = self
            .checker
            .sym(symbol)
            .declarations
            .iter()
            .any(|declaration| {
                !self
                    .prelude
                    .contains(&crate::ast::get_source_file_of_node(ast, *declaration))
            });
        self.classes.insert(symbol, own);
        own
    }

    /// Whether the type query `node` is of a type that holds a class's
    /// constructor type, as the type it is written in does.
    fn is_constructor_type(&mut self, node: Node) -> bool {
        self.holds(Rule::ConstructorType, node)
            && self.holds(Rule::ConstructorType, outermost_type(self.ast, node))
    }

    /// Whether the type reference `node`, of type arguments, is of a tuple
    /// of a rest element that its instantiation makes (its alias's own
    /// type is none), and the type it is written in holds one.
    fn is_tuple_rest(&mut self, node: Node) -> bool {
        if !self.is_rest_reference(node) {
            return false;
        }
        // (Of nested ones, `Readonly<Parameters<typeof f>>`, the outermost:
        // its nearest enclosing reference, where it is one.)
        let ast = self.ast;
        let mut outer = node.parent(ast);
        while !outer.is_nil() && crate::ast::is_type_node(ast, outer) {
            if outer.kind(ast) == SyntaxKind::TypeReference {
                return !self.is_rest_reference(outer);
            }
            outer = outer.parent(ast);
        }
        true
    }

    /// [`Self::is_tuple_rest`] of `node` alone, whatever encloses it; not
    /// one whose type arguments write a rest tuple the gate rejected
    /// (STC0052: `Readonly<[number, ...number[]]>`, that error's).
    fn is_rest_reference(&mut self, node: Node) -> bool {
        let ast = self.ast;
        if node.type_arguments(ast).is_empty() {
            return false;
        }
        let ty = self.checker.get_type_from_type_node(node);
        if !is_rest_tuple(self.checker, ty) {
            return false;
        }
        let declared = self
            .checker
            .ty(ty)
            .alias
            .as_ref()
            .map(|alias| alias.symbol)
            .map(|alias| self.checker.get_declared_type_of_symbol_exported(alias));
        if declared.is_some_and(|declared| is_rest_tuple(self.checker, declared)) {
            return false;
        }
        if !self.holds(Rule::TupleRest, outermost_type(ast, node)) {
            return false;
        }
        let root = crate::ast::get_source_file_of_node(ast, node);
        let start = get_token_pos_of_node(ast, node, root, false);
        // (A range outside its file is the walk's internal failure, at the
        // reference's error.)
        !self
            .files
            .span(root, start, node.end(ast))
            .is_ok_and(|span| self.gate_errors.any_within(span))
    }

    /// Whether the type reference `node` is of the prelude's `Record` of a
    /// key that rests on a type parameter, and no reference around it is.
    fn is_record_key(&mut self, node: Node) -> bool {
        if !self.is_generic_record(node) {
            return false;
        }
        let ast = self.ast;
        let mut outer = node.parent(ast);
        while !outer.is_nil() && crate::ast::is_type_node(ast, outer) {
            if outer.kind(ast) == SyntaxKind::TypeReference && self.is_generic_record(outer) {
                return false;
            }
            outer = outer.parent(ast);
        }
        true
    }

    /// [`Self::is_record_key`] of `node` alone, whatever encloses it.
    fn is_generic_record(&mut self, node: Node) -> bool {
        let mut ty = self.checker.get_type_from_type_node(node);
        let mut seen: FxHashSet<TypeId> = FxHashSet::default();
        while self
            .checker
            .ty(ty)
            .object_flags
            .intersects(ObjectFlags::MAPPED)
            && seen.insert(ty)
        {
            if self.is_record(ty) {
                let key = self.checker.get_constraint_type_from_mapped_type(ty);
                return self.rests_on_a_type_parameter(key);
            }
            // (`Partial<Record<K, V>>`: the type its keys are of.)
            let modifiers = self.checker.get_modifiers_type_from_mapped_type(ty);
            if modifiers.is_nil() {
                return false;
            }
            ty = modifiers;
        }
        false
    }

    /// Whether the mapped type `ty` is one of the prelude's `Record`: its
    /// declaration is that alias's.
    fn is_record(&mut self, ty: TypeId) -> bool {
        let ast = self.ast;
        let symbol = self.checker.ty(ty).symbol;
        if symbol.is_nil() {
            return false;
        }
        self.checker
            .sym(symbol)
            .declarations
            .iter()
            .any(|declaration| {
                let alias = declaration.parent(ast);
                alias.is_some()
                    && alias.kind(ast) == SyntaxKind::TypeAliasDeclaration
                    && crate::sources::text_of(alias.name(ast).text(ast)) == "Record"
                    && self
                        .prelude
                        .contains(&crate::ast::get_source_file_of_node(ast, alias))
            })
    }

    /// Whether the key type `key` is generic by a type parameter that no
    /// alias or interface declares: through a union's or an intersection's
    /// members, `keyof` and a template literal's types.
    fn rests_on_a_type_parameter(&mut self, key: TypeId) -> bool {
        let ast = self.ast;
        let mut seen: FxHashSet<TypeId> = FxHashSet::default();
        let mut pending = vec![key];
        while let Some(at) = pending.pop() {
            if !seen.insert(at) || !self.checker.is_generic_index_type(at) {
                continue;
            }
            let ty = self.checker.ty(at);
            match &ty.data {
                TypeData::Index(index) => pending.push(index.target),
                TypeData::TemplateLiteral(template) => pending.extend(template.types.iter()),
                TypeData::TypeParameter(_) => {
                    let symbol = ty.symbol;
                    let of_a_type = !symbol.is_nil()
                        && self
                            .checker
                            .sym(symbol)
                            .declarations
                            .iter()
                            .any(|parameter| {
                                matches!(
                                    parameter.parent(ast).kind(ast),
                                    SyntaxKind::TypeAliasDeclaration
                                        | SyntaxKind::InterfaceDeclaration
                                )
                            });
                    if !of_a_type {
                        return true;
                    }
                }
                _ if ty.flags.intersects(TypeFlags::UNION_OR_INTERSECTION) => {
                    pending.extend_from_slice(ty.types());
                }
                _ => return true,
            }
        }
        false
    }

    /// Whether the checker's type of the type node `node` holds a part of
    /// `rule`'s: a class's constructor type, or a tuple of a rest element.
    /// A type past the walk's bound holds none.
    fn holds(&mut self, rule: Rule, node: Node) -> bool {
        let ty = self.checker.get_type_from_type_node(node);
        if let Some(holds) = self.holds.get(&(rule, ty)) {
            return *holds == Some(true);
        }
        let holds = match rule {
            Rule::TupleRest => crate::type_parts::holds_part(self.checker, ty, is_rest_tuple),
            _ => crate::type_parts::holds_part(self.checker, ty, is_class_constructor),
        };
        self.holds.insert((rule, ty), holds);
        holds == Some(true)
    }

    /// Notes in `made` what the reported form of `rule` at `at` makes: the
    /// class a read is of, the classes whose constructor types a type
    /// query's type holds (within [`crate::type_parts::holds_part`]'s
    /// bound), the tuple of a rest element a reference is.
    fn note_made(&mut self, rule: Rule, at: Node, made: &mut Made) {
        match rule {
            Rule::ClassValue => {
                if let Some(symbol) = self
                    .checker
                    .typed_facts()
                    .expression(at)
                    .and_then(|facts| facts.symbol)
                {
                    let class = self.target(symbol);
                    made.classes.insert(class);
                }
            }
            Rule::ConstructorType => {
                let ty = self.checker.get_type_from_type_node(at);
                let classes = &mut made.classes;
                // (Every part asked, none taken: the walk visits them all.)
                let _ = crate::type_parts::holds_part(self.checker, ty, |checker, part| {
                    if is_class_constructor(checker, part) {
                        classes.insert(checker.ty(part).symbol);
                    }
                    false
                });
            }
            Rule::TupleRest => {
                made.rest_tuples
                    .insert(self.checker.get_type_from_type_node(at));
            }
            Rule::Intersection
            | Rule::MixedEnum
            | Rule::ReverseMapping
            | Rule::RecordKey
            | Rule::IntrinsicValue => {}
        }
    }

    /// `symbol` without the import that names it, or the local symbol of
    /// its export.
    fn target(&mut self, symbol: SymbolId) -> SymbolId {
        // (A read in its own module of an exported declaration resolves to
        // the binder's local symbol, of neither the class's nor the enum's
        // flags: the declaration's is its export symbol.)
        let symbol = self
            .checker
            .get_export_symbol_of_value_symbol_if_exported(symbol);
        if self
            .checker
            .sym(symbol)
            .flags
            .intersects(SymbolFlags::ALIAS)
        {
            self.checker.resolve_alias(symbol)
        } else {
            symbol
        }
    }
}

/// The compiler's intrinsics (row `product-intrinsics`): the members of the
/// internal file's `JSON`, its `assert` and the prelude's
/// `BigInt.fromString` (each there in `submilli` mode).
fn intrinsics(checker: &mut Checker<'_>) -> Vec<SymbolId> {
    let mut intrinsics: Vec<SymbolId> = global_value(checker, "assert").into_iter().collect();
    for (object, member) in [
        ("JSON", "parse"),
        ("JSON", "stringify"),
        ("BigInt", "fromString"),
    ] {
        let Some(object) = global_value(checker, object) else {
            continue;
        };
        let object = checker.get_type_of_symbol(object);
        let member = checker.get_property_of_type_exported(object, member);
        if !member.is_nil() {
            intrinsics.push(member);
        }
    }
    intrinsics
}

/// The expression `node` within the parentheses, `!` and instantiations
/// around it, and the node around those.
fn wrapped(ast: &Ast, node: Node) -> (Node, Node) {
    let mut inner = node;
    let mut outer = node.parent(ast);
    while matches!(
        outer.kind(ast),
        SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression
    ) || (outer.kind(ast) == SyntaxKind::ExpressionWithTypeArguments
        && outer.parent(ast).kind(ast) != SyntaxKind::HeritageClause)
    {
        inner = outer;
        outer = outer.parent(ast);
    }
    (inner, outer)
}

/// Whether the read `node` of a class is a use by its name, which the
/// lowering lowers (but `new C!()`, I-757): through parentheses, `!` and
/// type arguments (`new (G<number>)(8)`), the callee of `new`, the receiver
/// of a member, the right operand of `instanceof`, a class's heritage, an
/// `export default` (whose refusal is row `default-exports`'), or the
/// callee of a call (the pin's TS2348, whose repair is `new`).
fn is_by_name(ast: &Ast, node: Node) -> bool {
    let (inner, outer) = wrapped(ast, node);
    match outer.kind(ast) {
        SyntaxKind::NewExpression
        | SyntaxKind::CallExpression
        | SyntaxKind::PropertyAccessExpression
        | SyntaxKind::ElementAccessExpression => outer.expression(ast) == inner,
        SyntaxKind::BinaryExpression => {
            outer.operator_token(ast).kind(ast) == SyntaxKind::InstanceOfKeyword
                && outer.right(ast) == inner
        }
        SyntaxKind::ExpressionWithTypeArguments => {
            outer.parent(ast).kind(ast) == SyntaxKind::HeritageClause
        }
        SyntaxKind::ExportAssignment => true,
        _ => false,
    }
}

/// The outermost type node `node` is written in whose type holds what
/// `node`'s does (itself where its parent is no type node): not past a
/// type predicate, whose type is `boolean`, nor past a conditional type's
/// branch, the type it may be, which the checker defers where the check
/// is generic.
fn outermost_type(ast: &Ast, node: Node) -> Node {
    let mut outer = node;
    loop {
        let parent = outer.parent(ast);
        if parent.is_nil() || !crate::ast::is_type_node(ast, parent) {
            return outer;
        }
        match parent.kind(ast) {
            SyntaxKind::TypePredicate => return outer,
            SyntaxKind::ConditionalType
                if parent.true_type(ast) == outer || parent.false_type(ast) == outer =>
            {
                return outer;
            }
            _ => {}
        }
        outer = parent;
    }
}

/// Whether the checker's type `t` is an intersection with a member that is
/// no object type.
fn is_unobject_intersection_type(checker: &Checker<'_>, t: TypeId) -> bool {
    checker.ty(t).flags.intersects(TypeFlags::INTERSECTION)
        && checker
            .ty(t)
            .data
            .as_union_or_intersection_type()
            .is_some_and(|data| {
                data.types
                    .iter()
                    .any(|member| !checker.ty(*member).flags.intersects(TypeFlags::OBJECT))
            })
}

/// Whether the checker's type `t` is a class's constructor type (the
/// anonymous object type of a class's static side, `typeof C`). Shared
/// with the lowering, whose refusal of a result of such a type the rule's
/// error at the read covers.
pub(crate) fn is_class_constructor(checker: &Checker<'_>, t: TypeId) -> bool {
    let ty = checker.ty(t);
    ty.flags.intersects(TypeFlags::OBJECT)
        && ty.object_flags.intersects(ObjectFlags::ANONYMOUS)
        && !ty.symbol.is_nil()
        && checker.sym(ty.symbol).flags.intersects(SymbolFlags::CLASS)
}

/// Whether the checker's type `t` is a key a number index signature reads
/// by: a number type, a string literal of a numeric name (`"0"`, which
/// TypeScript's `isNumericLiteralName` takes), or a union of such alone
/// (an enum's type, `E`, of its members).
fn is_number_like(checker: &Checker<'_>, t: TypeId) -> bool {
    let is_number_key = |t: TypeId| {
        let ty = checker.ty(t);
        ty.flags.intersects(TypeFlags::NUMBER_LIKE)
            || matches!(
                &ty.data,
                TypeData::Literal(literal) if matches!(
                    literal.value.as_ref(),
                    Some(LiteralValue::String(value))
                        if crate::prelude::is_numeric_literal_name(&crate::sources::literal_text(value))
                )
            )
    };
    if is_number_key(t) {
        return true;
    }
    let ty = checker.ty(t);
    ty.flags.intersects(TypeFlags::UNION)
        && ty
            .data
            .as_union_or_intersection_type()
            .is_some_and(|data| data.types.iter().all(|member| is_number_key(*member)))
}

/// Whether the checker's type `t` is a tuple of a rest element.
fn is_rest_tuple(checker: &Checker<'_>, t: TypeId) -> bool {
    let target = match &checker.ty(t).data {
        TypeData::TypeReference(reference) => reference.object.target,
        TypeData::Tuple(_) => t,
        _ => return false,
    };
    match &checker.ty(target).data {
        TypeData::Tuple(tuple) => tuple
            .element_infos
            .iter()
            .any(|info| info.flags.intersects(ElementFlags::REST)),
        _ => false,
    }
}
