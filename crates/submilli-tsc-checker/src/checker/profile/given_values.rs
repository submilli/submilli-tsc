//! Whether what a function or a class gives back is new at each call, and kept
//! by none of its own code (row `guard-constraint-variance`, O-434; I-1829,
//! PRF-159).
//!
//! `only<S extends Item>(p: (x: Item) => x is S): (xs: Item[]) => S[]` gives a
//! function, and an array that its caller may add an `S` to. Its type does not
//! tell a new array, which nothing but the caller reads, from one that the
//! function keeps and later writes through an `Item`
//! ([`super::guard_constraints`]). Its body does: this module reads the values
//! that it returns, down to those whose types have such a place. Each is one
//! that is made there: a literal, a function written there (of which the same is
//! asked), an array that a method of the prelude makes, a new container of the
//! prelude's, or a variable of the very call that no other code keeps
//! ([`Checker::is_used_at_home`]).
//!
//! A class is read by its members: what its methods return, and the fields that
//! have such a place, each a private one that the class reads of `this` alone
//! (a static method would write any instance's) and the program names in no
//! brackets (`c["kept"]` reads a private member too).
//!
//! What cannot be told is no such value. A cast hides what it is of, so below one
//! only what is made there counts, whatever its type.
//!
//! SUBMILLI INTERVENTION (O-434): this module is Submilli's, a part of the
//! profile hooks' module, with no counterpart in the pin; Go: none.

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

use super::fresh_values::Filled;
use super::guard_constraints::GivenBy;
use super::read_once::names_a_member;
use super::stability::is_written;
use super::written_values::{
    gives_its_returns, holds_itself, member_name, object_ways, past_transparent, values_of_returns,
};
use crate::prelude::*;

/// Most values, functions and uses of a variable that one question reads.
const STEPS: usize = 4096;

/// The prelude's methods that write what they are given into their receiver, and
/// give back no more than a number or the receiver.
const ADDS: [&str; 4] = ["push", "unshift", "add", "set"];

/// Those that give back the elements of their receiver, or what a callback makes
/// of them.
const READS: [&str; 21] = [
    "at",
    "pop",
    "shift",
    "includes",
    "indexOf",
    "lastIndexOf",
    "join",
    "slice",
    "some",
    "every",
    "find",
    "findIndex",
    "findLast",
    "findLastIndex",
    "forEach",
    "map",
    "flatMap",
    "filter",
    "get",
    "has",
    "delete",
];

/// Those that give back an iterator, which reads its receiver as it is asked.
const ITERATES: [&str; 3] = ["keys", "values", "entries"];

/// Those that give back their receiver.
const ORDERS: [&str; 2] = ["sort", "reverse"];

/// At what type a value is seen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Seen {
    /// Its own.
    Itself,
    /// This one, by a cast.
    As(TypeId),
    /// Another, by a cast of a value around it.
    Within,
}

impl Seen {
    /// How a part of a value seen so is seen.
    fn part(self) -> Self {
        match self {
            Seen::Itself => Seen::Itself,
            Seen::As(_) | Seen::Within => Seen::Within,
        }
    }
}

/// A question that a walk is still to ask.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Asked {
    /// Whether this value is made there.
    Value(Node, Seen),
    /// Whether each value that this function returns is.
    Function(Node, Seen),
    /// Whether no use of the variable that this declares keeps what it has of a
    /// place of this type, which is seen so.
    Uses(Node, (TypeId, Seen)),
}

/// What the bodies of the program's functions and classes told, by the
/// declaration, the type parameter and its constraint at the call.
pub(super) type GivenBack = FxHashMap<(Node, TypeId, TypeId), bool>;

/// The identifiers of a function's text, by name.
type Names = FxHashMap<Name, Vec<Node>>;

/// One question's walk.
struct Walk {
    by: GivenBy,
    pending: Vec<Asked>,
    met: FxHashSet<Asked>,
    steps: usize,
    /// By function: the names in it, but those of members.
    names: FxHashMap<Node, Rc<Names>>,
    /// By type: whether it has no place that a caller may write.
    unwritten: FxHashMap<TypeId, bool>,
}

