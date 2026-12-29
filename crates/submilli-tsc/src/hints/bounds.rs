//! The hints of a tuple's bounds and of an index's type (DIA-007): TS2493
//! (a tuple has no element at the index), TS2514 (a tuple indexed by a
//! negative value) and TS7015 (an index of no `number` type): the
//! runtime's tuple-bounds and array-index diagnostics
//! (`docs/diagnostics-parity.tsv`).
//!
//! The pin's message names the tuple, its length and the index (TS2493);
//! what it leaves to the hint is the runtime's repair and, for TS7015,
//! the index's type:
//!
//! - an element access past a tuple's end, or at a negative index, gets
//!   the runtime's `.at(i)` (`t[5]` → `t.at(5)`, which gives `undefined`
//!   past the end; `t.at(-1)` counts from it), as a rewrite where the use
//!   of the read takes the type `.at(i)` gives (the elements' or
//!   `undefined`), else in words with that type; never for a write;
//! - a destructuring's element past the end or at a negative key (a
//!   binding element, an element or a property of an assignment's
//!   pattern) gets a default, which TypeScript and the runtime take
//!   there, as a placeholder to replace; under a written type, which no
//!   default satisfies there, the repairs in words;
//! - an index of no `number` type gets a note naming its type and the
//!   receiver's.

use submilli_front_end::compiler_error::CompilerFailure;

use super::Hinter;
use crate::diagnostic::Help;
use crate::prelude::{LiteralValue, Node, SyntaxKind, TypeData, TypeId};

impl Hinter<'_, '_, '_, '_> {
    /// The hints of the tuple-bounds diagnostic `diagnostic` (TS2493,
    /// TS2514) reports at `node`.
    pub(super) fn tuple_bounds(
        &mut self,
        diagnostic: &crate::prelude::Diagnostic,
        root: Node,
        node: Node,
    ) -> Result<Vec<Help>, CompilerFailure> {
        let ast = self.ast;
        let parent = node.parent(ast);
        if parent.kind(ast) == SyntaxKind::ElementAccessExpression
            && parent.argument_expression(ast) == node
        {
            return self.element_at(diagnostic.code == 2514, root, parent, node);
        }
        // A pattern's element past the end or at a negative key (`{ "-1":
        // a }`): a default, which silences either.
        let Some(end) = default_point(ast, node) else {
            return Ok(Vec::new());
        };
        // Under a written type the element is of type `never`
        // (`getBindingElementTypeFromParentType`): no default compiles.
        if is_typed_binding(ast, node) {
            return Ok(vec![Help::Note {
                text: "the pattern's written type has no element at the index, so no default compiles here: drop the element, or give the written type an optional element there and the element a default".to_string(),
            }]);
        }
        let span = self.files.span(root, end, end)?;
        Ok(vec![Help::Rewrite {
            span,
            replacement: " = fallback".to_string(),
            label: "give it a default, which it takes where the tuple has no element at the index (replace `fallback` with the value)".to_string(),
        }])
    }

