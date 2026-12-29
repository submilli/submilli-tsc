//! What a write by a key onto the value of an `Object.assign` with a `Record`
//! may give it beside what TypeScript's signature has (I-2400, D-1587).
//!
//! A read of such a value by a key is of the named members' types too (row
//! `object-assign-record-source`, O-596), and its signature stays
//! TypeScript's, so that the value is a `Record<string, number>` wherever it is
//! given. What such a read gives may be written back by a key, `r[j] = r[i]`,
//! which TypeScript accepts, only where no one reads it by that signature: the
//! value is a constant's, made of a literal by the call, and each use of the
//! constant reads or writes a named member, or by a key of which the type is no
//! literal's, or lists the value. Everywhere else the write is an error, as the
//! value would hold a `string` where its type says a `number`.
//!
//! The uses are told by the text alone: what is not one of these forms is a use
//! that may read the value by its type.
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

/// Most nodes read of the scope of one constant; past them it may be used in
/// any way.
const NODES_OF_A_SCOPE: usize = 1 << 16;

/// The functions of the library that list a value and read none of its members
/// by a type.
const LISTS: [(&str, &str); 6] = [
    ("Object", "keys"),
    ("JSON", "stringify"),
    ("console", "log"),
    ("console", "error"),
    ("console", "warn"),
    ("console", "info"),
];

