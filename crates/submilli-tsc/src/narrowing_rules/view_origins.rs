//! Which value of a class a test narrowed, for row
//! `narrowed-view-member-write` ([`super::view_writes`], O-195): whether a
//! member of the type of a value, an intersection, has a property that a
//! test (`"z" in c`, a guard `isZ(c)`) gave it, rather than a declaration.
//!
//! The checker's facts tell what a test did at a read: the type before it
//! (`ExpressionFacts::declared`) and after it. So a value is followed to
//! the reads it comes from ([`Origins::is_tested`]): through a variable
//! with no annotation to its initializer, an iteration's to what it
//! iterates, a pattern's to what it takes apart (past the narrowing of the
//! member it reads, [`crate::pattern_reads`]), an import's to what it names,
//! a callback's parameter to the call that runs it, a call to its receiver, its arguments and what
//! its function returns. An annotation, a cast and a declared result state
//! the type and end the way. What TypeScript types by later assignments
//! (`let x;`, `const xs = []`), and a value past [`BUDGET`], is taken as a
//! test's where some test or guard of the program makes that very type
//! ([`Origins::is_made_anywhere`]).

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

use std::rc::Rc;

use rustc_hash::{FxHashMap, FxHashSet};

use super::{is_access, parts};
use crate::ast::Ast;
use crate::pattern_reads::{destructuring, reads};
use crate::prelude::{
    Checker, Node, SignatureKind, SyntaxKind, TypeFlags, TypeId, get_this_parameter, is_class_like,
    is_const_assertion, is_function_like, is_function_like_declaration,
};
use crate::sources::{Files, port_text};

/// How many nodes and members of types one value is followed through.
const BUDGET: usize = 2048;

/// Most parts of a list a way takes: one more than it follows, so that a
/// longer one ends its budget.
const PARTS: usize = BUDGET + 1;

/// The members of the union that a type is, or it alone, and of its type
/// parameters' constraints.
#[derive(Default)]
struct Members {
    all: FxHashSet<TypeId>,
    /// Those that are intersections, in the order of the types.
    intersections: Vec<TypeId>,
}

/// The members of each type asked about.
type KnownMembers = FxHashMap<TypeId, Rc<Members>>;

/// What the values of one program ask more than once.
#[derive(Default)]
pub(super) struct Origins {
    known: Known,
    /// By a member's name: the places, each with the type followed there,
    /// that no test gives it.
    stated: FxHashMap<String, FxHashSet<(Node, TypeId)>>,
    /// The intersections that a test or a written guard of the program
    /// makes, found at the first question of them.
    made: Option<FxHashSet<TypeId>>,
    /// By a member's name: of a place that a receiver's own read goes on to
    /// alone, whether a test gives it the member.
    answers: FxHashMap<String, FxHashMap<(Node, TypeId), bool>>,
}

/// What the program's types and patterns tell, kept.
#[derive(Default)]
struct Known {
    members: KnownMembers,
    /// By an element of a variable's pattern, the type of the member it
    /// reads before a test and after it ([`Known::pattern_types`]).
    patterns: FxHashMap<Node, (TypeId, TypeId)>,
    /// The variables whose patterns are in `patterns`.
    read: FxHashSet<Node>,
    /// Of the types before a test and after it, whether the test made the
    /// type of what holds the value ([`Known::is_made`]).
    made: FxHashMap<(TypeId, TypeId), bool>,
    /// Of the type before a test and a view, the types a value of the view
    /// may be of before it ([`Known::own_views`]).
    own: FxHashMap<(TypeId, TypeId), Rc<[TypeId]>>,
}

impl Known {
    /// The types before any test and after it of the member that the
    /// pattern's element `element` reads (`const { c } = o` past `"z" in
    /// o.c`), where TypeScript narrows it.
    fn pattern_types(
        &mut self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        element: Node,
    ) -> Option<(TypeId, TypeId)> {
        let mut root = element;
        while matches!(
            root.kind(ast),
            SyntaxKind::BindingElement
                | SyntaxKind::ObjectBindingPattern
                | SyntaxKind::ArrayBindingPattern
        ) {
            root = root.parent(ast);
        }
        if self.read.insert(root)
            && let Some((pattern, value)) = destructuring(ast, root)
        {
            for read in reads(checker, ast, pattern, value) {
                self.patterns
                    .insert(read.element, (read.declared, read.narrowed));
            }
        }
        self.patterns.get(&element).copied()
    }