impl Checker<'_> {
    /// Whether all that the generic signature `generic` gives its caller, of the
    /// type parameter `by` tells, is made by `call`, a call or a `new` of it.
    /// Asked where the files are checked.
    pub(super) fn makes_what_it_gives(
        &mut self,
        call: Node,
        generic: SignatureId,
        by: GivenBy,
    ) -> bool {
        let ast = self.ast;
        let declaration = self.declared_as(generic);
        if call.is_nil() || declaration.is_nil() {
            return false;
        }
        let callee = call.expression(ast);
        let (form, is_it) = match call.kind(ast) {
            SyntaxKind::CallExpression => (declaration, self.is_surely(callee, declaration)),
            SyntaxKind::NewExpression => {
                let class = if declaration.kind(ast) == SyntaxKind::Constructor {
                    declaration.parent(ast)
                } else {
                    declaration
                };
                (
                    class,
                    class.kind(ast) == SyntaxKind::ClassDeclaration
                        && self.is_surely_the_class(callee, class),
                )
            }
            _ => return false,
        };
        is_it && self.gives_what_it_makes(form, by)
    }

    /// Whether the function or the class `form` makes what it gives, kept for
    /// its next call.
    fn gives_what_it_makes(&mut self, form: Node, by: GivenBy) -> bool {
        let key = (form, by.parameter, by.constraint);
        if let Some(&known) = self.strict_check.given_back.get(&key) {
            return known;
        }
        let mut walk = Walk {
            by,
            pending: Vec::new(),
            met: FxHashSet::default(),
            steps: 0,
            names: FxHashMap::default(),
            unwritten: FxHashMap::default(),
        };
        let begun = if form.kind(self.ast) == SyntaxKind::ClassDeclaration {
            self.asks_the_class(form, &mut walk)
        } else {
            walk.pending.push(Asked::Function(form, Seen::Itself));
            true
        };
        let made = begun && self.all_are_made(&mut walk);
        self.strict_check.given_back.insert(key, made);
        made
    }

    /// Whether each question of `walk`, and each that these lead to, holds.
    fn all_are_made(&mut self, walk: &mut Walk) -> bool {
        while let Some(asked) = walk.pending.pop() {
            if !walk.met.insert(asked) {
                continue;
            }
            walk.steps = walk.steps.saturating_add(1);
            let made = walk.steps <= STEPS
                && match asked {
                    Asked::Value(value, seen) => self.is_made_there(value, seen, walk),
                    Asked::Function(function, seen) => self.asks_the_returns(function, seen, walk),
                    Asked::Uses(bound, held) => self.is_kept_at_home(bound, held, walk),
                };
            if !made {
                return false;
            }
        }
        true
    }

    /// Whether the type `t` has no place of the type parameter's that a caller
    /// may write, however it is reached.
    fn is_unwritten(&mut self, t: TypeId, walk: &mut Walk) -> bool {
        if let Some(&known) = walk.unwritten.get(&t) {
            return known;
        }
        let known = !self.ty(t).flags.intersects(TypeFlags::ANY)
            && self
                .read_given(vec![t], walk.by)
                .is_some_and(|given| !given.is_written());
        walk.unwritten.insert(t, known);
        known
    }

    /// Asks `walk` of each value that `function` returns, where the type it is
    /// written to return has a place that a caller may write. Whether that tells
    /// what a call gives.
    fn asks_the_returns(&mut self, function: Node, seen: Seen, walk: &mut Walk) -> bool {
        let ast = self.ast;
        if seen == Seen::Itself {
            let signature = self.get_signature_from_declaration(function);
            let returned = self.get_return_type_of_signature(signature);
            if self.is_unwritten(returned, walk) {
                return true;
            }
        }
        if !gives_its_returns(ast, function) {
            return false;
        }
        walk.pending.extend(
            values_of_returns(ast, function)
                .into_iter()
                .map(|value| Asked::Value(value, seen.part())),
        );
        true
    }

    /// Whether `value` is made there, but for the parts that it asks `walk` of.
    fn is_made_there(&mut self, value: Node, seen: Seen, walk: &mut Walk) -> bool {
        let ast = self.ast;
        let value = past_transparent(ast, value);
        if value.is_nil() {
            return true;
        }
        let ty = self.type_of_value(value);
        let settled = match seen {
            Seen::Itself => self.is_unwritten(ty, walk),
            Seen::As(_) | Seen::Within => self.is_all_primitive(ty),
        };
        if settled {
            return true;
        }
        let mut ways = Vec::new();
        if object_ways(ast, value, &mut ways) {
            walk.pending
                .extend(ways.into_iter().map(|way| Asked::Value(way, seen)));
            return true;
        }
        match value.kind(ast) {
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression => {
                let seen = if seen == Seen::Itself {
                    Seen::As(ty)
                } else {
                    seen
                };
                walk.pending.push(Asked::Value(value.expression(ast), seen));
                true
            }
            SyntaxKind::ArrayLiteralExpression => {
                for element in value.elements(ast).iter() {
                    if element.kind(ast) == SyntaxKind::SpreadElement {
                        let ty = self.type_of_value(element.expression(ast));
                        if !self.gives_unwritten_elements(ty, seen.part(), walk) {
                            return false;
                        }
                    } else if element.kind(ast) != SyntaxKind::OmittedExpression {
                        walk.pending.push(Asked::Value(element, seen.part()));
                    }
                }
                true
            }
            SyntaxKind::ObjectLiteralExpression => {
                !holds_itself(ast, value) && {
                    let properties = value.properties(ast);
                    properties.iter().all(|property| {
                        let asked = match property.kind(ast) {
                            SyntaxKind::PropertyAssignment => {
                                Asked::Value(property.initializer(ast), seen.part())
                            }
                            SyntaxKind::ShorthandPropertyAssignment => {
                                Asked::Value(property.name(ast), seen.part())
                            }
                            SyntaxKind::SpreadAssignment => {
                                Asked::Value(property.expression(ast), seen.part())
                            }
                            SyntaxKind::MethodDeclaration => Asked::Function(property, seen.part()),
                            _ => return false,
                        };
                        walk.pending.push(asked);
                        true
                    })
                }
            }
            SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression => {
                walk.pending.push(Asked::Function(value, seen.part()));
                true
            }
            SyntaxKind::Identifier => self.asks_the_name(value, seen, walk),
            SyntaxKind::CallExpression => self.is_a_new_array(value, (ty, seen), walk),
            SyntaxKind::NewExpression => {
                let callee = past_transparent(ast, value.expression(ast));
                let named = self.type_of_value(callee);
                let symbol = self.ty(named).symbol;
                symbol.is_some()
                    && self.declared_by_the_prelude(symbol)
                    && self.gives_unwritten_elements(ty, seen, walk)
            }
            _ => false,
        }
    }

    /// Whether `ty`, or the type that `seen` says, is an array, another
    /// container of the prelude's or an iterator, whose elements have no place
    /// that a caller may write.
    fn gives_unwritten_elements(&mut self, ty: TypeId, seen: Seen, walk: &mut Walk) -> bool {
        let ty = match seen {
            Seen::Itself => ty,
            Seen::As(ty) => ty,
            Seen::Within => return false,
        };
        let ty = self.get_non_nullable_type(ty);
        self.union_members(ty).into_iter().all(|member| {
            let Some(generic) = self.reference_target(member) else {
                return false;
            };
            let named = self.ty(generic).symbol;
            (self.is_array_or_tuple_type(member)
                || self.is_invariant_container(generic)
                || named.is_some() && self.declared_by_the_prelude(named))
                && self
                    .get_type_arguments(member)
                    .to_vec()
                    .into_iter()
                    .all(|element| self.is_unwritten(element, walk))
        })
    }

    /// Whether `call`, of the type `ty`, is of a method of the prelude's that
    /// makes an array, or gives back its receiver, which is made there.
    fn is_a_new_array(&mut self, call: Node, (ty, seen): (TypeId, Seen), walk: &mut Walk) -> bool {
        let ast = self.ast;
        let Some((filled, receiver)) = self.array_of_a_method(call) else {
            return false;
        };
        let arguments: Vec<Node> = call.arguments(ast).iter().collect();
        match filled {
            Filled::Receiver | Filled::ReceiverGiven(_) => {
                walk.pending.push(Asked::Value(receiver, seen));
                walk.pending.extend(
                    arguments
                        .into_iter()
                        .map(|argument| Asked::Value(argument, seen.part())),
                );
                true
            }
            Filled::ByCallback(position) if !self.gives_unwritten_elements(ty, seen, walk) => {
                let callback = arguments
                    .get(position)
                    .map(|&callback| past_transparent(ast, callback))
                    .filter(|callback| is_function_like(ast, *callback));
                walk.pending
                    .extend(callback.map(|callback| Asked::Function(callback, seen.part())));
                callback.is_some()
            }
            Filled::ByCallback(_) => true,
            Filled::ByCallbacksArrays(_)
            | Filled::FromReceiver
            | Filled::FromIterable
            | Filled::ByTuples
            | Filled::Otherwise => self.gives_unwritten_elements(ty, seen, walk),
        }
    }

    /// Asks `walk` of what the name `name` has: a function declared, or the
    /// value of a variable of the same call that nothing else keeps. Whether it
    /// is one of these.
    fn asks_the_name(&mut self, name: Node, seen: Seen, walk: &mut Walk) -> bool {
        let ast = self.ast;
        let mut names = self.written_names();
        let Some(symbol) = self.sure_value(name, &mut names) else {
            return false;
        };
        let bound = self.sym(symbol).value_declaration;
        if bound.is_nil() {
            return false;
        }
        if bound.kind(ast) == SyntaxKind::FunctionDeclaration {
            walk.pending.push(Asked::Function(bound, seen.part()));
            return true;
        }
        let Some(value) = self.value_of_variable(name) else {
            return false;
        };
        if get_containing_function(ast, name) != get_containing_function(ast, bound) {
            return false;
        }
        let ty = self.get_type_of_symbol(symbol);
        walk.pending.push(Asked::Value(value, seen));
        walk.pending.push(Asked::Uses(bound, (ty, seen)));
        true
    }

    /// Whether no use of the variable that `bound` declares in a function keeps
    /// what it has of the place `held` ([`Asked::Uses`]).
    fn is_kept_at_home(&mut self, bound: Node, held: (TypeId, Seen), walk: &mut Walk) -> bool {
        let ast = self.ast;
        let function = get_containing_function(ast, bound);
        if function.is_nil() {
            return false;
        }
        let name = bound.name(ast);
        let named = names_within(ast, function, walk);
        let uses = named.get(&name.text_name(ast)).cloned().unwrap_or_default();
        walk.steps = walk.steps.saturating_add(uses.len());
        walk.steps <= STEPS
            && uses
                .into_iter()
                .all(|used| used == name || self.is_used_at_home(used, (held, function), walk))
    }

    /// Whether the use `used` of a variable of `function` that has the place
    /// `held` keeps it nowhere: it reads a member or an element, adds a value (of
    /// which `walk` is asked), tests it, puts it in a value that `function`
    /// returns, or gives it to a variable of the same kind.
    fn is_used_at_home(
        &mut self,
        used: Node,
        (held, function): ((TypeId, Seen), Node),
        walk: &mut Walk,
    ) -> bool {
        let ast = self.ast;
        if !self.runs_within(used, function) {
            return false;
        }
        let mut value = used;
        let mut parent = value.parent(ast);
        while matches!(
            parent.kind(ast),
            SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression
        ) {
            value = parent;
            parent = value.parent(ast);
        }
        let (ty, seen) = held;
        match parent.kind(ast) {
            SyntaxKind::PropertyAccessExpression => self.is_a_method_at_home(parent, held, walk),
            SyntaxKind::ElementAccessExpression if parent.expression(ast) == value => {
                if is_written(ast, parent) {
                    let assignment = parent.parent(ast);
                    let is_plain = assignment.kind(ast) == SyntaxKind::BinaryExpression
                        && assignment.left(ast) == parent
                        && assignment.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken;
                    is_plain && self.asks_the_added(vec![assignment.right(ast)], held, walk)
                } else {
                    self.gives_unwritten_elements(ty, seen, walk)
                }
            }
            SyntaxKind::ForOfStatement => {
                parent.expression(ast) == value && self.gives_unwritten_elements(ty, seen, walk)
            }
            SyntaxKind::SpreadElement => self.gives_unwritten_elements(ty, seen, walk),
            SyntaxKind::IfStatement | SyntaxKind::WhileStatement | SyntaxKind::TypeOfExpression => {
                true
            }
            SyntaxKind::PrefixUnaryExpression => true,
            SyntaxKind::BinaryExpression
                if matches!(
                    parent.operator_token(ast).kind(ast),
                    SyntaxKind::EqualsEqualsEqualsToken | SyntaxKind::ExclamationEqualsEqualsToken
                ) =>
            {
                true
            }
            _ => self.is_given_back(value, (held, function), walk),
        }
    }

    /// Asks `walk` of the values `added` to the place `held`: by their own types
    /// where it is seen by its own, and not where it is seen by one whose
    /// elements have no place that a caller may write. Whether each of the
    /// arrays spread there adds only such.
    fn asks_the_added(
        &mut self,
        added: Vec<Node>,
        (ty, seen): (TypeId, Seen),
        walk: &mut Walk,
    ) -> bool {
        if matches!(seen, Seen::As(_)) && self.gives_unwritten_elements(ty, seen, walk) {
            return true;
        }
        let ast = self.ast;
        added.into_iter().all(|value| {
            if is_spread_element(ast, value) {
                let given = self.type_of_value(value.expression(ast));
                return self.gives_unwritten_elements(given, seen.part(), walk);
            }
            walk.pending.push(Asked::Value(value, seen.part()));
            true
        })
    }

    /// Whether `access` reads a number of a variable that has the place `held`,
    /// or calls a method of the prelude's on it that keeps neither it nor its
    /// elements.
    fn is_a_method_at_home(&mut self, access: Node, held: (TypeId, Seen), walk: &mut Walk) -> bool {
        let ast = self.ast;
        let name = access.name(ast).text(ast);
        if matches!(name, "length" | "size") {
            return true;
        }
        let call = access.parent(ast);
        if call.kind(ast) != SyntaxKind::CallExpression
            || call.expression(ast) != access
            || !self.calls_the_library(call)
        {
            return false;
        }
        let (ty, seen) = held;
        let is_dropped = call.parent(ast).kind(ast) == SyntaxKind::ExpressionStatement;
        let arguments: Vec<Node> = call.arguments(ast).iter().collect();
        if ADDS.contains(&name) {
            return (is_dropped || matches!(name, "push" | "unshift"))
                && self.asks_the_added(arguments, held, walk);
        }
        (READS.contains(&name)
            || is_dropped && ORDERS.contains(&name)
            || ITERATES.contains(&name) && is_used_up(ast, call))
            && self.gives_unwritten_elements(ty, seen, walk)
            && arguments.into_iter().all(|argument| {
                let argument = past_transparent(ast, argument);
                // (The third parameter of a callback is the array.)
                argument.kind(ast) == SyntaxKind::ArrowFunction
                    && argument.parameters(ast).len() <= 2
                    && argument
                        .parameters(ast)
                        .iter()
                        .all(|parameter| parameter.dot_dot_dot_token(ast).is_nil())
                    || {
                        let ty = self.type_of_value(argument);
                        !self.may_hold_a_function(ty)
                    }
            })
    }

    /// Whether `node` runs in the call of `function` that is running: within no
    /// other function but callbacks written at a call of the prelude's array
    /// methods, which run at once and are not kept.
    fn runs_within(&mut self, node: Node, function: Node) -> bool {
        let ast = self.ast;
        let mut around = get_containing_function(ast, node);
        while around != function {
            // (An `async` one goes on after the call.)
            if around.is_nil()
                || around.kind(ast) != SyntaxKind::ArrowFunction
                || !gives_its_returns(ast, around)
            {
                return false;
            }
            let call = around.parent(ast);
            if call.kind(ast) != SyntaxKind::CallExpression
                || call.expression(ast) == around
                || !self.calls_the_library(call)
            {
                return false;
            }
            let callee = past_transparent(ast, call.expression(ast));
            if callee.kind(ast) != SyntaxKind::PropertyAccessExpression
                || !READS.contains(&callee.name(ast).text(ast))
            {
                return false;
            }
            around = get_containing_function(ast, around);
        }
        true
    }

    /// Whether `value`, a variable's in the call of `function` that has the place
    /// `held`, goes from there into what `function` returns, or into a variable
    /// of the call, of whose uses `walk` is asked.
    fn is_given_back(
        &mut self,
        value: Node,
        (held, function): ((TypeId, Seen), Node),
        walk: &mut Walk,
    ) -> bool {
        let ast = self.ast;
        let mut value = value;
        let (ty, mut seen) = held;
        loop {
            walk.steps = walk.steps.saturating_add(1);
            if walk.steps > STEPS {
                return false;
            }
            let parent = value.parent(ast);
            match parent.kind(ast) {
                SyntaxKind::ParenthesizedExpression
                | SyntaxKind::NonNullExpression
                | SyntaxKind::SatisfiesExpression
                | SyntaxKind::AsExpression
                | SyntaxKind::ConditionalExpression => value = parent,
                // (A variable of such a one has the place within its value.)
                SyntaxKind::ArrayLiteralExpression
                | SyntaxKind::ShorthandPropertyAssignment
                | SyntaxKind::ObjectLiteralExpression => {
                    seen = Seen::Within;
                    value = parent;
                }
                SyntaxKind::PropertyAssignment if parent.initializer(ast) == value => {
                    seen = Seen::Within;
                    value = parent;
                }
                SyntaxKind::BinaryExpression
                    if matches!(
                        parent.operator_token(ast).kind(ast),
                        SyntaxKind::AmpersandAmpersandToken
                            | SyntaxKind::BarBarToken
                            | SyntaxKind::QuestionQuestionToken
                    ) =>
                {
                    value = parent;
                }
                SyntaxKind::ReturnStatement => {
                    return get_containing_function(ast, parent) == function;
                }
                SyntaxKind::VariableDeclaration => {
                    let name = parent.name(ast);
                    if name.kind(ast) != SyntaxKind::Identifier
                        || get_containing_function(ast, parent) != function
                    {
                        return false;
                    }
                    walk.pending.push(Asked::Uses(parent, (ty, seen)));
                    return true;
                }
                _ => return parent == function && function.body(ast) == value,
            }
        }
    }

    /// Asks `walk` of what the instances of the class `class` give: what each
    /// method and getter returns, and each field that has a place a caller may
    /// write. Whether the class is one that its own text tells of, and each such
    /// field is a private one that it reads of `this` alone.
    fn asks_the_class(&mut self, class: Node, walk: &mut Walk) -> bool {
        let ast = self.ast;
        if get_class_extends_heritage_element(ast, class).is_some() {
            return false;
        }
        let mut fields = Vec::new();
        for member in class.members(ast).iter() {
            if is_static(ast, member) {
                continue;
            }
            match member.kind(ast) {
                SyntaxKind::Constructor => {
                    if !member.body(ast).is_nil() && !values_of_returns(ast, member).is_empty() {
                        return false;
                    }
                    fields.extend(member.parameters(ast).iter().filter(|&parameter| {
                        is_parameter_property_declaration(ast, parameter, member)
                    }));
                }
                SyntaxKind::MethodDeclaration | SyntaxKind::GetAccessor => {
                    walk.pending.push(Asked::Function(member, Seen::Itself));
                }
                SyntaxKind::PropertyDeclaration => fields.push(member),
                SyntaxKind::SemicolonClassElement | SyntaxKind::ClassStaticBlockDeclaration => {}
                _ => return false,
            }
        }
        let mut elsewhere = None;
        fields
            .into_iter()
            .all(|field| self.is_a_field_at_home(field, (class, &mut elsewhere), walk))
    }

    /// Whether the field `field` of `class` gives no caller a place to write: of
    /// a type that has none of the type parameter, a `readonly` one of a type to
    /// read (or a function's, of which `walk` is asked), or a private one.
    /// `elsewhere` gets the names that the class reads of more than its `this`
    /// ([`names_read_elsewhere`]), once one is asked for.
    fn is_a_field_at_home(
        &mut self,
        field: Node,
        (class, elsewhere): (Node, &mut Option<FxHashSet<Name>>),
        walk: &mut Walk,
    ) -> bool {
        let ast = self.ast;
        let symbol = self.sym_of(field);
        let held = self.get_type_of_symbol(symbol);
        if !self.names_the_parameter(held, walk.by.elsewhere) {
            return true;
        }
        let Some(name) = member_name(ast, field).or_else(|| {
            let name = field.name(ast);
            (name.kind(ast) == SyntaxKind::PrivateIdentifier).then(|| name.text_name(ast))
        }) else {
            return false;
        };
        let modifiers = get_combined_modifier_flags(ast, field);
        let written = field.name(ast).kind(ast);
        let is_hidden = written == SyntaxKind::PrivateIdentifier;
        if is_hidden || modifiers.intersects(ModifierFlags::PRIVATE) {
            // (A field named by a string or a number is read in brackets.)
            return (is_hidden || written == SyntaxKind::Identifier && !self.is_quoted(&name))
                && !elsewhere
                    .get_or_insert_with(|| names_read_elsewhere(ast, class))
                    .contains(&name);
        }
        if !modifiers.intersects(ModifierFlags::READONLY) {
            return false;
        }
        if self.is_unwritten(held, walk) {
            return true;
        }
        let value = past_transparent(ast, field.initializer(ast));
        if value.is_nil() || !is_function_like(ast, value) || self.is_member_written(&name) {
            return false;
        }
        walk.pending.push(Asked::Function(value, Seen::Itself));
        true
    }

    /// The symbol that `declaration` declares.
    fn sym_of(&self, declaration: Node) -> SymbolId {
        let symbol = declaration.symbol(self.ast);
        self.get_merged_symbol(symbol)
    }
}

