//! The parts of a pattern's defaults the check typed while the pattern's
//! names were `any`, checked again with their types (INT-104, D-1656):
//! which reads those are, the part around each that the check kept (a
//! call's arguments, a cast, a default, a computed key, an expression
//! whose type something else keeps), and what TypeScript's own check of
//! that part says of each read now.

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

use crate::ast::{
    Ast, for_each_return_statement, is_block, is_class_like, is_function_like, skip_parentheses,
};
use crate::prelude::{
    CheckMode, CheckedAnew, Checker, Node, SymbolFlags, SymbolId, SyntaxKind, TypeFlags, TypeId,
};
use crate::sources::Files;
use crate::type_parts::{holds_part, recorded_type};

use super::{CircularReads, Rejection};

/// The code of an error of TypeScript's and its place.
pub(super) type Place = (i32, Span);

/// The part of the program around a circular read that the check typed
/// once, with the read `any`, and does not type again.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Part {
    /// The arguments of a call, a `new` or a tagged template, whose
    /// signature the check keeps.
    Arguments(Node),
    /// A cast, whose type is the written one.
    Cast(Node),
    /// The default of a pattern's element, or of a parameter or another
    /// declaration of a written type.
    Default(Node),
    /// The computed key of a pattern's element, whose name's type the
    /// check keeps.
    PatternKey(Node),
    /// The computed key of a class's member.
    ClassKey(Node),
    /// An expression whose type something outside it keeps: a callee, a
    /// function's returned expression, a statement's.
    Kept(Node),
}

/// The reads of one part, and the nodes between them and it.
#[derive(Default)]
struct Reads {
    /// In source order.
    reads: Vec<Node>,
    /// What the check may keep the type of, made of the reads.
    stale: Vec<Node>,
}

/// The reads of the script `root` the check made while their variables'
/// types were circular, each part around them checked again: what is
/// sound is in the program's typed facts from then on, as the pin's check
/// types it with the names' types, and `readings` has the rest. `reported`
/// has the errors the program is known to have.
///
/// # Errors
///
/// An internal failure when an error's range is outside its file.
pub(super) fn settle(
    (checker, ast, files): (&mut Checker<'_>, &Ast, &Files<'_>),
    root: Node,
    reported: &mut FxHashSet<Place>,
    readings: &mut CircularReads,
) -> Result<(), CompilerFailure> {
    let mut found = Found::default();
    found.walk(checker, ast, root);
    let Found {
        mut parts,
        tops,
        kept,
        declared_in,
        ..
    } = found;
    // (A part inside another first: its errors are its own.)
    let mut order: Vec<Part> = parts.keys().copied().collect();
    order.sort_by_key(|part| {
        let node = part.node();
        (node.end(ast), std::cmp::Reverse(node.pos(ast)))
    });
    if order.is_empty() && kept.is_empty() {
        return Ok(());
    }
    let mut settling = Settling {
        checker,
        ast,
        files,
        root,
        tops,
        declared_in,
        holds: FxHashMap::default(),
        carries: FxHashMap::default(),
        class_members: FxHashMap::default(),
        rests: Vec::new(),
        keys_of: FxHashMap::default(),
        fitting: Vec::new(),
        reported,
        readings,
    };
    for part in order {
        if let Some(reads) = parts.remove(&part) {
            settling.part(part, &reads)?;
        }
    }
    settling.rest_elements();
    for kept in kept {
        settling.kept_declaration(kept);
    }
    Ok(())
}

impl Part {
    fn node(self) -> Node {
        match self {
            Part::Arguments(node)
            | Part::Cast(node)
            | Part::Default(node)
            | Part::PatternKey(node)
            | Part::ClassKey(node)
            | Part::Kept(node) => node,
        }
    }
}

/// A function or a variable of no written type inside a pattern's
/// default, and the last read of the pattern's names in it: the check may
/// have typed it from the read's `any`.
struct KeptDeclaration {
    declaration: Node,
    read: Node,
}

/// What the walk of a script found.
#[derive(Default)]
struct Found {
    parts: FxHashMap<Part, Reads>,
    /// The part of each node between a read and its part, and the topmost
    /// such node.
    tops: FxHashMap<Node, (Part, Node)>,
    kept: Vec<KeptDeclaration>,
    /// The function or the variable of no written type around each read
    /// that has one.
    declared_in: FxHashMap<Node, Node>,
    /// The outermost pattern that declares each variable asked of.
    patterns: FxHashMap<SymbolId, Option<Node>>,
}

/// What a node's walk hands down to its children.
#[derive(Clone, Copy, Default)]
struct Around {
    /// Whether the check keeps the type of the computed name, or of the
    /// operand of the cast, around as `any`, though it has another now.
    is_stale: bool,
    /// The declaration of no written type around, by its place in `kept`
    /// candidates.
    declaration: Option<usize>,
}

