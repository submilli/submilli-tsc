//! Whether a function of the guard's caller may have the object that a guard reads (PRF-301,
//! D-1738): not one that the program makes, and that no value of it gives away. Each expression that
//! an object comes from is followed back to where it is made (a literal, a `new`, a new list of a
//! method), through names, calls, loops, and what holds it; and from there, on to each use of
//! it (`leaks`), in one walk, whatever the order they are run in.
//!
//! What it does not own: when such a function is run, and what a new list copies of another
//! (`stored`).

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

use rustc_hash::FxHashSet;

use super::bounds::GIVES_ONE;
use super::generics::Invocation;
use super::least::{is_plain_parameter, loop_of};
use super::parts::part_taken;
use super::place_of;
use super::search::{NESTED, given_back, is_run_unseen};
use super::through::{NEW_COPIES, SAME};
use crate::ast::{
    Ast, get_combined_modifier_flags, get_containing_function, get_function_flags,
    get_source_file_of_node, has_syntactic_modifier, is_access_expression, is_assignment_target,
    is_external_module, is_function_like, is_node_descendant_of, skip_parentheses,
};
use crate::predicate_rules::Rules;
use crate::predicate_rules::members::{past_casts, uses_of, write_of};
use crate::predicate_rules::throws::Within;
use crate::prelude::{
    FunctionFlags, ModifierFlags, Name, Node, SignatureKind, SymbolId, SyntaxKind, TypeFlags,
    TypeId,
};

/// The calls, each within the one before it, that a value is followed through as one.
const CALLED: usize = 4;

/// The steps of one walk: past them, the object may be given away.
const WALKED: usize = 2048;

/// The reads from what holds an object to it that are told apart.
const FAR: u8 = 4;

/// The uses of one function that are followed: past them, it may be given away.
const HANDED: usize = 256;

/// What is followed of an object.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Mode {
    /// It alone.
    Itself,
    /// What holds the object that is followed, so many reads from it, whatever else it holds: at
    /// [`FAR`], that many or more.
    Holder(u8),
    /// It, with all that it holds.
    Deep,
}

impl Mode {
    /// Of what holds the object that is followed so.
    pub(super) const fn of_holder(self) -> Self {
        match self {
            Self::Itself => Self::Holder(1),
            Self::Holder(far) if far < FAR => Self::Holder(far.saturating_add(1)),
            Self::Holder(_) | Self::Deep => self,
        }
    }

    /// Of what is read of an object that is followed so.
    pub(super) const fn of_read(self) -> Self {
        match self {
            Self::Holder(0 | 1) => Self::Itself,
            Self::Holder(far) if far < FAR => Self::Holder(far.saturating_sub(1)),
            Self::Itself | Self::Holder(_) | Self::Deep => self,
        }
    }
}

/// What a walk found of an object that no function of the guard's caller has.
#[derive(Default)]
pub(in crate::predicate_rules) struct Reached {
    /// Where it, and each that it is made of or read of, is made.
    pub(super) makers: Vec<Node>,
    /// The calls and the writes that take an element from a list that it may be.
    pub(super) takes: Vec<Node>,
    /// Whether what a module or a class declares holds it: any function of theirs may write it.
    pub(super) is_shared: bool,
    /// Whether it, or what holds it, may hold what no type of the program says: what a cast hides, or
    /// what `Object.assign` or a spread copies past the type of its source.
    pub(super) is_hiding: bool,
    /// What `Object.assign` and the spreads of a literal copy into it, or into what holds it.
    pub(super) copied: Vec<Node>,
}

/// The functions that the walk is in, each with the call that it came to it by.
pub(super) type Came = Rc<[(Node, Node)]>;

/// What is left to follow.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Task {
    /// Where the value of this expression is made.
    Value(Node, Mode, Came),
    /// What is done with the value that this expression gives.
    Flow(Node, Mode, Came),
    /// What is done with the value of this name.
    Name(SymbolId, Mode, Came),
    /// What a class gives its private member, declared here, and does with it.
    Slot(Node, Mode),
}

/// One walk, from what a guard reads.
#[derive(Default)]
pub(super) struct Walk {
    left: Vec<Task>,
    met: FxHashSet<Task>,
    /// As those of [`Reached`].
    makers: Vec<Node>,
    pub(super) takes: Vec<Node>,
    pub(super) is_shared: bool,
    pub(super) is_hiding: bool,
    pub(super) copied: Vec<Node>,
    /// The guard, and the calls that it, or what it runs, makes, where all are told.
    guard: Option<(Node, Rc<[Invocation]>)>,
}

impl Walk {
    pub(super) fn value(&mut self, ast: &Ast, node: Node, mode: Mode, came: &Came) {
        self.left
            .push(Task::Value(node, mode, around(ast, came, node)));
    }

    pub(super) fn flow(&mut self, ast: &Ast, node: Node, mode: Mode, came: &Came) {
        self.left
            .push(Task::Flow(node, mode, around(ast, came, node)));
    }

    pub(super) fn name(&mut self, symbol: SymbolId, mode: Mode, came: &Came) {
        self.left.push(Task::Name(symbol, mode, Rc::clone(came)));
    }

    pub(super) fn slot(&mut self, member: Node, mode: Mode) {
        self.left.push(Task::Slot(member, mode));
    }

    /// Notes that `node` makes an object, which goes where that is used.
    fn made(&mut self, ast: &Ast, node: Node, mode: Mode, came: &Came) {
        self.makers.push(node);
        self.flow(ast, node, mode, came);
    }
}