    /// Whether the type `after` a test has an object of its own that the
    /// type `before` it, of the members `stated`, has not.
    fn is_made(
        &mut self,
        checker: &Checker<'_>,
        types: (TypeId, TypeId),
        (stated, now): (&Members, &Members),
    ) -> bool {
        *self.made.entry(types).or_insert_with(|| {
            now.all.iter().any(|member| {
                checker
                    .ty(*member)
                    .flags
                    .intersects(TypeFlags::OBJECT | TypeFlags::INTERSECTION)
                    && !stated.all.contains(member)
            })
        })
    }

    /// Of the members `stated` of the type `before` a test: `view`, its
    /// parts, and the intersections of some of them.
    fn own_views(
        &mut self,
        checker: &Checker<'_>,
        before: TypeId,
        view: TypeId,
        stated: &Members,
    ) -> Rc<[TypeId]> {
        let key = (before, view);
        if let Some(found) = self.own.get(&key) {
            return Rc::clone(found);
        }
        let mut own = parts(checker, view);
        let parts_of_view: FxHashSet<TypeId> = own.iter().copied().collect();
        own.push(view);
        own.retain(|part| stated.all.contains(part));
        own.extend(stated.intersections.iter().copied().filter(|&member| {
            member != view
                && !parts_of_view.contains(&member)
                && parts(checker, member)
                    .iter()
                    .all(|part| parts_of_view.contains(part))
        }));
        let own: Rc<[TypeId]> = own.into();
        self.own.insert(key, Rc::clone(&own));
        own
    }
}

/// One value's way back to the reads it comes from.
struct Way<'w> {
    /// The member's name.
    name: &'w str,
    /// The places left, each an expression or a declaration with the type
    /// followed there.
    pending: Vec<(Node, TypeId)>,
    seen: FxHashSet<(Node, TypeId)>,
    /// What is left of [`BUDGET`]: a place takes one where it is noted.
    left: usize,
}

/// What one place of a way tells.
enum Told {
    /// A test gave the member.
    Tested,
    /// Nothing here did; the places it goes on to are pending.
    Goes,
    /// Nothing tells: the type may be a test's.
    Unknown,
}

impl Way<'_> {
    fn go(&mut self, at: Node, view: TypeId) {
        if at.is_some() {
            self.take(1);
            self.pending.push((at, view));
        }
    }

    /// Takes `count` of the budget; whether it was left.
    fn take(&mut self, count: usize) -> bool {
        match self.left.checked_sub(count) {
            Some(left) => {
                self.left = left;
                true
            }
            None => {
                self.left = 0;
                false
            }
        }
    }
}

/// The members of `ty` ([`Members`]).
fn members(checker: &mut Checker<'_>, known: &mut Known, ty: TypeId) -> Rc<Members> {
    if let Some(found) = known.members.get(&ty) {
        return Rc::clone(found);
    }
    let mut found = Members::default();
    let mut seen = FxHashSet::default();
    let mut pending = vec![ty];
    while let Some(ty) = pending.pop() {
        if ty.is_nil() || !seen.insert(ty) {
            continue;
        }
        let flags = checker.ty(ty).flags;
        if flags.intersects(TypeFlags::UNION) {
            pending.extend(parts(checker, ty));
            continue;
        }
        found.all.insert(ty);
        if flags.intersects(TypeFlags::INTERSECTION) {
            found.intersections.push(ty);
        }
        if flags.intersects(TypeFlags::INSTANTIABLE) {
            pending.push(checker.get_base_constraint_of_type(ty));
        }
    }
    let found = Rc::new(found);
    known.members.insert(ty, Rc::clone(&found));
    found
}