impl Found {
    fn walk(&mut self, checker: &mut Checker<'_>, ast: &Ast, root: Node) {
        // (The declarations of no written type met, each with the last read
        // of a name of the pattern around in it, a condition's before its
        // values, and the one around, which is before it in the list.)
        let mut declarations: Vec<(Node, Option<Node>, Option<usize>)> = Vec::new();
        // An explicit stack: a source nests as deep as the parser allows.
        let mut stack = vec![(root, Around::default())];
        let mut children = Vec::new();
        while let Some((node, mut around)) = stack.pop() {
            match node.kind(ast) {
                SyntaxKind::Identifier => self.read(checker, ast, node, around, &mut declarations),
                SyntaxKind::ComputedPropertyName => {
                    around.is_stale = is_stale_key(checker, ast, node);
                }
                SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression => {
                    around.is_stale |= is_stale_cast(checker, ast, node);
                }
                SyntaxKind::VariableDeclaration if node.type_(ast).is_nil() => {
                    declarations.push((node, None, around.declaration));
                    around.declaration = declarations.len().checked_sub(1);
                }
                _ if is_function_like(ast, node) => {
                    around.is_stale = false;
                    around.declaration = None;
                    if node.type_(ast).is_nil() && node.body(ast).is_some() {
                        declarations.push((node, None, None));
                        around.declaration = declarations.len().checked_sub(1);
                    }
                }
                _ => {}
            }
            node.for_each_child(ast, |child| {
                children.push(child);
                false
            });
            // (The last first, so that the first is taken first.)
            while let Some(child) = children.pop() {
                stack.push((child, around));
            }
        }
        while let Some((declaration, read, outer)) = declarations.pop() {
            let Some(read) = read else {
                continue;
            };
            if let Some((_, of_outer, _)) = outer.and_then(|index| declarations.get_mut(index))
                && of_outer.is_none_or(|before| before.pos(ast) < read.pos(ast))
            {
                *of_outer = Some(read);
            }
            self.kept.push(KeptDeclaration { declaration, read });
        }
        self.kept.reverse();
    }

    /// Notes the name `node` where it is a read of a variable a pattern
    /// declares, made in that pattern, or typed `any` while its type was
    /// circular.
    fn read(
        &mut self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        node: Node,
        around: Around,
        declarations: &mut [(Node, Option<Node>, Option<usize>)],
    ) {
        let Some(facts) = checker.typed_facts().expression(node).copied() else {
            return;
        };
        let Some(symbol) = facts.symbol else {
            return;
        };
        let symbol = checker.get_export_symbol_of_value_symbol_if_exported(symbol);
        let pattern = *self
            .patterns
            .entry(symbol)
            .or_insert_with(|| outermost_pattern(checker, ast, symbol));
        let Some(pattern) = pattern else {
            return;
        };
        let inside = pattern.pos(ast) <= node.pos(ast) && node.end(ast) <= pattern.end(ast);
        let is_any = checker.is_type_any(facts.ty);
        if !inside && !(is_any && facts.declared.is_none()) {
            return;
        }
        // A variable whose type the check left `any` (circular in its own
        // initializer, the pin's TS7022) has that error, which covers its
        // reads.
        let resolved = checker.get_type_of_symbol(symbol);
        if checker.is_type_any(resolved) {
            return;
        }
        if inside {
            if let Some((declared, read, _)) = around
                .declaration
                .and_then(|index| declarations.get_mut(index))
            {
                self.declared_in.insert(node, *declared);
                *read = Some(node);
            }
        }
        if is_any || around.is_stale {
            self.climb(ast, node);
        }
    }

    /// Notes the part around the read `read`, and the nodes on the way to
    /// it (each once: a part of many reads is walked once).
    fn climb(&mut self, ast: &Ast, read: Node) {
        let mut way = Vec::new();
        let mut at = read;
        let (part, top) = loop {
            if let Some(known) = self.tops.get(&at) {
                break *known;
            }
            way.push(at);
            if at == read
                && let Some(satisfies) = satisfies_of(ast, read)
            {
                at = at.parent(ast);
                while at != satisfies {
                    way.push(at);
                    at = at.parent(ast);
                }
                continue;
            }
            if let Some(part) = part_above(ast, at) {
                break (part, at);
            }
            at = at.parent(ast);
        };
        for node in &way {
            self.tops.insert(*node, (part, top));
        }
        let reads = self.parts.entry(part).or_default();
        reads.reads.push(read);
        reads.stale.extend(way);
    }
}

