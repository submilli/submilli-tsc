//! The values no other place holds that the pin's types no longer tell
//! (PRF-031, D-1006): what a function returns as a literal written there,
//! at any depth, and the array a method of the default library makes.
//!
//! Rows `array-invariance` (O-20) and `writable-member-invariance` (O-21)
//! relate a writable place both ways, but for a value held at its site
//! alone (`member_variance`). The pin marks such a value on its type, an
//! object literal's fresh type and an array literal's, and drops the mark
//! where it widens a function's inferred return type: `() => ({ o: { v:
//! "a" } })` returns a `{ o: { v: string } }` of which nothing says that
//! each call makes both objects.
//!
//! So where the strict assignability of a value fails by a hook, this
//! module builds the value's type again from what the program writes, with
//! each part that is made there marked ([`ObjectFlags::HELD_HERE`]), and
//! the relation is asked of that type: an object or array literal, down its
//! own members and elements; each way out of a conditional, a logical or a
//! comma operator; and the result of a call that runs a function the callee
//! surely is (a function's declaration, a `const`'s function), by what that
//! function returns, or a method of the library's that makes an array
//! ([`MAKES_ARRAYS`]), with what its callback returns as the elements. Any
//! other part has the type the pin gives it, widened, which has no mark: a
//! name, an assignment's value, a member's.
//!
//! A type is built only where a site's check is deciding (the source file's
//! check ends): each expression it reads was checked by then.
//!
//! A function's type tells its declaration, not that a value of the type is
//! that function: `let mk = () => ({ v: "a" }); mk = other;`. A call is
//! followed only where the callee surely is the function
//! ([`Checker::is_surely`]). What a function of the relation returns is told
//! by its declaration where the value surely is it, and for no other value:
//! a function that the site's value is or holds, by what is written there
//! ([`Checker::sure_functions`]), in runs of the relation of their own; and
//! the method of a class, read on a value of that class
//! ([`Checker::class_member_function`]).
//!
//! SUBMILLI INTERVENTION (D-231): this module is Submilli's, a part of the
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

use super::relations::{SignatureHooks, Undecided};
use super::stability::is_written;
use super::written_types::WrittenNames;
use crate::prelude::*;

/// Most values one question builds the type of; past it a value has the
/// pin's type.
const STEPS: usize = 4096;

/// How deep a value is followed: its literals, and the functions it calls.
const DEPTH: usize = 48;

/// The default library's methods that return an array they make, by the
/// names of their owner's type and their own, with how each fills it.
const MAKES_ARRAYS: [(&str, &str, Filled); 25] = [
    ("Array", "map", Filled::ByCallback(0)),
    ("Array", "flatMap", Filled::ByCallbacksArrays(0)),
    ("Array", "filter", Filled::FromReceiver),
    ("Array", "slice", Filled::FromReceiver),
    ("Array", "toReversed", Filled::FromReceiver),
    ("Array", "toSorted", Filled::FromReceiver),
    ("Array", "concat", Filled::Otherwise),
    ("Array", "splice", Filled::Otherwise),
    ("Array", "toSpliced", Filled::Otherwise),
    ("Array", "with", Filled::Otherwise),
    ("Array", "flat", Filled::Otherwise),
    ("ReadonlyArray", "map", Filled::ByCallback(0)),
    ("ReadonlyArray", "flatMap", Filled::ByCallbacksArrays(0)),
    ("ReadonlyArray", "filter", Filled::FromReceiver),
    ("ReadonlyArray", "slice", Filled::FromReceiver),
    ("ReadonlyArray", "concat", Filled::Otherwise),
    ("ReadonlyArray", "flat", Filled::Otherwise),
    ("ArrayConstructor", "from", Filled::ByCallback(1)),
    ("ArrayConstructor", "of", Filled::Otherwise),
    ("ObjectConstructor", "keys", Filled::Otherwise),
    ("ObjectConstructor", "values", Filled::Otherwise),
    ("ObjectConstructor", "entries", Filled::Otherwise),
    ("String", "split", Filled::Otherwise),
    ("Array", "sort", Filled::Receiver),
    ("Array", "reverse", Filled::Receiver),
];

/// What the elements of an array the default library makes are.
#[derive(Clone, Copy, Debug)]
enum Filled {
    /// What the callback at this argument returns.
    ByCallback(usize),
    /// The elements of the arrays the callback at this argument returns.
    ByCallbacksArrays(usize),
    /// Elements of the receiver.
    FromReceiver,
    /// It is the receiver itself.
    Receiver,
    /// Other values.
    Otherwise,
}

/// The functions of the default library's that an array's method may call
/// with its elements: each reads one and keeps none.
const READS_ONLY: [&str; 3] = ["Boolean", "Number", "String"];

/// Most types, but the primitives, that [`Checker::find_functions`] looks at;
/// past it a value may hold any function.
const PARTS: usize = 4096;

/// The functions that a value of a type is, holds or returns, as the type
/// names them.
#[derive(Clone, Debug)]
struct HeldFunctions {
    declarations: Rc<[Node]>,
    /// The type parameters around it that it may be or hold a value of,
    /// which any function may be.
    open: Rc<[TypeId]>,
}

/// What the questions of a program found.
#[derive(Default)]
pub(super) struct FreshValues {
    /// By value: its built type.
    types: FxHashMap<Node, Built>,
    /// By value the check kept no type of: the pin's
    /// ([`Checker::type_of_value`]).
    checked: FxHashMap<Node, TypeId>,
    /// While a value is checked again: the loops then in the flow walk
    /// ([`Checker::keep_checked`]).
    keeping: Option<usize>,
    /// By an instance of a function's signature and what it is seen through
    /// further: the function's built result ([`Checker::fresh_result`]).
    results: FxHashMap<(SignatureId, Rc<[MapperId]>), Option<Built>>,
    /// The values whose type is being built.
    building: FxHashSet<Node>,
    /// By function: whether a way out of it is written as a value made
    /// there.
    returns: FxHashMap<Node, bool>,
    /// By function: the values it returns ([`returned_values`]).
    returned: FxHashMap<Node, Rc<[Node]>>,
    /// By function: whether a literal it returns is held by a member of its
    /// own ([`Checker::returns_a_holder`]).
    holders: FxHashMap<Node, bool>,
    /// Which of its parameters each function returns
    /// ([`Checker::parameters_returned`]).
    passed: FxHashMap<Node, Option<Rc<[usize]>>>,
    /// By type: the functions that a value of it holds
    /// ([`Checker::functions_of`]).
    functions: FxHashMap<(TypeId, Names), Option<HeldFunctions>>,
    /// By object literal: whether a function of it holds it
    /// ([`holds_itself`]).
    held_by_itself: FxHashMap<Node, bool>,
    /// By object literal a name holds: whether no part of it is or makes a
    /// function ([`is_plain_data`]).
    data: FxHashMap<Node, bool>,
    /// By object literal: the properties that give its members
    /// ([`given_members`]).
    given: FxHashMap<Node, FxHashMap<Name, Node>>,
    places: Option<Rc<Places>>,
    /// Whether a member's write by a key that is no literal may store a
    /// function, once asked.
    keys_a_function: Option<bool>,
    /// The classes an `instanceof` tests, once asked
    /// ([`Checker::tested_classes`]).
    tested: Option<Option<Rc<Vec<SymbolId>>>>,
    /// The last site's values and the type of its place, with the functions
    /// those surely are or hold.
    site: Option<((Vec<Node>, TypeId), Option<Sure>)>,
    /// The sets of functions sites hold, by their functions in order: each
    /// set's number, from one.
    sets: FxHashMap<Vec<(Node, bool)>, u32>,
}

/// The functions that a site's values surely are or hold: wherever the type
/// of one is part of the values' types, the value there is that function.
#[derive(Clone, Debug)]
pub(super) struct Sure {
    /// Each with whether what it returns is known down its parts: else the
    /// value there is that function or another, each of which returns a
    /// literal written there.
    functions: Rc<FxHashMap<Node, bool>>,
    /// The set's number, which the keys of its runs' pairs hold.
    number: u32,
}

impl Sure {
    pub(super) const fn number(&self) -> u32 {
        self.number
    }
}

/// What of a type [`Checker::find_functions`] asks.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Names {
    /// What a value of it is, holds or returns.
    Given,
    /// And what its functions take.
    Taken,
}

/// How a value stands in those of its site ([`Checker::sure_functions`]).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Stands {
    /// At a place of its own: its type is that place's.
    Alone,
    /// Beside others at one place, whose type may name but one of those
    /// that TypeScript takes for alike.
    Beside,
    /// What a function that stands so returns.
    Returned,
}

/// A walk of [`Checker::sure_functions`].
struct SureWalk<'n> {
    steps: usize,
    pending: Vec<(Node, Stands)>,
    seen: FxHashSet<(Node, Stands)>,
    functions: FxHashSet<Node>,
    /// Those of them that stand beside others.
    beside: FxHashSet<Node>,
    /// Whether one of these returns a value held elsewhere, so that the
    /// type of one tells no more of another's result than that it is a
    /// literal.
    apart: bool,
    /// Whether a value not known that stands beside another is or holds a
    /// function, for whose type the other's may stand.
    hidden: bool,
    /// The functions followed to what they return.
    followed: FxHashSet<(Node, Stands)>,
    /// The functions whose type is part of that of a value not known.
    elsewhere: FxHashSet<Node>,
    /// The type parameters that a value not known may be of, and those told
    /// yet.
    open: Vec<(TypeId, Stands)>,
    told: FxHashSet<(TypeId, Stands)>,
    /// By type parameter: the types that the calls followed give it, where
    /// they give another than itself.
    arguments: FxHashMap<TypeId, Vec<TypeId>>,
    /// Those of the functions followed as values, which the relation to the
    /// place's type gives.
    uncalled: FxHashSet<TypeId>,
    names: WrittenNames<'n>,
}

impl SureWalk<'_> {
    /// Notes what `functions` holds as that of a value not known, which
    /// stands as `stands` tells.
    fn leave(&mut self, functions: &HeldFunctions, stands: Stands) {
        self.open
            .extend(functions.open.iter().map(|&parameter| (parameter, stands)));
        self.elsewhere
            .extend(functions.declarations.iter().copied());
    }
}

/// Most sets of functions told apart: a key has 19 bits for their number.
const SETS: u32 = 1 << 19;

/// A value's type as [`Checker::fresh_type`] builds it.
#[derive(Clone, Copy, Debug)]
struct Built {
    ty: TypeId,
    /// Whether a part of it is held at the site alone.
    held: bool,
    /// Whether the pin's type of a value written at a site does not tell
    /// that: a part is a call's result.
    called: bool,
}

/// One question's bounds, and the mappers of the instantiation the value
/// is seen through, innermost first.
struct Walk {
    steps: usize,
    depth: usize,
    /// Whether a value was not followed: by the bounds, or as its own part.
    /// What a value around it is then depends on where the walk began.
    cut: bool,
    /// The types of the values around one not followed, for this walk.
    met: FxHashMap<Node, Built>,
    /// The values past the depth, each to be followed from there first.
    deferred: Vec<Node>,
    mappers: Rc<[MapperId]>,
}

/// What the program writes that lets another function stand where a type is
/// that of a function written there, all by name.
#[derive(Debug, Default)]
struct Places {
    /// The members the program writes, but as an object literal's own.
    written: FxHashSet<Name>,
    /// The members that a class with a base class declares.
    overridden: FxHashSet<Name>,
    /// The accesses by a key that is no literal, which it writes.
    keyed: Vec<Node>,
    /// Whether it may write a member of any name: `Object.assign` of an
    /// object that is no literal, a computed name of a class's member.
    any: bool,
    /// Whether a constructor returns a value, which `new` then gives in place
    /// of the class's own instance.
    constructs_another: bool,
    /// The names of the classes an `instanceof` tests a value to be of.
    tested: Vec<Node>,
    /// Whether another test may tell a value to be of a type its own does
    /// not have: a function whose result is a type predicate, an
    /// `instanceof` of a class with no name.
    tests_another: bool,
}

/// What a method's receiver surely is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Receiver {
    /// A value of the very class or literal that declares or inherits it.
    Itself,
    /// That, or a value of a subclass.
    OrSubclass,
}

/// What [`Checker::relate_fresh_return`] found.
#[derive(Clone, Copy, Debug)]
pub(crate) enum FreshReturn {
    /// The return types are related.
    Held(Ternary),
    /// This source return type is to be related.
    Related(TypeId),
}

/// The value of `node` past its parentheses and `satisfies`, whose value is
/// the operand's.
fn past_transparent(ast: &Ast, node: Node) -> Node {
    let mut at = node;
    while at.is_some()
        && matches!(
            at.kind(ast),
            SyntaxKind::ParenthesizedExpression | SyntaxKind::SatisfiesExpression
        )
    {
        at = at.expression(ast);
    }
    at
}