/// Whether a value of `ty` has the member `name` by its type: a property,
/// or an index signature that holds it.
fn has_member(checker: &mut Checker<'_>, ty: TypeId, name: &str) -> bool {
    let apparent = checker.get_apparent_type_exported(ty);
    !checker
        .get_property_of_type_exported(apparent, &port_text(name))
        .is_nil()
        || !checker
            .get_applicable_index_info_for_name(apparent, &port_text(name))
            .is_nil()
}

/// The type before any test and the type after it that the read `node` of
/// a variable, a property or an element has.
fn types_at(checker: &mut Checker<'_>, node: Node) -> Option<(TypeId, TypeId)> {
    let facts = checker.typed_facts().expression(node)?;
    let (after, declared, symbol) = (facts.ty, facts.declared, facts.symbol);
    let inside = facts.narrowed_inside;
    let before = match (symbol, declared) {
        (Some(symbol), _) if inside => checker.get_type_of_symbol(symbol),
        (_, Some(declared)) => declared,
        (_, None) => after,
    };
    Some((before, after))
}

/// The declaration of what the read `node` names.
fn declaration_of(checker: &mut Checker<'_>, node: Node) -> Option<Node> {
    checker
        .typed_facts()
        .expression(node)
        .and_then(|facts| facts.symbol)
        .map(|symbol| {
            // (An import's is what it names; an exported variable's name
            // has a symbol of its own in its module.)
            let symbol = checker.skip_alias_exported(symbol);
            let symbol = checker.get_export_symbol_of_value_symbol_if_exported(symbol);
            checker.sym(symbol).value_declaration
        })
}

impl Origins {
    /// Whether a test gave the member `name` to the member `view` of the
    /// type of `receiver`'s value (the module documentation).
    pub(super) fn is_tested(
        &mut self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        files: &Files<'_>,
        (receiver, view): (Node, TypeId),
        name: &str,
    ) -> bool {
        let mut way = Way {
            name,
            pending: Vec::new(),
            seen: FxHashSet::default(),
            left: BUDGET,
        };
        // The receiver's own step takes nothing of the budget, so that the
        // answer of the one place it goes on to is the same for each read.
        let told = follow(checker, ast, &mut self.known, &mut way, (receiver, view));
        way.left = BUDGET;
        let next = match (told, way.pending.as_slice()) {
            (Told::Tested, _) => return true,
            (Told::Unknown, _) => return self.is_made_anywhere(checker, ast, files, &[view]),
            (Told::Goes, &[next]) => Some(next),
            (Told::Goes, _) => None,
        };
        if let Some(next) = next
            && let Some(&known) = self
                .answers
                .get(name)
                .and_then(|answers| answers.get(&next))
        {
            return known;
        }
        let tested = self.is_way_tested(checker, ast, files, &mut way);
        if let Some(next) = next {
            self.answers
                .entry(name.to_string())
                .or_default()
                .insert(next, tested);
        }
        tested
    }

    /// Whether a place of `way`, or one it leads to, is of a type that a
    /// test gave the member.
    fn is_way_tested(
        &mut self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        files: &Files<'_>,
        way: &mut Way<'_>,
    ) -> bool {
        while let Some(place) = way.pending.pop() {
            if self
                .stated
                .get(way.name)
                .is_some_and(|stated| stated.contains(&place))
                || !way.seen.insert(place)
            {
                continue;
            }
            let told = follow(checker, ast, &mut self.known, way, place);
            if matches!(told, Told::Tested) {
                return true;
            }
            if way.left == 0 {
                // (The types left on the way, and this place's.)
                let mut views: Vec<TypeId> = way.pending.iter().map(|&(_, view)| view).collect();
                views.push(place.1);
                return self.is_made_anywhere(checker, ast, files, &views);
            }
            if matches!(told, Told::Unknown)
                && self.is_made_anywhere(checker, ast, files, &[place.1])
            {
                return true;
            }
        }
        // (Each place of the way leads to no test.)
        self.stated
            .entry(way.name.to_string())
            .or_default()
            .extend(way.seen.drain());
        false
    }