/// The part whose child on a read's way is `at`; `None` where the value of
/// `at` goes on into its parent, an expression the check types from it.
fn part_above(ast: &Ast, at: Node) -> Option<Part> {
    let parent = at.parent(ast);
    if parent.is_nil() {
        return Some(Part::Kept(at));
    }
    let goes_on = match parent.kind(ast) {
        SyntaxKind::ParenthesizedExpression
        | SyntaxKind::NonNullExpression
        | SyntaxKind::SatisfiesExpression
        | SyntaxKind::PropertyAccessExpression
        | SyntaxKind::ElementAccessExpression
        | SyntaxKind::BinaryExpression
        | SyntaxKind::PrefixUnaryExpression
        | SyntaxKind::PostfixUnaryExpression
        | SyntaxKind::DeleteExpression
        | SyntaxKind::TypeOfExpression
        | SyntaxKind::VoidExpression
        | SyntaxKind::AwaitExpression
        | SyntaxKind::ConditionalExpression
        | SyntaxKind::TemplateExpression
        | SyntaxKind::ArrayLiteralExpression
        | SyntaxKind::ObjectLiteralExpression
        | SyntaxKind::PropertyAssignment
        | SyntaxKind::ShorthandPropertyAssignment
        | SyntaxKind::SpreadAssignment
        | SyntaxKind::SpreadElement => true,
        SyntaxKind::TemplateSpan => {
            let tagged = parent.parent(ast).parent(ast);
            if tagged.kind(ast) == SyntaxKind::TaggedTemplateExpression {
                return Some(Part::Arguments(tagged));
            }
            true
        }
        SyntaxKind::ComputedPropertyName => {
            let member = parent.parent(ast);
            if member.kind(ast) == SyntaxKind::BindingElement {
                return Some(Part::PatternKey(parent));
            }
            if is_class_like(ast, member.parent(ast)) {
                return Some(Part::ClassKey(parent));
            }
            true
        }
        // (A method or an accessor of an object literal, of a computed
        // name: a read of its body ends at its statement.)
        SyntaxKind::MethodDeclaration | SyntaxKind::GetAccessor | SyntaxKind::SetAccessor => {
            at.kind(ast) == SyntaxKind::ComputedPropertyName
        }
        // (`as const` gives its operand's type.)
        SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression => {
            if !crate::ast::is_const_assertion(ast, parent) {
                return Some(Part::Cast(parent));
            }
            true
        }
        SyntaxKind::CallExpression | SyntaxKind::NewExpression => {
            if parent.expression(ast) != at {
                return Some(Part::Arguments(parent));
            }
            false
        }
        SyntaxKind::BindingElement if parent.initializer(ast) == at => {
            return Some(Part::Default(parent));
        }
        SyntaxKind::Parameter
        | SyntaxKind::VariableDeclaration
        | SyntaxKind::PropertyDeclaration
            if parent.initializer(ast) == at && parent.type_(ast).is_some() =>
        {
            return Some(Part::Default(parent));
        }
        _ => false,
    };
    (!goes_on).then_some(Part::Kept(at))
}

/// Whether the check keeps the type of the computed name `name` as `any`
/// where its expression has another type now.
fn is_stale_key(checker: &mut Checker<'_>, ast: &Ast, name: Node) -> bool {
    recorded_type(checker, name.expression(ast)).is_some_and(|ty| !checker.is_type_any(ty)) && {
        let kept = checker.type_node_links.get(name).resolved_type;
        kept.is_some() && checker.is_type_any(kept)
    }
}

/// Whether the check of the cast `cast` compared its operand as `any`,
/// though it has another type now (its comparison waits for the end of the
/// file, and a question of the pattern's implied type in between types the
/// default anew, `checkAssertionDeferred`).
fn is_stale_cast(checker: &mut Checker<'_>, ast: &Ast, cast: Node) -> bool {
    recorded_type(checker, cast.expression(ast)).is_some_and(|ty| !checker.is_type_any(ty)) && {
        let compared = checker.assertion_links.get(cast).expr_type;
        compared.is_some() && checker.is_type_any(compared)
    }
}

/// The outermost pattern that declares the variable `symbol`, where one
/// does.
fn outermost_pattern(checker: &Checker<'_>, ast: &Ast, symbol: SymbolId) -> Option<Node> {
    let mut element = checker.sym(symbol).value_declaration;
    let mut pattern = None;
    while element.is_some() && element.kind(ast) == SyntaxKind::BindingElement {
        let around = element.parent(ast);
        pattern = Some(around);
        element = around.parent(ast);
    }
    pattern
}

/// Whether a part of the checker's type `ty` is `any`; not where the walk
/// stops undecided, past its bound.
fn holds_any(checker: &mut Checker<'_>, ty: TypeId) -> bool {
    holds_part(checker, ty, |checker, part| {
        checker.ty(part).flags.intersects(TypeFlags::ANY)
    }) == Some(true)
}

/// The parts of one script being checked again.
struct Settling<'s, 'c> {
    checker: &'s mut Checker<'c>,
    ast: &'s Ast,
    files: &'s Files<'s>,
    root: Node,
    tops: FxHashMap<Node, (Part, Node)>,
    /// [`Found::declared_in`].
    declared_in: FxHashMap<Node, Node>,
    holds: FxHashMap<TypeId, bool>,
    /// Whether each expression from a node to the top of its part holds an
    /// `any` ([`Settling::carries_any`]).
    carries: FxHashMap<Node, bool>,
    /// The members of circular keys of each class met, by the names they
    /// have now (a static one's apart), with the last one's kind.
    class_members: FxHashMap<(Node, bool, String), SyntaxKind>,
    /// The patterns with a rest element and a circular key, in order, and
    /// the reads of each one's keys.
    rests: Vec<Node>,
    keys_of: FxHashMap<Node, Reads>,
    /// The arguments and the default of the part being checked again whose
    /// values fit.
    fitting: Vec<Node>,
    /// The errors the program's check reported, and those of the parts
    /// before.
    reported: &'s mut FxHashSet<Place>,
    readings: &'s mut CircularReads,
}

