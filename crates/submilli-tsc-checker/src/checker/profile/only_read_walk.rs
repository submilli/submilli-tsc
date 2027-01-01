//! The walk of a function for what it does with one of its parameters
//! (PRF-367, D-1923; `only_read`).
//!
//! It starts at the names that the parameter binds and goes from each expression
//! that is a value reached from the parameter to what is around it: a member or
//! an element of the value is reached too, as are a local that holds it, what a
//! loop or a pattern takes of it, and the result of a call that may give it back.
//! A primitive is a copy, and ends the way. A literal, a spread, `slice()` or
//! `Object.entries(p)` make a container of the function's own, which it may
//! write: only what is in it is reached ([`Held::Parts`]). The walk ends without
//! an answer at the first way out, and at whatever it does not know: a form of
//! the language that is not listed, a function that is not told, a method of the
//! library that no table here has. A value is followed through a cast and
//! through `unknown`, whatever type it has there.
//!
//! A function within the walked one may read the value where it does not outlive
//! the call: it is called where it is written, or is given to a method of the
//! library that calls it at once, or has a name that is only called or given so.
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

use super::functions_called::parameters_given;
use super::only_read::parameter_at;
use super::written_types::WrittenNames;
use super::written_values::{is_value, past_transparent};
use crate::prelude::*;

/// Most steps of the walk of one parameter: past them it may be written.
const STEPS: usize = 1 << 14;

/// How much of a value is reached from the parameter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Held {
    /// The value itself.
    Whole,
    /// Its members or its elements: the value is a container that the function
    /// made of them.
    Parts,
}

/// What the members of an array, a map or a set that write it are called: a type of
/// the program's that has one may be a view of such a value.
fn writes_a_container(name: &str) -> bool {
    matches!(
        name,
        "add"
            | "clear"
            | "copyWithin"
            | "delete"
            | "fill"
            | "pop"
            | "push"
            | "reverse"
            | "set"
            | "shift"
            | "sort"
            | "splice"
            | "unshift"
    )
}

/// The arguments of a call.
struct Given {
    places: FxHashMap<Node, usize>,
    /// The first that is a spread.
    spread: Option<usize>,
}

/// Where the value that a function within the walked one returns goes.
#[derive(Clone, Copy, Debug)]
enum Returned {
    /// It is the value of this call.
    Of(Node),
    /// It is a part of the value of this call.
    In(Node),
    /// It is the value of this call and of the first parameter of the function
    /// itself.
    Folded(Node),
}

/// What a method of the default library's does with its receiver.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Method {
    /// It tells something of it.
    Tells,
    /// It gives a part of it.
    Gives,
    /// It gives a new container of its parts.
    Copies,
    /// It gives their entries, each made with the container of them.
    Lists,
    /// It writes it, and may give it back.
    Orders,
    /// It writes it, and gives a part that was in it.
    Takes,
    /// It writes it, and gives those that were in it.
    TakesSome,
}

/// What a method of the default library's does with an argument.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Argument {
    /// It only reads it.
    Reads,
    /// It gives a new container of its parts.
    Copies,
    /// It gives the entries of its members, each made with the container.
    Lists,
    /// It puts it into its receiver, which it may give back.
    Stores,
    /// It puts its members into the first argument, which it gives back.
    Assigns,
    /// It writes it, and gives it back.
    Writes,
    /// It gives its parts to the callback at this argument, and makes a
    /// container of what that gives; with none, of the parts.
    Maps(usize),
    /// It gives its parts to the callback at this argument, and makes a
    /// container of the parts.
    Groups(usize),
    /// It is what a fold begins with.
    Folds,
}

/// What the method `name` of the library's type `owner` does with its receiver;
/// none where no table has it.
pub(super) fn method(owner: &str, name: &str) -> Option<Method> {
    Some(match owner {
        "Array" | "ReadonlyArray" => match name {
            "every" | "findIndex" | "findLastIndex" | "flatMap" | "forEach" | "includes"
            | "indexOf" | "join" | "lastIndexOf" | "map" | "reduce" | "reduceRight" | "some"
            | "toString" => Method::Tells,
            "at" | "find" | "findLast" => Method::Gives,
            "entries" => Method::Lists,
            "concat" | "filter" | "flat" | "keys" | "slice" | "toReversed" | "toSorted"
            | "toSpliced" | "values" | "with" => Method::Copies,
            "copyWithin" | "fill" | "push" | "reverse" | "sort" | "unshift" => Method::Orders,
            "pop" | "shift" => Method::Takes,
            "splice" => Method::TakesSome,
            _ => return None,
        },
        "Map" | "ReadonlyMap" | "Set" | "ReadonlySet" => match name {
            "forEach" | "has" => Method::Tells,
            "get" => Method::Gives,
            "entries" => Method::Lists,
            "keys" | "values" => Method::Copies,
            "add" | "clear" | "delete" | "set" => Method::Orders,
            _ => return None,
        },
        _ => return None,
    })
}

