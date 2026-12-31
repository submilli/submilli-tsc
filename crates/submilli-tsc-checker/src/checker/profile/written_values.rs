//! What the program writes as a value, by its syntax alone: the ways out of
//! an expression, what a function's `return`s give, which of these is a value
//! made there, and the members an object literal gives.
//!
//! The relation of a value held at its site alone reads it, for the types of
//! what is made there ([`super::fresh_values`]) and for the functions a value
//! surely is ([`super::sure_functions`]).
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

use crate::prelude::*;

/// The value of `node` past its parentheses and `satisfies`, whose value is
/// the operand's.
pub(super) fn past_transparent(ast: &Ast, node: Node) -> Node {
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

/// The value of `node` past its parentheses, `satisfies` and `!`: the same
/// value, though a `!` drops `undefined` and `null` of its type.
pub(super) fn past_non_null(ast: &Ast, node: Node) -> Node {
    let mut at = past_transparent(ast, node);
    while at.is_some() && at.kind(ast) == SyntaxKind::NonNullExpression {
        at = past_transparent(ast, at.expression(ast));
    }
    at
}

/// What the cast `node` is of, where it is one that names a type (`x as T`,
/// `<T>x`): the same value, at that type. None of an `as const`.
pub(super) fn cast_value(ast: &Ast, node: Node) -> Option<Node> {
    (is_assertion_expression(ast, node) && !is_const_assertion(ast, node))
        .then(|| node.expression(ast))
}

/// [`ways_out`], and those of what each cast there is of.
pub(super) fn ways_out_past_casts(ast: &Ast, node: Node, ways: &mut Vec<Node>) {
    let mut pending = vec![node];
    while let Some(node) = pending.pop() {
        let mut found = Vec::new();
        ways_out(ast, node, &mut found);
        for way in found {
            match cast_value(ast, way) {
                Some(value) => pending.push(value),
                None => ways.push(way),
            }
        }
    }
}

/// Adds the values that `node` may be, one way out each, to `ways`: past
/// parentheses, a comma, a conditional's branches and a logical operator's
/// operands.
pub(super) fn ways_out(ast: &Ast, node: Node, ways: &mut Vec<Node>) {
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

/// Adds the ways out of `value` that may give an object to `ways`: a
/// conditional's branches, an operator's operands (the left one of an `&&`
/// gives a primitive alone), what a `!` and an `as const` are of. Whether it is
/// one of these.
pub(super) fn object_ways(ast: &Ast, value: Node, ways: &mut Vec<Node>) -> bool {
    match value.kind(ast) {
        SyntaxKind::ConditionalExpression => {
            ways.extend([value.when_true(ast), value.when_false(ast)]);
        }
        SyntaxKind::BinaryExpression => match value.operator_token(ast).kind(ast) {
            SyntaxKind::CommaToken | SyntaxKind::AmpersandAmpersandToken => {
                ways.push(value.right(ast));
            }
            SyntaxKind::BarBarToken | SyntaxKind::QuestionQuestionToken => {
                ways.extend([value.left(ast), value.right(ast)]);
            }
            _ => return false,
        },
        SyntaxKind::NonNullExpression => ways.push(value.expression(ast)),
        _ if is_const_assertion(ast, value) => ways.push(value.expression(ast)),
        _ => return false,
    }
    true
}

/// The value that `node` reads a member or an element of, however deep:
/// itself where it is no such read.
pub(super) fn read_of(ast: &Ast, node: Node) -> Node {
    let mut value = past_transparent(ast, node);
    while matches!(
        value.kind(ast),
        SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
    ) || value.kind(ast) == SyntaxKind::NonNullExpression
    {
        value = past_transparent(ast, value.expression(ast));
    }
    value
}

/// Whether the member or the element that the access `node` reads is one of a
/// literal written there, on any way ([`read_ways`]).
pub(super) fn reads_a_literal(ast: &Ast, node: Node) -> bool {
    read_ways(ast, node)
        .into_iter()
        .any(|way| is_a_literal(ast, way))
}

/// Whether the access `node` reads literals written there and nothing else.
pub(super) fn reads_literals_alone(ast: &Ast, node: Node) -> bool {
    read_ways(ast, node)
        .into_iter()
        .all(|way| is_a_literal(ast, way))
}

fn is_a_literal(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::ObjectLiteralExpression | SyntaxKind::ArrayLiteralExpression
    )
}

/// The values that `node` reads a part of, however deep, on each way out of a
/// conditional or an operator: `a` and `{ … }` of `(b ? a.o : { … }).p`.
fn read_ways(ast: &Ast, node: Node) -> Vec<Node> {
    let mut found = Vec::new();
    let mut pending = vec![node];
    while let Some(value) = pending.pop() {
        let mut ways = Vec::new();
        ways_out(ast, read_of(ast, value), &mut ways);
        for way in ways {
            let read = read_of(ast, way);
            if read == way {
                found.push(way);
            } else {
                pending.push(read);
            }
        }
    }
    found
}

/// Whether `node`, one way out of a value, is written as one made there, as a
/// part of one, or as a cast of either.
pub(super) fn is_made(ast: &Ast, node: Node) -> bool {
    let mut pending = vec![node];
    while let Some(node) = pending.pop() {
        let read = read_of(ast, node);
        if let Some(value) = cast_value(ast, read) {
            ways_out(ast, value, &mut pending);
        } else if matches!(
            read.kind(ast),
            SyntaxKind::ObjectLiteralExpression
                | SyntaxKind::ArrayLiteralExpression
                | SyntaxKind::CallExpression
        ) || constructed_array(ast, read).is_some()
        {
            return true;
        }
    }
    false
}

/// The name `Array` that `node` is a `new` or a call of, where it is one, in
/// parentheses or with type arguments of its own (`new (Array<string>)(2)`).
/// Whose name it is, the name alone does not tell.
pub(super) fn constructed_array(ast: &Ast, node: Node) -> Option<Node> {
    if !matches!(
        node.kind(ast),
        SyntaxKind::NewExpression | SyntaxKind::CallExpression
    ) {
        return None;
    }
    let mut callee = node.expression(ast);
    while matches!(
        callee.kind(ast),
        SyntaxKind::ParenthesizedExpression | SyntaxKind::ExpressionWithTypeArguments
    ) {
        callee = callee.expression(ast);
    }
    (callee.kind(ast) == SyntaxKind::Identifier && callee.text(ast) == "Array").then_some(callee)
}

/// The calls, the names and the constructed arrays whose values are parts of
/// `value`, or that it reads a part of, and the literals written there that
/// it reads a part of or spreads; the casts, whose types do not tell what they
/// are of; and the spreads of an array literal, whose elements may be made as
/// they are given (a `Map`'s entries).
pub(super) fn made_elsewhere(ast: &Ast, value: Node) -> Vec<Node> {
    let mut found = Vec::new();
    let mut pending = vec![value];
    while let Some(value) = pending.pop() {
        let mut ways = Vec::new();
        ways_out(ast, value, &mut ways);
        for way in ways {
            let read = read_of(ast, way);
            match read.kind(ast) {
                SyntaxKind::CallExpression | SyntaxKind::Identifier => found.push(read),
                SyntaxKind::NewExpression if constructed_array(ast, read).is_some() => {
                    found.push(read);
                }
                _ if read != way || cast_value(ast, way).is_some() => found.push(read),
                SyntaxKind::ArrayLiteralExpression => {
                    pending.extend(way.elements(ast).iter().map(|element| {
                        if element.kind(ast) == SyntaxKind::SpreadElement {
                            found.push(element);
                            element.expression(ast)
                        } else {
                            element
                        }
                    }));
                }
                SyntaxKind::ObjectLiteralExpression => {
                    pending.extend(way.properties(ast).iter().filter_map(|property| {
                        match property.kind(ast) {
                            SyntaxKind::PropertyAssignment => Some(property.initializer(ast)),
                            SyntaxKind::ShorthandPropertyAssignment => Some(property.name(ast)),
                            SyntaxKind::SpreadAssignment => {
                                let spread = past_transparent(ast, property.expression(ast));
                                if spread.kind(ast) == SyntaxKind::ObjectLiteralExpression {
                                    found.push(spread);
                                }
                                Some(spread)
                            }
                            _ => None,
                        }
                    }));
                }
                _ => {}
            }
        }
    }
    found
}

/// The values the function `declaration` returns: an arrow's body, or that
/// of each `return`; none of a generator's or an `async` function's, whose
/// call gives another value, nor of one with a written return type, which
/// is a view of them.
pub(super) fn returned_values(ast: &Ast, declaration: Node) -> Vec<Node> {
    if returns_as_written(ast, declaration) {
        values_of_returns(ast, declaration)
    } else {
        Vec::new()
    }
}

/// The body of the arrow `declaration`, or the value of each `return` of
/// another function's.
pub(super) fn values_of_returns(ast: &Ast, declaration: Node) -> Vec<Node> {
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
pub(super) fn holds_itself(ast: &Ast, literal: Node) -> bool {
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
pub(super) fn is_typed_by_its_place(ast: &Ast, declaration: Node) -> bool {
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
pub(super) fn has_plain_name(ast: &Ast, node: Node) -> bool {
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
pub(super) fn member_name(ast: &Ast, node: Node) -> Option<Name> {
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
pub(super) fn given_members(ast: &Ast, literal: Node) -> FxHashMap<Name, Node> {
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
pub(super) fn is_plain_data(ast: &Ast, literal: Node) -> bool {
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

/// Whether the node `node` of a site is a value the program writes there: an
/// expression that is evaluated. A heritage clause's site is the name its
/// declaration declares, and a member's may be the member's name.
pub(super) fn is_value(ast: &Ast, node: Node) -> bool {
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

/// Whether a call of the function `declaration` gives a value it returns,
/// at the type of that value ([`returned_values`]).
pub(super) fn returns_as_written(ast: &Ast, declaration: Node) -> bool {
    gives_its_returns(ast, declaration) && declaration.type_(ast).is_nil()
}

/// Whether a call of the function `declaration` gives a value that its body
/// returns.
pub(super) fn gives_its_returns(ast: &Ast, declaration: Node) -> bool {
    is_function_like_declaration(ast, declaration)
        && declaration.body(ast).is_some()
        && !get_function_flags(ast, declaration)
            .intersects(FunctionFlags::ASYNC | FunctionFlags::GENERATOR)
}