impl Settling<'_, '_> {
    /// Checks `part` again, tells what each of its `reads` is, and keeps
    /// the records of the check.
    fn part(&mut self, part: Part, reads: &Reads) -> Result<(), CompilerFailure> {
        self.fitting.clear();
        let again = match part {
            Part::Arguments(call) => self.arguments(call, reads),
            Part::Cast(cast) => Some(self.cast(cast, reads)),
            Part::Default(element) => Some(self.default(element, reads)),
            Part::PatternKey(name) => Some(self.pattern_key(name, reads)),
            Part::ClassKey(name) => Some(self.class_key(name, reads)),
            Part::Kept(top) => Some(self.kept(top, reads)),
        };
        let Some(mut again) = again else {
            return Ok(());
        };
        self.blame(&std::mem::take(&mut again.errors), &reads.reads)?;
        // (The way of a read that is not sound stays as the check typed it,
        // whose errors are the read's: no other rule finds more in it.)
        for read in &reads.reads {
            if self.readings.of(*read).is_none() {
                continue;
            }
            let mut at = *read;
            while self.readings.ways.insert(at)
                && let Some((_, top)) = self.tops.get(&at)
                && *top != at
            {
                at = at.parent(self.ast);
            }
        }
        let ways = &self.readings.ways;
        self.checker
            .keep_checked_anew(again, |node| ways.contains(&node));
        Ok(())
    }

    /// The arguments of `call`, against the signature it resolved to. An
    /// argument whose parameter TypeScript inferred `any` from the read, or
    /// of a call it did not resolve or resolved untyped (`resolveUntypedCall`),
    /// is a place of `any`; `None` where every one is, the call's own type
    /// with them.
    fn arguments(&mut self, call: Node, reads: &Reads) -> Option<CheckedAnew> {
        let signature = self
            .checker
            .typed_facts()
            .expression(call)
            .and_then(|facts| facts.signature)
            .filter(|signature| {
                *signature != self.checker.unknown_signature
                    && *signature != self.checker.any_signature
            });
        let Some(signature) = signature else {
            for read in &reads.reads {
                self.readings.any_typed(*read, call);
            }
            return None;
        };
        let tops = &self.tops;
        let (fitting, again) = self.checker.check_anew(&reads.stale, |checker| {
            checker.check_arguments_again(call, signature, |argument| tops.contains_key(&argument))
        });
        self.fitting = fitting;
        // The arguments whose parameters hold an `any`, by the written
        // argument (a spread's by the arguments its tuple makes).
        let ast = self.ast;
        let arguments: Vec<Node> = self
            .checker
            .get_effective_call_arguments(call)
            .iter()
            .collect();
        let mut places: FxHashSet<Node> = FxHashSet::default();
        for (position, argument) in (0i32..).zip(arguments) {
            let written = if argument.kind(ast) == SyntaxKind::SyntheticExpression {
                argument.parent(ast)
            } else {
                argument
            };
            if self.tops.contains_key(&written) && !places.contains(&written) {
                let parameter = self.checker.get_type_at_position(signature, position);
                if self.holds_any(parameter) {
                    places.insert(written);
                }
            }
        }
        for read in &reads.reads {
            if self
                .tops
                .get(read)
                .is_some_and(|(_, top)| places.contains(top))
                && self.carries_any(*read)
            {
                self.any_typed(*read);
                self.note_any_call(call);
            }
        }
        Some(again)
    }

    /// The cast `cast`, its operand's type compared with the written one
    /// (`checkAssertionDeferred`).
    fn cast(&mut self, cast: Node, reads: &Reads) -> CheckedAnew {
        let ((), again) = self.checker.check_anew(&reads.stale, |checker| {
            checker.check_expression(cast);
            checker.check_assertion_deferred(cast);
        });
        again
    }

    /// The default of `element`, a pattern's element or a declaration of a
    /// written type: its value of that type.
    fn default(&mut self, element: Node, reads: &Reads) -> CheckedAnew {
        let value = element.initializer(self.ast);
        let written = element.type_(self.ast);
        let target = if written.is_nil() {
            let binding = self.checker.get_symbol_of_declaration(element);
            if binding.is_nil() {
                return self.kept(value, reads);
            }
            self.checker.get_type_of_symbol(binding)
        } else {
            self.checker.get_type_from_type_node(written)
        };
        let (fits, again) = self.checker.check_anew(&reads.stale, |checker| {
            let ty = checker.check_expression(value);
            checker.check_value_again(ty, target, value, None)
        });
        if fits {
            self.fitting.push(value);
        }
        if self.holds_any(target) {
            self.set_any_typed(reads);
        }
        again
    }

    /// The expression `top`, whose type at the check something keeps: the
    /// type it has now is of that one, or the value is dropped.
    fn kept(&mut self, top: Node, reads: &Reads) -> CheckedAnew {
        let before = recorded_type(self.checker, top);
        let (now, again) = self
            .checker
            .check_anew(&reads.stale, |checker| checker.check_expression(top));
        self.note_call(top);
        if !is_value_dropped(self.ast, top)
            && let Some(before) = before
        {
            self.keeps(before, now, reads);
        }
        again
    }

    /// Something keeps the type `before` of a value of `now`, made of
    /// `reads`.
    fn keeps(&mut self, before: TypeId, now: TypeId, reads: &Reads) {
        if before == now {
            return;
        }
        if self.holds_any(before) && !self.holds_any(now) && self.set_any_typed(reads) {
            return;
        }
        self.checker.begin_query();
        let now = self.checker.get_regular_type_of_object_literal(now);
        if !self.checker.is_type_assignable_in_profile(now, before) {
            self.reject_first(reads);
        }
    }