/// `came` with `function`, run by `call`: past so many, that alone, which any call may have led to.
pub(super) fn into_call(came: &Came, function: Node, call: Node) -> Came {
    let before = if came.len() < CALLED { &came[..] } else { &[] };
    before.iter().copied().chain([(function, call)]).collect()
}

/// What `came` says of `node`: the calls of the functions that it is in.
pub(super) fn around(ast: &Ast, came: &Came, node: Node) -> Came {
    let mut left = &came[..];
    while let Some((&(function, _), before)) = left.split_last() {
        if is_node_descendant_of(ast, node, function) {
            break;
        }
        left = before;
    }
    if left.len() == came.len() {
        Rc::clone(came)
    } else {
        Rc::from(left)
    }
}

/// The call that `came` came to `function` by, with what it came to that by.
pub(super) fn out_of_call(came: &Came, function: Node) -> Option<(Node, Came)> {
    let (&(last, call), before) = came.split_last()?;
    (last == function).then(|| (call, Rc::from(before)))
}

/// The argument of `call` at `place`; none past one that is spread. (`Some(None)`: there is none.)
#[expect(
    clippy::option_option,
    reason = "an argument that is left out is told, and one past a spread is not"
)]
fn argument_of(ast: &Ast, call: Node, place: usize) -> Option<Option<Node>> {
    if call.kind(ast) == SyntaxKind::NewExpression && call.argument_list(ast).is_nil() {
        return Some(None);
    }
    for (at, argument) in call.arguments(ast).iter().enumerate() {
        (argument.kind(ast) != SyntaxKind::SpreadElement).then_some(())?;
        if at == place {
            return Some(Some(argument));
        }
    }
    Some(None)
}

/// Each `this` of `function`, or of the initializer of a field, itself; none where it calls or reads
/// by `super` what its base has.
fn find_uses_of_this(ast: &Ast, function: Node) -> Option<Vec<Node>> {
    let mut found = Vec::new();
    let mut stack = vec![function];
    while let Some(node) = stack.pop() {
        match node.kind(ast) {
            SyntaxKind::ThisKeyword => found.push(node),
            SyntaxKind::SuperKeyword if is_access_expression(ast, node.parent(ast)) => return None,
            _ => {}
        }
        let is_apart = node != function
            && (is_function_like(ast, node) && node.kind(ast) != SyntaxKind::ArrowFunction
                || crate::ast::is_class_like(ast, node));
        if !is_apart {
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
        }
    }
    Some(found)
}