/// What the method `name` of the library's type `owner` does with its argument
/// at `position`; none where no table has it, or where it is a function.
pub(super) fn argument_of(owner: &str, name: &str, position: usize) -> Option<Argument> {
    Some(match (owner, name, position) {
        ("Array" | "ReadonlyArray", "includes" | "indexOf" | "lastIndexOf", 0)
        | ("Map" | "ReadonlyMap", "get" | "has" | "delete", 0)
        | ("Set" | "ReadonlySet", "has" | "delete", 0)
        | ("ObjectConstructor", "hasOwn" | "is" | "keys", _)
        | ("ArrayConstructor", "isArray", _)
        | ("Console", _, _) => Argument::Reads,
        ("Array" | "ReadonlyArray", "concat", _)
        | ("Array", "with", 1)
        | ("Array", "toSpliced", 2..)
        | ("ArrayConstructor", "of", _)
        | ("ObjectConstructor", "values" | "fromEntries", 0) => Argument::Copies,
        ("ObjectConstructor", "entries", 0) => Argument::Lists,
        ("Array", "push" | "unshift", _)
        | ("Array", "fill", 0)
        | ("Array", "splice", 2..)
        | ("Map", "set", _)
        | ("Set", "add", 0) => Argument::Stores,
        ("ObjectConstructor", "assign", 0) => Argument::Writes,
        ("ObjectConstructor", "assign", _) => Argument::Assigns,
        ("ArrayConstructor", "from", 0) => Argument::Maps(1),
        ("ObjectConstructor", "groupBy", 0) => Argument::Groups(1),
        ("Array" | "ReadonlyArray", "reduce" | "reduceRight", 1) => Argument::Folds,
        _ => return None,
    })
}

/// How a method of the library's calls the function that it is given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Callback {
    /// What it returns is dropped, or read as a truth or a number.
    Dropped,
    /// What it returns is put into what the method gives.
    Mapped,
    /// What it returns is what it is given next, and what the method gives.
    Folded,
}

/// How the method `name` of the library's type `owner` calls the function at
/// `position`, before it returns; none where it does not, or no table has it.
pub(super) fn callback(owner: &str, name: &str, position: usize) -> Option<Callback> {
    Some(match (owner, name, position) {
        (
            "Array" | "ReadonlyArray",
            "every" | "filter" | "find" | "findIndex" | "findLast" | "findLastIndex" | "forEach"
            | "some" | "sort" | "toSorted",
            0,
        )
        | ("Map" | "ReadonlyMap" | "Set" | "ReadonlySet", "forEach", 0)
        | ("String", "replace" | "replaceAll", 1)
        | ("ObjectConstructor", "groupBy", 1) => Callback::Dropped,
        ("Array" | "ReadonlyArray", "map" | "flatMap", 0) | ("ArrayConstructor", "from", 1) => {
            Callback::Mapped
        }
        ("Array" | "ReadonlyArray", "reduce" | "reduceRight", 0) => Callback::Folded,
        _ => return None,
    })
}

/// The walk of one parameter.
struct Walk<'a> {
    /// The function whose parameter it is.
    function: Node,
    names: WrittenNames<'a>,
    steps: usize,
    /// The values that are reached, to be followed.
    pending: Vec<(Node, Held)>,
    met: FxHashSet<(Node, Held)>,
    /// The variables that hold one.
    locals: FxHashSet<(SymbolId, Held)>,
    /// The functions within that read one, or that return one: where what each
    /// returns goes; none of one that is not told yet.
    closures: FxHashMap<Node, Option<Rc<[Returned]>>>,
    to_tell: Vec<Node>,
    /// What each of them returns of what is reached.
    returned: FxHashMap<Node, FxHashSet<Held>>,
    /// The parameters that a value was given to.
    needed: FxHashSet<Node>,
    /// The functions whose parameters are all among them.
    spread_to: FxHashSet<Node>,
    /// The arguments of the calls that a value was given to, and the parameters of
    /// the functions they are of.
    given: FxHashMap<Node, Rc<Given>>,
    parameters: FxHashMap<Node, Rc<[Node]>>,
    /// Whether the literals that hold a value are plain ([`Checker::is_plain`]).
    plain: FxHashMap<Node, bool>,
}

impl Walk<'_> {
    /// Takes a step; none is left past [`STEPS`].
    fn step(&mut self) -> Option<()> {
        self.steps = self.steps.checked_sub(1)?;
        Some(())
    }

    /// Takes a step for each of `count` things that are looked at together.
    fn steps(&mut self, count: usize) -> Option<()> {
        self.steps = self.steps.checked_sub(count)?;
        Some(())
    }

    /// The arguments of `call`, looked at once.
    fn given(&mut self, ast: &Ast, call: Node) -> Option<Rc<Given>> {
        if let Some(known) = self.given.get(&call) {
            return Some(Rc::clone(known));
        }
        let arguments = call.arguments(ast);
        self.steps(arguments.iter().count())?;
        let given = Rc::new(Given {
            places: arguments.iter().zip(0..).collect(),
            spread: arguments
                .iter()
                .position(|each| each.kind(ast) == SyntaxKind::SpreadElement),
        });
        self.given.insert(call, Rc::clone(&given));
        Some(given)
    }

    /// The parameters of `function` that a call gives a value to, looked at once.
    fn parameters(&mut self, ast: &Ast, function: Node) -> Option<Rc<[Node]>> {
        if let Some(known) = self.parameters.get(&function) {
            return Some(Rc::clone(known));
        }
        let parameters: Rc<[Node]> = parameters_given(ast, function).into();
        self.steps(parameters.len())?;
        self.parameters.insert(function, Rc::clone(&parameters));
        Some(parameters)
    }

    /// The value of `node` is reached.
    fn reach(&mut self, node: Node, held: Held) {
        if self.met.insert((node, held)) {
            self.pending.push((node, held));
        }
    }

    /// A function whose value goes to `returned` returns one.
    fn give(&mut self, returned: Returned, held: Held) {
        match returned {
            Returned::Of(call) | Returned::Folded(call) => self.reach(call, held),
            Returned::In(call) => self.reach(call, Held::Parts),
        }
    }
}