    /// The computed key `name` of a pattern's element: the element of the
    /// type it has at the key's type now. (A rest element after it once all
    /// the keys are, [`Settling::rest_elements`].)
    fn pattern_key(&mut self, name: Node, reads: &Reads) -> CheckedAnew {
        let ast = self.ast;
        let element = name.parent(ast);
        let pattern = element.parent(ast);
        let parent = self
            .checker
            .get_type_for_binding_element_parent(pattern.parent(ast), CheckMode::NORMAL);
        if rest_of(ast, pattern).is_some() {
            let keys = self.keys_of.entry(pattern).or_default();
            if keys.reads.is_empty() {
                self.rests.push(pattern);
            }
            keys.reads.extend(&reads.reads);
        }
        let type_now = |checker: &mut Checker<'_>| {
            checker.get_binding_element_type_from_parent_type(element, parent, false)
        };
        let (before, _) = self.checker.check_anew(&[], type_now);
        let (now, again) = self
            .checker
            .check_anew(&with(&reads.stale, name), |checker| {
                checker.check_computed_property_name(name);
                type_now(checker)
            });
        self.keeps(before, now, reads);
        again
    }

    /// The rest element of each pattern of a circular key: what the names of
    /// the keys leave now is of the type it was given.
    fn rest_elements(&mut self) {
        let ast = self.ast;
        for pattern in std::mem::take(&mut self.rests) {
            let (Some(rest), Some(reads)) = (rest_of(ast, pattern), self.keys_of.remove(&pattern))
            else {
                continue;
            };
            let symbol = self.checker.get_symbol_of_declaration(rest);
            if symbol.is_nil() {
                continue;
            }
            let before = self.checker.get_type_of_symbol(symbol);
            let (now, _) = self.checker.check_anew(&[], |checker| {
                let parent = checker
                    .get_type_for_binding_element_parent(pattern.parent(ast), CheckMode::NORMAL);
                checker.get_binding_element_type_from_parent_type(rest, parent, false)
            });
            self.keeps(before, now, &reads);
        }
    }

    /// The computed key `name` of a class's member (`checkComputedPropertyName`).
    /// Where it names one member now, the check left that member out of the
    /// class: no other of the class has the name (TS2300, TS2393), and one
    /// it overrides takes it (TS2416).
    fn class_key(&mut self, name: Node, reads: &Reads) -> CheckedAnew {
        let (key, again) = self
            .checker
            .check_anew(&with(&reads.stale, name), |checker| {
                checker.check_computed_property_name(name)
            });
        if self.checker.is_type_usable_as_property_name(key)
            && let Some(read) = reads.reads.first()
        {
            let key = self.checker.get_property_name_from_type(key);
            if let Some(rejection) = self.class_member(name.parent(self.ast), key) {
                self.readings.reject(*read, rejection);
            }
        }
        again
    }

    /// Why the class of `member` does not take it by the name `key`.
    fn class_member(&mut self, member: Node, key: String) -> Option<Rejection> {
        let ast = self.ast;
        let class = member.parent(ast);
        let is_static = crate::ast::is_static(ast, member);
        let kind = member.kind(ast);
        let is_accessor = |kind| matches!(kind, SyntaxKind::GetAccessor | SyntaxKind::SetAccessor);
        let named = self
            .class_members
            .insert((class, is_static, key.clone()), kind);
        if let Some(other) = named {
            let is_pair = other != kind && is_accessor(other) && is_accessor(kind);
            return (!is_pair).then_some(Rejection::Duplicate);
        }
        let symbol = self.checker.get_symbol_of_declaration(class);
        let of_class = if is_static {
            self.checker.get_type_of_symbol(symbol)
        } else {
            self.checker.get_declared_type_of_symbol(symbol)
        };
        let property = self.checker.get_property_of_type_exported(of_class, &key);
        if property.is_nil() {
            return None;
        }
        let other = self.checker.sym(property);
        if other.parent == symbol {
            let its_pair = match kind {
                SyntaxKind::GetAccessor => SymbolFlags::SET_ACCESSOR,
                SyntaxKind::SetAccessor => SymbolFlags::GET_ACCESSOR,
                _ => SymbolFlags::NONE,
            };
            let is_pair = other.flags.intersects(its_pair)
                && !other
                    .flags
                    .intersects(SymbolFlags::PROPERTY_OR_ACCESSOR & !its_pair);
            return (!is_pair).then_some(Rejection::Duplicate);
        }
        // (A method overrides a method alone, and an accessor an accessor,
        // TS2425, TS2426, TS2611.)
        let is_method = other.flags.intersects(SymbolFlags::METHOD);
        let overrides_accessor = other.flags.intersects(SymbolFlags::ACCESSOR);
        if (kind == SyntaxKind::MethodDeclaration && !is_method)
            || is_accessor(kind) != overrides_accessor
        {
            return Some(Rejection::OtherType);
        }
        let own = self.checker.get_symbol_of_declaration(member);
        let own = self.checker.get_type_of_symbol(own);
        let overridden = self.checker.get_type_of_symbol(property);
        self.checker.begin_query();
        (!self.checker.is_type_assignable_in_profile(own, overridden))
            .then_some(Rejection::OtherType)
    }

    /// A declaration of no written type in a pattern's default: where the
    /// check typed it `any` from a read of the pattern's names in it, which
    /// it types otherwise now, that read is one TypeScript types `any` from.
    fn kept_declaration(&mut self, kept: KeptDeclaration) {
        let KeptDeclaration { declaration, read } = kept;
        let ast = self.ast;
        let function = declaration.kind(ast) != SyntaxKind::VariableDeclaration;
        let before = if function {
            let signature = self.checker.get_signature_from_declaration(declaration);
            self.checker.get_return_type_of_signature(signature)
        } else {
            let symbol = self.checker.get_symbol_of_declaration(declaration);
            if symbol.is_nil() || declaration.initializer(ast).is_nil() {
                return;
            }
            self.checker.get_type_of_symbol(symbol)
        };
        if !self.holds_any(before) {
            return;
        }
        // (The check keeps the type of what a function returns.)
        let mut stale = Vec::new();
        if function {
            let body = declaration.body(ast);
            if is_block(ast, body) {
                for_each_return_statement(ast, body, &mut |statement: Node| {
                    let value = statement.expression(ast);
                    if value.is_some() {
                        let value = skip_parentheses(ast, value);
                        stale.push(value);
                        if value.kind(ast) == SyntaxKind::AwaitExpression {
                            stale.push(skip_parentheses(ast, value.expression(ast)));
                        }
                    }
                    false
                });
            } else {
                stale.push(body);
            }
        }
        let (now, _) = self.checker.check_anew(&stale, |checker| {
            if function {
                checker.get_return_type_from_body(declaration, CheckMode::NORMAL)
            } else {
                checker.check_expression(declaration.initializer(ast))
            }
        });
        if !self.holds_any(now) {
            self.readings.any_typed(read, declaration);
            self.note_call(declaration);
        }
    }

    /// Notes the call that `value`, of an `any` a read made, is the callee,
    /// the receiver or an argument of, where the call's type holds an `any`.
    fn note_call(&mut self, value: Node) {
        let ast = self.ast;
        let mut call = value.parent(ast);
        while matches!(
            call.kind(ast),
            SyntaxKind::ParenthesizedExpression
                | SyntaxKind::PropertyAccessExpression
                | SyntaxKind::ElementAccessExpression
        ) {
            call = call.parent(ast);
        }
        self.note_any_call(call);
    }

    /// Notes `call`, one of a value of an `any` a read made, where it is a
    /// call whose type holds an `any`.
    fn note_any_call(&mut self, call: Node) {
        if matches!(
            call.kind(self.ast),
            SyntaxKind::CallExpression | SyntaxKind::NewExpression
        ) && recorded_type(self.checker, call).is_some_and(|ty| self.holds_any(ty))
        {
            self.readings.calls.insert(call);
        }
    }

    /// TypeScript types the part of `read` `any` from it, and the variable,
    /// the parameter or the function whose type that part's is.
    fn any_typed(&mut self, read: Node) {
        let top = self.tops.get(&read).map_or(read, |(_, top)| *top);
        let around = top.parent(self.ast);
        let reached = match around.kind(self.ast) {
            SyntaxKind::VariableDeclaration | SyntaxKind::Parameter | SyntaxKind::ArrowFunction => {
                around
            }
            SyntaxKind::ReturnStatement => self.declared_in.get(&read).copied().unwrap_or(top),
            _ => top,
        };
        self.readings.any_typed(read, reached);
    }

    fn holds_any(&mut self, ty: TypeId) -> bool {
        if let Some(holds) = self.holds.get(&ty) {
            return *holds;
        }
        self.checker.begin_query();
        let holds = holds_any(self.checker, ty);
        self.holds.insert(ty, holds);
        holds
    }

    /// Whether each expression from `read` to the top of its part holds an
    /// `any` at the check: the part's own is the read's.
    fn carries_any(&mut self, read: Node) -> bool {
        let mut way = Vec::new();
        let mut at = read;
        let carries = loop {
            if let Some(known) = self.carries.get(&at) {
                break *known;
            }
            way.push(at);
            if !self.is_any_at(at) {
                break false;
            }
            match self.tops.get(&at) {
                Some((_, top)) if *top != at => {
                    if is_only_tested(self.ast, at) {
                        break false;
                    }
                    at = at.parent(self.ast);
                }
                _ => break true,
            }
        };
        self.carries
            .extend(way.into_iter().map(|node| (node, carries)));
        carries
    }

    /// Whether the check typed `node` with an `any` (a node of no type,
    /// an object literal's member, is none that ends one).
    fn is_any_at(&mut self, node: Node) -> bool {
        recorded_type(self.checker, node).is_none_or(|ty| self.holds_any(ty))
    }

    /// Whether the `any` of `read` reaches the whole of the place from
    /// `start` to `end` of its part.
    fn reaches(&mut self, read: Node, start: i32, end: i32) -> bool {
        let ast = self.ast;
        let mut at = read;
        while self.is_any_at(at) {
            match self.tops.get(&at) {
                Some((_, top)) if *top != at && (start < at.pos(ast) || at.end(ast) < end) => {
                    if is_only_tested(ast, at) {
                        return false;
                    }
                    at = at.parent(ast);
                }
                _ => return true,
            }
        }
        false
    }

    /// Each of `reads` whose `any` reaches its part's type; whether one's
    /// does.
    fn set_any_typed(&mut self, reads: &Reads) -> bool {
        let mut is_any = false;
        for read in &reads.reads {
            if self.carries_any(*read) {
                self.any_typed(*read);
                is_any = true;
            }
        }
        is_any
    }

    /// The value of a part does not fit the type something keeps of it:
    /// by the first read whose `any` reaches it, or the first of all.
    fn reject_first(&mut self, reads: &Reads) {
        let mut first = reads.reads.first().copied();
        for read in &reads.reads {
            if self.carries_any(*read) {
                first = Some(*read);
                break;
            }
        }
        if let Some(read) = first {
            self.readings.reject(read, Rejection::OtherType);
        }
    }

    /// Gives each error of a part's check to one of its `reads`: in the
    /// error's place, the first whose `any` reaches all of it, or the
    /// first; with none there, one of [`Settling::beside`].
    fn blame(
        &mut self,
        errors: &[crate::prelude::Diagnostic],
        reads: &[Node],
    ) -> Result<(), CompilerFailure> {
        let ast = self.ast;
        let unnamed: Vec<(i32, i32)> = errors
            .iter()
            .filter(|error| matches!(error.code(), 2353 | 2561))
            .map(|error| (error.pos(), error.end()))
            .collect();
        for error in errors {
            let (start, end) = (error.pos(), error.end());
            let code = u32::try_from(error.code()).unwrap_or(0);
            let place = self.files.span(self.root, start, end)?;
            if !self.reported.insert((error.code(), place)) {
                continue;
            }
            let inside = reads_within(ast, reads, (start, end));
            // (No value of another type reaches anything: a property its
            // target does not name, where that hides none; two values compared that are never equal;
            // and a name read in the pattern of a function called on the
            // spot, which TypeScript takes for one read before its pattern
            // has it. Not two that `==` converts, row `loose-eq-as-strict`:
            // JavaScript may find them equal.)
            let is_harmless = match code {
                2353 | 2561 => inside
                    .first()
                    .copied()
                    .or_else(|| nearest(ast, reads, (start, end)).map(|(_, node)| node))
                    .is_some_and(|node| self.hides_nothing(node, reads, &unnamed)),
                2454 | 2678 => true,
                2367 => inside
                    .first()
                    .is_some_and(|read| is_strict_equality(ast, *read, (start, end))),
                _ => false,
            };
            if is_harmless {
                continue;
            }
            let reason = Rejection::of_code(code);
            let blamed = if inside.is_empty() {
                self.beside(reads, (start, end), reason == Rejection::Duplicate)
            } else {
                self.whole_or_first(inside, (start, end))
            };
            if let Some(read) = blamed {
                self.readings.reject(read, reason);
            }
        }
        Ok(())
    }

    /// Whether the error at a key of an object literal, `node` or in it, a
    /// property its target does not name, hides no misfit of another of `reads`:
    /// TypeScript tells of the literal's first such property alone, and of a
    /// value that has one nothing else. The literal's value fits, as an
    /// argument or a default, or every read in the value is in the place of
    /// such an error, one of `unnamed`.
    fn hides_nothing(&self, node: Node, reads: &[Node], unnamed: &[(i32, i32)]) -> bool {
        let ast = self.ast;
        let value = value_around(ast, node);
        if self.fitting.contains(&value) {
            return true;
        }
        // (The arguments of a rest parameter are one value.)
        let is_top = |read: Node| {
            self.tops
                .get(&read)
                .is_some_and(|(_, top)| !self.fitting.contains(top))
        };
        let is_of_part = self.tops.get(&node).is_some_and(|(_, top)| *top == value);
        reads.iter().all(|read| {
            let (start, end) = (read.pos(ast), read.end(ast));
            let is_of_value = value.pos(ast) <= start && end <= value.end(ast);
            !(is_of_value || is_of_part && is_top(*read))
                || unnamed.iter().any(|place| place.0 < end && start < place.1)
        })
    }

    /// The first of `inside`, reads in the place from `start` to `end`,
    /// whose `any` reaches all of it, or the first.
    fn whole_or_first(&mut self, inside: &[Node], (start, end): (i32, i32)) -> Option<Node> {
        for read in inside {
            if self.reaches(*read, start, end) {
                return Some(*read);
            }
        }
        inside.first().copied()
    }

    /// The read an error is of whose place, from `start` to `end`, holds
    /// none. Of a duplicate, whose error is at the later member
    /// (`is_later`), it is the last before the place. Else it is one in the
    /// smallest node around the place that has any: of a member's name
    /// (`s.k`) one of the object's; of another place the first after it (what
    /// a pattern assigned to takes, `[o.k] = s`), or the last before it.
    fn beside(&mut self, reads: &[Node], (start, end): (i32, i32), is_later: bool) -> Option<Node> {
        let ast = self.ast;
        if is_later && let Some(before) = reads.iter().rev().find(|read| read.end(ast) <= start) {
            return Some(*before);
        }
        let (read, node) = nearest(ast, reads, (start, end))?;
        if matches!(
            node.kind(ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        ) {
            let object = node.expression(ast);
            let place = (object.pos(ast), object.end(ast));
            let of_object = reads_within(ast, reads, place);
            if let Some(read) = self.whole_or_first(of_object, place) {
                return Some(read);
            }
        }
        Some(read)
    }
}