    /// Whether a read of the program has one of the intersections `views` by
    /// a test alone, or a guard's annotation states it.
    fn is_made_anywhere(
        &mut self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        files: &Files<'_>,
        views: &[TypeId],
    ) -> bool {
        let known = &mut self.known;
        let made = self
            .made
            .get_or_insert_with(|| made_views(checker, ast, files, known));
        views.iter().any(|view| made.contains(view))
    }
}

/// The intersections that the tests and the written guards of `files` make.
fn made_views(
    checker: &mut Checker<'_>,
    ast: &Ast,
    files: &Files<'_>,
    known: &mut Known,
) -> FxHashSet<TypeId> {
    let mut made = FxHashSet::default();
    // (A pair of types is compared once, whatever reads have it.)
    let mut asked = FxHashSet::default();
    for root in files.roots() {
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
            let (before, after) = match node.kind(ast) {
                SyntaxKind::TypePredicate if node.type_(ast).is_some() => {
                    let guarded = checker.get_type_from_type_node_exported(node.type_(ast));
                    (TypeId::NIL, guarded)
                }
                // (The type of one that its assignments type is no test's.)
                SyntaxKind::Identifier
                    if declaration_of(checker, node)
                        .is_some_and(|at| is_typed_by_assignments(ast, at)) =>
                {
                    continue;
                }
                _ if node.kind(ast) == SyntaxKind::Identifier || is_access(ast, node) => {
                    match types_at(checker, node) {
                        Some(types) => types,
                        None => continue,
                    }
                }
                _ => continue,
            };
            if before == after || !asked.insert((before, after)) {
                continue;
            }
            let stated = members(checker, known, before);
            let after = members(checker, known, after);
            made.extend(
                after
                    .intersections
                    .iter()
                    .copied()
                    .filter(|member| !stated.all.contains(member)),
            );
        }
    }
    made
}

/// Follows the value of the type `view` one step back from `at`, an
/// expression that gives it (alone or in what it holds), or a declaration
/// of what does.
fn follow(
    checker: &mut Checker<'_>,
    ast: &Ast,
    known: &mut Known,
    way: &mut Way<'_>,
    (at, view): (Node, TypeId),
) -> Told {
    match at.kind(ast) {
        SyntaxKind::ParenthesizedExpression
        | SyntaxKind::SatisfiesExpression
        | SyntaxKind::NonNullExpression
        | SyntaxKind::AwaitExpression
        | SyntaxKind::SpreadElement
        | SyntaxKind::SpreadAssignment => way.go(at.expression(ast), view),
        SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression => {
            // (Any other states the type.)
            if is_const_assertion(ast, at) {
                way.go(at.expression(ast), view);
            }
        }
        SyntaxKind::ConditionalExpression => {
            way.go(at.when_true(ast), view);
            way.go(at.when_false(ast), view);
        }
        SyntaxKind::BinaryExpression => match at.operator_token(ast).kind(ast) {
            SyntaxKind::BarBarToken
            | SyntaxKind::QuestionQuestionToken
            | SyntaxKind::BarBarEqualsToken
            | SyntaxKind::QuestionQuestionEqualsToken => {
                way.go(at.left(ast), view);
                way.go(at.right(ast), view);
            }
            _ => way.go(at.right(ast), view),
        },
        SyntaxKind::ObjectLiteralExpression => {
            // (Each takes one of the budget: `Way::go`.)
            for property in at.properties(ast).iter().take(PARTS) {
                way.go(property, view);
            }
        }
        SyntaxKind::ArrayLiteralExpression => {
            for element in at.elements(ast).iter().take(PARTS) {
                way.go(element, view);
            }
        }
        SyntaxKind::Identifier => return follow_read(checker, ast, known, way, (at, view)),
        SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
            way.go(at.expression(ast), view);
            return follow_read(checker, ast, known, way, (at, view));
        }
        SyntaxKind::ThisKeyword => return follow_this(checker, ast, known, way, (at, view)),
        SyntaxKind::CallExpression | SyntaxKind::NewExpression => {
            return follow_call(checker, ast, known, way, (at, view));
        }
        _ if is_function_like(ast, at) => return follow_results(ast, way, at, view),
        _ => return follow_declaration(checker, ast, known, way, (at, view)),
    }
    Told::Goes
}