/// Adds the values that `node` may be, one way out each, to `ways`: past
/// parentheses, a comma, a conditional's branches and a logical operator's
/// operands.
fn ways_out(ast: &Ast, node: Node, ways: &mut Vec<Node>) {
    let mut pending = vec![node];
    while let Some(node) = pending.pop() {
        let node = past_transparent(ast, node);
        if node.is_nil() {
            continue;
        }
        match node.kind(ast) {
            SyntaxKind::ConditionalExpression => {
                pending.push(node.when_false(ast));
                pending.push(node.when_true(ast));
            }
            SyntaxKind::BinaryExpression => match node.operator_token(ast).kind(ast) {
                SyntaxKind::CommaToken => pending.push(node.right(ast)),
                SyntaxKind::QuestionQuestionToken
                | SyntaxKind::BarBarToken
                | SyntaxKind::AmpersandAmpersandToken => {
                    pending.push(node.right(ast));
                    pending.push(node.left(ast));
                }
                _ => ways.push(node),
            },
            _ => ways.push(node),
        }
    }
}

/// Whether `node`, one way out of a value, is written as one made there.
fn is_made(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::ObjectLiteralExpression
            | SyntaxKind::ArrayLiteralExpression
            | SyntaxKind::CallExpression
    )
}

/// The calls whose results are parts of `value` that are made there.
fn made_by_calls(ast: &Ast, value: Node) -> Vec<Node> {
    let mut calls = Vec::new();
    let mut pending = vec![value];
    while let Some(value) = pending.pop() {
        let mut ways = Vec::new();
        ways_out(ast, value, &mut ways);
        for way in ways {
            match way.kind(ast) {
                SyntaxKind::CallExpression => calls.push(way),
                SyntaxKind::ArrayLiteralExpression => {
                    pending.extend(way.elements(ast).iter().map(|element| {
                        if element.kind(ast) == SyntaxKind::SpreadElement {
                            element.expression(ast)
                        } else {
                            element
                        }
                    }));
                }
                SyntaxKind::ObjectLiteralExpression => pending.extend(
                    way.properties(ast)
                        .iter()
                        .filter(|property| property.kind(ast) == SyntaxKind::PropertyAssignment)
                        .map(|property| property.initializer(ast)),
                ),
                _ => {}
            }
        }
    }
    calls
}

/// The values the function `declaration` returns: an arrow's body, or that
/// of each `return`; none of a generator's or an `async` function's, whose
/// call gives another value, nor of one with a written return type, which
/// is a view of them.
fn returned_values(ast: &Ast, declaration: Node) -> Vec<Node> {
    if returns_as_written(ast, declaration) {
        values_of_returns(ast, declaration)
    } else {
        Vec::new()
    }
}

/// The body of the arrow `declaration`, or the value of each `return` of
/// another function's.
fn values_of_returns(ast: &Ast, declaration: Node) -> Vec<Node> {
    let body = declaration.body(ast);
    if body.kind(ast) != SyntaxKind::Block {
        return vec![body];
    }
    let mut values = Vec::new();
    for_each_return_statement(ast, body, |statement| {
        let value = statement.expression(ast);
        if value.is_some() {
            values.push(value);
        }
        false
    });
    values
}

/// Whether a function written in the object literal `literal` reads its
/// `this`: the literal itself, which its member then holds.
fn holds_itself(ast: &Ast, literal: Node) -> bool {
    let mut pending: Vec<Node> = literal
        .properties(ast)
        .iter()
        .filter(|property| property.kind(ast) != SyntaxKind::SpreadAssignment)
        .collect();
    while let Some(node) = pending.pop() {
        if node.kind(ast) == SyntaxKind::ThisKeyword {
            return true;
        }
        // (Within another literal or a class, the functions but arrows have
        // a `this` of their own, as a class's initializers do; the values
        // written there, a computed name and a heritage clause do not.)
        let nested = matches!(
            node.kind(ast),
            SyntaxKind::ObjectLiteralExpression
                | SyntaxKind::ClassExpression
                | SyntaxKind::ClassDeclaration
        );
        node.for_each_child(ast, |child| {
            if !nested || child.kind(ast) == SyntaxKind::HeritageClause {
                pending.push(child);
            } else if child.name(ast).is_some() {
                pending.push(child.name(ast));
            }
            if nested
                && child.kind(ast) == SyntaxKind::PropertyAssignment
                && past_transparent(ast, child.initializer(ast)).kind(ast)
                    != SyntaxKind::FunctionExpression
            {
                pending.push(child.initializer(ast));
            }
            false
        });
    }
    false
}

/// Whether the place the function `declaration` is written at types it: an
/// arrow or a function expression that no variable or member with no written
/// type holds, through the literals and the functions around it.
fn is_typed_by_its_place(ast: &Ast, declaration: Node) -> bool {
    if !is_function_expression_or_arrow_function(ast, declaration) {
        return false;
    }
    let mut node = declaration;
    loop {
        let parent = node.parent(ast);
        if parent.is_nil() {
            return false;
        }
        match parent.kind(ast) {
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::SatisfiesExpression
            | SyntaxKind::ConditionalExpression
            | SyntaxKind::BinaryExpression
            | SyntaxKind::ArrayLiteralExpression
            | SyntaxKind::PropertyAssignment
            | SyntaxKind::ObjectLiteralExpression => {}
            SyntaxKind::VariableDeclaration
            | SyntaxKind::PropertyDeclaration
            | SyntaxKind::Parameter
            | SyntaxKind::BindingElement => return parent.type_(ast).is_some(),
            SyntaxKind::ArrowFunction | SyntaxKind::ReturnStatement => {
                let function = if parent.kind(ast) == SyntaxKind::ArrowFunction {
                    parent
                } else {
                    get_containing_function(ast, parent)
                };
                if function.is_nil() {
                    return false;
                }
                if function.type_(ast).is_some() {
                    return true;
                }
                if !is_function_expression_or_arrow_function(ast, function) {
                    return false;
                }
                node = function;
                continue;
            }
            _ => return true,
        }
        node = parent;
    }
}

/// Whether `node`'s name is written there, by an identifier or a literal.
fn has_plain_name(ast: &Ast, node: Node) -> bool {
    let name = node.name(ast);
    name.is_some()
        && matches!(
            name.kind(ast),
            SyntaxKind::Identifier
                | SyntaxKind::PrivateIdentifier
                | SyntaxKind::StringLiteral
                | SyntaxKind::NoSubstitutionTemplateLiteral
                | SyntaxKind::NumericLiteral
        )
}

/// The name of the member `node` declares, where it is written there: by an
/// identifier or a literal, or as `["m"]`.
fn member_name(ast: &Ast, node: Node) -> Option<Name> {
    if has_plain_name(ast, node) {
        return Some(node.name(ast).text_name(ast));
    }
    let name = node.name(ast);
    (name.is_some() && name.kind(ast) == SyntaxKind::ComputedPropertyName)
        .then(|| name.expression(ast))
        .filter(|&key| is_string_or_numeric_literal_like(ast, key))
        .map(|key| key.text_name(ast))
}

/// The properties of the object literal `literal` that give its members the
/// values they have, by the members' names: the last one of a name, where no
/// spread and no computed name after it may give another.
fn given_members(ast: &Ast, literal: Node) -> FxHashMap<Name, Node> {
    let mut given = FxHashMap::default();
    for property in literal.properties(ast).iter() {
        match member_name(ast, property) {
            Some(name) => {
                given.insert(name, property);
            }
            None => given.clear(),
        }
    }
    given
}

/// Whether the object literal `literal` is written of literals alone: no
/// part of it is a function, or names a value that may be one.
fn is_plain_data(ast: &Ast, literal: Node) -> bool {
    let mut pending = vec![literal];
    while let Some(value) = pending.pop() {
        match value.kind(ast) {
            SyntaxKind::NumericLiteral
            | SyntaxKind::StringLiteral
            | SyntaxKind::NoSubstitutionTemplateLiteral
            | SyntaxKind::TrueKeyword
            | SyntaxKind::FalseKeyword
            | SyntaxKind::NullKeyword
            | SyntaxKind::PrefixUnaryExpression => {}
            SyntaxKind::ArrayLiteralExpression => pending.extend(value.elements(ast)),
            SyntaxKind::ObjectLiteralExpression => {
                for property in value.properties(ast).iter() {
                    if property.kind(ast) != SyntaxKind::PropertyAssignment
                        || !has_plain_name(ast, property)
                    {
                        return false;
                    }
                    pending.push(property.initializer(ast));
                }
            }
            _ => return false,
        }
    }
    true
}

/// Whether a function of the default library's of this name writes members
/// of an object it is given.
fn writes_members(name: &str) -> bool {
    matches!(
        name,
        "assign" | "defineProperty" | "defineProperties" | "setPrototypeOf"
    )
}

/// Whether the node `node` of a site is a value the program writes there: an
/// expression that is evaluated. A heritage clause's site is the name its
/// declaration declares, and a member's may be the member's name.
fn is_value(ast: &Ast, node: Node) -> bool {
    if node.is_nil() || !is_expression(ast, node) {
        return false;
    }
    if node.kind(ast) != SyntaxKind::Identifier {
        return true;
    }
    let parent = node.parent(ast);
    match parent.kind(ast) {
        SyntaxKind::ShorthandPropertyAssignment => true,
        SyntaxKind::PropertyAccessExpression => parent.expression(ast) == node,
        _ => is_expression_node(ast, node),
    }
}

/// Whether the access `node` is what a call calls.
fn is_callee(ast: &Ast, node: Node) -> bool {
    let mut value = node;
    while value.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
        value = value.parent(ast);
    }
    let call = value.parent(ast);
    call.kind(ast) == SyntaxKind::CallExpression && call.expression(ast) == value
}

/// How a part of a value that stands so does, beside `others` or not.
fn beside(stands: Stands, others: bool) -> Stands {
    if others && stands == Stands::Alone {
        Stands::Beside
    } else {
        stands
    }
}

/// Whether a call of the function `declaration` gives a value it returns,
/// at the type of that value ([`returned_values`]).
fn returns_as_written(ast: &Ast, declaration: Node) -> bool {
    gives_its_returns(ast, declaration) && declaration.type_(ast).is_nil()
}

/// Whether a call of the function `declaration` gives a value that its body
/// returns.
fn gives_its_returns(ast: &Ast, declaration: Node) -> bool {
    is_function_like_declaration(ast, declaration)
        && declaration.body(ast).is_some()
        && !get_function_flags(ast, declaration)
            .intersects(FunctionFlags::ASYNC | FunctionFlags::GENERATOR)
}

impl Places {
    /// The places of the program's `files`: one walk of their nodes.
    fn of(ast: &Ast, files: &[Node]) -> Self {
        let mut places = Self::default();
        let mut pending = files.to_vec();
        while let Some(node) = pending.pop() {
            node.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
            match node.kind(ast) {
                SyntaxKind::PropertyAccessExpression => {
                    let name = node.name(ast).text_name(ast);
                    // (Called by another name, it writes what its arguments
                    // say there.)
                    places.any |= writes_members(node.name(ast).text(ast)) && !is_callee(ast, node);
                    if is_written(ast, node) {
                        places.written.insert(name);
                    }
                }
                SyntaxKind::ElementAccessExpression => {
                    let key = node.argument_expression(ast);
                    let name =
                        is_string_or_numeric_literal_like(ast, key).then(|| key.text_name(ast));
                    places.any |= name.is_some() && writes_members(key.text(ast));
                    if is_written(ast, node) {
                        match name {
                            Some(name) => {
                                places.written.insert(name);
                            }
                            None => places.keyed.push(node),
                        }
                    }
                }
                SyntaxKind::CallExpression => places.assigns(ast, node),
                SyntaxKind::BinaryExpression
                    if node.operator_token(ast).kind(ast) == SyntaxKind::InstanceOfKeyword =>
                {
                    let class = skip_parentheses(ast, node.right(ast));
                    if class.kind(ast) == SyntaxKind::Identifier {
                        places.tested.push(class);
                    } else {
                        places.tests_another = true;
                    }
                }
                SyntaxKind::TypePredicate => places.tests_another = true,
                SyntaxKind::BindingElement => {
                    let property = if node.property_name(ast).is_some() {
                        node.property_name(ast)
                    } else {
                        node.name(ast)
                    };
                    places.any |= matches!(
                        property.kind(ast),
                        SyntaxKind::Identifier | SyntaxKind::StringLiteral
                    ) && writes_members(property.text(ast));
                }
                // (A subclass's member may stand where the base class's is
                // typed.)
                SyntaxKind::PropertyDeclaration
                | SyntaxKind::MethodDeclaration
                | SyntaxKind::GetAccessor
                    if is_class_like(ast, node.parent(ast)) =>
                {
                    let class = node.parent(ast);
                    match member_name(ast, node) {
                        Some(name) => {
                            if get_class_extends_heritage_element(ast, class).is_some() {
                                places.overridden.insert(name);
                            }
                        }
                        None => places.any = true,
                    }
                }
                SyntaxKind::ReturnStatement if node.expression(ast).is_some() => {
                    places.constructs_another |=
                        get_containing_function(ast, node).kind(ast) == SyntaxKind::Constructor;
                }
                SyntaxKind::Parameter
                    if is_parameter_property_declaration(ast, node, node.parent(ast))
                        && node.name(ast).kind(ast) == SyntaxKind::Identifier =>
                {
                    places.overridden.insert(node.name(ast).text_name(ast));
                }
                _ => {}
            }
        }
        places
    }