    /// The runtime's `.at(i)` of the element access `access` by `index`:
    /// a rewrite where the read's use takes what it gives, else a note.
    fn element_at(
        &mut self,
        negative: bool,
        root: Node,
        access: Node,
        index: Node,
    ) -> Result<Vec<Help>, CompilerFailure> {
        let ast = self.ast;
        // A write (`t[5] = v`, `t[5]++`, `delete t[5]`) takes no call.
        if crate::ast::is_assignment_target(ast, access)
            || crate::checker::is_delete_target(ast, access)
        {
            return Ok(Vec::new());
        }
        self.checker.begin_query();
        let Some(text) = self.at_argument(root, index) else {
            return Ok(Vec::new());
        };
        let optional = !access.question_dot_token(ast).is_nil();
        let call = format!("{}.at({text})", if optional { "?" } else { "" });
        let what = if negative {
            "it counts a negative index from the end (`-1` is the last element)"
        } else {
            "it gives `undefined` past the tuple's end"
        };
        let Some(value) = self.at_type(access.expression(ast)) else {
            return Ok(Vec::new());
        };
        let Some(shown) = self.written_type(value) else {
            return Ok(Vec::new());
        };
        if self.takes_value(access, value) {
            let start = access.expression(ast).end(ast);
            let span = self.files.span(root, start, access.end(ast))?;
            return Ok(vec![Help::Rewrite {
                span,
                replacement: call,
                label: format!(
                    "read it with `.at`: {what}, a value of type {shown_code}",
                    shown_code = crate::quoting::code(&shown)
                ),
            }]);
        }
        Ok(vec![Help::Note {
            text: format!(
                "a read with {call_code} is of type {shown_code} ({what}), which the use here must take",
                call_code = crate::quoting::code(&call),
                shown_code = crate::quoting::code(&shown)
            ),
        }])
    }

    /// The argument of `.at` for the index `index`, decided by its
    /// recorded literal type, since `.at` truncates its argument and takes
    /// no string: an integer as the source writes it (`5`, `-1`, `E.A`), a
    /// string or template literal's integer name as its number (`t["5"]`
    /// → `.at(5)`); `None` for any other index (`1.5`, `"05"`, a `string`
    /// variable) or one too long to quote.
    fn at_argument(&mut self, root: Node, index: Node) -> Option<String> {
        let ast = self.ast;
        let recorded = self
            .checker
            .typed_facts()
            .expression(index)
            .map(|facts| facts.ty)
            .filter(|ty| !ty.is_nil())?;
        let TypeData::Literal(literal) = &self.checker.ty(recorded).data else {
            return None;
        };
        match literal.value.as_ref()? {
            LiteralValue::Number(number) => {
                let integer = number.0.is_finite() && number.0.fract() == 0.0;
                return integer.then(|| self.short_source(root, index)).flatten();
            }
            LiteralValue::String(_) => {}
            _ => return None,
        }
        if !matches!(
            index.kind(ast),
            SyntaxKind::StringLiteral | SyntaxKind::NoSubstitutionTemplateLiteral
        ) {
            return None;
        }
        let name = crate::sources::text_of(index.text(ast));
        let digits = name.strip_prefix('-').unwrap_or(&name);
        let canonical = !digits.is_empty()
            && digits.len() <= 20
            && digits.bytes().all(|byte| byte.is_ascii_digit())
            && (digits == "0" || !digits.starts_with('0'))
            && name != "-0";
        canonical.then_some(name)
    }

    /// The type `.at(i)` gives of the tuple `object` reads: its elements'
    /// or `undefined`. The pin reports TS2493 and TS2514 of one tuple type
    /// only (`getPropertyTypeForIndexType`; a union of tuples is TS2339),
    /// the receiver's recorded type without `null` and `undefined` (an
    /// optional chain's), whose apparent type has a `number` index; `None`
    /// where the check recorded no type of it, or it has none.
    fn at_type(&mut self, object: Node) -> Option<TypeId> {
        let receiver = self
            .checker
            .typed_facts()
            .expression(object)
            .map(|facts| facts.ty)
            .filter(|ty| !ty.is_nil())?;
        let receiver = self.checker.get_non_nullable_type(receiver);
        let apparent = self.checker.get_apparent_type(receiver);
        let number = self.checker.number_type;
        let element = self.checker.get_index_type_of_type(apparent, number);
        if element.is_nil() {
            return None;
        }
        let undefined = self.checker.undefined_type;
        Some(self.checker.get_union_type(&[element, undefined]))
    }

