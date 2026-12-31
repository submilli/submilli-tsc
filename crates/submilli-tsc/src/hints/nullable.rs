//! The hints of a value possibly `null` or `undefined` (TS2531, TS2532,
//! TS2533, TS18047, TS18048, TS18049, TS2721, TS2722, TS2723): the
//! runtime's possibly-undefined family (`docs/diagnostics-parity.tsv`).
//!
//! The pin reports at the expression that may be `null` or `undefined`
//! (`checkNonNullExpression`): a name or a property path by its text
//! (TS18047 to TS18049), any other expression as "Object" (TS2531 to
//! TS2533), a callee as "Cannot invoke" (TS2721 to TS2723). Each repair
//! names the expression and says what it does at run time (O-42: `x!` is
//! checked, and throws a `TypeError`):
//!
//! - `x!`, a rewrite of the expression (each rewrite only where the
//!   expression is short enough to quote, else the repairs in words);
//! - `x?.` for the receiver of a read (`x?.name`, `x?.[0]`), and for a
//!   callee the optional call `x?.()`, which give `undefined` where it is
//!   nullish: only where the use of the chain's value takes `undefined`
//!   (a statement, an unannotated variable, a test, a place whose
//!   contextual type admits it), so never for a callee past parentheses,
//!   a `new`'s callee or a tag;
//! - `(x ?? fallback)`, its fallback the runtime's for a number (`0`), a
//!   string's (`""`) and a boolean's (`false`), else a placeholder; not for
//!   a callee;
//! - neither `?.` nor `??` where the chain the expression starts (its
//!   reads, calls and `!`) is written or deleted, nor `??` for a target
//!   written itself (`x++`); an operand other than a left-hand side
//!   expression is parenthesized (`(<T>x)!`);
//! - a guard, in words: `if (x !== undefined) { … }` for a name or a
//!   property path, which the check narrows inside it; any other
//!   expression is stored in a `const` first.
//!
//! Where the program checks the value and the check does not hold at the
//! read, a note before the repairs says why (`earlier_checks`).
//!
//! The runtime's own fact for a read of `Map.get` is a note: it gives
//! `undefined` for a key that is not there.

use submilli_front_end::compiler_error::CompilerFailure;

use super::Hinter;
use crate::ast::{is_entity_name_expression, skip_parentheses};
use crate::diagnostic::{Help, Related};
use crate::prelude::{ContextFlags, Node, RefusedNarrowing, SyntaxKind, TypeFlags, TypeId};

/// What a value may be that the check rejects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Nullish {
    Null,
    Undefined,
    Both,
}

impl Nullish {
    fn of(code: i32) -> Option<Self> {
        match code {
            2531 | 18047 | 2721 => Some(Self::Null),
            2532 | 18048 | 2722 => Some(Self::Undefined),
            2533 | 18049 | 2723 => Some(Self::Both),
            _ => None,
        }
    }

    /// The value as the help names it.
    const fn word(self) -> &'static str {
        match self {
            Self::Null => "`null`",
            Self::Undefined => "`undefined`",
            Self::Both => "`null` or `undefined`",
        }
    }

    /// The test a guard of `x` writes.
    fn test(self, x: &str) -> String {
        match self {
            Self::Null => format!("{x} !== null"),
            Self::Undefined => format!("{x} !== undefined"),
            Self::Both => format!("{x} !== null && {x} !== undefined"),
        }
    }
}