/// The names in `function`, but those of members, found once a walk.
fn names_within(ast: &Ast, function: Node, walk: &mut Walk) -> Rc<Names> {
    if let Some(names) = walk.names.get(&function) {
        return Rc::clone(names);
    }
    let mut names = Names::default();
    let mut pending = vec![function];
    while let Some(node) = pending.pop() {
        if node.kind(ast) == SyntaxKind::Identifier && !names_a_member(ast, node) {
            names.entry(node.text_name(ast)).or_default().push(node);
        }
        node.for_each_child(ast, |child| {
            pending.push(child);
            false
        });
    }
    let names = Rc::new(names);
    walk.names.insert(function, Rc::clone(&names));
    names
}

/// The names that the text of `class` has at more than its own members'
/// declarations and `this.name`, of an instance's own `this`.
fn names_read_elsewhere(ast: &Ast, class: Node) -> FxHashSet<Name> {
    let mut found = FxHashSet::default();
    let mut pending = vec![class];
    while let Some(node) = pending.pop() {
        if matches!(
            node.kind(ast),
            SyntaxKind::Identifier
                | SyntaxKind::PrivateIdentifier
                | SyntaxKind::StringLiteral
                | SyntaxKind::NoSubstitutionTemplateLiteral
        ) && !is_named_at_home(ast, class, node)
        {
            found.insert(node.text_name(ast));
        }
        node.for_each_child(ast, |child| {
            pending.push(child);
            false
        });
    }
    found
}