    /// Notes what the call `call` writes, where it is one of `Object.assign`
    /// or `Object.defineProperty`: the members its literals write, or any.
    fn assigns(&mut self, ast: &Ast, call: Node) {
        let callee = skip_parentheses(ast, call.expression(ast));
        if callee.kind(ast) != SyntaxKind::PropertyAccessExpression {
            return;
        }
        let arguments: Vec<Node> = call.arguments(ast).iter().collect();
        match callee.name(ast).text(ast) {
            "assign" => {
                let Some((&target, sources)) = arguments.split_first() else {
                    return;
                };
                // (A new object: its type is the sources'.)
                if skip_parentheses(ast, target).kind(ast) == SyntaxKind::ObjectLiteralExpression {
                    return;
                }
                for &source in sources {
                    let source = skip_parentheses(ast, source);
                    if source.kind(ast) != SyntaxKind::ObjectLiteralExpression {
                        self.any = true;
                        return;
                    }
                    for property in source.properties(ast).iter() {
                        match member_name(ast, property) {
                            Some(name) => {
                                self.written.insert(name);
                            }
                            None => self.any = true,
                        }
                    }
                }
            }
            name => self.any |= writes_members(name),
        }
    }
}

impl Checker<'_> {
    /// Whether what the function that the signature of the declaration
    /// `declaration` calls returns is surely what `declaration` does (the
    /// module documentation), and is held by its caller alone: a literal
    /// one of whose members reads it as `this` is held by that member at
    /// the type the literal has, unless the place the function is written at
    /// gives `this` its own. Where not `wholly`, the value may be another
    /// function too, each of which returns a literal written there.
    pub(super) fn returns_its_own(&mut self, declaration: Node, wholly: bool) -> bool {
        let ast = self.ast;
        let check = &self.strict_check;
        let known = check.known_function.is_some_and(|known| {
            let symbol = self.ty(known).symbol;
            symbol.is_some() && self.sym(symbol).value_declaration == declaration
        });
        if !known
            && !check
                .sure
                .as_ref()
                .and_then(|sure| sure.functions.get(&declaration))
                .is_some_and(|&known| known || !wholly)
        {
            return false;
        }
        is_typed_by_its_place(ast, declaration) || !self.returns_a_holder(declaration)
    }

    /// Whether a way out of the function `declaration` is an object literal
    /// that a function written in it holds by its `this`.
    fn returns_a_holder(&mut self, declaration: Node) -> bool {
        if let Some(&known) = self.strict_check.fresh.holders.get(&declaration) {
            return known;
        }
        let ast = self.ast;
        let found = self.values_returned(declaration).iter().any(|&value| {
            let mut ways = Vec::new();
            ways_out(ast, value, &mut ways);
            ways.into_iter().any(|way| {
                way.kind(ast) == SyntaxKind::ObjectLiteralExpression && holds_itself(ast, way)
            })
        });
        self.strict_check.fresh.holders.insert(declaration, found);
        found
    }

    /// The values that the function `declaration` returns
    /// ([`returned_values`]), found once.
    fn values_returned(&mut self, declaration: Node) -> Rc<[Node]> {
        let ast = self.ast;
        let returned = &mut self.strict_check.fresh.returned;
        Rc::clone(
            returned
                .entry(declaration)
                .or_insert_with(|| Rc::from(returned_values(ast, declaration))),
        )
    }

    /// The type of the member `property` of a value of the class instance's
    /// type `source`, where it is the function that the class declares: a
    /// method, or a function that initializes a property of no written type,
    /// which the program writes no other value to and no subclass declares
    /// again. A value of the type is of the class, or a subclass's (O-30).
    pub(super) fn class_member_function(
        &mut self,
        source: TypeId,
        property: SymbolId,
    ) -> Option<TypeId> {
        let ast = self.ast;
        let member = self.sym(property).value_declaration;
        if member.is_nil() || !is_class_like(ast, member.parent(ast)) {
            return None;
        }
        let declared = self.get_target_type(source);
        if !self.is_class_type(declared) {
            return None;
        }
        let function = match member.kind(ast) {
            SyntaxKind::MethodDeclaration => member,
            SyntaxKind::PropertyDeclaration if member.type_(ast).is_nil() => {
                past_transparent(ast, member.initializer(ast))
            }
            _ => return None,
        };
        if function.is_nil()
            || !is_function_like(ast, function)
            || !self.returns_a_made_value(function)
        {
            return None;
        }
        let name = member_name(ast, member)?;
        let places = self.places();
        if places.any || places.written.contains(&name) || places.overridden.contains(&name) {
            return None;
        }
        // (The types of the writes by a key are known once the files are
        // checked.)
        if !places.keyed.is_empty() && !self.strict_check.deciding {
            self.abandon_undecided();
            return None;
        }
        if self.keys_a_function() {
            return None;
        }
        let ty = self.get_type_of_symbol(property);
        let symbol = self.ty(ty).symbol;
        (symbol.is_some() && self.sym(symbol).value_declaration == function).then_some(ty)
    }

    /// Whether the program may write a member of the name `name`, but as an
    /// object literal's own.
    pub(super) fn writes_a_member(&mut self, name: &Name) -> bool {
        let places = self.places();
        !places.keyed.is_empty()
            || places.any
            || places.written.contains(name)
            || places.overridden.contains(name)
    }

    /// The classes an `instanceof` of the program tests a value to be of;
    /// none where another test may tell more of a value than its type.
    pub(super) fn tested_classes(
        &mut self,
        names: &mut WrittenNames<'_>,
    ) -> Option<Rc<Vec<SymbolId>>> {
        if let Some(known) = &self.strict_check.fresh.tested {
            return known.clone();
        }
        let places = self.places();
        let mut classes = (!places.tests_another).then(Vec::new);
        let mut seen = FxHashSet::default();
        for &class in &places.tested {
            let named = self.sure_value(class, names);
            match (named, &mut classes) {
                (Some(symbol), Some(classes)) if seen.insert(symbol) => classes.push(symbol),
                (Some(_), _) => {}
                (None, _) => classes = None,
            }
        }
        let classes = classes.map(Rc::new);
        self.strict_check.fresh.tested = Some(classes.clone());
        classes
    }

    /// Whether a write by a key that is no literal may store a function, by
    /// the types the check gave its places; not told before the files are
    /// checked.
    fn keys_a_function(&mut self) -> bool {
        let places = self.places();
        if places.keyed.is_empty() {
            return false;
        }
        if let Some(known) = self.strict_check.fresh.keys_a_function {
            return known;
        }
        if !self.strict_check.deciding {
            return true;
        }
        let found = places.keyed.iter().any(|&access| {
            let object = self.type_of_value(access.expression(self.ast));
            // (An array's elements are no members a function is written at.)
            if self.is_array_type(object) || self.is_tuple_type(object) {
                return false;
            }
            let ty = self.type_of_value(access);
            self.may_hold_a_function(ty)
        });
        self.strict_check.fresh.keys_a_function = Some(found);
        found
    }

    /// Whether a value of the type `ty` may be a function of the program's,
    /// or hold one, as far as [`PARTS`] types tell.
    fn may_hold_a_function(&mut self, ty: TypeId) -> bool {
        self.functions_of(ty, Names::Given).is_none_or(|functions| {
            !functions.open.is_empty() || !functions.declarations.is_empty()
        })
    }

    /// The functions of [`Checker::find_functions`], found once a type.
    fn functions_of(&mut self, ty: TypeId, names: Names) -> Option<HeldFunctions> {
        if let Some(known) = self.strict_check.fresh.functions.get(&(ty, names)) {
            return known.clone();
        }
        let found = self.find_functions(ty, names);
        self.strict_check
            .fresh
            .functions
            .insert((ty, names), found.clone());
        found
    }

    /// The declarations of the functions that a value of the type `ty` is,
    /// holds or returns, as its type names them, but the library's, and by
    /// `names` those that its functions take; none where that is not told. No type is instantiated for it: an instance
    /// of a generic type is asked as the declared type and its arguments
    /// ([`Checker::declared_parts`]), as its instances may have no end
    /// (`interface L<T> { next: L<T[]> }`) and grow at each.
    fn find_functions(&mut self, ty: TypeId, names: Names) -> Option<HeldFunctions> {
        let mut found: Vec<Node> = Vec::new();
        // (The type parameters whose arguments are asked too.)
        let mut bound = FxHashSet::default();
        let mut open = Vec::new();
        let mut seen = FxHashSet::default();
        let mut pending = vec![ty];
        while let Some(ty) = pending.pop() {
            let flags = self.ty(ty).flags;
            // (A value of `any`, `unknown` or `object` is of no function's
            // type.)
            if flags.intersects(
                TypeFlags::PRIMITIVE
                    | TypeFlags::ANY_OR_UNKNOWN
                    | TypeFlags::NON_PRIMITIVE
                    | TypeFlags::INDEX
                    | TypeFlags::TEMPLATE_LITERAL
                    | TypeFlags::STRING_MAPPING,
            ) || !seen.insert(ty)
            {
                continue;
            }
            if seen.len() > PARTS {
                return None;
            }
            if flags.intersects(TypeFlags::UNION | TypeFlags::INTERSECTION) {
                pending.extend(self.ty(ty).types_list().iter().copied());
                continue;
            }
            if flags.intersects(TypeFlags::TYPE_PARAMETER) {
                let constraint = self.get_constraint_of_type(ty);
                if !bound.contains(&ty)
                    && !(constraint.is_some()
                        && self.ty(constraint).flags.intersects(TypeFlags::PRIMITIVE))
                {
                    open.push(ty);
                }
                pending.extend(Some(constraint).filter(|constraint| constraint.is_some()));
                continue;
            }
            match &self.ty(ty).data {
                // (A member's type is a part of the object's.)
                TypeData::IndexedAccess(access) => {
                    pending.push(access.object_type());
                    continue;
                }
                TypeData::Substitution(substitution) => {
                    pending.push(substitution.base_type());
                    continue;
                }
                _ => {}
            }
            if !flags.intersects(TypeFlags::OBJECT) {
                return None;
            }
            if let Some(parts) = self.declared_parts(ty, &mut bound)? {
                pending.extend(parts);
                continue;
            }
            for kind in [SignatureKind::CALL, SignatureKind::CONSTRUCT] {
                for signature in self.get_signatures_of_type(ty, kind).to_vec() {
                    let declaration = self.sig(signature).declaration;
                    found.extend(Some(declaration).filter(|declaration| declaration.is_some()));
                    bound.extend(self.sig(signature).type_parameters.iter().copied());
                    pending.push(self.get_return_type_of_signature(signature));
                    if names == Names::Taken {
                        for parameter in self.sig(signature).parameters.clone() {
                            pending.push(self.get_type_of_symbol(parameter));
                        }
                    }
                }
            }
            if self.is_of_the_library(ty) {
                continue;
            }
            for property in self.get_properties_of_type(ty) {
                pending.push(self.get_type_of_symbol(property));
            }
            for info in self.get_index_infos_of_type(ty).to_vec() {
                pending.push(self.index_info(info).value_type);
            }
        }
        found.sort_unstable();
        found.dedup();
        Some(HeldFunctions {
            declarations: Rc::from(found),
            open: Rc::from(open),
        })
    }

    /// Whether the object type `ty` is one that the library declares: a value
    /// of it holds functions of the library's, and what its type arguments
    /// do.
    fn is_of_the_library(&mut self, ty: TypeId) -> bool {
        if self.is_array_type(ty) || self.is_tuple_type(ty) {
            return true;
        }
        let symbol = self.ty(ty).symbol;
        let declaration = if symbol.is_some() {
            self.sym(symbol).declarations.first().copied()
        } else {
            None
        };
        declaration.is_some_and(|declaration| self.is_prelude_declaration(declaration))
    }

    /// The types whose parts are those of the object type `ty`, where it is
    /// an instance of a generic one (that one, as declared, and its type
    /// arguments) or a mapped type (what its members are made of); none
    /// where its own members are to be asked. Nothing where that is not told.
    /// The type parameters that the arguments are of are added to `bound`.
    #[expect(clippy::option_option, reason = "nothing told is not no parts")]
    fn declared_parts(
        &mut self,
        ty: TypeId,
        bound: &mut FxHashSet<TypeId>,
    ) -> Option<Option<Vec<TypeId>>> {
        let flags = self.ty(ty).object_flags;
        if flags
            .intersects(ObjectFlags::REVERSE_MAPPED | ObjectFlags::INSTANTIATION_EXPRESSION_TYPE)
        {
            return None;
        }
        if flags.intersects(ObjectFlags::REFERENCE) {
            let node = self.ty(ty).as_type_reference().node;
            if node.is_some() {
                // (An array or a tuple within an alias that names itself,
                // whose arguments each instance would make anew.)
                let declared = self.type_node_links.get(node).resolved_type;
                if declared.is_some() && declared != ty {
                    let mut parts = self.outer_arguments(ty, node, bound)?;
                    parts.push(declared);
                    return Some(Some(parts));
                }
                return Some(Some(self.get_type_arguments(ty).to_vec()));
            }
            let declared = self.get_target_type(ty);
            let of_the_library = self.is_of_the_library(ty);
            if declared == ty && !of_the_library {
                return Some(None);
            }
            let mut parts = self.get_type_arguments(ty).to_vec();
            if !of_the_library {
                let interface = self.ty(declared).as_interface_type();
                bound.extend(interface.type_parameters().iter().copied());
                bound.insert(interface.this_type);
                parts.push(declared);
            }
            return Some(Some(parts));
        }
        let mut parts = Vec::new();
        if flags.intersects(ObjectFlags::INSTANTIATED) {
            let symbol = self.ty(ty).symbol;
            let declaration = self.sym(symbol).declarations.first().copied()?;
            parts = self.outer_arguments(ty, declaration, bound)?;
            parts.push(self.ty(ty).as_object_type().target);
        } else if flags.intersects(ObjectFlags::MAPPED) {
            bound.insert(self.ty(ty).as_mapped_type().type_parameter);
            parts.push(self.get_template_type_from_mapped_type(ty));
        } else {
            return Some(None);
        }
        Some(Some(parts))
    }

    /// The type arguments that the instance `ty` of the type written at
    /// `declaration` has of the type parameters around it, where they are
    /// known.
    fn outer_arguments(
        &mut self,
        ty: TypeId,
        declaration: Node,
        bound: &mut FxHashSet<TypeId>,
    ) -> Option<Vec<TypeId>> {
        let mapper = self.ty(ty).as_object_type().mapper;
        let outer = self
            .type_node_links
            .get(declaration)
            .outer_type_parameters
            .clone()?;
        bound.extend(outer.iter().copied());
        Some(
            outer
                .iter()
                .map(|&parameter| self.get_mapped_type(parameter, mapper))
                .collect(),
        )
    }

    /// The functions that the running site's values surely are or hold, or
    /// that one of those returns, by what is written there: a function, a
    /// name of one, the members of a literal, there or that a `const` holds.
    /// Wherever the type of one is part of the values', the value there is
    /// that function: it is no part of the type of a value not followed; and
    /// of values one of which TypeScript's type may leave out for another's
    /// (an array's elements, a conditional's ways), each function gives
    /// nothing but what it makes, or is known by no more than the literal it
    /// returns. None where there is none, or where more
    /// than [`STEPS`] nodes beyond the site's own tell. Asked where the files
    /// are checked, for a place of the type `target`.
    pub(super) fn sure_functions(&mut self, target: TypeId) -> Option<Sure> {
        let check = &self.strict_check;
        let ast = self.ast;
        if check.aliased
            || check.unhooked
            || check.site_values.iter().any(|&value| !is_value(ast, value))
        {
            return None;
        }
        if let Some(((values, asked), sure)) = &check.fresh.site
            && *asked == target
            && *values == check.site_values
        {
            return sure.clone();
        }
        let values = check.site_values.clone();
        let mut names = self.written_names();
        names.follow_aliases();
        let stands = if values.len() > 1 {
            Stands::Beside
        } else {
            Stands::Alone
        };
        // (What is written at the site is followed once, and what it names
        // up to [`STEPS`].)
        let written = values.iter().fold(STEPS, |steps, value| {
            let length = value.end(ast).saturating_sub(value.pos(ast));
            steps.saturating_add(usize::try_from(length).unwrap_or(0))
        });
        let mut walk = SureWalk {
            steps: written,
            pending: values.iter().map(|&value| (value, stands)).collect(),
            seen: FxHashSet::default(),
            functions: FxHashSet::default(),
            beside: FxHashSet::default(),
            apart: false,
            hidden: false,
            followed: FxHashSet::default(),
            elsewhere: FxHashSet::default(),
            open: Vec::new(),
            told: FxHashSet::default(),
            arguments: FxHashMap::default(),
            uncalled: FxHashSet::default(),
            names,
        };
        let sure = self
            .walk_sure(&mut walk)
            .and_then(|()| self.tell_parameters(&values, target, &mut walk))
            .and_then(|()| self.numbered(&walk));
        self.strict_check.fresh.site = Some(((values, target), sure.clone()));
        sure
    }

    /// The functions that `walk` found and no value from elsewhere is of,
    /// numbered; none past [`SETS`].
    fn numbered(&mut self, walk: &SureWalk<'_>) -> Option<Sure> {
        if (walk.hidden || walk.apart)
            && walk.beside.iter().any(|&function| {
                self.makes_a_value(function)
                    && (walk.hidden || !self.returns_what_is_written(function))
            })
        {
            return None;
        }
        let functions: FxHashMap<Node, bool> = walk
            .functions
            .difference(&walk.elsewhere)
            .map(|&function| (function, !(walk.apart && walk.beside.contains(&function))))
            .collect();
        if functions.is_empty() {
            return None;
        }
        let mut set: Vec<(Node, bool)> = functions
            .iter()
            .map(|(&function, &wholly)| (function, wholly))
            .collect();
        set.sort_unstable();
        let sets = &mut self.strict_check.fresh.sets;
        let next = u32::try_from(sets.len()).ok()?.checked_add(1)?;
        let number = *sets.entry(set).or_insert(next);
        (number < SETS).then(|| Sure {
            functions: Rc::new(functions),
            number,
        })
    }

    /// Whether what the function `function` returns is more than a primitive:
    /// it is of no weight otherwise which function its type stands for.
    fn makes_a_value(&mut self, function: Node) -> bool {
        let signature = self.get_signature_from_declaration(function);
        let returned = self.get_return_type_of_signature(signature);
        !self.is_all_primitive(returned)
    }

    /// Whether each way out of the function `function` is a literal or a
    /// function written there.
    fn returns_what_is_written(&mut self, function: Node) -> bool {
        let ast = self.ast;
        self.returns_only_literals(function)
            || returns_as_written(ast, function)
                && self.values_returned(function).iter().all(|&value| {
                    let mut ways = Vec::new();
                    ways_out(ast, value, &mut ways);
                    ways.into_iter().all(|way| {
                        is_function_expression_or_arrow_function(ast, way)
                            || matches!(
                                way.kind(ast),
                                SyntaxKind::ObjectLiteralExpression
                                    | SyntaxKind::ArrayLiteralExpression
                            )
                    })
                })
    }

    /// Follows the pending values of `walk` ([`Checker::sure_functions`]);
    /// none where nothing can be told of the site's functions.
    fn walk_sure(&mut self, walk: &mut SureWalk<'_>) -> Option<()> {
        let ast = self.ast;
        while let Some((value, stands)) = walk.pending.pop() {
            walk.steps = walk.steps.checked_sub(1)?;
            let value = past_transparent(ast, value);
            if value.is_nil() || !walk.seen.insert((value, stands)) {
                continue;
            }
            match value.kind(ast) {
                SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression => {
                    self.follow_function(value, stands, walk)?;
                }
                // (A test may have left a name another type than its value's:
                // here, and at a member and a call that gives its argument
                // back, the relation reads that type.)
                SyntaxKind::Identifier if !self.has_its_own_type(value, &mut walk.names) => {
                    self.leave_value(value, stands, walk)?;
                }
                SyntaxKind::Identifier => match self.bound_value(value, &mut walk.names) {
                    Some(function) if is_function_like(ast, function) => {
                        self.follow_function(function, stands, walk)?;
                    }
                    Some(literal)
                        if stands != Stands::Returned
                            && literal.kind(ast) == SyntaxKind::ObjectLiteralExpression =>
                    {
                        self.follow_object(literal, stands, true, walk)?;
                    }
                    Some(name) if name.kind(ast) == SyntaxKind::Identifier => {
                        walk.pending.push((name, stands));
                    }
                    _ => self.leave_value(value, stands, walk)?,
                },
                SyntaxKind::ObjectLiteralExpression => {
                    self.follow_object(value, stands, false, walk)?;
                }
                SyntaxKind::ArrayLiteralExpression => {
                    let elements: Vec<Node> = value.elements(ast).iter().collect();
                    let inner = beside(stands, elements.len() > 1);
                    for element in elements {
                        walk.steps = walk.steps.checked_sub(1)?;
                        match element.kind(ast) {
                            SyntaxKind::OmittedExpression => {}
                            SyntaxKind::SpreadElement => {
                                let spread = past_transparent(ast, element.expression(ast));
                                let inner = beside(stands, true);
                                if spread.kind(ast) == SyntaxKind::ArrayLiteralExpression {
                                    walk.pending.push((spread, inner));
                                } else {
                                    self.leave_value(spread, inner, walk)?;
                                }
                            }
                            _ => walk.pending.push((element, inner)),
                        }
                    }
                }
                SyntaxKind::ConditionalExpression | SyntaxKind::BinaryExpression => {
                    let mut ways = Vec::new();
                    ways_out(ast, value, &mut ways);
                    // (Another operator's value.)
                    if ways.as_slice() == [value] {
                        self.leave_value(value, stands, walk)?;
                        continue;
                    }
                    let inner = beside(stands, ways.len() > 1);
                    walk.pending
                        .extend(ways.into_iter().map(|way| (way, inner)));
                }
                SyntaxKind::CallExpression
                    if let Some(passed) = self.passed_through(value)
                        && let ty = self.type_of_value(value)
                        && passed
                            .iter()
                            .any(|&argument| self.type_of_value(argument) == ty) =>
                {
                    let inner = beside(stands, passed.len() > 1);
                    walk.pending
                        .extend(passed.into_iter().map(|argument| (argument, inner)));
                }
                SyntaxKind::CallExpression => {
                    let signature = self.resolved_call(value).unwrap_or(SignatureId::NIL);
                    let declaration = if signature.is_some() {
                        self.declared_as(signature)
                    } else {
                        Node::NIL
                    };
                    if declaration.is_nil()
                        || self.is_prelude_declaration(declaration)
                        || !returns_as_written(ast, declaration)
                        || !self.is_surely(value.expression(ast), declaration)
                    {
                        self.leave_value(value, stands, walk)?;
                        continue;
                    }
                    self.note_arguments(signature, declaration, walk)?;
                    let returned = self.values_returned(declaration);
                    let inner = beside(stands, returned.len() > 1);
                    walk.pending
                        .extend(returned.iter().map(|&value| (value, inner)));
                }
                SyntaxKind::PropertyAccessExpression
                    if let Some(member) = self.member_read(value, walk) =>
                {
                    if member.kind(ast) == SyntaxKind::MethodDeclaration {
                        self.follow_function(member, stands, walk)?;
                    } else {
                        walk.pending.push((member, stands));
                    }
                }
                SyntaxKind::PropertyAccessExpression => {
                    let ty = self.type_of_value(value);
                    let signature = self.get_single_call_signature(ty);
                    let declaration = if signature.is_some() {
                        self.declared_as(signature)
                    } else {
                        Node::NIL
                    };
                    if declaration.is_some() && self.is_surely(value, declaration) {
                        self.note_arguments(signature, declaration, walk)?;
                        self.follow_function(declaration, stands, walk)?;
                    } else {
                        self.leave_value(value, stands, walk)?;
                    }
                }
                _ => self.leave_value(value, stands, walk)?,
            }
        }
        Some(())
    }

    /// Notes in `walk` what the signature `at`, an instance of that of the
    /// function `declaration`, gives each type parameter in scope there.
    fn note_arguments(
        &mut self,
        mut at: SignatureId,
        declaration: Node,
        walk: &mut SureWalk<'_>,
    ) -> Option<()> {
        let mut mappers = Vec::new();
        while self.sig(at).target.is_some() {
            if self.sig(at).mapper.is_some() {
                mappers.push(self.sig(at).mapper);
            }
            at = self.sig(at).target;
        }
        if mappers.is_empty() {
            return Some(());
        }
        mappers.reverse();
        let mut parameters = self.get_outer_type_parameters(declaration, true);
        parameters.extend(self.sig(at).type_parameters.iter().copied());
        for parameter in parameters {
            walk.steps = walk.steps.checked_sub(1)?;
            let argument = self.seen_through(parameter, &mappers);
            if argument != parameter {
                walk.arguments.entry(parameter).or_default().push(argument);
            }
        }
        Some(())
    }

    /// Notes in `walk` what each type parameter that a value not known is of
    /// stands for: what the calls followed give it, and of a function that is
    /// a value itself, what the type `target` of the place tells its callers
    /// to. None where another call may give it more, but one around the
    /// site's `values`, whose parts have its type there and no function's.
    fn tell_parameters(
        &mut self,
        values: &[Node],
        target: TypeId,
        walk: &mut SureWalk<'_>,
    ) -> Option<()> {
        let site = values.first().copied()?;
        while let Some((parameter, stands)) = walk.open.pop() {
            if !walk.told.insert((parameter, stands)) {
                continue;
            }
            let uncalled = walk.uncalled.contains(&parameter);
            if uncalled {
                walk.hidden |= stands != Stands::Alone;
                let functions = self.functions_of(target, Names::Taken)?;
                walk.leave(&functions, Stands::Alone);
            }
            let Some(arguments) = walk.arguments.get(&parameter).cloned() else {
                if uncalled || self.is_in_scope(parameter, site) {
                    continue;
                }
                return None;
            };
            for argument in arguments {
                walk.steps = walk.steps.checked_sub(1)?;
                self.leave_type(argument, stands, walk)?;
            }
        }
        Some(())
    }

    /// Whether the type parameter `parameter` is of a declaration around
    /// `site` (the `this` type of a class: of that class).
    fn is_in_scope(&self, parameter: TypeId, site: Node) -> bool {
        let ast = self.ast;
        let symbol = self.ty(parameter).symbol;
        if symbol.is_nil() {
            return false;
        }
        self.sym(symbol).declarations.iter().any(|&declaration| {
            let around = if declaration.kind(ast) == SyntaxKind::TypeParameter {
                declaration.parent(ast)
            } else {
                declaration
            };
            find_ancestor(ast, site, |node| node == around).is_some()
        })
    }

    /// The arguments one of which the call `call` surely gives back, at the
    /// type parameter that the result of its function is (`id<T>(t: T): T`):
    /// a function, or a name of what a `const` holds. None where it may give
    /// another value, or one that its body may write a member of.
    fn passed_through(&mut self, call: Node) -> Option<Vec<Node>> {
        let ast = self.ast;
        let mut signature = self.resolved_call(call)?;
        let declaration = self.declared_as(signature);
        while self.sig(signature).target.is_some() {
            signature = self.sig(signature).target;
        }
        if declaration.is_nil() || self.sig(signature).type_parameters.is_empty() {
            return None;
        }
        let result = self.get_return_type_of_signature(signature);
        if !self.sig(signature).type_parameters.contains(&result) {
            return None;
        }
        let positions = self.parameters_returned(declaration)?;
        if !self.is_surely(call.expression(ast), declaration) {
            return None;
        }
        let arguments: Vec<Node> = call.arguments(ast).iter().collect();
        let mut passed = Vec::new();
        for (position, &argument) in arguments.iter().enumerate() {
            if is_spread_element(ast, argument) {
                return None;
            }
            if positions.binary_search(&position).is_err() {
                continue;
            }
            let mut ways = Vec::new();
            ways_out(ast, argument, &mut ways);
            if !ways.iter().all(|&way| {
                is_function_expression_or_arrow_function(ast, way)
                    || way.kind(ast) == SyntaxKind::Identifier
            }) {
                return None;
            }
            passed.append(&mut ways);
        }
        (!passed.is_empty()).then_some(passed)
    }

    /// The positions of the parameters of the function `declaration` that
    /// it returns, where each way out of it is the name of one it never
    /// assigns; found once.
    fn parameters_returned(&mut self, declaration: Node) -> Option<Rc<[usize]>> {
        if let Some(known) = self.strict_check.fresh.passed.get(&declaration) {
            return known.clone();
        }
        let found = self.find_parameters_returned(declaration);
        self.strict_check
            .fresh
            .passed
            .insert(declaration, found.clone());
        found
    }

    /// See [`Checker::parameters_returned`].
    fn find_parameters_returned(&mut self, declaration: Node) -> Option<Rc<[usize]>> {
        let ast = self.ast;
        if !gives_its_returns(ast, declaration) {
            return None;
        }
        let parameters: Vec<Node> = declaration.parameters(ast).iter().collect();
        // (A `this` has no argument, and a rest, a pattern and a default
        // are other values than one.)
        if parameters.iter().any(|&parameter| {
            parameter.dot_dot_dot_token(ast).is_some()
                || parameter.initializer(ast).is_some()
                || parameter.name(ast).kind(ast) != SyntaxKind::Identifier
                || is_this_parameter(ast, parameter)
        }) {
            return None;
        }
        let at: FxHashMap<Node, usize> = parameters
            .into_iter()
            .enumerate()
            .map(|(position, parameter)| (parameter, position))
            .collect();
        let mut names = self.written_names();
        let mut positions = Vec::new();
        for value in values_of_returns(ast, declaration) {
            let mut ways = Vec::new();
            ways_out(ast, value, &mut ways);
            for way in ways {
                if way.kind(ast) != SyntaxKind::Identifier {
                    return None;
                }
                let symbol = self.sure_value(way, &mut names)?;
                let bound = self.sym(symbol).value_declaration;
                let position = *at.get(&bound)?;
                if self.is_symbol_assigned(symbol) {
                    return None;
                }
                positions.push(position);
            }
        }
        positions.sort_unstable();
        positions.dedup();
        Some(Rc::from(positions))
    }

    /// Follows the function `function`, which a value of `walk` surely is,
    /// to what it returns.
    fn follow_function(
        &mut self,
        function: Node,
        stands: Stands,
        walk: &mut SureWalk<'_>,
    ) -> Option<()> {
        let ast = self.ast;
        walk.functions.insert(function);
        let signature = self.get_signature_from_declaration(function);
        walk.uncalled
            .extend(self.sig(signature).type_parameters.iter().copied());
        if stands != Stands::Alone {
            walk.beside.insert(function);
        }
        if !walk.followed.insert((function, stands)) {
            return Some(());
        }
        let inner = if stands == Stands::Alone {
            Stands::Alone
        } else {
            Stands::Returned
        };
        if !returns_as_written(ast, function) {
            let returned = self.get_return_type_of_signature(signature);
            return self.leave_type(returned, inner, walk);
        }
        let returned = self.values_returned(function);
        let inner = beside(inner, returned.len() > 1);
        for &value in returned.iter() {
            walk.steps = walk.steps.checked_sub(1)?;
            walk.pending.push((value, inner));
        }
        Some(())
    }

    /// Follows the members of the object literal `literal`, one that a
    /// `const` holds where `kept`: a member the program may write is then of
    /// its type alone.
    fn follow_object(
        &mut self,
        literal: Node,
        stands: Stands,
        kept: bool,
        walk: &mut SureWalk<'_>,
    ) -> Option<()> {
        let ast = self.ast;
        // (A table of data, however long, is one step.)
        let data = &mut self.strict_check.fresh.data;
        if kept
            && *data
                .entry(literal)
                .or_insert_with(|| is_plain_data(ast, literal))
        {
            return Some(());
        }
        let properties: Vec<Node> = literal.properties(ast).iter().collect();
        // (The values that computed names write are of one type.)
        let computed = properties.iter().any(|&property| {
            property.kind(ast) != SyntaxKind::SpreadAssignment
                && property.name(ast).kind(ast) == SyntaxKind::ComputedPropertyName
        });
        let inner = beside(stands, computed);
        // (The members written so far that no spread was asked against.)
        let mut before: Vec<Node> = Vec::new();
        for property in properties {
            walk.steps = walk.steps.checked_sub(1)?;
            if property.kind(ast) == SyntaxKind::SpreadAssignment {
                // (Its member may stand for one written here, whose type is
                // then one of a union, or is not told by the type where that
                // is a type parameter's.)
                let spread = property.expression(ast);
                let ty = self.type_of_value(spread);
                if self.may_hold_a_function(ty) {
                    for member in std::mem::take(&mut before) {
                        let member = self.get_type_of_symbol(member.symbol(ast));
                        if self.may_hold_a_function(member) {
                            return None;
                        }
                    }
                }
                self.leave_type(ty, Stands::Beside, walk)?;
                continue;
            }
            before.push(property);
            let written =
                kept && member_name(ast, property).is_none_or(|name| self.is_member_written(&name));
            match property.kind(ast) {
                SyntaxKind::MethodDeclaration if !written => {
                    self.follow_function(property, inner, walk)?;
                }
                SyntaxKind::PropertyAssignment if !written => {
                    walk.pending.push((property.initializer(ast), inner));
                }
                SyntaxKind::ShorthandPropertyAssignment if !written => {
                    walk.pending.push((property.name(ast), inner));
                }
                _ => {
                    let symbol = property.symbol(ast);
                    let ty = self.get_type_of_symbol(symbol);
                    self.leave_type(ty, inner, walk)?;
                }
            }
        }
        Some(())
    }

    /// Whether the program may write another value to a member of the name
    /// `name` of an object literal that a name holds.
    fn is_member_written(&mut self, name: &Name) -> bool {
        let places = self.places();
        places.any || places.written.contains(name) || self.keys_a_function()
    }

    /// The value, or the method, that `access` reads down the members of an
    /// object literal, one written there or that a `const` holds: none where
    /// another may be a member's value.
    fn member_read(&mut self, access: Node, walk: &mut SureWalk<'_>) -> Option<Node> {
        let ast = self.ast;
        let ty = self.type_of_value(access);
        let mut path = Vec::new();
        let mut value = access;
        while value.kind(ast) == SyntaxKind::PropertyAccessExpression {
            walk.steps = walk.steps.checked_sub(1)?;
            path.push(value.name(ast).text_name(ast));
            value = past_transparent(ast, value.expression(ast));
        }
        // (A name holds the literal: the program may write its members.)
        let mut kept = false;
        while let Some(name) = path.pop() {
            while value.kind(ast) == SyntaxKind::Identifier {
                walk.steps = walk.steps.checked_sub(1)?;
                value = self.bound_value(value, &mut walk.names)?;
                kept = true;
            }
            if value.kind(ast) != SyntaxKind::ObjectLiteralExpression
                || kept && self.is_member_written(&name)
            {
                return None;
            }
            let property = self.gives_member(value, &name)?;
            if path.is_empty() && self.get_type_of_symbol(property.symbol(ast)) != ty {
                return None;
            }
            value = match property.kind(ast) {
                SyntaxKind::MethodDeclaration if path.is_empty() => return Some(property),
                SyntaxKind::PropertyAssignment => past_transparent(ast, property.initializer(ast)),
                SyntaxKind::ShorthandPropertyAssignment => property.name(ast),
                _ => return None,
            };
        }
        Some(value)
    }

    /// The property of the object literal `literal` that gives its member
    /// `name` the value it has ([`given_members`]).
    fn gives_member(&mut self, literal: Node, name: &Name) -> Option<Node> {
        let ast = self.ast;
        let given = &mut self.strict_check.fresh.given;
        given
            .entry(literal)
            .or_insert_with(|| given_members(ast, literal))
            .get(name)
            .copied()
    }

    /// Notes in `walk` the value `value`, which is not followed.
    fn leave_value(&mut self, value: Node, stands: Stands, walk: &mut SureWalk<'_>) -> Option<()> {
        let ty = self.type_of_value(value);
        self.leave_type(ty, stands, walk)
    }

    /// Notes in `walk` a value of the type `ty` that is not followed: the
    /// functions its type names are any of their types; none where it is, or
    /// holds, a function beside another whose type may stand for its own.
    fn leave_type(&mut self, ty: TypeId, stands: Stands, walk: &mut SureWalk<'_>) -> Option<()> {
        // (There is no value of `never`.)
        if self.is_all_primitive(ty) || self.ty(ty).flags.intersects(TypeFlags::NEVER) {
            return Some(());
        }
        let functions = self.functions_of(ty, Names::Given)?;
        walk.apart |= stands == Stands::Returned;
        walk.hidden |= stands != Stands::Alone && !functions.declarations.is_empty();
        walk.leave(&functions, stands);
        Some(())
    }

    /// Whether the name `name`, where it surely names one value, has that
    /// value's type where it stands.
    fn has_its_own_type(&mut self, name: Node, names: &mut WrittenNames<'_>) -> bool {
        self.sure_value(name, names)
            .is_none_or(|symbol| self.get_type_of_symbol(symbol) == self.type_of_value(name))
    }

    /// The value the name `name` surely has: the function or the class it
    /// declares, or the initializer of a variable of no written type that
    /// nothing assigns.
    fn bound_value(&mut self, name: Node, names: &mut WrittenNames<'_>) -> Option<Node> {
        let ast = self.ast;
        let symbol = self.sure_value(name, names)?;
        let bound = self.sym(symbol).value_declaration;
        if bound.is_nil() {
            return None;
        }
        match bound.kind(ast) {
            SyntaxKind::FunctionDeclaration | SyntaxKind::ClassDeclaration => Some(bound),
            SyntaxKind::VariableDeclaration
                if bound.type_(ast).is_nil()
                    && bound.name(ast).kind(ast) == SyntaxKind::Identifier
                    && (is_var_const(ast, bound) || self.is_never_assigned(symbol)) =>
            {
                Some(past_transparent(ast, bound.initializer(ast))).filter(|value| value.is_some())
            }
            _ => None,
        }
    }

    /// Whether the variable `symbol` is one of a `let` that nothing assigns,
    /// by its name or as a member of its namespace.
    fn is_never_assigned(&mut self, symbol: SymbolId) -> bool {
        let data = self.sym(symbol);
        let (declaration, name) = (data.value_declaration, data.name.clone());
        is_var_let(self.ast, declaration)
            && !self.is_symbol_assigned(symbol)
            && !self.is_member_written(&name)
    }

    fn places(&mut self) -> Rc<Places> {
        if let Some(places) = &self.strict_check.fresh.places {
            return Rc::clone(places);
        }
        let ast = self.ast;
        let files: Vec<Node> = self
            .files
            .iter()
            .copied()
            .filter(|&file| !with_source_file_info(ast, file, |info| info.is_declaration_file))
            .collect();
        let places = Rc::new(Places::of(ast, &files));
        self.strict_check.fresh.places = Some(Rc::clone(&places));
        places
    }

    /// The type of the running site's value, of the pin's type `source`,
    /// with each part of it that a call makes held there alone, where it
    /// has one; none in an aliased run (an assignment holds the value too).
    pub(super) fn fresh_site_source(
        &mut self,
        source: TypeId,
    ) -> Result<Option<TypeId>, Undecided> {
        let ast = self.ast;
        let check = &self.strict_check;
        let &[value] = check.site_values.as_slice() else {
            return Ok(None);
        };
        if check.aliased || check.unhooked || !is_value(ast, value) {
            return Ok(None);
        }
        if !made_by_calls(ast, value)
            .into_iter()
            .any(|call| self.may_make_its_result(call))
        {
            return Ok(None);
        }
        if !self.strict_check.deciding {
            return Err(Undecided);
        }
        // (A site may relate another type than its expression's: a loop's
        // element, a rest's packed arguments.)
        let own = self.type_of_value(value);
        if own != source && self.get_widened_type(own) != self.get_widened_type(source) {
            return Ok(None);
        }
        let built = self.followed(|c, walk| c.fresh_type(value, Some(own), walk));
        Ok((built.held && built.called).then_some(built.ty))
    }

    /// Whether the call `call` may be one that [`Checker::fresh_call`]
    /// follows, by the declaration it resolved to: a function with a way out
    /// made there, or a method of the default library that makes an array.
    fn may_make_its_result(&mut self, call: Node) -> bool {
        let Some(signature) = self.resolved_call(call) else {
            return true;
        };
        let declaration = self.sig(signature).declaration;
        declaration.is_some()
            && (self.returns_a_made_value(declaration)
                || self.is_prelude_declaration(declaration)
                    && self.fills_an_array(declaration).is_some())
    }

    /// The declaration of the signature `signature`, nil of a union's, which
    /// stands for each member's.
    pub(super) fn declared_as(&self, signature: SignatureId) -> Node {
        let mut at = signature;
        while at.is_some() {
            if self.sig(at).composite.is_some() {
                return Node::NIL;
            }
            at = self.sig(at).target;
        }
        self.sig(signature).declaration
    }

    /// The signature the check of `call` resolved it to, where it did.
    fn resolved_call(&self, call: Node) -> Option<SignatureId> {
        self.signature_links
            .try_get(call)
            .map(|links| links.resolved_signature)
            .filter(|signature| signature.is_some())
    }

    /// The type of what the function of the signature `source` returns,
    /// with each part it makes held by the call alone; none where it makes
    /// none, or where the value may be another function's
    /// ([`Checker::returns_its_own`]).
    pub(crate) fn fresh_return(&mut self, source: SignatureId) -> Option<TypeId> {
        if !self.strict_check.deciding {
            return None;
        }
        let declaration = self.declared_as(source);
        if declaration.is_nil() || !self.returns_its_own(declaration, true) {
            return None;
        }
        self.followed(|c, walk| c.fresh_result(declaration, source, walk))
            .map(|built| built.ty)
    }

    /// Before the relation of `source_return`, the return type of the
    /// signature `source`, to a target signature's, `target_return`, by
    /// `compare_types` under `hooks`: in the strict assignability, where a
    /// hook turns it false and `source` declares a function that returns a
    /// value it makes, it is asked again of the type that tells what the
    /// call alone holds of it ([`Checker::fresh_return`]). What to relate,
    /// where neither holds: the type whose failure the hook made.
    pub(crate) fn relate_fresh_return(
        &mut self,
        hooks: SignatureHooks,
        source: SignatureId,
        (source_return, target_return): (TypeId, TypeId),
        compare_types: &TypeComparer,
    ) -> FreshReturn {
        let pins = FreshReturn::Related(source_return);
        let declaration = self.sig(source).declaration;
        if declaration.is_nil()
            || !self.may_hold_a_return(hooks)
            || !(self.returns_a_made_value(declaration) || self.returns_only_literals(declaration))
        {
            return pins;
        }
        let trusted = self.returns_its_own(self.declared_as(source), true);
        let held = self.enter_held_return(hooks, source, source_return);
        let (related, by_hook) =
            self.relate_apart(|c| compare_types(c, source_return, target_return, false));
        self.leave_held_return(held);
        if related != Ternary::FALSE {
            return FreshReturn::Held(related);
        }
        if !by_hook {
            return pins;
        }
        if !self.strict_check.deciding {
            self.abandon_undecided();
            return pins;
        }
        if !trusted {
            return pins;
        }
        let Some(fresh) = self.fresh_return(source) else {
            return pins;
        };
        let known = self.strict_check.known_function.take();
        let related = self.relate_apart(|c| compare_types(c, fresh, target_return, false));
        self.strict_check.known_function = known;
        match related {
            (Ternary::FALSE, true) => FreshReturn::Related(fresh),
            (Ternary::FALSE, false) => pins,
            (related, _) => FreshReturn::Held(related),
        }
    }

    /// Whether a way out of the function `declaration` is written as a value
    /// made there.
    pub(super) fn returns_a_made_value(&mut self, declaration: Node) -> bool {
        if declaration.is_nil() {
            return false;
        }
        if let Some(&known) = self.strict_check.fresh.returns.get(&declaration) {
            return known;
        }
        let ast = self.ast;
        let made = self.values_returned(declaration).iter().any(|&value| {
            let mut ways = Vec::new();
            ways_out(ast, value, &mut ways);
            ways.into_iter().any(|way| is_made(ast, way))
        });
        self.strict_check.fresh.returns.insert(declaration, made);
        made
    }

    /// What the function `declaration` returns, as the call of the signature
    /// `signature` (it, or an instance of it) sees it: a union of its ways
    /// out, and of the primitives of its return type (the `undefined` of an
    /// end with no `return`). None where no way out makes a value.
    fn fresh_result(
        &mut self,
        declaration: Node,
        signature: SignatureId,
        walk: &mut Walk,
    ) -> Option<Built> {
        if !self.returns_a_made_value(declaration) {
            return None;
        }
        let instance = (signature, Rc::clone(&walk.mappers));
        if let Some(&built) = self.strict_check.fresh.results.get(&instance) {
            return built;
        }
        let around = std::mem::replace(&mut walk.cut, false);
        let built = self.build_result(declaration, signature, walk);
        if !walk.cut {
            self.strict_check.fresh.results.insert(instance, built);
        }
        walk.cut |= around;
        built
    }

    /// [`Checker::fresh_result`] of a function that makes a value.
    fn build_result(
        &mut self,
        declaration: Node,
        signature: SignatureId,
        walk: &mut Walk,
    ) -> Option<Built> {
        // (The instance's mappers, from the declaration's signature out,
        // then those the whole value is seen through.)
        let mut mappers = Vec::new();
        let mut at = signature;
        while self.sig(at).target.is_some() {
            if self.sig(at).mapper.is_some() {
                mappers.push(self.sig(at).mapper);
            }
            at = self.sig(at).target;
        }
        mappers.reverse();
        mappers.extend_from_slice(&walk.mappers);
        let around = std::mem::replace(&mut walk.mappers, Rc::from(mappers));
        let mut types = Vec::new();
        let mut held = false;
        for &value in self.values_returned(declaration).iter() {
            let built = self.fresh_type(value, None, walk);
            held |= built.held;
            types.push(built.ty);
        }
        walk.mappers = around;
        if !held {
            return None;
        }
        let stated = self.get_return_type_of_signature(signature);
        let stated = self.seen_through(stated, &walk.mappers);
        types.extend(self.primitives_of(stated));
        Some(Built {
            ty: self.get_union_type_ex(&types, UnionReduction::LITERAL, None, TypeId::NIL),
            held,
            called: true,
        })
    }

    /// The primitive members of `t`.
    fn primitives_of(&mut self, t: TypeId) -> Vec<TypeId> {
        let members = match &self.ty(t).data {
            TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
            _ => vec![t],
        };
        members
            .into_iter()
            .filter(|&member| self.ty(member).flags.intersects(TypeFlags::PRIMITIVE))
            .collect()
    }

    /// The pin's type of the expression `value`: the one it kept, or that of
    /// a check of it again, as an error's elaboration checks a value's
    /// parts, whose sites are the program's own.
    fn type_of_value(&mut self, value: Node) -> TypeId {
        let kept = self
            .type_node_links
            .try_get(value)
            .map(|links| links.resolved_type)
            .filter(|kept| kept.is_some());
        if let Some(kept) = kept {
            return kept;
        }
        if let Some(&checked) = self.strict_check.fresh.checked.get(&value) {
            return checked;
        }
        let keeping = self
            .strict_check
            .deciding
            .then_some(self.flow_loop_stack.len());
        let keeping = std::mem::replace(&mut self.strict_check.fresh.keeping, keeping);
        let saved = std::mem::replace(&mut self.strict_check.elaborating, true);
        let ty = self.elaborating_quietly(|c| c.check_expression(value));
        self.strict_check.elaborating = saved;
        self.strict_check.fresh.keeping = keeping;
        if self.strict_check.deciding {
            self.strict_check.fresh.checked.insert(value, ty);
        }
        ty
    }

    /// A check of the expression `node` gave `ty`. Where it is a part of a
    /// value being checked again ([`Checker::type_of_value`]), that is kept
    /// as the part's own type: a value is so checked once, however many
    /// values it is a part of. Not what a check for an inference gave, nor
    /// one in a loop that the flow walk has not finished.
    #[inline]
    pub(in crate::checker) fn keep_checked(&mut self, node: Node, ty: TypeId, mode: CheckMode) {
        if let Some(loops) = self.strict_check.fresh.keeping
            && mode == CheckMode::NORMAL
            && self.flow_loop_stack.len() == loops
        {
            self.strict_check.fresh.checked.insert(node, ty);
        }
    }

    fn seen_through(&mut self, t: TypeId, mappers: &[MapperId]) -> TypeId {
        mappers
            .iter()
            .fold(t, |t, &mapper| self.instantiate_type(t, mapper))
    }

    /// The pin's type `t` of a value that other places may hold.
    fn elsewhere(&mut self, t: TypeId, mappers: &[MapperId]) -> Built {
        let widened = self.get_widened_type(t);
        Built {
            ty: self.seen_through(widened, mappers),
            held: false,
            called: false,
        }
    }

    /// What `root` builds in a walk of its own: where that ends at values
    /// past its depth, again once each of these is followed from there, so
    /// that a type does not depend on the values asked about before it. All
    /// within [`STEPS`].
    fn followed<R>(&mut self, root: impl Fn(&mut Self, &mut Walk) -> R) -> R {
        let mut walk = Walk::new();
        let mut tried: FxHashSet<Node> = FxHashSet::default();
        loop {
            let built = root(self, &mut walk);
            let mut pending = walk.again(&mut tried);
            if pending.is_empty() {
                return built;
            }
            while let Some(&value) = pending.last() {
                self.fresh_type(value, None, &mut walk);
                let below = walk.again(&mut tried);
                if below.is_empty() {
                    pending.pop();
                }
                pending.extend(below);
            }
        }
    }

    /// The type of the expression `value`, of the pin's type `known` (none:
    /// asked for), with each part of it that is made there held at its site
    /// alone (the module documentation).
    fn fresh_type(&mut self, value: Node, known: Option<TypeId>, walk: &mut Walk) -> Built {
        let ast = self.ast;
        let value = past_transparent(ast, value);
        if value.is_nil() {
            return self.elsewhere(self.undefined_type, &[]);
        }
        let plain = walk.mappers.is_empty();
        if plain && let Some(&built) = self.strict_check.fresh.types.get(&value) {
            return built;
        }
        if plain && let Some(&built) = walk.met.get(&value) {
            walk.cut = true;
            return built;
        }
        let taken = walk.take();
        if plain && !taken && walk.steps > 0 {
            walk.deferred.push(value);
        }
        // (A function that calls itself: its own result is the pin's.)
        if !taken || !self.strict_check.fresh.building.insert(value) {
            let ty = known.unwrap_or_else(|| self.type_of_value(value));
            walk.give_back(taken);
            walk.cut = true;
            return self.elsewhere(ty, &walk.mappers);
        }
        let around = std::mem::replace(&mut walk.cut, false);
        let built = match value.kind(ast) {
            SyntaxKind::ConditionalExpression => {
                let ways = [value.when_true(ast), value.when_false(ast)];
                self.fresh_union(&ways, None, walk)
            }
            SyntaxKind::BinaryExpression => self.fresh_operator(value, walk),
            SyntaxKind::ObjectLiteralExpression => {
                let ty = known
                    .filter(|&known| self.object_literal_of(known) == Some(value))
                    .unwrap_or_else(|| self.type_of_value(value));
                self.fresh_object(value, ty, walk)
            }
            SyntaxKind::ArrayLiteralExpression => {
                let ty = known
                    .filter(|&known| {
                        self.ty(known)
                            .object_flags
                            .intersects(ObjectFlags::ARRAY_LITERAL)
                    })
                    .unwrap_or_else(|| self.type_of_value(value));
                self.fresh_array(value, ty, walk)
            }
            SyntaxKind::CallExpression => self.fresh_call(value, walk),
            _ => None,
        };
        let built = match built {
            Some(built) => built,
            None => {
                let ty = known.unwrap_or_else(|| self.type_of_value(value));
                self.elsewhere(ty, &walk.mappers)
            }
        };
        walk.give_back(taken);
        self.strict_check.fresh.building.remove(&value);
        if plain && walk.cut {
            walk.met.insert(value, built);
        } else if plain {
            self.strict_check.fresh.types.insert(value, built);
        }
        walk.cut |= around;
        built
    }

    /// The union of the values `ways`, and of `beside` where given.
    fn fresh_union(
        &mut self,
        ways: &[Node],
        beside: Option<Built>,
        walk: &mut Walk,
    ) -> Option<Built> {
        let mut parts: Vec<Built> = beside.into_iter().collect();
        for &way in ways {
            parts.push(self.fresh_type(way, None, walk));
        }
        Some(self.united(&parts))
    }

    fn united(&mut self, parts: &[Built]) -> Built {
        let types: Vec<TypeId> = parts.iter().map(|part| part.ty).collect();
        Built {
            ty: self.get_union_type_ex(&types, UnionReduction::LITERAL, None, TypeId::NIL),
            held: parts.iter().any(|part| part.held),
            called: parts.iter().any(|part| part.called),
        }
    }

    /// The value of a comma's last operand, or of either operand of a
    /// logical operator, the left one's as the operator leaves it.
    fn fresh_operator(&mut self, value: Node, walk: &mut Walk) -> Option<Built> {
        let ast = self.ast;
        let operator = value.operator_token(ast).kind(ast);
        if operator == SyntaxKind::CommaToken {
            return Some(self.fresh_type(value.right(ast), None, walk));
        }
        if !matches!(
            operator,
            SyntaxKind::QuestionQuestionToken
                | SyntaxKind::BarBarToken
                | SyntaxKind::AmpersandAmpersandToken
        ) {
            return None;
        }
        let mut left = self.fresh_type(value.left(ast), None, walk);
        left.ty = match operator {
            SyntaxKind::QuestionQuestionToken => self.get_non_nullable_type(left.ty),
            SyntaxKind::BarBarToken => self.remove_definitely_falsy_types(left.ty),
            _ => self.extract_definitely_falsy_types(left.ty),
        };
        self.fresh_union(&[value.right(ast)], Some(left), walk)
    }

    /// The object literal `literal`, of the pin's type `ty` (a union where a
    /// spread's is one), with each member it writes by a value made there.
    fn fresh_object(&mut self, literal: Node, ty: TypeId, walk: &mut Walk) -> Option<Built> {
        let members = match &self.ty(ty).data {
            TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
            _ => vec![ty],
        };
        if self.may_hold_itself(literal, &members) {
            return None;
        }
        let mut parts = Vec::with_capacity(members.len());
        for member in members {
            if self.object_literal_of(member) != Some(literal) {
                return None;
            }
            parts.push(self.fresh_object_part(literal, member, walk)?);
        }
        Some(self.united(&parts))
    }

    /// Whether a function that the object literal `literal` holds may keep
    /// the literal by its `this`: one written there, one a spread gives, or
    /// one whose type is a function's that may read it. `parts` are the
    /// pin's type of the literal, or the members of its union.
    fn may_hold_itself(&mut self, literal: Node, parts: &[TypeId]) -> bool {
        if let Some(&known) = self.strict_check.fresh.held_by_itself.get(&literal) {
            return known;
        }
        let ast = self.ast;
        let found = holds_itself(ast, literal)
            || literal.properties(ast).iter().any(|property| {
                property.kind(ast) == SyntaxKind::SpreadAssignment && {
                    let ty = self.type_of_value(property.expression(ast));
                    self.may_hold_a_function(ty)
                }
            })
            || parts.iter().any(|&part| {
                self.get_properties_of_type(part)
                    .into_iter()
                    .any(|property| {
                        let ty = self.get_type_of_symbol(property);
                        self.may_read_this(ty, literal)
                    })
            });
        self.strict_check
            .fresh
            .held_by_itself
            .insert(literal, found);
        found
    }

    /// Whether a function of the type `ty`, or of a member of the union it
    /// is, declares its `this`, or is a method written elsewhere than in
    /// `literal`, which reads the one of its own object or class.
    fn may_read_this(&mut self, ty: TypeId, literal: Node) -> bool {
        let ast = self.ast;
        let members = match &self.ty(ty).data {
            TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
            _ => vec![ty],
        };
        members.into_iter().any(|member| {
            self.get_signatures_of_type(member, SignatureKind::CALL)
                .to_vec()
                .into_iter()
                .any(|signature| {
                    let signature = self.sig(signature);
                    let declaration = signature.declaration;
                    signature.this_parameter.is_some()
                        || declaration.is_some()
                            && matches!(
                                declaration.kind(ast),
                                SyntaxKind::MethodDeclaration | SyntaxKind::MethodSignature
                            )
                            && declaration.parent(ast) != literal
                })
        })
    }

    fn fresh_object_part(&mut self, literal: Node, ty: TypeId, walk: &mut Walk) -> Option<Built> {
        if !self.ty(ty).flags.intersects(TypeFlags::OBJECT) {
            return None;
        }
        let ast = self.ast;
        self.resolve_structured_type_members(ty);
        // (A member written before a spread or a computed name may have the
        // value of either.)
        let replaced = literal
            .properties(ast)
            .iter()
            .filter(|&property| {
                property.kind(ast) == SyntaxKind::SpreadAssignment || !has_plain_name(ast, property)
            })
            .map(|property| property.pos(ast))
            .last();
        let members = self.symbols.new_table();
        let mut called = false;
        let properties = self.get_properties_of_object_type(ty);
        // (Seen through a mapper, the literal is built at each call.)
        if !walk.mappers.is_empty() {
            walk.steps = walk.steps.saturating_sub(properties.len());
        }
        for property in properties {
            let stated = self.get_type_of_symbol(property);
            let declaration = self.sym(property).value_declaration;
            let written = declaration.is_some()
                && declaration.kind(ast) == SyntaxKind::PropertyAssignment
                && declaration.parent(ast) == literal
                && has_plain_name(ast, declaration)
                && replaced.is_none_or(|replaced| declaration.pos(ast) > replaced);
            let part = if written {
                self.fresh_type(declaration.initializer(ast), Some(stated), walk)
            } else {
                self.elsewhere(stated, &walk.mappers)
            };
            called |= part.called;
            let member = if part.ty == stated {
                property
            } else {
                self.create_symbol_with_type(property, part.ty)
            };
            let name = self.sym(property).name.clone();
            self.symbols.set(members, &name, member);
        }
        let (symbol, flags) = (self.ty(ty).symbol, self.ty(ty).object_flags);
        let infos = self.ty(ty).as_structured_type().index_infos_list().to_vec();
        let mut index_infos = Vec::with_capacity(infos.len());
        if !infos.is_empty() {
            let part = self.fresh_keyed_part(literal, walk);
            for info in infos {
                let info = self.index_info(info);
                let (key, stated, readonly) = (info.key_type, info.value_type, info.is_readonly);
                let part = match part {
                    Some(part) => part,
                    None => self.elsewhere(stated, &walk.mappers),
                };
                called |= part.called;
                index_infos.push(self.new_index_info(key, part.ty, readonly, Node::NIL, &[]));
            }
        }
        let made = self.new_anonymous_type(symbol, members, &[], &[], &index_infos);
        self.ty_mut(made).object_flags |= flags
            & (ObjectFlags::OBJECT_LITERAL
                | ObjectFlags::CONTAINS_OBJECT_OR_ARRAY_LITERAL
                | ObjectFlags::CONTAINS_SPREAD)
            | ObjectFlags::HELD_HERE;
        Some(Built {
            ty: made,
            held: true,
            called,
        })
    }

    /// What a member of the object literal `literal` that a computed name
    /// writes may be: one of its values; none where another member's kind is
    /// written there.
    fn fresh_keyed_part(&mut self, literal: Node, walk: &mut Walk) -> Option<Built> {
        let ast = self.ast;
        let mut values = Vec::new();
        for property in literal.properties(ast).iter() {
            if property.kind(ast) != SyntaxKind::PropertyAssignment {
                return None;
            }
            values.push(property.initializer(ast));
        }
        self.fresh_union(&values, None, walk)
    }

    /// The array literal `literal`, of the pin's type `ty`, an array's or a
    /// tuple's, with each element made there.
    fn fresh_array(&mut self, literal: Node, ty: TypeId, walk: &mut Walk) -> Option<Built> {
        let ast = self.ast;
        let elements: Vec<Node> = literal.elements(ast).iter().collect();
        let stated = self.get_type_arguments(ty).to_vec();
        if self.is_tuple_type(ty) {
            let spread = elements
                .iter()
                .any(|&element| is_spread_element(ast, element));
            let mut parts = Vec::with_capacity(stated.len());
            for (position, &part) in stated.iter().enumerate() {
                parts.push(match elements.get(position) {
                    Some(&element)
                        if !spread && element.kind(ast) != SyntaxKind::OmittedExpression =>
                    {
                        self.fresh_type(element, Some(part), walk)
                    }
                    _ => self.elsewhere(part, &walk.mappers),
                });
            }
            return self.held_reference(ty, &parts);
        }
        if !self.is_array_type(ty) {
            return None;
        }
        // (An empty literal's element type is the pin's own.)
        if elements.is_empty() {
            let element = stated.first().copied()?;
            let part = Built {
                ty: element,
                held: false,
                called: false,
            };
            return self.held_reference(ty, &[part]);
        }
        // (The type of an only element is the elements'.)
        let only = stated.first().copied().filter(|_| elements.len() == 1);
        let mut parts = Vec::with_capacity(elements.len());
        for element in elements {
            parts.push(match element.kind(ast) {
                SyntaxKind::OmittedExpression => {
                    let undefined = self.undefined_type;
                    self.elsewhere(undefined, &[])
                }
                SyntaxKind::SpreadElement => {
                    let spread = self.fresh_type(element.expression(ast), None, walk);
                    match self.elements_of(spread) {
                        Some(part) => part,
                        // (Another iterable's elements: the pin's type of
                        // the literal's.)
                        None => {
                            let all = stated.first().copied()?;
                            self.elsewhere(all, &walk.mappers)
                        }
                    }
                }
                _ => self.fresh_type(element, only, walk),
            });
        }
        let element = self.united(&parts);
        self.held_reference(ty, &[element])
    }

    /// The elements of the arrays `array` is, where each of its members is
    /// one.
    fn elements_of(&mut self, array: Built) -> Option<Built> {
        let members = match &self.ty(array.ty).data {
            TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
            _ => vec![array.ty],
        };
        let mut types = Vec::new();
        for member in members {
            if !self.is_array_type(member) && !self.is_tuple_type(member) {
                return None;
            }
            let number = self.number_type;
            let element = self.get_index_type_of_type(member, number);
            if element.is_nil() {
                return None;
            }
            types.push(element);
        }
        Some(Built {
            ty: self.get_union_type_ex(&types, UnionReduction::LITERAL, None, TypeId::NIL),
            ..array
        })
    }

    /// The array or tuple type of `like`'s kind, of the elements `parts`,
    /// held at its site alone.
    fn held_reference(&mut self, like: TypeId, parts: &[Built]) -> Option<Built> {
        let target = self
            .ty(like)
            .data
            .as_type_reference()
            .map(|reference| reference.object.target)
            .filter(|target| target.is_some())?;
        let types: Vec<TypeId> = parts.iter().map(|part| part.ty).collect();
        let shared = self.create_normalized_type_reference(target, &types);
        if !self
            .ty(shared)
            .object_flags
            .intersects(ObjectFlags::REFERENCE)
        {
            return None;
        }
        let made = self.clone_type_reference(shared);
        self.ty_mut(made).object_flags |= ObjectFlags::ARRAY_LITERAL
            | ObjectFlags::CONTAINS_OBJECT_OR_ARRAY_LITERAL
            | ObjectFlags::HELD_HERE;
        Some(Built {
            ty: made,
            held: true,
            called: parts.iter().any(|part| part.called),
        })
    }

    /// The result of the call `call`, of a function the callee surely is, or
    /// of a method of the default library's that makes an array.
    fn fresh_call(&mut self, call: Node, walk: &mut Walk) -> Option<Built> {
        let signature = self.resolved_call(call)?;
        let declaration = self.declared_as(signature);
        if declaration.is_nil() {
            return None;
        }
        if self.is_prelude_declaration(declaration) {
            return self.library_array(call, declaration, walk);
        }
        if !self.is_surely(call.expression(self.ast), declaration) {
            return None;
        }
        self.fresh_result(declaration, signature, walk)
    }

    /// Whether the value of the expression `callee` is surely the function
    /// `declaration`: written there; a name of its declaration, or of a
    /// `const`'s whose initializer it is; a member of an object literal that
    /// a `const` holds, or of a class whose instance, or subclass's, the
    /// receiver surely is, which the program writes no other value to.
    fn is_surely(&mut self, callee: Node, declaration: Node) -> bool {
        let ast = self.ast;
        let callee = past_transparent(ast, callee);
        let mut names = self.written_names();
        names.follow_aliases();
        match callee.kind(ast) {
            SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression => callee == declaration,
            SyntaxKind::Identifier => self.bound_value(callee, &mut names) == Some(declaration),
            SyntaxKind::PropertyAccessExpression => {
                let member = if declaration.kind(ast) == SyntaxKind::MethodDeclaration {
                    declaration
                } else {
                    let mut member = declaration.parent(ast);
                    while member.kind(ast) == SyntaxKind::ParenthesizedExpression {
                        member = member.parent(ast);
                    }
                    member
                };
                if !matches!(
                    member.kind(ast),
                    SyntaxKind::MethodDeclaration
                        | SyntaxKind::PropertyAssignment
                        | SyntaxKind::PropertyDeclaration
                ) {
                    return false;
                }
                let owner = member.parent(ast);
                let receiver = past_transparent(ast, callee.expression(ast));
                let Some(name) = member_name(ast, member) else {
                    return false;
                };
                let held = if owner.kind(ast) == SyntaxKind::ObjectLiteralExpression {
                    (receiver.kind(ast) == SyntaxKind::Identifier
                        && self.bound_value(receiver, &mut names) == Some(owner)
                        && self.gives_member(owner, &name) == Some(member))
                    .then_some(Receiver::Itself)
                } else {
                    self.receiver_of_a_class(receiver, &mut names)
                };
                let Some(held) = held else {
                    return false;
                };
                let places = self.places();
                !places.any
                    && !places.written.contains(&name)
                    && !(held == Receiver::OrSubclass && places.overridden.contains(&name))
                    && !self.keys_a_function()
            }
            _ => false,
        }
    }

    /// Whether `receiver` surely is an instance of a class the program
    /// declares, or the class: `new C()`, a `const` it initializes, `C`;
    /// `this` and `super` in one, or in a subclass. A value typed by a class
    /// is always of the class or of a subclass (O-30); of the very class only
    /// where nothing else tells what `new` and `extends` give.
    fn receiver_of_a_class(
        &mut self,
        receiver: Node,
        names: &mut WrittenNames<'_>,
    ) -> Option<Receiver> {
        let ast = self.ast;
        let mut value = receiver;
        if value.kind(ast) == SyntaxKind::Identifier {
            value = self.bound_value(value, names)?;
        }
        let class = match value.kind(ast) {
            SyntaxKind::ClassDeclaration if value != receiver => value,
            SyntaxKind::NewExpression => {
                let class = past_transparent(ast, value.expression(ast));
                if class.kind(ast) != SyntaxKind::Identifier {
                    return None;
                }
                self.bound_value(class, names)
                    .filter(|class| class.kind(ast) == SyntaxKind::ClassDeclaration)?
            }
            SyntaxKind::SuperKeyword => get_containing_class(ast, value),
            SyntaxKind::ThisKeyword => {
                let ty = self.type_of_value(value);
                return self
                    .ty(ty)
                    .flags
                    .intersects(TypeFlags::TYPE_PARAMETER)
                    .then_some(Receiver::OrSubclass);
            }
            _ => return None,
        };
        let itself = !self.places().constructs_another && self.names_its_bases(class, names);
        Some(if itself {
            Receiver::Itself
        } else {
            Receiver::OrSubclass
        })
    }

    /// Whether the class `class` surely extends the classes its type does:
    /// each heritage clause names a class's declaration, up to [`DEPTH`].
    fn names_its_bases(&mut self, class: Node, names: &mut WrittenNames<'_>) -> bool {
        let ast = self.ast;
        let mut class = class;
        for _ in 0..DEPTH {
            if class.is_nil() {
                return false;
            }
            let heritage = get_class_extends_heritage_element(ast, class);
            if heritage.is_nil() {
                return true;
            }
            let base = past_transparent(ast, heritage.expression(ast));
            if base.kind(ast) != SyntaxKind::Identifier {
                return false;
            }
            match self.bound_value(base, names) {
                Some(bound) if bound.kind(ast) == SyntaxKind::ClassDeclaration => class = bound,
                _ => return false,
            }
        }
        false
    }

    /// How the default library's method `declaration` fills the array it
    /// makes, where it makes one ([`MAKES_ARRAYS`]).
    fn fills_an_array(&self, declaration: Node) -> Option<Filled> {
        let ast = self.ast;
        let owner = declaration.parent(ast);
        if !matches!(
            owner.kind(ast),
            SyntaxKind::InterfaceDeclaration | SyntaxKind::ClassDeclaration
        ) || !has_plain_name(ast, declaration)
            || !has_plain_name(ast, owner)
        {
            return None;
        }
        let (owner, method) = (owner.name(ast).text(ast), declaration.name(ast).text(ast));
        MAKES_ARRAYS
            .iter()
            .find(|&&(of, name, _)| of == owner && name == method)
            .map(|&(_, _, filled)| filled)
    }

    /// The array that `call` of the default library's method `declaration`
    /// makes, where it makes one ([`MAKES_ARRAYS`]).
    fn library_array(&mut self, call: Node, declaration: Node, walk: &mut Walk) -> Option<Built> {
        let ast = self.ast;
        let filled = self.fills_an_array(declaration)?;
        let arguments: Vec<Node> = call.arguments(ast).iter().collect();
        let callee = past_transparent(ast, call.expression(ast));
        let receiver = matches!(callee.kind(ast), SyntaxKind::PropertyAccessExpression)
            .then(|| callee.expression(ast))?;
        if !self.is_a_librarys(receiver, declaration.parent(ast)) {
            return None;
        }
        let made = match filled {
            Filled::ByCallback(position) => arguments
                .get(position)
                .and_then(|&callback| self.fresh_callback(callback, walk)),
            Filled::ByCallbacksArrays(position) => arguments
                .get(position)
                .and_then(|&callback| self.fresh_callback(callback, walk))
                .and_then(|built| self.elements_of(built)),
            Filled::FromReceiver | Filled::Receiver => {
                if arguments
                    .iter()
                    .all(|&argument| self.keeps_no_argument(argument))
                {
                    let built = self.fresh_type(receiver, None, walk);
                    if matches!(filled, Filled::Receiver) {
                        return built.held.then_some(Built {
                            called: true,
                            ..built
                        });
                    }
                    built.held.then(|| self.elements_of(built)).flatten()
                } else {
                    None
                }
            }
            Filled::Otherwise => None,
        };
        if matches!(filled, Filled::Receiver) {
            return None;
        }
        // (The elements the method leaves out, and an element another place
        // holds, have the pin's type of the array's.)
        let stated = self.type_of_value(call);
        if !self.is_array_type(stated) {
            return None;
        }
        let part = match made {
            Some(made) => made,
            None => {
                let element = self.get_type_arguments(stated).first().copied()?;
                self.elsewhere(element, &walk.mappers)
            }
        };
        self.held_reference(stated, &[part]).map(|built| Built {
            called: true,
            ..built
        })
    }

    /// Whether the value of `receiver` is one the default library's type
    /// `owner` is the type of: an array, a string or the constructor itself.
    /// Another type may name the type of `owner`'s method for a function of
    /// its own (`{ slice: string[]["slice"] }`, a `Pick`).
    fn is_a_librarys(&mut self, receiver: Node, owner: Node) -> bool {
        let ty = self.type_of_value(receiver);
        let ty = self.get_non_nullable_type(ty);
        self.union_members(ty).into_iter().all(|member| {
            let member = self.get_apparent_type(member);
            let symbol = self.ty(member).symbol;
            self.is_array_type(member)
                || self.is_tuple_type(member)
                || symbol.is_some() && self.sym(symbol).declarations.contains(&owner)
        })
    }

    /// What the callback `callback` returns, a function written there or one
    /// a name surely is.
    fn fresh_callback(&mut self, callback: Node, walk: &mut Walk) -> Option<Built> {
        let ast = self.ast;
        let callback = past_transparent(ast, callback);
        let ty = self.type_of_value(callback);
        let signature = self.get_single_call_signature(ty);
        if signature.is_nil() {
            return None;
        }
        let declaration = self.sig(signature).declaration;
        if declaration.is_nil() || !self.is_surely(callback, declaration) {
            return None;
        }
        self.fresh_result(declaration, signature, walk)
    }

    /// Whether `argument` of an array's method keeps no element it is given:
    /// a primitive; one of the library's functions ([`READS_ONLY`]); or a
    /// function written there that reads of its parameters only primitives,
    /// and the members its result is.
    fn keeps_no_argument(&mut self, argument: Node) -> bool {
        let ast = self.ast;
        let argument = past_transparent(ast, argument);
        match argument.kind(ast) {
            SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression => {}
            _ => {
                let ty = self.type_of_value(argument);
                return self.is_all_primitive(ty) || self.names_a_reader(argument);
            }
        }
        let mut names: FxHashSet<Name> = FxHashSet::default();
        for parameter in argument.parameters(ast).iter() {
            let name = parameter.name(ast);
            // (An initializer runs too, and may read another parameter.)
            if name.kind(ast) != SyntaxKind::Identifier || parameter.initializer(ast).is_some() {
                return false;
            }
            names.insert(name.text_name(ast));
        }
        let mut pending = vec![argument.body(ast)];
        while let Some(node) = pending.pop() {
            match node.kind(ast) {
                SyntaxKind::Identifier if names.contains(&node.text_name(ast)) => {
                    if !self.reads_no_part(node) {
                        return false;
                    }
                    continue;
                }
                // (A nested function may run later, or bind the name.)
                _ if is_function_like(ast, node) || is_class_like(ast, node) => return false,
                SyntaxKind::Identifier if node.text(ast) == "arguments" => return false,
                SyntaxKind::PropertyAccessExpression => {
                    pending.push(node.expression(ast));
                    continue;
                }
                _ => {}
            }
            node.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
        }
        true
    }

    /// Whether each value of the type `ty` is a primitive.
    fn is_all_primitive(&self, ty: TypeId) -> bool {
        let of = self.ty(ty);
        if of.flags.intersects(TypeFlags::UNION) {
            of.types_list()
                .iter()
                .all(|&member| self.ty(member).flags.intersects(TypeFlags::PRIMITIVE))
        } else {
            of.flags.intersects(TypeFlags::PRIMITIVE)
        }
    }

    /// Whether `argument` names one of the library's functions that keep
    /// nothing they are given ([`READS_ONLY`]).
    fn names_a_reader(&mut self, argument: Node) -> bool {
        let ast = self.ast;
        if argument.kind(ast) != SyntaxKind::Identifier || !READS_ONLY.contains(&argument.text(ast))
        {
            return false;
        }
        let mut names = self.written_names();
        self.sure_value(argument, &mut names)
            .is_some_and(|symbol| self.is_librarys(symbol, &mut names))
    }

    /// Whether the read `name` of a parameter of a function whose caller
    /// drops its result gives no other place an object of the argument: a
    /// member's, of a primitive type, or as the result.
    fn reads_no_part(&mut self, name: Node) -> bool {
        let ast = self.ast;
        let mut node = name;
        let mut parent = node.parent(ast);
        while parent.kind(ast) == SyntaxKind::PropertyAccessExpression {
            node = parent;
            parent = node.parent(ast);
            let ty = self.type_of_value(node);
            if self.is_all_primitive(ty) {
                return true;
            }
        }
        matches!(
            parent.kind(ast),
            SyntaxKind::ArrowFunction | SyntaxKind::ReturnStatement
        )
    }
}

impl Walk {
    fn new() -> Walk {
        Walk {
            steps: STEPS,
            depth: DEPTH,
            cut: false,
            met: FxHashMap::default(),
            deferred: Vec::new(),
            mappers: Rc::from([]),
        }
    }

    /// The walk begins again, at another value: gives the values past its
    /// depth that are to be followed first, each once by `tried`.
    fn again(&mut self, tried: &mut FxHashSet<Node>) -> Vec<Node> {
        self.cut = false;
        self.met.clear();
        std::mem::take(&mut self.deferred)
            .into_iter()
            .filter(|&value| tried.insert(value))
            .collect()
    }

    /// Whether one more value may be followed, which it then counts.
    fn take(&mut self) -> bool {
        let (Some(steps), Some(depth)) = (self.steps.checked_sub(1), self.depth.checked_sub(1))
        else {
            return false;
        };
        (self.steps, self.depth) = (steps, depth);
        true
    }

    /// The value [`Walk::take`] took, or did not, is left.
    fn give_back(&mut self, taken: bool) {
        if taken {
            self.depth = self.depth.saturating_add(1);
        }
    }
}