/// The largest value around `node`, an object literal, a key of one or a
/// value it is in, that is related to a type as one.
fn value_around(ast: &Ast, node: Node) -> Node {
    let mut at = node;
    loop {
        let parent = at.parent(ast);
        let is_part = match parent.kind(ast) {
            SyntaxKind::ComputedPropertyName
            | SyntaxKind::PropertyAssignment
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::GetAccessor
            | SyntaxKind::SetAccessor
            | SyntaxKind::ObjectLiteralExpression
            | SyntaxKind::ArrayLiteralExpression
            | SyntaxKind::SpreadElement
            | SyntaxKind::SpreadAssignment
            | SyntaxKind::ParenthesizedExpression
            | SyntaxKind::ConditionalExpression => true,
            SyntaxKind::ArrowFunction => parent.type_(ast).is_nil(),
            SyntaxKind::BinaryExpression => matches!(
                parent.operator_token(ast).kind(ast),
                SyntaxKind::BarBarToken
                    | SyntaxKind::AmpersandAmpersandToken
                    | SyntaxKind::QuestionQuestionToken
                    | SyntaxKind::CommaToken
            ),
            _ => false,
        };
        if !is_part {
            return at;
        }
        at = parent;
    }
}

/// The smallest node around the place from `start` to `end`, which holds
/// none of `reads`, that has one, and that read: the first after the place,
/// or the last before it.
fn nearest(ast: &Ast, reads: &[Node], (start, end): (i32, i32)) -> Option<(Node, Node)> {
    let from = reads.partition_point(|read| read.end(ast) <= start);
    let around = |read: &Node| {
        let mut at = *read;
        while at.is_some() && (start < at.pos(ast) || at.end(ast) < end) {
            at = at.parent(ast);
        }
        (*read, at)
    };
    let before = from
        .checked_sub(1)
        .and_then(|before| reads.get(before))
        .map(around);
    let after = reads.get(from).map(around);
    match (before, after) {
        (Some(before), Some(after)) => {
            let is_before_nearer = before.1 != after.1
                && after.1.pos(ast) <= before.1.pos(ast)
                && before.1.end(ast) <= after.1.end(ast);
            Some(if is_before_nearer { before } else { after })
        }
        (before, after) => before.or(after),
    }
}