impl Rules<'_, '_, '_> {
    /// [`find_uses_of_this`], asked once of a function; none where the allowance ends.
    pub(super) fn uses_of_this(&mut self, function: Node) -> Option<Rc<[Node]>> {
        if let Some(known) = self.writers.uses_of_this.get(&function) {
            return known.clone();
        }
        let found = self
            .pay_walk(function)
            .then(|| find_uses_of_this(self.ast, function))
            .flatten()
            .map(Rc::from);
        self.writers.uses_of_this.insert(function, found.clone());
        found
    }

    /// Whether the member `name`, or one of any name, may be what an accessor of the program gives, or
    /// takes: that may be the object itself, or one that is held elsewhere.
    pub(super) fn may_be_accessor(&mut self, name: Option<Name>) -> bool {
        let implicit = self.implicit();
        implicit.has_accessor(name)
    }

    /// [`Self::may_be_accessor`], of the member that the access `node` is of.
    pub(super) fn is_of_accessor(&mut self, node: Node) -> bool {
        let ast = self.ast;
        if node.kind(ast) == SyntaxKind::PropertyAccessExpression
            && node.name(ast).kind(ast) == SyntaxKind::PrivateIdentifier
        {
            return self.declared_by(node).is_none_or(|member| {
                matches!(
                    member.kind(ast),
                    SyntaxKind::GetAccessor | SyntaxKind::SetAccessor
                )
            });
        }
        let (name, is_known) = self.checker.get_accessed_property_name(node);
        let of = node.expression(ast);
        if !is_known && (self.is_array_value(of) || self.is_string_value(of)) {
            return false;
        }
        self.may_be_accessor(Some(name).filter(|_| is_known))
    }

    /// [`Self::may_be_accessor`], of the part `part` of a pattern.
    pub(super) fn is_part_of_accessor(&mut self, part: Node) -> bool {
        let ast = self.ast;
        part.parent(ast).kind(ast) == SyntaxKind::ObjectBindingPattern
            && part.dot_dot_dot_token(ast).is_nil()
            && self.may_be_accessor(part_taken(ast, part).map(|(name, _)| name))
    }

    /// What the value of `of` may be: each object with where it is made, where no
    /// function of the caller of the guard that `within` starts from may have it; none where one
    /// may. Asked once of a name.
    pub(super) fn makers_of(&mut self, of: Node, within: &Within) -> Option<Rc<Reached>> {
        let of = past_casts(self.ast, of);
        let stores = self.stores_of(within);
        // (Its type here may be narrower than at its other reads.)
        if self.holds_nothing(of) {
            return Some(Rc::new(Reached::default()));
        }
        let of = self.first_named(of);
        let named = self
            .symbol_named(of)
            .map(|symbol| self.checker.sym(symbol).value_declaration)
            .filter(|declaration| declaration.is_some());
        let asked = (named.unwrap_or(of), stores.key);
        if let Some(known) = self.writers.makers.get(&asked) {
            return known.clone();
        }
        let guard = within
            .first()
            .filter(|_| stores.around.is_some() && !stores.is_untold())
            .map(|&(guard, _)| (guard, stores.calls));
        let mut reached = self.walk_from(of, guard.clone());
        // (What others hold too, any call of theirs gives, not those of the guard alone.)
        if guard.is_some() && reached.as_ref().is_some_and(|reached| reached.is_shared) {
            reached = self.walk_from(of, None);
        }
        let reached = reached.map(Rc::new);
        self.writers.makers.insert(asked, reached.clone());
        reached
    }

    /// What `of` names, by each `const` that is given the name of another.
    fn first_named(&mut self, of: Node) -> Node {
        let mut of = of;
        for _ in 0..WALKED {
            let Some(symbol) = self.symbol_named(of).filter(|_| self.pay(1)) else {
                break;
            };
            let Some(value) = self.value_of_const(symbol) else {
                break;
            };
            let value = past_casts(self.ast, value);
            if value.kind(self.ast) != SyntaxKind::Identifier || self.holds_nothing(value) {
                break;
            }
            of = value;
        }
        of
    }

    /// One walk from `of`, where a parameter is what the calls that `guard` runs give it, or each of
    /// the program.
    fn walk_from(&mut self, of: Node, guard: Option<(Node, Rc<[Invocation]>)>) -> Option<Reached> {
        let mut walk = Walk {
            guard,
            ..Walk::default()
        };
        walk.value(self.ast, of, Mode::Itself, &Rc::from([]));
        self.walk_on(&mut walk)?;
        Some(Reached {
            makers: walk.makers,
            takes: walk.takes,
            is_shared: walk.is_shared,
            is_hiding: walk.is_hiding,
            copied: walk.copied,
        })
    }

    fn walk_on(&mut self, walk: &mut Walk) -> Option<()> {
        while let Some(task) = walk.left.pop() {
            if !walk.met.insert(task.clone()) {
                continue;
            }
            (walk.met.len() <= WALKED && self.pay(1)).then_some(())?;
            match task {
                Task::Value(node, mode, came) => self.trace_value(node, mode, &came, walk)?,
                Task::Flow(node, mode, came) => self.follow(node, mode, &came, walk)?,
                Task::Name(symbol, mode, came) => self.follow_name(symbol, mode, &came, walk)?,
                Task::Slot(member, mode) => self.trace_slot(member, mode, walk)?,
            }
        }
        Some(())
    }

    /// Whether each value of `node` is a primitive or a function with no member: no object that is
    /// read of. (What is said to be `never` is whatever a cast says so of.)
    pub(super) fn holds_nothing(&mut self, node: Node) -> bool {
        self.type_of(node)
            .is_some_and(|ty| self.is_type_of_nothing(ty))
    }

    fn is_type_of_nothing(&mut self, ty: TypeId) -> bool {
        !self.checker.ty(ty).flags.intersects(TypeFlags::NEVER)
            && self.parts_of(ty, TypeFlags::UNION).into_iter().all(|part| {
                self.checker.ty(part).flags.intersects(TypeFlags::PRIMITIVE)
                    || self.is_function_type(part) && !self.has_own_members(part)
            })
    }

    fn is_function_type(&mut self, part: TypeId) -> bool {
        !self
            .checker
            .get_signatures_of_type(part, SignatureKind::CALL)
            .is_empty()
    }

    fn has_own_members(&mut self, part: TypeId) -> bool {
        !self.checker.get_properties_of_type(part).is_empty()
    }

    /// Whether `node` may be a function with members: where that goes, its type may say nothing of
    /// them.
    pub(super) fn may_be_function_with_members(&mut self, node: Node) -> bool {
        self.type_of(node).is_some_and(|ty| {
            self.parts_of(ty, TypeFlags::UNION)
                .into_iter()
                .any(|part| self.is_function_type(part) && self.has_own_members(part))
        })
    }

    /// `mode`, but of a list whose elements are no objects, which holds none: by the type of what
    /// names it, as a literal's own says less than what it is given to (`const rows: O[] = []`).
    pub(super) fn mode_there(&mut self, node: Node, mode: Mode) -> Mode {
        let is_named =
            node.kind(self.ast) == SyntaxKind::Identifier || is_access_expression(self.ast, node);
        let holds_none = is_named
            && self
                .type_of(node)
                .and_then(|ty| self.elements_of(ty))
                .is_some_and(|(_, of_all)| self.is_type_of_nothing(of_all));
        if holds_none { Mode::Itself } else { mode }
    }

    /// Adds to `walk` where the value of `node` is made; none where that is not told.
    fn trace_value(&mut self, node: Node, mode: Mode, came: &Came, walk: &mut Walk) -> Option<()> {
        let ast = self.ast;
        walk.is_hiding |= self.is_cast_untold(node);
        let node = past_casts(ast, node);
        if self.holds_nothing(node) {
            return Some(());
        }
        (!self.may_be_function_with_members(node)).then_some(())?;
        let mode = self.mode_there(node, mode);
        match node.kind(ast) {
            SyntaxKind::ArrayLiteralExpression => {
                walk.made(ast, node, mode, came);
                for element in node.elements(ast).iter().filter(|_| mode == Mode::Deep) {
                    let of = if element.kind(ast) == SyntaxKind::SpreadElement {
                        element.expression(ast)
                    } else {
                        element
                    };
                    walk.value(ast, of, mode, came);
                }
            }
            SyntaxKind::ObjectLiteralExpression => {
                walk.made(ast, node, mode, came);
                self.trace_members(node, mode, came, walk)?;
            }
            SyntaxKind::NewExpression => self.trace_new(node, mode, came, walk)?,
            SyntaxKind::Identifier => self.trace_name(node, mode, came, walk)?,
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                match self.slot_read(node) {
                    Some(member) => walk.slot(member, mode),
                    None => {
                        (!self.is_of_accessor(node)).then_some(())?;
                        walk.value(ast, node.expression(ast), Mode::Deep, came);
                    }
                }
            }
            SyntaxKind::ThisKeyword => {
                // (What a method is called of, or a constructor makes.)
                let (function, call) = came.last().copied()?;
                let (_, before) = out_of_call(came, function)?;
                is_node_descendant_of(ast, node, function).then_some(())?;
                if call.kind(ast) == SyntaxKind::NewExpression {
                    walk.value(ast, call, mode, &before);
                } else {
                    let callee = skip_parentheses(ast, call.expression(ast));
                    is_access_expression(ast, callee).then_some(())?;
                    walk.value(ast, callee.expression(ast), mode, &before);
                }
            }
            SyntaxKind::ConditionalExpression => {
                walk.value(ast, node.when_true(ast), mode, came);
                walk.value(ast, node.when_false(ast), mode, came);
            }
            SyntaxKind::BinaryExpression => {
                match node.operator_token(ast).kind(ast) {
                    SyntaxKind::AmpersandAmpersandToken
                    | SyntaxKind::CommaToken
                    | SyntaxKind::EqualsToken => {}
                    SyntaxKind::BarBarToken | SyntaxKind::QuestionQuestionToken => {
                        walk.value(ast, node.left(ast), mode, came);
                    }
                    _ => return None,
                }
                walk.value(ast, node.right(ast), mode, came);
            }
            SyntaxKind::CallExpression => self.trace_call(node, mode, came, walk)?,
            _ => return None,
        }
        Some(())
    }

    /// Whether `node` is cast to what its own type does not say that it is: what it holds may lack
    /// what is read of it (`set(z as O)`).
    fn is_cast_untold(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let mut at = skip_parentheses(ast, node);
        while super::wider::is_written_on(ast, at) {
            let inner = skip_parentheses(ast, at.expression(ast));
            let is_cast = at.kind(ast) != SyntaxKind::NonNullExpression;
            let types = self.type_of(inner).zip(self.type_of(at));
            if is_cast && types.is_none_or(|(from, to)| from != to && !self.is_of(from, to)) {
                return true;
            }
            at = inner;
        }
        false
    }

    /// [`Self::functions_run`], and of a package the method of an object that is made by its class there,
    /// which no other class may override.
    pub(super) fn functions_followed(&mut self, callee: Node) -> Option<Vec<Node>> {
        let functions = self.functions_run(callee);
        if functions.is_some() || callee.kind(self.ast) != SyntaxKind::PropertyAccessExpression {
            return functions;
        }
        let ast = self.ast;
        let method = self.declared_by(callee)?;
        let mut made = skip_parentheses(ast, callee.expression(ast));
        if let Some(symbol) = self.symbol_named(made) {
            made = self.value_of_const(symbol)?;
        }
        let is_own = method.kind(ast) == SyntaxKind::MethodDeclaration
            && method.body(ast).is_some()
            && made.kind(ast) == SyntaxKind::NewExpression
            && self.class_named(made.expression(ast)) == Some(Some(method.parent(ast)));
        is_own.then(|| vec![method])
    }

    /// Whether what copies the members of `source` into an object of the type of `into` may write one
    /// that the type of `source` does not name, nor `named`, which are written after it.
    pub(super) fn may_copy_untold(&mut self, source: Node, into: Node, named: &[Name]) -> bool {
        let ast = self.ast;
        let ast = self.ast;
        // (What is written there names each member that it has.)
        let of = skip_parentheses(ast, source);
        let is_written = of.kind(ast) == SyntaxKind::ObjectLiteralExpression
            && !of
                .properties(ast)
                .iter()
                .any(|member| member.kind(ast) == SyntaxKind::SpreadAssignment);
        if is_written {
            return false;
        }
        let Some((from, into)) = self.type_of(source).zip(self.type_of(into)) else {
            return true;
        };
        let from = self.parts_of(from, TypeFlags::UNION);
        for part in self.parts_of(into, TypeFlags::UNION) {
            let members = self.checker.get_properties_of_type(part).to_vec();
            let asked = from.len().saturating_add(named.len());
            if !self.pay(members.len().saturating_mul(asked) / 16) {
                return true;
            }
            for member in members {
                let name = self.checker.sym(member).name;
                let is_told = named.contains(&name)
                    || from.iter().all(|&from| {
                        self.checker.ty(from).flags.intersects(TypeFlags::PRIMITIVE)
                            || self.checker.get_property_of_type(from, &name) != SymbolId::NIL
                    });
                if !is_told {
                    return true;
                }
            }
        }
        false
    }

    /// Adds to `walk` what the members of the object literal `node` are given, of which no function
    /// may give the object itself.
    fn trace_members(
        &mut self,
        node: Node,
        mode: Mode,
        came: &Came,
        walk: &mut Walk,
    ) -> Option<()> {
        let ast = self.ast;
        for (at, member) in node.properties(ast).iter().enumerate() {
            let value = match member.kind(ast) {
                SyntaxKind::PropertyAssignment => {
                    let value = past_casts(ast, member.initializer(ast));
                    let is_own = value.kind(ast) == SyntaxKind::FunctionExpression;
                    (!is_own || self.uses_of_this(value)?.is_empty()).then_some(value)?
                }
                SyntaxKind::ShorthandPropertyAssignment => member.name(ast),
                SyntaxKind::SpreadAssignment => {
                    let from = member.expression(ast);
                    let after = node.properties(ast).iter().skip(at.saturating_add(1));
                    let named: Vec<Name> = after
                        .map(|member| member.symbol(ast))
                        .filter(|&symbol| symbol != SymbolId::NIL)
                        .map(|symbol| self.checker.sym(symbol).name)
                        .collect();
                    walk.is_hiding |= self.may_copy_untold(from, node, &named);
                    walk.copied.push(from);
                    from
                }
                _ => {
                    // (What lists or copies its members holds what a getter gives.)
                    let is_method = member.kind(ast) == SyntaxKind::MethodDeclaration;
                    (is_method || mode != Mode::Deep).then_some(())?;
                    self.uses_of_this(member)?.is_empty().then_some(())?;
                    continue;
                }
            };
            if mode == Mode::Deep {
                walk.value(ast, value, mode, came);
            }
        }
        Some(())
    }

    /// [`Self::trace_value`], of the `new` expression `node`.
    fn trace_new(&mut self, node: Node, mode: Mode, came: &Came, walk: &mut Walk) -> Option<()> {
        let ast = self.ast;
        let Some(class) = self.class_named(node.expression(ast))? else {
            self.is_collection(node).then_some(())?;
            walk.made(ast, node, mode, came);
            if let Some(list) = argument_of(ast, node, 0)?.filter(|_| mode == Mode::Deep) {
                walk.value(ast, list, mode, came);
            }
            return Some(());
        };
        walk.made(ast, node, mode, came);
        let mut class = class;
        // Whether a class that extends this one gives its constructor what that is written with.
        let mut is_by_super = false;
        for _ in 0..NESTED {
            self.pay_walk(class).then_some(())?;
            for member in class.members(ast).iter() {
                let is_run = match member.kind(ast) {
                    SyntaxKind::Constructor => member.body(ast).is_some(),
                    SyntaxKind::PropertyDeclaration
                    | SyntaxKind::GetAccessor
                    | SyntaxKind::SetAccessor => {
                        !has_syntactic_modifier(ast, member, ModifierFlags::STATIC)
                    }
                    // (No call shows that an operator runs it.)
                    SyntaxKind::MethodDeclaration => is_run_unseen(ast, member),
                    _ => false,
                };
                if !is_run {
                    continue;
                }
                let is_constructor = member.kind(ast) == SyntaxKind::Constructor;
                if is_constructor && is_by_super {
                    member.parameters(ast).is_empty().then_some(())?;
                }
                is_by_super |= is_constructor;
                let within = into_call(came, member, node);
                for &used in self.uses_of_this(member)?.iter() {
                    walk.flow(ast, used, mode, &within);
                }
                if is_constructor {
                    given_back(ast, member).is_empty().then_some(())?;
                    self.trace_parameter_properties(member, node, mode, came, walk)?;
                } else if mode == Mode::Deep
                    && member.kind(ast) == SyntaxKind::PropertyDeclaration
                    && member.initializer(ast).is_some()
                {
                    walk.value(ast, member.initializer(ast), mode, &within);
                }
            }
            if crate::ast::get_class_extends_heritage_element(ast, class).is_nil() {
                return Some(());
            }
            class = self.base_of(class)?;
        }
        None
    }

    /// Adds to `walk` what `call`, a `new`, gives the members that `constructor` declares with its
    /// parameters.
    fn trace_parameter_properties(
        &mut self,
        constructor: Node,
        call: Node,
        mode: Mode,
        came: &Came,
        walk: &mut Walk,
    ) -> Option<()> {
        let ast = self.ast;
        for (place, parameter) in constructor.parameters(ast).iter().enumerate() {
            let is_one = crate::ast::is_parameter_property_declaration(ast, parameter, constructor);
            if !is_one || mode != Mode::Deep {
                continue;
            }
            if let Some(argument) = argument_of(ast, call, place)? {
                walk.value(ast, argument, mode, came);
            }
            if parameter.initializer(ast).is_some() {
                walk.value(ast, parameter.initializer(ast), mode, came);
            }
        }
        Some(())
    }

    /// [`Self::trace_value`], of the call `node`.
    fn trace_call(&mut self, node: Node, mode: Mode, came: &Came, walk: &mut Walk) -> Option<()> {
        let ast = self.ast;
        let callee = skip_parentheses(ast, node.expression(ast));
        if !self.is_builtin_member(callee) {
            for function in self.functions_followed(callee)? {
                (get_function_flags(ast, function) == FunctionFlags::NORMAL).then_some(())?;
                let within = into_call(came, function, node);
                for value in given_back(ast, function) {
                    walk.value(ast, value, mode, &within);
                }
            }
            return Some(());
        }
        (callee.kind(ast) == SyntaxKind::PropertyAccessExpression).then_some(())?;
        let of = callee.expression(ast);
        let method = callee.name(ast).text(ast);
        let first = argument_of(ast, node, 0)?;
        let is_deep = mode == Mode::Deep;
        if self.is_global(skip_parentheses(ast, of)) {
            match method {
                "assign" => {
                    walk.value(ast, first?, mode, came);
                    let sources = node.arguments(ast).iter().skip(1).filter(|_| is_deep);
                    for source in sources {
                        (source.kind(ast) != SyntaxKind::SpreadElement).then_some(())?;
                        walk.value(ast, source, mode, came);
                    }
                    return Some(());
                }
                "from" if argument_of(ast, node, 1)?.is_some() => {
                    walk.made(ast, node, mode, came);
                    let by = argument_of(ast, node, 1)??;
                    return if is_deep {
                        self.trace_callback(by, came, walk)
                    } else {
                        Some(())
                    };
                }
                "entries" | "from" | "fromEntries" | "of" | "values" => {
                    walk.made(ast, node, mode, came);
                    for argument in node.arguments(ast).iter().filter(|_| is_deep) {
                        walk.value(ast, argument, mode, came);
                    }
                    return Some(());
                }
                "keys" | "parse" => {
                    walk.made(ast, node, mode, came);
                    return Some(());
                }
                _ => return None,
            }
        }
        if self.is_string_value(of) || method == "keys" {
            walk.made(ast, node, mode, came);
        } else if GIVES_ONE.contains(&method) || method == "get" {
            walk.value(ast, of, Mode::Deep, came);
        } else if matches!(
            method,
            "add" | "copyWithin" | "fill" | "reverse" | "set" | "sort"
        ) {
            walk.value(ast, of, mode, came);
        } else if matches!(method, "flatMap" | "map") {
            walk.made(ast, node, mode, came);
            if is_deep {
                self.trace_callback(first?, came, walk)?;
            }
        } else if NEW_COPIES.contains(&method)
            || SAME.contains(&method)
            || matches!(method, "entries" | "flat" | "toArray")
        {
            walk.made(ast, node, mode, came);
            if is_deep {
                walk.value(ast, of, mode, came);
                for argument in node.arguments(ast).iter().filter(|_| method != "filter") {
                    (argument.kind(ast) != SyntaxKind::SpreadElement).then_some(())?;
                    walk.value(ast, argument, mode, came);
                }
            }
        } else {
            return None;
        }
        Some(())
    }

    /// Adds to `walk` what the function `by`, given to a method that makes a list of what it gives,
    /// gives back.
    fn trace_callback(&mut self, by: Node, came: &Came, walk: &mut Walk) -> Option<()> {
        let ast = self.ast;
        for function in self.functions_given(by)? {
            (get_function_flags(ast, function) == FunctionFlags::NORMAL).then_some(())?;
            for value in given_back(ast, function) {
                walk.value(ast, value, Mode::Deep, came);
            }
        }
        Some(())
    }

    /// The functions that `node`, given to a call, holds: one that is written there, or one of a
    /// name.
    pub(super) fn functions_given(&mut self, node: Node) -> Option<Vec<Node>> {
        let ast = self.ast;
        let node = skip_parentheses(ast, node);
        match node.kind(ast) {
            SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression => Some(vec![node]),
            SyntaxKind::Identifier | SyntaxKind::PropertyAccessExpression => {
                self.functions_called(node)
            }
            _ => None,
        }
    }

    /// [`Self::trace_value`], of the name `node`: what each value given to it is.
    fn trace_name(&mut self, node: Node, mode: Mode, came: &Came, walk: &mut Walk) -> Option<()> {
        let ast = self.ast;
        let symbol = self.symbol_named(node)?;
        let declaration = self.checker.sym(symbol).value_declaration;
        if let Some(Some(class)) = self.class_named(node) {
            // (What a class holds is its statics.)
            for member in class.members(ast).iter().filter(|_| mode == Mode::Deep) {
                let is_one = member.kind(ast) == SyntaxKind::PropertyDeclaration
                    && has_syntactic_modifier(ast, member, ModifierFlags::STATIC);
                if is_one && member.initializer(ast).is_some() {
                    walk.value(ast, member.initializer(ast), mode, came);
                }
            }
            walk.makers.push(class);
            walk.name(symbol, mode, came);
            return Some(());
        }
        declaration.is_some().then_some(())?;
        // (What another call gives a name that is declared around the function is there too.)
        let came = &around(ast, came, declaration);
        match declaration.kind(ast) {
            SyntaxKind::VariableDeclaration | SyntaxKind::BindingElement => {
                self.trace_declared(declaration, mode, came, walk)?;
            }
            SyntaxKind::Parameter if is_plain_parameter(ast, declaration) => {
                for (argument, mode, came) in
                    self.given_to_parameter(declaration, mode, came, walk)?
                {
                    walk.value(ast, argument, mode, &came);
                }
            }
            _ => return None,
        }
        if self.checker.is_symbol_assigned(symbol) {
            self.trace_assigned(symbol, declaration, mode, came, walk)?;
        }
        Some(())
    }

    /// Adds to `walk` what `declaration`, of a variable or a part of a pattern, gives its name.
    fn trace_declared(
        &mut self,
        declaration: Node,
        mode: Mode,
        came: &Came,
        walk: &mut Walk,
    ) -> Option<()> {
        let ast = self.ast;
        let mut whole = declaration;
        let mut mode = mode;
        while whole.kind(ast) == SyntaxKind::BindingElement {
            if whole.initializer(ast).is_some() {
                walk.value(ast, whole.initializer(ast), mode, came);
            }
            (!self.is_part_of_accessor(whole)).then_some(())?;
            mode = Mode::Deep;
            whole = whole.parent(ast).parent(ast);
        }
        if whole.kind(ast) == SyntaxKind::Parameter {
            whole.initializer(ast).is_nil().then_some(())?;
            for (argument, mode, came) in self.given_to_parameter(whole, mode, came, walk)? {
                walk.value(ast, argument, mode, &came);
            }
            return Some(());
        }
        (whole.kind(ast) == SyntaxKind::VariableDeclaration).then_some(())?;
        if whole.initializer(ast).is_some() {
            walk.value(ast, whole.initializer(ast), mode, came);
        } else if let Some(statement) = loop_of(ast, whole) {
            walk.value(ast, statement.expression(ast), Mode::Deep, came);
        }
        Some(())
    }

    /// Adds to `walk` what each assignment gives the name `symbol`; none where one is of a pattern.
    fn trace_assigned(
        &mut self,
        symbol: SymbolId,
        declaration: Node,
        mode: Mode,
        came: &Came,
        walk: &mut Walk,
    ) -> Option<()> {
        let ast = self.ast;
        for used in self.uses_told(symbol, declaration)? {
            if !is_assignment_target(ast, used) {
                continue;
            }
            let write = write_of(ast, used)?;
            (write.kind(ast) == SyntaxKind::BinaryExpression).then_some(())?;
            walk.value(ast, write.right(ast), mode, came);
        }
        Some(())
    }

    /// Each use of the name `symbol`, where no other file has it.
    pub(super) fn uses_told(&mut self, symbol: SymbolId, declaration: Node) -> Option<Vec<Node>> {
        let ast = self.ast;
        let exported = ModifierFlags::EXPORT | ModifierFlags::AMBIENT;
        let is_given_out = get_combined_modifier_flags(ast, declaration).intersects(exported);
        // (Not the function around that: a name within one with a parameter of that name is not read.)
        let mut scope = get_containing_function(ast, declaration);
        if scope.is_nil() {
            scope = get_source_file_of_node(ast, declaration);
            (self.is_script || is_external_module(ast, scope)).then_some(())?;
        }
        (!is_given_out && self.pay_walk(scope)).then_some(())?;
        let spelled = declaration.name(ast).text(ast);
        let mut uses = Vec::new();
        for used in uses_of(ast, scope, spelled) {
            let around = used.parent(ast);
            // (Whatever they resolve to.)
            let is_given = matches!(
                around.kind(ast),
                SyntaxKind::ExportSpecifier | SyntaxKind::ShorthandPropertyAssignment
            );
            // (`{ w: x }`, a member of that name, is no use of the variable `w`.)
            let is_member = matches!(
                around.kind(ast),
                SyntaxKind::GetAccessor
                    | SyntaxKind::MethodDeclaration
                    | SyntaxKind::MethodSignature
                    | SyntaxKind::PropertyAssignment
                    | SyntaxKind::PropertyDeclaration
                    | SyntaxKind::PropertySignature
                    | SyntaxKind::SetAccessor
            ) && around.name(ast) == used;
            if around != declaration && !is_member && (is_given || self.is_name_of(used, symbol)) {
                uses.push(used);
            }
        }
        Some(uses)
    }

    /// What `parameter` is given, by the call that `came` says, or by each that runs its function;
    /// none of one that the guard's caller gives.
    fn given_to_parameter(
        &mut self,
        parameter: Node,
        mode: Mode,
        came: &Came,
        walk: &Walk,
    ) -> Option<Vec<(Node, Mode, Came)>> {
        let ast = self.ast;
        let function = parameter.parent(ast);
        let place = place_of(ast, function, parameter)?;
        // (No call gives what an accessor takes.)
        matches!(
            function.kind(ast),
            SyntaxKind::ArrowFunction
                | SyntaxKind::Constructor
                | SyntaxKind::FunctionDeclaration
                | SyntaxKind::FunctionExpression
                | SyntaxKind::MethodDeclaration
        )
        .then_some(())?;
        if let Some((call, before)) = out_of_call(came, function) {
            let is_made = call.kind(ast) == SyntaxKind::NewExpression;
            (is_made == (function.kind(ast) == SyntaxKind::Constructor)).then_some(())?;
            let argument = argument_of(ast, call, place)?;
            return Some(
                argument
                    .map(|one| (one, mode, before))
                    .into_iter()
                    .collect(),
            );
        }
        if let Some((list, at)) = self.listed_for(function) {
            return if at.checked_sub(1) == Some(place) {
                Some(vec![(list, Mode::Deep, Rc::clone(came))])
            } else if at.checked_add(1) == Some(place) {
                Some(vec![(list, mode, Rc::clone(came))])
            } else {
                None
            };
        }
        let calls: Vec<Node> = match &walk.guard {
            Some((guard, _)) if is_node_descendant_of(ast, *guard, function) => return None,
            Some((_, calls)) => {
                // (One that is written within another has what that has, whoever calls it.)
                let is_within = get_containing_function(ast, function).is_some();
                (!is_within || self.is_called_alone(function)).then_some(())?;
                let of = calls.iter().filter(|run| run.function == function);
                of.map(|run| run.call).collect()
            }
            None => self.calls_or_none_of(function)?.to_vec(),
        };
        let mut given = Vec::new();
        for call in calls {
            call.is_some().then_some(())?;
            let argument = argument_of(ast, call, place)?;
            given.extend(argument.map(|one| (one, mode, Rc::from([]))));
        }
        Some(given)
    }

    /// Whether `function` is given to nothing that keeps it, or that is not told: each use of it, by
    /// the name of a `const` or of a parameter of a function of the program too, is a call.
    fn is_called_alone(&mut self, function: Node) -> bool {
        if let Some(&known) = self.writers.called_alone.get(&function) {
            return known;
        }
        let is_one = self.find_whether_called_alone(function).is_some();
        self.writers.called_alone.insert(function, is_one);
        is_one
    }

    fn find_whether_called_alone(&mut self, function: Node) -> Option<()> {
        let ast = self.ast;
        let mut left = match function.kind(ast) {
            SyntaxKind::FunctionDeclaration => self.uses_told(function.symbol(ast), function)?,
            SyntaxKind::ArrowFunction => vec![function],
            SyntaxKind::FunctionExpression if function.name(ast).is_nil() => vec![function],
            _ => return None,
        };
        let mut met: FxHashSet<Node> = FxHashSet::default();
        while let Some(held) = left.pop() {
            if !met.insert(held) {
                continue;
            }
            (met.len() <= HANDED && self.pay(1)).then_some(())?;
            let mut used = held;
            while used.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
                used = used.parent(ast);
            }
            let around = used.parent(ast);
            match around.kind(ast) {
                SyntaxKind::CallExpression if around.expression(ast) == used => {}
                SyntaxKind::CallExpression => {
                    let arguments = around.arguments(ast);
                    let place = arguments.iter().position(|one| one == used)?;
                    let mut before = arguments.iter().take(place);
                    before
                        .all(|one| one.kind(ast) != SyntaxKind::SpreadElement)
                        .then_some(())?;
                    let callee = skip_parentheses(ast, around.expression(ast));
                    (!self.is_builtin_member(callee)).then_some(())?;
                    for given in self.functions_run(callee)? {
                        // (None takes it.)
                        let takes_rest = given
                            .parameters(ast)
                            .last()
                            .is_some_and(|last| last.dot_dot_dot_token(ast).is_some());
                        let Some(parameter) = given.parameters(ast).iter().nth(place) else {
                            (!takes_rest).then_some(())?;
                            continue;
                        };
                        let symbol = parameter.symbol(ast);
                        (is_plain_parameter(ast, parameter)
                            && symbol != SymbolId::NIL
                            && !self.checker.is_symbol_assigned(symbol))
                        .then_some(())?;
                        left.extend(self.uses_told(symbol, parameter)?);
                    }
                }
                SyntaxKind::VariableDeclaration
                    if around.name(ast).kind(ast) == SyntaxKind::Identifier
                        && crate::ast::is_var_const(ast, around) =>
                {
                    left.extend(self.uses_told(around.symbol(ast), around)?);
                }
                _ => return None,
            }
        }
        Some(())
    }

    /// Where the member that the access `node` reads is declared, where only its class may write it:
    /// `#rows`, or a `private` one.
    pub(super) fn slot_read(&mut self, node: Node) -> Option<Node> {
        let ast = self.ast;
        if !is_access_expression(ast, node) {
            return None;
        }
        let declaration = self.declared_by(node)?;
        let is_field = matches!(
            declaration.kind(ast),
            SyntaxKind::Parameter | SyntaxKind::PropertyDeclaration
        );
        let is_private = is_field
            && (declaration.name(ast).kind(ast) == SyntaxKind::PrivateIdentifier
                || has_syntactic_modifier(ast, declaration, ModifierFlags::PRIVATE));
        is_private.then_some(declaration)
    }

    /// Where the member that the access `node` is of is declared.
    pub(super) fn declared_by(&mut self, node: Node) -> Option<Node> {
        let member = self
            .checker
            .typed_facts()
            .expression(node)
            .and_then(|facts| facts.symbol)?;
        let declaration = self.checker.sym(member).value_declaration;
        declaration.is_some().then_some(declaration)
    }

    /// Adds to `walk` what a class gives its private member `member`, and what is done with that:
    /// none where a pattern, a text or another type may name it.
    fn trace_slot(&mut self, member: Node, mode: Mode, walk: &mut Walk) -> Option<()> {
        let ast = self.ast;
        let none: Came = Rc::from([]);
        walk.is_shared = true;
        if member.kind(ast) == SyntaxKind::Parameter {
            let constructor = member.parent(ast);
            let place = place_of(ast, constructor, member)?;
            for call in self.constructions_of(constructor.parent(ast))? {
                if let Some(argument) = argument_of(ast, call, place)? {
                    walk.value(ast, argument, mode, &none);
                }
            }
        }
        if member.initializer(ast).is_some() {
            walk.value(ast, member.initializer(ast), mode, &none);
        }
        let name = member.name(ast);
        let is_hash = name.kind(ast) == SyntaxKind::PrivateIdentifier;
        let fields = self.fields_marked();
        let uses = fields.uses_of(name.text_name(ast));
        self.pay(uses.len()).then_some(())?;
        for &used in uses {
            let named = is_access_expression(ast, used)
                .then(|| self.declared_by(used))
                .flatten();
            if named != Some(member) {
                // (A member of another class.)
                let is_other = is_hash
                    || named.is_some_and(|other| {
                        let holder = other.parent(ast);
                        crate::ast::is_class_like(ast, holder)
                            || holder.kind(ast) == SyntaxKind::Constructor
                    });
                is_other.then_some(())?;
            } else if is_assignment_target(ast, used) {
                let write = write_of(ast, used)?;
                (write.kind(ast) == SyntaxKind::BinaryExpression).then_some(())?;
                walk.value(ast, write.right(ast), mode, &none);
            } else {
                walk.flow(ast, used, mode, &none);
            }
        }
        Some(())
    }

    /// Each `new` of `class`, where nothing else makes one, and one does.
    fn constructions_of(&mut self, class: Node) -> Option<Vec<Node>> {
        let ast = self.ast;
        let is_named = class.name(ast).is_some() && !self.fields_marked().is_any_made();
        let symbol =
            Some(class.symbol(ast)).filter(|&symbol| is_named && symbol != SymbolId::NIL)?;
        let mut calls = Vec::new();
        for used in self.uses_told(symbol, class)? {
            let around = used.parent(ast);
            match around.kind(ast) {
                SyntaxKind::NewExpression if around.expression(ast) == used => calls.push(around),
                SyntaxKind::PropertyAccessExpression | SyntaxKind::TypeReference => {}
                _ => return None,
            }
        }
        (!calls.is_empty()).then_some(calls)
    }
}