/// Whether `name` is that of a field that `class` declares, or reads one of an
/// instance's own `this`.
fn is_named_at_home(ast: &Ast, class: Node, name: Node) -> bool {
    let around = name.parent(ast);
    match around.kind(ast) {
        SyntaxKind::PropertyDeclaration => around.name(ast) == name && around.parent(ast) == class,
        SyntaxKind::Parameter => {
            let constructor = around.parent(ast);
            around.name(ast) == name
                && constructor.parent(ast) == class
                && is_parameter_property_declaration(ast, around, constructor)
        }
        SyntaxKind::PropertyAccessExpression => {
            if around.name(ast) != name
                || around.expression(ast).kind(ast) != SyntaxKind::ThisKeyword
            {
                return false;
            }
            // (Of the class's own: an arrow has none.)
            let member = get_this_container(ast, around, false, false);
            member.is_some() && member.parent(ast) == class && !is_static(ast, member)
        }
        _ => false,
    }
}

/// Whether the iterator that `call` gives is used up where it is made: by a
/// `for…of`, or a spread.
fn is_used_up(ast: &Ast, call: Node) -> bool {
    let mut value = call;
    let mut parent = value.parent(ast);
    while parent.kind(ast) == SyntaxKind::ParenthesizedExpression {
        value = parent;
        parent = value.parent(ast);
    }
    match parent.kind(ast) {
        SyntaxKind::ForOfStatement => parent.expression(ast) == value,
        SyntaxKind::SpreadElement => true,
        _ => false,
    }
}