/// [`follow`], of a read of a variable, a property or an element: what its
/// own test did, then what its declaration holds.
fn follow_read(
    checker: &mut Checker<'_>,
    ast: &Ast,
    known: &mut Known,
    way: &mut Way<'_>,
    (at, view): (Node, TypeId),
) -> Told {
    let declaration = declaration_of(checker, at);
    // (One that TypeScript types by its assignments has no type before a
    // test.)
    if declaration.is_some_and(|declaration| is_typed_by_assignments(ast, declaration)) {
        return Told::Unknown;
    }
    let Some((before, after)) = types_at(checker, at) else {
        return Told::Unknown;
    };
    let views = match views_before(checker, known, way, (before, after), view) {
        Some(views) => views,
        None => return Told::Tested,
    };
    if way.left == 0 {
        return Told::Unknown;
    }
    if let Some(declaration) = declaration {
        for view in views {
            way.go(declaration, view);
        }
    }
    Told::Goes
}

/// The types, before the test at a read whose type was `before` and is
/// `after`, whose values may be of `view` after it: `None` where the test
/// gave the member the way is of, to one of them that lacks it, or made the
/// type of what holds the value.
fn views_before(
    checker: &mut Checker<'_>,
    known: &mut Known,
    way: &mut Way<'_>,
    (before, after): (TypeId, TypeId),
    view: TypeId,
) -> Option<Vec<TypeId>> {
    if before == after {
        return Some(vec![view]);
    }
    let stated = members(checker, known, before);
    let now = members(checker, known, after);
    if !now.all.contains(&view) {
        // (Of an array, a record: the same one, or one of a union's.)
        if !way.take(now.all.len()) {
            return Some(Vec::new());
        }
        let made = known.is_made(checker, (before, after), (&stated, &now));
        return (!made).then(|| vec![view]);
    }
    if !way.take(stated.intersections.len()) {
        return Some(Vec::new());
    }
    let own = known.own_views(checker, before, view, &stated);
    if own.is_empty()
        || own
            .iter()
            .any(|&member| !has_member(checker, member, way.name))
    {
        return None;
    }
    Some(own.to_vec())
}

/// [`follow`], of a `this`: its parameter's annotation states its type; of
/// a member of a class it is the class's own, which a test alone makes an
/// intersection.
fn follow_this(
    checker: &mut Checker<'_>,
    ast: &Ast,
    known: &mut Known,
    way: &mut Way<'_>,
    (at, view): (Node, TypeId),
) -> Told {
    let container = checker.get_this_container(at, false, false);
    let parameter = if container.is_nil() {
        Node::NIL
    } else {
        get_this_parameter(ast, container)
    };
    let after = checker.typed_facts().expression(at).map(|facts| facts.ty);
    let before = if parameter.is_nil() || parameter.type_(ast).is_nil() {
        None
    } else {
        Some(checker.get_type_from_type_node_exported(parameter.type_(ast)))
    };
    let Some(after) = after else {
        return Told::Unknown;
    };
    let Some(before) = before else {
        // (Another function's `this` is typed by its context.)
        let of_class = container.is_some()
            && container.parent(ast).is_some()
            && is_class_like(ast, container.parent(ast));
        return if !members(checker, known, after).all.contains(&view) {
            Told::Goes
        } else if of_class {
            Told::Tested
        } else {
            Told::Unknown
        };
    };
    match views_before(checker, known, way, (before, after), view) {
        Some(_) if way.left == 0 => Told::Unknown,
        Some(_) => Told::Goes,
        None => Told::Tested,
    }
}