impl Checker<'_> {
    /// The type of what the value that `target` writes by a key of the type
    /// `key` may hold there, where that is more than the `value` of its
    /// signature: the type of a read by such a key. `held` are the values of an
    /// `Object.assign` that it is one of.
    ///
    /// Of a target of `r[k]++` or `r[k] -= 1` it is what the operator reads, and
    /// what it writes is a number: the value may be used in any way then.
    pub(super) fn held_beside_a_record(
        &mut self,
        target: Node,
        held: &[TypeId],
        (key, value): (TypeId, TypeId),
    ) -> Option<TypeId> {
        let ast = self.ast;
        let &[held] = held else {
            return None;
        };
        let writing = writing_of(ast, target)?;
        // What is written may be read by a member's name.
        let mut members = Vec::new();
        for part in self.parts_of(held) {
            for property in self.get_properties_of_type(part) {
                if !self.is_told(property) && !self.type_stated_is_told(property) {
                    return None;
                }
                let member = self.get_type_of_symbol(property);
                let parts = self.members_of(member);
                if !parts.into_iter().all(|part| {
                    let flags = self.ty(part).flags;
                    flags.intersects(TypeFlags::PRIMITIVE)
                        && !flags.intersects(TypeFlags::BIG_INT_LIKE | TypeFlags::ES_SYMBOL_LIKE)
                }) {
                    return None;
                }
                if self.is_named_by_keys_of_type(property) && self.is_named_by(property, key) {
                    members.push(member);
                }
            }
        }
        let types: Vec<TypeId> = std::iter::once(value)
            .chain(members.iter().copied())
            .collect();
        let read = self.get_union_type(&types);
        if read == value {
            return None;
        }
        let object = target.expression(ast);
        let may_be_written = match writing {
            Writing::Number => self.is_type_assignable_to_kind(value, TypeFlags::NUMBER_LIKE),
            Writing::Value => {
                object.kind(ast) == SyntaxKind::Identifier
                    && members
                        .into_iter()
                        .all(|member| self.is_type_assignable_to(read, member))
                    && self.is_read_by_keys_alone(object)
            }
        };
        may_be_written.then_some(read)
    }

    /// Whether the identifier `node` names a constant that holds what an
    /// `Object.assign` made of a literal, and whose every use is one that reads
    /// it by its members and by keys. Found once for each constant.
    fn is_read_by_keys_alone(&mut self, node: Node) -> bool {
        let symbol = self.get_resolved_symbol(node);
        let known = &self.typed_facts.object_assign.read_by_keys_alone;
        if let Some(&known) = known.get(&symbol) {
            return known;
        }
        let is_alone = self.is_made_of_a_literal(symbol) && self.are_uses_by_keys(symbol);
        let known = &mut self.typed_facts.object_assign.read_by_keys_alone;
        known.insert(symbol, is_alone);
        is_alone
    }

    /// Whether `symbol` is a constant of no written type and no export that is
    /// initialized with an `Object.assign` onto a literal.
    fn is_made_of_a_literal(&mut self, symbol: SymbolId) -> bool {
        let ast = self.ast;
        let declaration = self.sym(symbol).value_declaration;
        if declaration.is_nil()
            || declaration.kind(ast) != SyntaxKind::VariableDeclaration
            || declaration.name(ast).kind(ast) != SyntaxKind::Identifier
            || declaration.type_(ast).is_some()
            || !self.is_constant_variable(symbol)
        {
            return false;
        }
        let statement = declaration.parent(ast).parent(ast);
        let call = declaration.initializer(ast);
        if statement.kind(ast) != SyntaxKind::VariableStatement
            || has_syntactic_modifier(ast, statement, ModifierFlags::EXPORT)
            || call.is_nil()
        {
            return false;
        }
        let call = skip_parentheses(ast, call);
        if call.kind(ast) != SyntaxKind::CallExpression {
            return false;
        }
        let target = call.arguments(ast).iter().next();
        target.is_some_and(|target| {
            skip_parentheses(ast, target).kind(ast) == SyntaxKind::ObjectLiteralExpression
        }) && self
            .recorded_signature(call)
            .is_some_and(|signature| self.is_object_assign(signature))
    }

    /// Whether each use of the variable `symbol` in the block that declares it
    /// reads it by its members and by keys alone. (One of another variable of
    /// the name counts as its own.)
    fn are_uses_by_keys(&mut self, symbol: SymbolId) -> bool {
        let ast = self.ast;
        let declaration = self.sym(symbol).value_declaration;
        let name = declaration.name(ast);
        let text = name.text_name(ast);
        // (Of a `case`, every clause: a function of another may read it.)
        let scope = get_enclosing_block_scope_container(ast, declaration);
        if scope.is_nil() {
            return false;
        }
        let mut keys = FxHashSet::default();
        let mut steps = 0_usize;
        // An explicit stack: a source nests as deep as the parser allows.
        let mut pending = vec![scope];
        while let Some(node) = pending.pop() {
            steps = steps.saturating_add(1);
            if steps > NODES_OF_A_SCOPE {
                return false;
            }
            if node.kind(ast) == SyntaxKind::Identifier
                && node != name
                && node.text_name(ast) == text
                && !self.is_use_by_keys(symbol, node, &mut keys)
            {
                return false;
            }
            node.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
        }
        true
    }

    /// Whether the identifier `node`, of the name of `symbol`, is no use of its
    /// value but by a member's name or a key, or one that lists it. `keys` has
    /// the keys that a test may narrow.
    fn is_use_by_keys(
        &mut self,
        symbol: SymbolId,
        node: Node,
        keys: &mut FxHashSet<SymbolId>,
    ) -> bool {
        let ast = self.ast;
        let around = node.parent(ast);
        match around.kind(ast) {
            SyntaxKind::PropertyAccessExpression if around.expression(ast) == node => {
                let ty = self.get_type_of_symbol(symbol);
                let name = around.name(ast).text_name(ast);
                self.get_property_of_type(ty, &name).is_some()
            }
            SyntaxKind::PropertyAccessExpression => true,
            SyntaxKind::PropertyAssignment => around.name(ast) == node,
            SyntaxKind::ElementAccessExpression => {
                around.expression(ast) == node
                    && self.is_key_of_no_literal(around.argument_expression(ast), keys)
            }
            SyntaxKind::ForInStatement => around.expression(ast) == node,
            SyntaxKind::CallExpression => {
                around.expression(ast) != node && self.is_call_of_a_list(around)
            }
            _ => false,
        }
    }

    /// Whether the expression `key` is of the type `string` at every read, by
    /// the text: a variable of that written type that nothing narrows, or a
    /// string that is put together of what TypeScript has no value of. (A key
    /// of the type `number` reads a member of such a name alone, and the
    /// signature for every other.)
    fn is_key_of_no_literal(&mut self, key: Node, keys: &mut FxHashSet<SymbolId>) -> bool {
        let ast = self.ast;
        let key = skip_parentheses(ast, key);
        match key.kind(ast) {
            SyntaxKind::Identifier => {
                if !self.is_of_a_keyword(key, &[SyntaxKind::StringKeyword]) {
                    return false;
                }
                let symbol = self.get_resolved_symbol(key);
                let known = &self.typed_facts.object_assign.never_narrowed;
                if known.contains(&symbol) {
                    return true;
                }
                // (A call that is not resolved yet may still tell nothing.)
                if keys.contains(&symbol) {
                    return false;
                }
                let is_never_narrowed = self.is_never_narrowed(key, NODES_OF_A_SCOPE);
                if is_never_narrowed {
                    let known = &mut self.typed_facts.object_assign.never_narrowed;
                    known.insert(symbol);
                } else {
                    keys.insert(symbol);
                }
                is_never_narrowed
            }
            // (TypeScript puts together a constant of no written type, and what
            // is made of such: `` `${c}` `` is the literal.)
            SyntaxKind::TemplateExpression => {
                key.template_spans(ast).nodes(ast).iter().any(|span| {
                    let part = skip_parentheses(ast, span.expression(ast));
                    let keywords = [SyntaxKind::StringKeyword, SyntaxKind::NumberKeyword];
                    part.kind(ast) == SyntaxKind::Identifier
                        && self.is_of_a_keyword(part, &keywords)
                })
            }
            // (`+` gives a `string` where a side is one, and no literal.)
            SyntaxKind::BinaryExpression => {
                key.operator_token(ast).kind(ast) == SyntaxKind::PlusToken
                    && [key.left(ast), key.right(ast)].into_iter().any(|side| {
                        let side = skip_parentheses(ast, side);
                        match side.kind(ast) {
                            SyntaxKind::StringLiteral
                            | SyntaxKind::NoSubstitutionTemplateLiteral
                            | SyntaxKind::TemplateExpression => true,
                            SyntaxKind::Identifier => {
                                self.is_of_a_keyword(side, &[SyntaxKind::StringKeyword])
                            }
                            _ => false,
                        }
                    })
            }
            _ => false,
        }
    }

    /// Whether the identifier `node` names a variable or a parameter whose
    /// written type is one of `keywords`.
    fn is_of_a_keyword(&mut self, node: Node, keywords: &[SyntaxKind]) -> bool {
        let ast = self.ast;
        let symbol = self.get_resolved_symbol(node);
        let declaration = self.sym(symbol).value_declaration;
        declaration.is_some()
            && matches!(
                declaration.kind(ast),
                SyntaxKind::VariableDeclaration | SyntaxKind::Parameter
            )
            && declaration.type_(ast).is_some()
            && keywords.contains(&declaration.type_(ast).kind(ast))
    }

    /// Whether the call `node` is of a function of the library that lists its
    /// arguments ([`LISTS`]).
    fn is_call_of_a_list(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let callee = node.expression(ast);
        if callee.kind(ast) != SyntaxKind::PropertyAccessExpression
            || callee.expression(ast).kind(ast) != SyntaxKind::Identifier
        {
            return false;
        }
        let object = callee.expression(ast);
        let named = (object.text(ast), callee.name(ast).text(ast));
        LISTS.contains(&named) && {
            let symbol = self.get_resolved_symbol(object);
            self.is_declared_by_prelude(symbol)
        }
    }
}

/// What writes a target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Writing {
    /// An `=`, a pattern or a loop: any value.
    Value,
    /// An operator that makes a number of what it reads.
    Number,
}

/// What writes the target `target`, where it is one of [`Writing`]'s.
fn writing_of(ast: &Ast, target: Node) -> Option<Writing> {
    let by = get_assignment_target(ast, target);
    if by.is_nil() {
        return None;
    }
    match by.kind(ast) {
        SyntaxKind::ForOfStatement => Some(Writing::Value),
        SyntaxKind::PrefixUnaryExpression | SyntaxKind::PostfixUnaryExpression => {
            Some(Writing::Number)
        }
        SyntaxKind::BinaryExpression => match by.operator_token(ast).kind(ast) {
            SyntaxKind::EqualsToken => Some(Writing::Value),
            // (`+=` joins a text, and a logical one writes what it is given.)
            SyntaxKind::PlusEqualsToken
            | SyntaxKind::BarBarEqualsToken
            | SyntaxKind::AmpersandAmpersandEqualsToken
            | SyntaxKind::QuestionQuestionEqualsToken => None,
            _ => Some(Writing::Number),
        },
        _ => None,
    }
}