impl Hinter<'_, '_, '_, '_> {
    /// The hints of the possibly-`null`-or-`undefined` diagnostic
    /// `diagnostic` reports at `node`.
    pub(super) fn nullable(
        &mut self,
        diagnostic: &crate::prelude::Diagnostic,
        root: Node,
        node: Node,
        related: &mut Vec<Related>,
    ) -> Result<Vec<Help>, CompilerFailure> {
        let ast = self.ast;
        let Some(nullish) = Nullish::of(diagnostic.code) else {
            return Ok(Vec::new());
        };
        // A type query (`typeof a.b`) writes no expression a rewrite
        // could change.
        if !crate::ast::is_expression_node(ast, node)
            || crate::ast::is_part_of_type_query(ast, node)
        {
            return Ok(vec![Help::Note {
                text: format!(
                    "in a type, name the member of the type without {}: `NonNullable<(typeof value)[\"field\"]>[\"member\"]`",
                    nullish.word()
                ),
            }]);
        }
        self.checker.begin_query();
        let read = skip_parentheses(ast, node);
        let refused = self.checker.refused_narrowings.get(&read).copied();
        let brand_member = matches!(refused, Some(RefusedNarrowing::BrandMember));
        // A brand's phantom member (row `brand-member`) that every value
        // reads as `undefined`: no repair here gives it a value, and the
        // row's note says what does.
        if brand_member {
            let ty = self.checker.get_type_of_expression(read);
            if self.checker.ty(ty).flags.intersects(TypeFlags::UNDEFINED) {
                return Ok(Vec::new());
            }
        }
        let callee = matches!(diagnostic.code, 2721..=2723);
        let Some(span) = self.span_of(node)? else {
            return Ok(Vec::new());
        };
        let text = self.short_source(root, node);
        let word = nullish.word();
        let mut helps = Vec::new();
        if let Some(note) = self.map_get_note(node) {
            helps.push(note);
        }
        helps.extend(self.earlier_check(node, related)?);
        let Some(text) = text else {
            // Nothing to quote: the repairs in words.
            helps.push(Help::Note {
                text: format!(
                    "where the expression may be {word}: assert it is not with a `!` after it (checked: a `TypeError` at run time where it is), give a fallback with `??`, or store it in a `const` and check that first"
                ),
            });
            return Ok(helps);
        };
        // The chain the node starts (its reads, calls and `!`): a `?.`
        // is no target and a fallback would take a write anywhere along
        // it, and its `undefined` must be one its use takes.
        let top = self.chain_top(node);
        let writes = crate::ast::is_assignment_target(ast, top)
            || crate::checker::is_delete_target(ast, top);
        let optional = !writes && self.takes_undefined(top);
        if optional {
            helps.extend(self.optional_read(root, node, &text, word)?);
        }
        // An operand of `!` and `??` other than a left-hand side
        // expression (`c ? a : b`, `a || b`) is parenthesized.
        let operand = if crate::ast::is_left_hand_side_expression(ast, node) {
            text.clone()
        } else {
            format!("({text})")
        };
        helps.push(Help::Rewrite {
            span,
            replacement: format!("{operand}!"),
            label: format!(
                "assert it is not {word} (checked: a `TypeError` at run time where it is)"
            ),
        });
        if callee {
            if optional {
                helps.push(Help::Rewrite {
                    span,
                    replacement: format!("{text}?."),
                    label: format!(
                        "call it only where it is not {word} (the call gives `undefined` where it is)"
                    ),
                });
            }
        } else if !writes {
            let (fallback, placeholder) = self.fallback(node);
            let label = if placeholder {
                format!("use a fallback where it is {word} (replace `fallback` with the value)")
            } else {
                format!(
                    "use {fallback_code} where it is {word}",
                    fallback_code = crate::quoting::code(&fallback)
                )
            };
            helps.push(Help::Rewrite {
                span,
                replacement: format!("({operand} ?? {fallback})"),
                label,
            });
        }
        // A read whose narrowing a row refused (PRF-005, D-956) is narrowed
        // by no check of its own: the repair checks a `const`. (One a brand
        // of a union lacks is no narrowing refused.)
        let narrowable = is_entity_name_expression(ast, read)
            && (brand_member || !refused.is_some_and(RefusedNarrowing::refuses_every_test));
        let guard = if narrowable {
            let test = nullish.test(&text);
            format!(
                "or check it first: inside `if ({test}) {{ … }}` the check narrows {text_code}",
                text_code = crate::quoting::code(&text)
            )
        } else {
            let test = nullish.test("value");
            format!(
                "or store it in a `const` and check that first: `const value = {text}; if ({test}) {{ … }}`"
            )
        };
        helps.push(Help::Note { text: guard });
        Ok(helps)
    }