/// [`follow`], of a call or a `new`: a declared result states its type;
/// another is inferred from the receiver, the arguments and what the
/// function returns, or is what a guard among the arguments claims
/// (`cs.find((c) => isZ(c))`).
fn follow_call(
    checker: &mut Checker<'_>,
    ast: &Ast,
    known: &mut Known,
    way: &mut Way<'_>,
    (at, view): (Node, TypeId),
) -> Told {
    let facts = checker.typed_facts().expression(at);
    let Some((given, signature)) = facts.map(|facts| (facts.ty, facts.signature)) else {
        return Told::Unknown;
    };
    let declaration = signature.map(|signature| checker.sig(signature).declaration);
    if let Some(declaration) = declaration
        && declaration.is_some()
        && is_function_like(ast, declaration)
        && declaration.type_(ast).is_some()
    {
        let stated = checker.get_type_from_type_node_exported(declaration.type_(ast));
        if stated == given || members(checker, known, stated).all.contains(&view) {
            return Told::Goes;
        }
    }
    way.go(at.expression(ast), view);
    for argument in at.arguments(ast) {
        if !way.take(1) {
            return Told::Unknown;
        }
        if claims(checker, known, way, argument, view) {
            return Told::Tested;
        }
        way.go(argument, view);
    }
    Told::Goes
}

/// Whether `argument` is a guard whose claim is of the type `view`.
fn claims(
    checker: &mut Checker<'_>,
    known: &mut Known,
    way: &mut Way<'_>,
    argument: Node,
    view: TypeId,
) -> bool {
    let Some(ty) = checker
        .typed_facts()
        .expression(argument)
        .map(|facts| facts.ty)
    else {
        return false;
    };
    if !checker.ty(ty).flags.intersects(TypeFlags::OBJECT) {
        return false;
    }
    let signatures = checker.get_signatures_of_type_exported(ty, SignatureKind::CALL);
    way.take(signatures.len())
        && signatures.into_iter().any(|signature| {
            let predicate = checker.get_type_predicate_of_signature_exported(signature);
            if predicate.is_nil() {
                return false;
            }
            let claimed = checker.pred(predicate).type_();
            !claimed.is_nil() && members(checker, known, claimed).all.contains(&view)
        })
}

/// [`follow`], of a function: what its `return`s give, where it declares no
/// result.
fn follow_results(ast: &Ast, way: &mut Way<'_>, at: Node, view: TypeId) -> Told {
    if at.type_(ast).is_some() || !is_function_like_declaration(ast, at) {
        return Told::Goes;
    }
    let body = at.body(ast);
    if body.is_nil() {
        return Told::Goes;
    }
    if body.kind(ast) != SyntaxKind::Block {
        way.go(body, view);
        return Told::Goes;
    }
    let mut stack = vec![body];
    while let Some(node) = stack.pop() {
        if !way.take(1) {
            return Told::Unknown;
        }
        if node.kind(ast) == SyntaxKind::ReturnStatement {
            way.go(node.expression(ast), view);
            continue;
        }
        node.for_each_child(ast, |child| {
            if !is_function_like(ast, child) && !is_class_like(ast, child) {
                stack.push(child);
            }
            stack.len() > PARTS
        });
    }
    Told::Goes
}

/// Whether TypeScript types the variable `declaration` by what is assigned
/// to it: no annotation, and no initializer or one of `null`, `undefined`
/// or `[]`.
fn is_typed_by_assignments(ast: &Ast, declaration: Node) -> bool {
    if declaration.is_nil()
        || declaration.kind(ast) != SyntaxKind::VariableDeclaration
        || declaration.type_(ast).is_some()
    {
        return false;
    }
    let initializer = declaration.initializer(ast);
    if initializer.is_nil() {
        return !matches!(
            declaration.parent(ast).parent(ast).kind(ast),
            SyntaxKind::ForOfStatement | SyntaxKind::ForInStatement
        ) && declaration.name(ast).kind(ast) == SyntaxKind::Identifier;
    }
    match initializer.kind(ast) {
        SyntaxKind::NullKeyword => true,
        SyntaxKind::Identifier => initializer.text(ast) == "undefined",
        SyntaxKind::ArrayLiteralExpression => initializer.elements(ast).len() == 0,
        _ => false,
    }
}