    /// The hints of TS7015 (an element access whose index is of no
    /// `number` type, of a receiver of `number` indexes) at `node`, its
    /// index: the index's type and the receiver's.
    pub(super) fn index_type(&mut self, node: Node) -> Vec<Help> {
        let ast = self.ast;
        let access = node.parent(ast);
        if access.kind(ast) != SyntaxKind::ElementAccessExpression
            || access.argument_expression(ast) != node
        {
            return Vec::new();
        }
        self.checker.begin_query();
        let recorded = |hinter: &mut Self, node: Node| {
            hinter
                .checker
                .typed_facts()
                .expression(node)
                .map(|facts| facts.ty)
                .filter(|ty| !ty.is_nil())
        };
        let (Some(key), Some(receiver)) =
            (recorded(self, node), recorded(self, access.expression(ast)))
        else {
            return Vec::new();
        };
        let receiver = self.checker.get_non_nullable_type(receiver);
        let (Some(key), Some(receiver)) = (self.written_type(key), self.written_type(receiver))
        else {
            return Vec::new();
        };
        vec![Help::Note {
            text: format!(
                "the index is of type {key_code}, and {receiver_code} is indexed by a `number`",
                key_code = crate::quoting::code(&key),
                receiver_code = crate::quoting::code(&receiver)
            ),
        }]
    }
}

/// Where a destructuring's element `node` (the pin's node of TS2493 and
/// TS2514: a binding element's name or property name, an element of an
/// array assignment pattern, a property name of an object assignment
/// pattern, a computed key's expression) takes a default: the end of its
/// target. `None` where it has one, is a rest or is of no such form.
fn default_point(ast: &crate::ast::Ast, node: Node) -> Option<i32> {
    // A computed key (`{ [2]: a }`) reports at its expression: its
    // property's place is the computed name's.
    let mut node = node;
    if node.parent(ast).kind(ast) == SyntaxKind::ComputedPropertyName {
        node = node.parent(ast);
    }
    let parent = node.parent(ast);
    match parent.kind(ast) {
        // The pin reports none at an element with a default (it reads
        // the default's type) or at a rest; a second default or a rest's
        // would not parse.
        SyntaxKind::BindingElement => (parent.initializer(ast).is_nil()
            && parent.dot_dot_dot_token(ast).is_nil())
        .then(|| parent.name(ast).end(ast)),
        // An assignment pattern's element (the pin reports at no element
        // of an array literal that is no pattern): the same, of a default
        // written `x = v` and a spread.
        SyntaxKind::ArrayLiteralExpression => (!is_default(ast, node)
            && node.kind(ast) != SyntaxKind::SpreadElement)
            .then(|| node.end(ast)),
        // An object assignment pattern's property by an index (`{ 2: x }`),
        // its target after the name.
        SyntaxKind::PropertyAssignment => {
            let value = parent.initializer(ast);
            (!is_default(ast, value)).then(|| value.end(ast))
        }
        _ => None,
    }
}

/// Whether the destructuring's element `node` is a binding element of a
/// declaration whose type is written (`const [a, b]: [T, T] = t`, a
/// typed parameter): the pin's `walkUpBindingElementsAndPatterns` root.
fn is_typed_binding(ast: &crate::ast::Ast, node: Node) -> bool {
    let mut element = node.parent(ast);
    if element.kind(ast) == SyntaxKind::ComputedPropertyName {
        element = element.parent(ast);
    }
    if element.kind(ast) != SyntaxKind::BindingElement {
        return false;
    }
    // A binding element's parent is its pattern, whose parent is a binding
    // element, a declaration or a parameter: up the tree, so it ends.
    loop {
        let holder = element.parent(ast).parent(ast);
        if holder.kind(ast) != SyntaxKind::BindingElement {
            return matches!(
                holder.kind(ast),
                SyntaxKind::VariableDeclaration | SyntaxKind::Parameter
            ) && !holder.type_(ast).is_nil();
        }
        element = holder;
    }
}

/// Whether `node` is a pattern's element with a default (`x = v`).
fn is_default(ast: &crate::ast::Ast, node: Node) -> bool {
    node.kind(ast) == SyntaxKind::BinaryExpression
        && node.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
}