impl Checker<'_> {
    /// The parameters that a value reached from `parameter` is given to; none
    /// where its function may write one, keep it or give it back (the module
    /// documentation).
    pub(super) fn parameters_needed(&mut self, parameter: Node) -> Option<FxHashSet<Node>> {
        let ast = self.ast;
        let function = parameter.parent(ast);
        if !is_function_like(ast, function) || function.body(ast).is_nil() {
            return None;
        }
        // (`arguments` holds each of them.)
        if let Some(name) = ast.names.find("arguments")
            && !self.named_within(function, &name).is_empty()
        {
            return None;
        }
        let mut names = self.written_names();
        names.follow_aliases();
        let mut walk = Walk {
            function,
            names,
            steps: STEPS,
            pending: Vec::new(),
            met: FxHashSet::default(),
            locals: FxHashSet::default(),
            closures: FxHashMap::default(),
            to_tell: Vec::new(),
            returned: FxHashMap::default(),
            needed: FxHashSet::default(),
            spread_to: FxHashSet::default(),
            given: FxHashMap::default(),
            parameters: FxHashMap::default(),
            plain: FxHashMap::default(),
        };
        let held = if has_dot_dot_dot_token(ast, parameter) {
            Held::Parts
        } else {
            Held::Whole
        };
        self.bind(parameter.name(ast), held, &mut walk)?;
        loop {
            if let Some(closure) = walk.to_tell.pop() {
                self.tell_closure(closure, &mut walk)?;
            } else if let Some((node, held)) = walk.pending.pop() {
                self.follow_value(node, held, &mut walk)?;
            } else {
                return Some(walk.needed);
            }
        }
    }

    /// The names that the name or the pattern `name` declares hold a value.
    fn bind(&mut self, name: Node, held: Held, walk: &mut Walk<'_>) -> Option<()> {
        let ast = self.ast;
        let mut pending = vec![(name, held)];
        while let Some((name, held)) = pending.pop() {
            walk.step()?;
            match name.kind(ast) {
                SyntaxKind::Identifier => {
                    let symbol = self.get_symbol_of_declaration(name.parent(ast));
                    self.hold(symbol, held, walk)?;
                }
                SyntaxKind::ObjectBindingPattern | SyntaxKind::ArrayBindingPattern => {
                    for element in name.elements(ast) {
                        if element.kind(ast) != SyntaxKind::BindingElement
                            || element.name(ast).is_nil()
                        {
                            continue;
                        }
                        // (`const { push } = view`.)
                        let taken = element.property_name(ast);
                        let taken = if taken.is_nil() {
                            element.name(ast)
                        } else {
                            taken
                        };
                        if name.kind(ast) == SyntaxKind::ObjectBindingPattern
                            && Self::may_write_a_container(ast, taken)
                        {
                            return None;
                        }
                        // (A rest is made of what is left.)
                        let held = if !has_dot_dot_dot_token(ast, element) {
                            Held::Whole
                        } else {
                            Held::Parts
                        };
                        pending.push((element.name(ast), held));
                    }
                }
                _ => return None,
            }
        }
        Some(())
    }

    /// Whether the variable `symbol` is declared within the walked function.
    fn is_declared_within(&self, symbol: SymbolId, walk: &Walk<'_>) -> bool {
        let ast = self.ast;
        let declaration = self.sym(symbol).value_declaration;
        declaration.is_some()
            && get_source_file_of_node(ast, declaration)
                == get_source_file_of_node(ast, walk.function)
            && declaration.pos(ast) >= walk.function.pos(ast)
            && declaration.end(ast) <= walk.function.end(ast)
    }

    /// Whether `name`, a member's in a pattern or its key, may be of one that writes a
    /// container.
    fn may_write_a_container(ast: &Ast, name: Node) -> bool {
        match name.kind(ast) {
            // (`view[key]`.)
            SyntaxKind::Identifier
                if name.parent(ast).kind(ast) == SyntaxKind::ElementAccessExpression =>
            {
                true
            }
            SyntaxKind::Identifier
            | SyntaxKind::StringLiteral
            | SyntaxKind::NoSubstitutionTemplateLiteral => writes_a_container(&name.text(ast)),
            SyntaxKind::NumericLiteral => false,
            _ => true,
        }
    }

    /// The variable `symbol` holds a value: each read of it is followed.
    fn hold(&mut self, symbol: SymbolId, held: Held, walk: &mut Walk<'_>) -> Option<()> {
        let ast = self.ast;
        if symbol.is_nil() || !self.is_declared_within(symbol, walk) {
            return None;
        }
        if !walk.locals.insert((symbol, held)) {
            return Some(());
        }
        let ty = self.get_type_of_symbol(symbol);
        if self.is_no_object(ty, held) {
            return Some(());
        }
        for name in self.reads_within(symbol, walk)? {
            // (A name that is given another value is not read; one that an
            // operator reads first is the operator's value.)
            if is_assignment_target(ast, name) {
                Self::reach_operator(ast, name, held, walk);
            } else {
                walk.reach(name, held);
            }
        }
        Some(())
    }

    /// Whether what is reached of a value of the type `ty` is primitives alone.
    fn is_no_object(&mut self, ty: TypeId, held: Held) -> bool {
        // (A copy of a `T extends string[]` is of the type `T`, which may list more.)
        if held != Held::Whole && self.holds_primitives(ty) {
            return true;
        }
        let ty = self.get_base_constraint_or_type(ty);
        self.is_copied(ty)
    }

    /// Whether `made` makes a value that runs nothing of the program's as it is read,
    /// written or told as a text: a literal of no accessor and no method, or an array,
    /// a map or a set of the library's.
    fn is_plain(&mut self, made: Node, walk: &mut Walk<'_>) -> Option<bool> {
        let ast = self.ast;
        if let Some(&known) = walk.plain.get(&made) {
            return Some(known);
        }
        let is_plain = match made.kind(ast) {
            SyntaxKind::ArrayLiteralExpression => true,
            SyntaxKind::ObjectLiteralExpression => {
                let mut is_plain = true;
                for member in made.properties(ast) {
                    walk.step()?;
                    is_plain &= matches!(
                        member.kind(ast),
                        SyntaxKind::PropertyAssignment
                            | SyntaxKind::ShorthandPropertyAssignment
                            | SyntaxKind::SpreadAssignment
                    );
                }
                is_plain
            }
            SyntaxKind::NewExpression => {
                let class = past_transparent(ast, made.expression(ast));
                class.kind(ast) == SyntaxKind::Identifier
                    && matches!(class.text(ast), "Array" | "Map" | "Set")
                    && self
                        .sure_value(class, &mut walk.names)
                        .is_some_and(|symbol| self.is_librarys(symbol, &mut walk.names))
            }
            _ => false,
        };
        walk.plain.insert(made, is_plain);
        Some(is_plain)
    }

    /// The literal `literal` holds what is reached.
    fn reach_literal(&mut self, literal: Node, walk: &mut Walk<'_>) -> Option<()> {
        self.is_plain(literal, walk)?.then_some(())?;
        walk.reach(literal, Held::Parts);
        Some(())
    }

    /// The names of the walked function that read the variable `symbol`, each
    /// where the call is not over.
    fn reads_within(&mut self, symbol: SymbolId, walk: &mut Walk<'_>) -> Option<Vec<Node>> {
        let ast = self.ast;
        let declared = self.sym(symbol).value_declaration.name(ast);
        if declared.is_nil() || declared.kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        let mut reads = Vec::new();
        for name in self.named_within(walk.function, &declared.text_name(ast)) {
            walk.step()?;
            if !is_value(ast, name) || is_in_type_query(ast, name) {
                continue;
            }
            // (Another variable of the name, in a scope within.)
            if self.sure_value(name, &mut walk.names)? == symbol {
                Self::is_within_the_call(ast, name, walk)?;
                reads.push(name);
            }
        }
        Some(reads)
    }

    /// None where `node` is in a class; the functions between it and the walked
    /// one are to be told ([`Checker::tell_closure`]).
    fn is_within_the_call(ast: &Ast, node: Node, walk: &mut Walk<'_>) -> Option<()> {
        let mut around = node.parent(ast);
        while around != walk.function {
            walk.step()?;
            if around.is_nil() || is_class_like(ast, around) {
                return None;
            }
            if is_function_like(ast, around) && !walk.closures.contains_key(&around) {
                walk.closures.insert(around, None);
                walk.to_tell.push(around);
            }
            around = around.parent(ast);
        }
        Some(())
    }

    /// Follows the value of the expression `node` to what is around it.
    fn follow_value(&mut self, node: Node, held: Held, walk: &mut Walk<'_>) -> Option<()> {
        let ast = self.ast;
        walk.step()?;
        let ty = self.type_of_value(node);
        if self.is_no_object(ty, held) {
            return Some(());
        }
        let around = node.parent(ast);
        match around.kind(ast) {
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::AsExpression
            | SyntaxKind::TypeAssertionExpression
            | SyntaxKind::SatisfiesExpression => walk.reach(around, held),
            SyntaxKind::ConditionalExpression => {
                if around.condition(ast) != node {
                    walk.reach(around, held);
                }
            }
            SyntaxKind::BinaryExpression => return self.follow_operand(node, held, walk),
            SyntaxKind::PropertyAccessExpression => {
                return self.follow_member(node, held, walk);
            }
            SyntaxKind::ElementAccessExpression => {
                if around.expression(ast) == node {
                    return self.follow_member(node, held, walk);
                }
            }
            SyntaxKind::CallExpression => {
                if around.expression(ast) == node {
                    return self.follow_unknown_call(around, walk);
                }
                return self.follow_argument((node, held), around, node, walk);
            }
            SyntaxKind::NewExpression => {
                if around.expression(ast) == node {
                    return None;
                }
                return self.follow_construction(around, node, walk);
            }
            // (What is spread is copied.)
            SyntaxKind::SpreadElement => {
                if self.holds_primitives(ty) {
                    return Some(());
                }
                let list = around.parent(ast);
                if list.kind(ast) == SyntaxKind::CallExpression {
                    return self.follow_argument((node, Held::Parts), list, around, walk);
                }
                if list.kind(ast) != SyntaxKind::ArrayLiteralExpression {
                    return None;
                }
                walk.reach(list, Held::Parts);
            }
            SyntaxKind::SpreadAssignment => {
                return self.reach_literal(around.parent(ast), walk);
            }
            SyntaxKind::ArrayLiteralExpression => walk.reach(around, Held::Parts),
            SyntaxKind::PropertyAssignment => {
                if around.initializer(ast) != node {
                    return None;
                }
                return self.reach_literal(around.parent(ast), walk);
            }
            SyntaxKind::ShorthandPropertyAssignment => {
                if around.name(ast) != node {
                    return None;
                }
                return self.reach_literal(around.parent(ast), walk);
            }
            SyntaxKind::VariableDeclaration
            | SyntaxKind::BindingElement
            | SyntaxKind::Parameter => {
                return self.bind(around.name(ast), held, walk);
            }
            SyntaxKind::ForOfStatement => {
                let each = around.initializer(ast);
                if each == node {
                    return None;
                }
                if each.kind(ast) != SyntaxKind::VariableDeclarationList {
                    return self.assign(each, Held::Whole, walk);
                }
                for declaration in each.declarations(ast).nodes(ast) {
                    self.bind(declaration.name(ast), Held::Whole, walk)?;
                }
            }
            SyntaxKind::ReturnStatement => {
                let function = get_containing_function(ast, around);
                return self.return_from(function, held, walk);
            }
            SyntaxKind::ArrowFunction => return self.return_from(around, held, walk),
            // (A tag is given it as it is.)
            SyntaxKind::TemplateSpan => {
                let tagged = around.parent(ast).parent(ast);
                if tagged.kind(ast) == SyntaxKind::TaggedTemplateExpression {
                    return None;
                }
            }
            // What a test, a text or a key takes of it is a primitive.
            SyntaxKind::TypeOfExpression
            | SyntaxKind::VoidExpression
            | SyntaxKind::PrefixUnaryExpression
            | SyntaxKind::ComputedPropertyName
            | SyntaxKind::ExpressionStatement
            | SyntaxKind::IfStatement
            | SyntaxKind::WhileStatement
            | SyntaxKind::DoStatement
            | SyntaxKind::ForStatement
            | SyntaxKind::ForInStatement
            | SyntaxKind::SwitchStatement
            | SyntaxKind::CaseClause => {}
            _ => return None,
        }
        Some(())
    }

    /// The operator `name`'s value is assigned by reads it first (`name ??= x`):
    /// its value may be the name's.
    fn reach_operator(ast: &Ast, name: Node, held: Held, walk: &mut Walk<'_>) {
        let around = walk_up_parenthesized_expressions(ast, name.parent(ast));
        if around.is_some()
            && around.kind(ast) == SyntaxKind::BinaryExpression
            && is_logical_or_coalescing_assignment_operator(around.operator_token(ast).kind(ast))
        {
            walk.reach(around, held);
        }
    }

    /// [`Checker::follow_value`], of an operand of an operator of two.
    fn follow_operand(&mut self, node: Node, held: Held, walk: &mut Walk<'_>) -> Option<()> {
        let ast = self.ast;
        let around = node.parent(ast);
        let is_right = around.right(ast) == node;
        match around.operator_token(ast).kind(ast) {
            // (The left of an `&&` is its value where it is a primitive.)
            SyntaxKind::CommaToken | SyntaxKind::AmpersandAmpersandToken => {
                if is_right {
                    walk.reach(around, held);
                }
            }
            SyntaxKind::BarBarToken | SyntaxKind::QuestionQuestionToken => {
                walk.reach(around, held);
            }
            SyntaxKind::EqualsToken
            | SyntaxKind::BarBarEqualsToken
            | SyntaxKind::AmpersandAmpersandEqualsToken
            | SyntaxKind::QuestionQuestionEqualsToken => {
                if !is_right {
                    return None;
                }
                walk.reach(around, held);
                return self.assign(around.left(ast), held, walk);
            }
            _ => {}
        }
        Some(())
    }

    /// The value is assigned to `target`.
    fn assign(&mut self, target: Node, held: Held, walk: &mut Walk<'_>) -> Option<()> {
        let ast = self.ast;
        let target = past_transparent(ast, target);
        match target.kind(ast) {
            SyntaxKind::Identifier => {
                let symbol = self.sure_value(target, &mut walk.names)?;
                let declared = self.sym(symbol).value_declaration;
                // (What the function around reads after has the type of before.)
                if get_containing_function(ast, target) != get_containing_function(ast, declared) {
                    return None;
                }
                self.hold(symbol, held, walk)
            }
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                self.store(target.expression(ast), Held::Parts, walk)
            }
            _ => None,
        }
    }

    /// The value is put into the container `container`, a plain one
    /// ([`Checker::is_plain`]) that the function made where it is written or for a
    /// variable of its own.
    fn store(&mut self, container: Node, held: Held, walk: &mut Walk<'_>) -> Option<()> {
        let ast = self.ast;
        let container = past_transparent(ast, container);
        if container.kind(ast) != SyntaxKind::Identifier {
            return self.is_plain(container, walk)?.then_some(());
        }
        let symbol = self.sure_value(container, &mut walk.names)?;
        let bound = self.sym(symbol).value_declaration;
        if bound.is_nil() || bound.kind(ast) != SyntaxKind::VariableDeclaration {
            return None;
        }
        let made = self.initial_value(symbol, bound)?;
        self.is_plain(made, walk)?.then_some(())?;
        self.hold(symbol, held, walk)
    }

    /// [`Checker::follow_value`], of the object of a member: what reads it is
    /// reached, a write of it is a way out but of a container of the function's
    /// own, and a call is a method's.
    fn follow_member(&mut self, node: Node, held: Held, walk: &mut Walk<'_>) -> Option<()> {
        let ast = self.ast;
        let access = node.parent(ast);
        if is_assignment_target(ast, access) || is_delete_target(ast, access) {
            if held == Held::Whole {
                return None;
            }
            Self::reach_operator(ast, access, Held::Whole, walk);
            return Some(());
        }
        // (A type of the program's may be a view of an array: what it takes there is
        // wider than what the array holds.)
        let key = if access.kind(ast) == SyntaxKind::PropertyAccessExpression {
            access.name(ast)
        } else {
            access.argument_expression(ast)
        };
        let ty = self.type_of_value(node);
        let ty = self.get_base_constraint_or_type(ty);
        if Self::may_write_a_container(ast, key) && !self.is_a_container(ty) {
            let read = self.type_of_value(access);
            if access.kind(ast) == SyntaxKind::PropertyAccessExpression || self.may_be_called(read)
            {
                return None;
            }
        }
        let mut callee = access;
        while matches!(
            callee.parent(ast).kind(ast),
            SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression
        ) {
            walk.step()?;
            callee = callee.parent(ast);
        }
        let call = callee.parent(ast);
        if call.kind(ast) != SyntaxKind::CallExpression || call.expression(ast) != callee {
            if held == Held::Parts && self.is_narrowed_to_a_copy(access, key, ty) {
                return None;
            }
            walk.reach(access, Held::Whole);
            return Some(());
        }
        self.type_of_value(call);
        let Some(declaration) = self.method_of_the_library(call) else {
            return self.follow_unknown_call(call, walk);
        };
        let (method, takes) = self
            .names_of_a_librarys(declaration)
            .and_then(|(owner, name)| Some((method(owner, name)?, callback(owner, name, 0))))?;
        let writes = matches!(method, Method::Orders | Method::Takes | Method::TakesSome);
        if writes && held == Held::Whole {
            return None;
        }
        if let Some(given) = call.arguments(ast).iter().next()
            && let Some(takes) = takes
        {
            // (The first parameter of a fold's is what it begins with.)
            self.give_parts(given, usize::from(takes == Callback::Folded), walk)?;
        }
        match method {
            Method::Tells => {}
            Method::Gives | Method::Takes => walk.reach(call, Held::Whole),
            Method::Lists => self.reach_entries(call, walk),
            Method::Copies | Method::Orders | Method::TakesSome => {
                walk.reach(call, Held::Parts);
            }
        }
        Some(())
    }

    /// Whether the member `access`, by `key`, of a container of the type `ty` is seen
    /// as a primitive where the type has it as more: a call may have put a value there
    /// since (`own[0] = 1; own.unshift(p); own[0]`).
    fn is_narrowed_to_a_copy(&mut self, access: Node, key: Node, ty: TypeId) -> bool {
        let read = self.type_of_value(access);
        if !self.is_copied(read) || self.holds_primitives(ty) {
            return false;
        }
        let container = self.get_non_nullable_type(ty);
        let named = if access.kind(self.ast) == SyntaxKind::PropertyAccessExpression {
            self.get_string_literal_type(key.text(self.ast))
        } else {
            self.type_of_value(key)
        };
        let declared = self.get_indexed_access_type(container, named);
        !self.is_copied(declared)
    }

    /// The entries that the value of `call` is of are reached, where one holds an
    /// object.
    fn reach_entries(&mut self, call: Node, walk: &mut Walk<'_>) {
        let ty = self.type_of_value(call);
        if !self.lists_primitives(ty) {
            walk.reach(call, Held::Parts);
        }
    }

    /// The function `given` is called with parts of a value, at each parameter
    /// but the first `but`.
    fn give_parts(&mut self, given: Node, but: usize, walk: &mut Walk<'_>) -> Option<()> {
        let ast = self.ast;
        let given = past_transparent(ast, given);
        if given.kind(ast) == SyntaxKind::Identifier && self.names_a_reader(given) {
            return Some(());
        }
        let is_written_here = matches!(
            given.kind(ast),
            SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression
        );
        let Some(function) = self.known_function(given, &mut walk.names) else {
            // (`sort(undefined)`.)
            let ty = self.type_of_value(given);
            return self.is_copied(ty).then_some(());
        };
        for &parameter in walk.parameters(ast, function)?.iter().skip(but) {
            walk.step()?;
            if !is_written_here {
                walk.needed.insert(parameter);
                continue;
            }
            let held = if has_dot_dot_dot_token(ast, parameter) {
                Held::Parts
            } else {
                Held::Whole
            };
            self.bind(parameter.name(ast), held, walk)?;
        }
        Some(())
    }

    /// The call `call` of a function that is reached, or of a member of a value
    /// that is: it gives a part of what holds it, and may write what it is given,
    /// which its own type takes narrower than the walked function sees it, so it
    /// is given primitives alone. None of a method of the library's, which may
    /// write its receiver.
    fn follow_unknown_call(&mut self, call: Node, walk: &mut Walk<'_>) -> Option<()> {
        let ast = self.ast;
        self.type_of_value(call);
        let signature = self.resolved_call(call)?;
        let declaration = self.declared_as(signature);
        if declaration.is_nil()
            || self.is_prelude_declaration(declaration)
            || self.sig(signature).this_parameter.is_some()
        {
            return None;
        }
        for argument in call.arguments(ast) {
            walk.step()?;
            let is_copied = if argument.kind(ast) == SyntaxKind::SpreadElement {
                let ty = self.type_of_value(argument.expression(ast));
                self.holds_primitives(ty)
            } else {
                let ty = self.type_of_value(argument);
                self.is_copied(ty)
            };
            if !is_copied {
                return None;
            }
        }
        walk.reach(call, Held::Whole);
        Some(())
    }

    /// The value of `node` is given to `call` as its argument `argument`, a
    /// spread of it or itself.
    fn follow_argument(
        &mut self,
        (node, held): (Node, Held),
        call: Node,
        argument: Node,
        walk: &mut Walk<'_>,
    ) -> Option<()> {
        let ast = self.ast;
        let arguments = call.arguments(ast);
        let given = walk.given(ast, call)?;
        let position = given.places.get(&argument).copied()?;
        let is_spread = given.spread.is_some_and(|spread| spread <= position);
        let given_back = self.type_of_value(call);
        let is_read_only = !is_spread && self.is_given_to_a_read_only_type(call, position);
        // (What is given back may be cast to a type that writes it, though the call is
        // of `void`.)
        if is_read_only
            && (self.is_copied(given_back)
                || call.parent(ast).kind(ast) == SyntaxKind::ExpressionStatement)
        {
            return Some(());
        }
        if let Some(function) = self.known_function(call.expression(ast), &mut walk.names) {
            let parameters = walk.parameters(ast, function)?;
            if !is_spread {
                let parameter = parameter_at(ast, &parameters, position)?;
                walk.needed.insert(parameter);
                return Some(());
            }
            // (Which of them it is given to is not told.)
            if walk.spread_to.insert(function) {
                walk.steps(parameters.len())?;
                walk.needed.extend(parameters.iter());
            }
            return Some(());
        }
        if is_read_only {
            walk.reach(call, Held::Whole);
            return Some(());
        }
        let callee = past_transparent(ast, call.expression(ast));
        if self.is_a_reader(callee, walk) {
            return Some(());
        }
        let declaration = self.method_of_the_library(call)?;
        let used = self
            .names_of_a_librarys(declaration)
            .and_then(|(owner, name)| argument_of(owner, name, position))?;
        let receiver = callee.expression(ast);
        match used {
            Argument::Reads => {}
            Argument::Copies => walk.reach(call, Held::Parts),
            Argument::Lists => self.reach_entries(call, walk),
            Argument::Stores => {
                self.store(receiver, Held::Parts, walk)?;
                walk.reach(call, Held::Parts);
            }
            Argument::Writes => {
                if held == Held::Whole {
                    return None;
                }
                walk.reach(call, held);
            }
            Argument::Assigns => {
                self.store(arguments.iter().next()?, Held::Parts, walk)?;
                walk.reach(call, Held::Parts);
            }
            Argument::Maps(at) | Argument::Groups(at) => {
                let given = arguments.iter().nth(at);
                if let Some(given) = given {
                    self.give_parts(given, 0, walk)?;
                }
                if given.is_none() || used == Argument::Groups(at) {
                    walk.reach(call, Held::Parts);
                }
            }
            Argument::Folds => {
                self.give_next(arguments.iter().next()?, held, walk)?;
                walk.reach(call, held);
            }
        }
        Some(())
    }

    /// Whether `callee` is a function of the library's that only reads what it is
    /// given and is no method of a type that it names: `String`, `assert`,
    /// `JSON.stringify` (whose replacer is no function).
    fn is_a_reader(&mut self, callee: Node, walk: &mut Walk<'_>) -> bool {
        let ast = self.ast;
        let name = match callee.kind(ast) {
            SyntaxKind::Identifier if self.names_a_reader(callee) => return true,
            SyntaxKind::Identifier if callee.text(ast) == "assert" => callee,
            SyntaxKind::PropertyAccessExpression
                if callee.name(ast).text(ast) == "stringify"
                    && callee.expression(ast).kind(ast) == SyntaxKind::Identifier
                    && callee.expression(ast).text(ast) == "JSON" =>
            {
                callee.expression(ast)
            }
            _ => return false,
        };
        self.sure_value(name, &mut walk.names)
            .is_some_and(|symbol| self.is_librarys(symbol, &mut walk.names))
    }

    /// The value is what the function `folding`, which a fold calls, is given
    /// first.
    fn give_next(&mut self, folding: Node, held: Held, walk: &mut Walk<'_>) -> Option<()> {
        let ast = self.ast;
        let folding = past_transparent(ast, folding);
        if !matches!(
            folding.kind(ast),
            SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression
        ) {
            return None;
        }
        match parameters_given(ast, folding).first() {
            Some(first) => self.bind(first.name(ast), held, walk),
            None => Some(()),
        }
    }

    /// Whether `call` gives its argument at `position` to a parameter of a type
    /// that nothing is written through ([`Checker::is_read_only_type`]), as it is
    /// declared: a `Readonly<T>` may be given back as the `T`.
    fn is_given_to_a_read_only_type(&mut self, call: Node, position: usize) -> bool {
        let (Some(mut signature), Ok(position)) =
            (self.resolved_call(call), i32::try_from(position))
        else {
            return false;
        };
        if self.declared_as(signature).is_nil() {
            return false;
        }
        while self.sig(signature).target.is_some() {
            signature = self.sig(signature).target;
        }
        let ty = self.get_type_at_position(signature, position);
        self.is_read_only_type(ty)
    }

    /// The value of `argument` is given to the construction `construction`: a set
    /// or a map of the library's holds its parts.
    fn follow_construction(
        &mut self,
        construction: Node,
        argument: Node,
        walk: &mut Walk<'_>,
    ) -> Option<()> {
        let ast = self.ast;
        let class = past_transparent(ast, construction.expression(ast));
        if class.kind(ast) != SyntaxKind::Identifier
            || !matches!(class.text(ast), "Map" | "Set")
            || construction.arguments(ast).iter().next() != Some(argument)
            || !self.is_plain(construction, walk)?
        {
            return None;
        }
        walk.reach(construction, Held::Parts);
        Some(())
    }

    /// The function `function` returns a value: a way out where it is the walked
    /// one.
    fn return_from(&mut self, function: Node, held: Held, walk: &mut Walk<'_>) -> Option<()> {
        if function == walk.function || function.is_nil() {
            return None;
        }
        if !walk.returned.entry(function).or_default().insert(held) {
            return Some(());
        }
        match walk.closures.get(&function) {
            Some(Some(ways)) => {
                let ways = Rc::clone(ways);
                self.give_returned(function, &ways, held, walk)
            }
            Some(None) => Some(()),
            None => {
                walk.closures.insert(function, None);
                walk.to_tell.push(function);
                Some(())
            }
        }
    }

    /// The function `closure`, whose values go `ways`, returns a value.
    fn give_returned(
        &mut self,
        closure: Node,
        ways: &[Returned],
        held: Held,
        walk: &mut Walk<'_>,
    ) -> Option<()> {
        for &way in ways {
            walk.step()?;
            walk.give(way, held);
            if let Returned::Folded(_) = way {
                self.give_next(closure, held, walk)?;
            }
        }
        Some(())
    }

    /// Tells where what the function `closure`, within the walked one, returns
    /// goes; none where it may outlive the call: where it is anything but called
    /// where it is written, given to a method of the library that calls it before
    /// it returns, or held by a variable of its own that is only used so.
    fn tell_closure(&mut self, closure: Node, walk: &mut Walk<'_>) -> Option<()> {
        let ast = self.ast;
        let is_named = match closure.kind(ast) {
            SyntaxKind::FunctionDeclaration => true,
            // (One that names itself may be anything's.)
            SyntaxKind::FunctionExpression if closure.name(ast).is_some() => return None,
            SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression => false,
            _ => return None,
        };
        // (A generator runs as it is read.)
        if get_function_flags(ast, closure).intersects(FunctionFlags::GENERATOR) {
            return None;
        }
        let mut ways = Vec::new();
        let written = Self::past_what_is_transparent(ast, closure, walk)?;
        let around = written.parent(ast);
        let named = if is_named {
            Some(closure)
        } else if around.kind(ast) == SyntaxKind::VariableDeclaration {
            Some(around)
        } else {
            None
        };
        match named {
            None => ways.extend(self.returned_to(written, walk)?),
            Some(named) => {
                let symbol = self.get_symbol_of_declaration(named);
                if symbol.is_nil() || !self.is_declared_within(symbol, walk) {
                    return None;
                }
                if !is_named && self.initial_value(symbol, named) != Some(closure) {
                    return None;
                }
                for name in self.reads_within(symbol, walk)? {
                    let used = Self::past_what_is_transparent(ast, name, walk)?;
                    ways.extend(self.returned_to(used, walk)?);
                }
            }
        }
        let ways: Rc<[Returned]> = Rc::from(ways);
        walk.closures.insert(closure, Some(Rc::clone(&ways)));
        let returned = walk.returned.get(&closure).cloned().unwrap_or_default();
        for held in returned {
            self.give_returned(closure, &ways, held, walk)?;
        }
        Some(())
    }

    /// The outermost expression whose value is that of `node`, past parentheses
    /// and `satisfies`.
    fn past_what_is_transparent(ast: &Ast, node: Node, walk: &mut Walk<'_>) -> Option<Node> {
        let mut at = node;
        while matches!(
            at.parent(ast).kind(ast),
            SyntaxKind::ParenthesizedExpression | SyntaxKind::SatisfiesExpression
        ) {
            walk.step()?;
            at = at.parent(ast);
        }
        Some(at)
    }

    /// Where what a function returns goes, whose value `used` is: called there,
    /// or given to a method of the library that calls it before it returns.
    /// None of any other use; an answer of none where what it returns is dropped.
    fn returned_to(&mut self, used: Node, walk: &mut Walk<'_>) -> Option<Option<Returned>> {
        let ast = self.ast;
        let call = used.parent(ast);
        if call.kind(ast) != SyntaxKind::CallExpression {
            return None;
        }
        if call.expression(ast) == used {
            return Some(Some(Returned::Of(call)));
        }
        walk.step()?;
        let position = walk.given(ast, call)?.places.get(&used).copied()?;
        self.type_of_value(call);
        let declaration = self.method_of_the_library(call)?;
        let called = self
            .names_of_a_librarys(declaration)
            .and_then(|(owner, name)| callback(owner, name, position))?;
        Some(match called {
            Callback::Dropped => None,
            Callback::Mapped => Some(Returned::In(call)),
            Callback::Folded => Some(Returned::Folded(call)),
        })
    }
}