/// Those of `reads`, in source order, in the place from `start` to `end`.
fn reads_within<'a>(ast: &Ast, reads: &'a [Node], (start, end): (i32, i32)) -> &'a [Node] {
    let from = reads.partition_point(|read| read.end(ast) <= start);
    let to = reads.partition_point(|read| read.pos(ast) < end);
    reads.get(from..to).unwrap_or(&[])
}

/// Whether the comparison from `start` to `end` around `read` is a `===` or
/// a `!==`.
fn is_strict_equality(ast: &Ast, read: Node, (start, end): (i32, i32)) -> bool {
    let mut at = read;
    while at.is_some() && at.end(ast) <= end {
        if at.kind(ast) == SyntaxKind::BinaryExpression
            && at.end(ast) == end
            && at.pos(ast) <= start
        {
            return matches!(
                at.operator_token(ast).kind(ast),
                SyntaxKind::EqualsEqualsEqualsToken | SyntaxKind::ExclamationEqualsEqualsToken
            );
        }
        at = at.parent(ast);
    }
    false
}

/// The rest element of the pattern `pattern`, its last.
fn rest_of(ast: &Ast, pattern: Node) -> Option<Node> {
    let last = pattern.elements(ast).iter().last()?;
    last.dot_dot_dot_token(ast).is_some().then_some(last)
}