/// [`follow`], of a declaration: an annotation states the type; with none,
/// what gives the variable or the member its value does.
fn follow_declaration(
    checker: &mut Checker<'_>,
    ast: &Ast,
    known: &mut Known,
    way: &mut Way<'_>,
    (at, view): (Node, TypeId),
) -> Told {
    match at.kind(ast) {
        SyntaxKind::VariableDeclaration
        | SyntaxKind::Parameter
        | SyntaxKind::PropertyDeclaration
        | SyntaxKind::PropertySignature
            if at.type_(ast).is_some() => {}
        SyntaxKind::PropertyAssignment => way.go(at.initializer(ast), view),
        SyntaxKind::ShorthandPropertyAssignment => way.go(at.name(ast), view),
        SyntaxKind::VariableDeclaration => {
            if at.initializer(ast).is_some() {
                way.go(at.initializer(ast), view);
                return Told::Goes;
            }
            let iteration = at.parent(ast).parent(ast);
            if iteration.kind(ast) == SyntaxKind::ForOfStatement {
                way.go(iteration.expression(ast), view);
            } else if at.parent(ast).kind(ast) == SyntaxKind::VariableDeclarationList {
                return Told::Unknown;
            }
        }
        SyntaxKind::PropertyDeclaration => {
            // (With no initializer, typed by its constructor's writes.)
            if at.initializer(ast).is_nil() {
                return Told::Unknown;
            }
            way.go(at.initializer(ast), view);
        }
        SyntaxKind::BindingElement => {
            let whole = at.parent(ast).parent(ast);
            let views = match known.pattern_types(checker, ast, at) {
                Some(types) => match views_before(checker, known, way, types, view) {
                    Some(views) => views,
                    None => return Told::Tested,
                },
                None => vec![view],
            };
            for view in views {
                way.go(at.initializer(ast), view);
                way.go(whole, view);
            }
        }
        // (`export default v`.)
        SyntaxKind::ExportAssignment => way.go(at.expression(ast), view),
        SyntaxKind::Parameter => {
            way.go(at.initializer(ast), view);
            follow_context(ast, way, at.parent(ast), view);
        }
        // (No value a test narrowed is of its type.)
        SyntaxKind::PropertySignature
        | SyntaxKind::ClassDeclaration
        | SyntaxKind::ClassExpression
        | SyntaxKind::EnumDeclaration
        | SyntaxKind::EnumMember
        | SyntaxKind::ModuleDeclaration
        | SyntaxKind::SourceFile
        | SyntaxKind::NumericLiteral
        | SyntaxKind::BigIntLiteral
        | SyntaxKind::StringLiteral
        | SyntaxKind::NoSubstitutionTemplateLiteral
        | SyntaxKind::TemplateExpression
        | SyntaxKind::RegularExpressionLiteral
        | SyntaxKind::TrueKeyword
        | SyntaxKind::FalseKeyword
        | SyntaxKind::NullKeyword
        | SyntaxKind::PrefixUnaryExpression
        | SyntaxKind::PostfixUnaryExpression
        | SyntaxKind::TypeOfExpression
        | SyntaxKind::VoidExpression
        | SyntaxKind::DeleteExpression
        | SyntaxKind::OmittedExpression => {}
        _ => return Told::Unknown,
    }
    Told::Goes
}

/// [`follow`], of a parameter of no annotation of the function `function`:
/// the call among whose arguments the function is gives it its type, by
/// its receiver and its other arguments; an annotation of what else holds
/// the function states it.
fn follow_context(ast: &Ast, way: &mut Way<'_>, function: Node, view: TypeId) {
    let mut held = function;
    loop {
        let holder = held.parent(ast);
        match holder.kind(ast) {
            SyntaxKind::CallExpression | SyntaxKind::NewExpression => {
                if holder.expression(ast) != held {
                    way.go(holder.expression(ast), view);
                }
                for argument in holder.arguments(ast).iter().take(PARTS) {
                    if argument != held {
                        way.go(argument, view);
                    }
                }
                return;
            }
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::SatisfiesExpression
            | SyntaxKind::ConditionalExpression
            | SyntaxKind::ArrayLiteralExpression
            | SyntaxKind::ObjectLiteralExpression
            | SyntaxKind::PropertyAssignment => {
                if !way.take(1) {
                    return;
                }
                held = holder;
            }
            _ => return,
        }
    }
}