    /// The runtime's `?.` repair of a read through `node` (`recv.name`,
    /// `recv[key]`): a rewrite of the receiver and the dot to
    /// `recv?.`, so the read gives `undefined` where the receiver is
    /// nullish. None for any other place.
    fn optional_read(
        &mut self,
        root: Node,
        node: Node,
        text: &str,
        word: &str,
    ) -> Result<Option<Help>, CompilerFailure> {
        let ast = self.ast;
        let access = node.parent(ast);
        let reads = match access.kind(ast) {
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                access.expression(ast) == node
            }
            _ => false,
        };
        if !reads {
            return Ok(None);
        }
        let start = crate::scanner_util::get_token_pos_of_node(ast, node, root, false);
        // A property access's dot goes with the receiver; an element
        // access keeps its bracket after the `?.`.
        let end = if access.kind(ast) == SyntaxKind::PropertyAccessExpression {
            crate::scanner_util::get_token_pos_of_node(ast, access.name(ast), root, false)
        } else {
            node.end(ast)
        };
        let span = self.files.span(root, start, end)?;
        Ok(Some(Help::Rewrite {
            span,
            replacement: format!("{text}?."),
            label: format!(
                "read it only where it is not {word} (the read gives `undefined` where it is)"
            ),
        }))
    }

    /// The fallback a `??` repair writes for `node`, by the type the
    /// check recorded without `null` and `undefined` (the runtime's `0`
    /// for a number), and whether it is a placeholder to replace.
    pub(super) fn fallback(&mut self, node: Node) -> (&'static str, bool) {
        let Some(ty) = self
            .checker
            .typed_facts()
            .expression(node)
            .map(|facts| facts.ty)
            .filter(|ty| !ty.is_nil())
        else {
            return ("fallback", true);
        };
        self.fallback_of(ty)
    }

    /// The value that stands for none of the type `ty`, `null` and
    /// `undefined` apart, and whether it is a placeholder to replace.
    pub(super) fn fallback_of(&mut self, ty: TypeId) -> (&'static str, bool) {
        let ty = self.checker.get_non_nullable_type(ty);
        let flags = self.checker.ty(ty).flags;
        if flags.intersects(TypeFlags::NUMBER_LIKE) {
            ("0", false)
        } else if flags.intersects(TypeFlags::STRING_LIKE) {
            ("\"\"", false)
        } else if flags.intersects(TypeFlags::BOOLEAN_LIKE) {
            ("false", false)
        } else {
            ("fallback", true)
        }
    }

    /// The end of the chain `node` starts: through the reads it is the
    /// receiver of, the calls it is the callee of and `!`, as far as an
    /// optional chain from it would reach.
    fn chain_top(&mut self, node: Node) -> Node {
        let ast = self.ast;
        let mut child = node;
        loop {
            self.work.spend(1);
            let parent = child.parent(ast);
            let continues = match parent.kind(ast) {
                SyntaxKind::PropertyAccessExpression
                | SyntaxKind::ElementAccessExpression
                | SyntaxKind::CallExpression => parent.expression(ast) == child,
                SyntaxKind::NonNullExpression => true,
                _ => false,
            };
            if !continues {
                return child;
            }
            child = parent;
        }
    }

    /// Whether the use of the value `top` (the end of a chain) takes the
    /// `undefined` an optional chain may give it (through parentheses, a
    /// conditional's branch and a comma's right side, which give it to
    /// the expression around them): a statement of its own or a `for`
    /// head's initializer or incrementor,
    /// an unannotated variable's initializer, a test (a condition, `!`,
    /// `typeof`, an equality, the left of `??`, `||`, `&&`), a value of no
    /// contextual type, or a place whose contextual type admits
    /// `undefined`. Not a callee, a receiver
    /// past parentheses, a `new`'s callee or a tag (TS1209, TS1358), nor
    /// an operand of arithmetic.
    fn takes_undefined(&mut self, top: Node) -> bool {
        let undefined = self.checker.undefined_type;
        self.takes_value(top, undefined)
    }

    /// Whether the use of the value `top` takes a value of the type
    /// `value` (which holds `undefined`): as [`Self::takes_undefined`]
    /// says, by the place, else by the place's contextual type, to which
    /// `value` must be assignable (DIA-007: the `.at(i)` of a tuple read
    /// past its end, of its elements' type or `undefined`).
    pub(super) fn takes_value(&mut self, top: Node, value: TypeId) -> bool {
        let ast = self.ast;
        let mut child = top;
        let mut parent = child.parent(ast);
        // Parentheses, a conditional's branch and a comma's right side
        // give the value of the expression around them.
        loop {
            let around = match parent.kind(ast) {
                SyntaxKind::ParenthesizedExpression => true,
                SyntaxKind::ConditionalExpression => parent.condition(ast) != child,
                SyntaxKind::BinaryExpression => {
                    parent.operator_token(ast).kind(ast) == SyntaxKind::CommaToken
                        && parent.right(ast) == child
                }
                _ => false,
            };
            if !around {
                break;
            }
            self.work.spend(1);
            child = parent;
            parent = child.parent(ast);
        }
        let tested = match parent.kind(ast) {
            SyntaxKind::ExpressionStatement
            | SyntaxKind::TypeOfExpression
            | SyntaxKind::VoidExpression => true,
            SyntaxKind::VariableDeclaration => {
                parent.initializer(ast) == child && parent.type_(ast).is_nil()
            }
            SyntaxKind::PrefixUnaryExpression => {
                parent.operator(ast) == SyntaxKind::ExclamationToken
            }
            SyntaxKind::IfStatement | SyntaxKind::WhileStatement | SyntaxKind::DoStatement => {
                parent.expression(ast) == child
            }
            // A `for` head's parts: the test, and the values its
            // initializer and incrementor throw away.
            SyntaxKind::ForStatement => {
                parent.condition(ast) == child
                    || parent.initializer(ast) == child
                    || parent.incrementor(ast) == child
            }
            SyntaxKind::ConditionalExpression => parent.condition(ast) == child,
            SyntaxKind::BinaryExpression => match parent.operator_token(ast).kind(ast) {
                SyntaxKind::EqualsEqualsEqualsToken
                | SyntaxKind::ExclamationEqualsEqualsToken
                | SyntaxKind::EqualsEqualsToken
                | SyntaxKind::ExclamationEqualsToken => true,
                SyntaxKind::QuestionQuestionToken
                | SyntaxKind::BarBarToken
                | SyntaxKind::AmpersandAmpersandToken
                | SyntaxKind::CommaToken => parent.left(ast) == child,
                _ => false,
            },
            _ => false,
        };
        if tested {
            return true;
        }
        let place = is_value_place(ast, parent, child);
        if !crate::ast::is_expression_node(ast, parent) && !place {
            return false;
        }
        // The query walks up the expressions around the value.
        if !self.work.charge(512) {
            return false;
        }
        let contextual = self.checker.get_contextual_type(child, ContextFlags::NONE);
        // A value of no contextual type (an unannotated property, a
        // function's return of no annotation) takes what it is given; an
        // operand of no contextual type (arithmetic) does not.
        if contextual.is_nil() {
            return place;
        }
        self.work.charge(512)
            && self
                .checker
                .is_type_assignable_in_profile(value, contextual)
    }

    /// The runtime's note for a read of `Map.get` (`m.get(k)`): it gives
    /// `undefined` for a key the map has not.
    fn map_get_note(&mut self, node: Node) -> Option<Help> {
        let ast = self.ast;
        let call = skip_parentheses(ast, node);
        if call.kind(ast) != SyntaxKind::CallExpression {
            return None;
        }
        let callee = skip_parentheses(ast, call.expression(ast));
        if callee.kind(ast) != SyntaxKind::PropertyAccessExpression
            || callee.name(ast).text(ast) != "get"
        {
            return None;
        }
        let receiver = self
            .checker
            .typed_facts()
            .expression(callee.expression(ast))
            .map(|facts| facts.ty)
            .filter(|ty| !ty.is_nil())?;
        let receiver = self.checker.get_non_nullable_type(receiver);
        let apparent = self.checker.get_apparent_type(receiver);
        let symbol = self.checker.ty(apparent).symbol;
        if symbol.is_nil() || !self.is_global_symbol(symbol, "Map") {
            return None;
        }
        Some(Help::Note {
            text: "`Map.get` gives `undefined` for a key the map has not: check `has(key)` first, or handle the `undefined`".to_string(),
        })
    }

    /// Whether `symbol` is the runtime's global `name`: of that name, and
    /// declared in the runtime's declarations only.
    fn is_global_symbol(&self, symbol: crate::prelude::SymbolId, name: &str) -> bool {
        let ast = self.ast;
        let data = self.checker.sym(symbol);
        if self.ast.names.text(&data.name) != name || data.declarations.is_empty() {
            return false;
        }
        data.declarations.iter().all(|&declaration| {
            let root = crate::ast::get_source_file_of_node(ast, declaration);
            !root.is_nil() && !self.files.is_source(root)
        })
    }
}

/// Whether `child` is a value `parent` holds whose contextual type
/// decides what it may be: an argument, a returned value, an initializer,
/// a property's value.
fn is_value_place(ast: &crate::ast::Ast, parent: Node, child: Node) -> bool {
    match parent.kind(ast) {
        SyntaxKind::ReturnStatement => parent.expression(ast) == child,
        SyntaxKind::VariableDeclaration
        | SyntaxKind::PropertyDeclaration
        | SyntaxKind::Parameter
        | SyntaxKind::PropertyAssignment => parent.initializer(ast) == child,
        _ => false,
    }
}