/// Whether nothing keeps the value of the expression `value`: a statement's
/// own, or one it tests or throws.
fn is_value_dropped(ast: &Ast, value: Node) -> bool {
    matches!(
        value.parent(ast).kind(ast),
        SyntaxKind::ExpressionStatement
            | SyntaxKind::IfStatement
            | SyntaxKind::WhileStatement
            | SyntaxKind::DoStatement
            | SyntaxKind::ForStatement
            | SyntaxKind::SwitchStatement
            | SyntaxKind::CaseClause
            | SyntaxKind::ThrowStatement
    )
}

/// The `satisfies` whose type queries the name `name` (`5 satisfies typeof
/// s`), whose value keeps its own type: every other type written of a name is
/// kept.
fn satisfies_of(ast: &Ast, name: Node) -> Option<Node> {
    let mut at = name;
    let mut is_queried = false;
    loop {
        let parent = at.parent(ast);
        if parent.is_nil() || is_block(ast, parent) {
            return None;
        }
        match parent.kind(ast) {
            SyntaxKind::TypeQuery => is_queried = true,
            SyntaxKind::QualifiedName => {}
            SyntaxKind::SatisfiesExpression => {
                return (is_queried && parent.type_(ast) == at).then_some(parent);
            }
            _ if !is_queried => return None,
            _ => {}
        }
        at = parent;
    }
}

/// Whether the value of `node` is no part of what its parent gives: a
/// conditional's condition, a comma's left operand.
fn is_only_tested(ast: &Ast, node: Node) -> bool {
    let parent = node.parent(ast);
    match parent.kind(ast) {
        SyntaxKind::ConditionalExpression => parent.condition(ast) == node,
        SyntaxKind::BinaryExpression => {
            parent.left(ast) == node
                && parent.operator_token(ast).kind(ast) == SyntaxKind::CommaToken
        }
        _ => false,
    }
}

/// `nodes` and `node`.
fn with(nodes: &[Node], node: Node) -> Vec<Node> {
    let mut all = nodes.to_vec();
    all.push(node);
    all
}
