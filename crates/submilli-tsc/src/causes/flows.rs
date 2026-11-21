//! The detectors of the two causes that operator rows of `docs/divergences.md`
//! end where a value is held at a declared type (§7's opening):
//! `nominal-enums` (O-31) and `array-invariance` (O-20). A value is held at
//! a declared type where it initializes a variable of an annotated type,
//! is assigned to a variable (`=`, or the value of `x op= y`; `x++` and
//! `x--` are not lowered yet), is an argument of a call (at the parameter's
//! type of the signature the call resolved to), or is returned from a
//! function of an annotated return type. Where both types are functions
//! of one call signature, what the held function returns is held at what
//! the place's returns, and what a caller gives the place's parameters is
//! held at the held function's (one level). A type parameter's type is
//! held as its base constraint. An array is held at another type where
//! another place may hold it too (`holds_a_shared_array`): a fresh array
//! is written through one type only.

use submilli_front_end::compiler_error::CompilerFailure;

use super::{Cause, Scan};
use crate::prelude::{
    Node, SignatureKind, SyntaxKind, TypeFlags, TypeId, get_source_file_of_node, is_function_like,
};

/// A type held at another: the value's own, or one of a function type's.
#[derive(Clone, Copy)]
struct Held {
    source: TypeId,
    target: TypeId,
    /// Whether the held value is the expression itself (not a part of a
    /// function it holds), whose freshness tells an array no other place
    /// holds.
    direct: bool,
}

impl Scan<'_, '_> {
    /// Both detectors, over every place a value is held at a declared type.
    pub(super) fn flows(&mut self) -> Result<(), CompilerFailure> {
        for (value, target) in self.held_values() {
            let Some(source) = self.facts(value).map(|facts| facts.ty) else {
                continue;
            };
            for held in self.held_types(source, target) {
                if self.number_at_an_enum(held.source, held.target) {
                    let (text, target) =
                        (self.text(value), self.checker.type_to_string(held.target));
                    self.found(
                        Cause::NominalEnums,
                        value,
                        format!(
                            "a `number` of `{text}` is held at the numeric enum type `{target}`"
                        ),
                    )?;
                }
                if (!held.direct || self.holds_a_shared_array(value))
                    && let Some(element) = self.array_at_another_element(held.source, held.target)
                {
                    let (text, target) =
                        (self.text(value), self.checker.type_to_string(held.target));
                    self.found(
                        Cause::ArrayInvariance,
                        value,
                        format!(
                            "an array of `{text}`, of elements `{element}`, is held at the mutable array type `{target}`"
                        ),
                    )?;
                }
            }
        }
        Ok(())
    }

    /// The types held where `source` is held at `target`: the pair, and
    /// where both are functions of one call signature, their returns and
    /// (the other way) their parameters.
    fn held_types(&mut self, source: TypeId, target: TypeId) -> Vec<Held> {
        let mut held = vec![Held {
            source,
            target,
            direct: true,
        }];
        let held_calls = self
            .checker
            .get_signatures_of_type(source, SignatureKind::CALL);
        let place_calls = self
            .checker
            .get_signatures_of_type(target, SignatureKind::CALL);
        if let ([held_call], [place_call]) = (held_calls.as_ref(), place_calls.as_ref()) {
            let (held_call, place_call) = (*held_call, *place_call);
            // A generic function held there is held as the relation reads
            // it: instantiated in the context of the place's signature, its
            // canonical one where that is generic too
            // (`compareSignaturesRelated`; INT-038).
            let held_call = if self.checker.sig(held_call).type_parameters.is_empty() {
                held_call
            } else {
                let context = self.checker.get_canonical_signature(place_call);
                self.checker.instantiate_signature_in_context_of(
                    held_call,
                    context,
                    crate::prelude::InferenceContextId::NIL,
                    None,
                )
            };
            held.push(Held {
                source: self.checker.get_return_type_of_signature(held_call),
                target: self.checker.get_return_type_of_signature(place_call),
                direct: false,
            });
            let count = self
                .checker
                .get_parameter_count(held_call)
                .min(self.checker.get_parameter_count(place_call));
            for position in 0..count {
                held.push(Held {
                    source: self.checker.get_type_at_position(place_call, position),
                    target: self.checker.get_type_at_position(held_call, position),
                    direct: false,
                });
            }
        }
        held
    }

    /// Each value held at a declared type, with that type.
    fn held_values(&mut self) -> Vec<(Node, TypeId)> {
        let mut held = Vec::new();
        let nodes = self.nodes.clone();
        for node in nodes {
            match node.kind(self.ast) {
                SyntaxKind::VariableDeclaration => {
                    let (name, initializer) = (node.name(self.ast), node.initializer(self.ast));
                    if node.type_(self.ast).is_some() && initializer.is_some() {
                        let symbol = self.checker.get_symbol_at_location(name, true);
                        if symbol.is_some() {
                            held.push((initializer, self.checker.get_type_of_symbol(symbol)));
                        }
                    }
                }
                SyntaxKind::BinaryExpression => {
                    let operator = node.operator_token(self.ast).kind(self.ast);
                    let left = node.left(self.ast);
                    let Some(declared) = self.facts(left).and_then(|facts| facts.declared) else {
                        continue;
                    };
                    if operator == SyntaxKind::EqualsToken {
                        held.push((node.right(self.ast), declared));
                    } else if is_compound_assignment(operator) {
                        // `e %= 2` holds `e % 2`, the expression's value.
                        held.push((node, declared));
                    }
                }
                SyntaxKind::CallExpression | SyntaxKind::TaggedTemplateExpression => {
                    let Some(signature) = self.facts(node).and_then(|facts| facts.signature) else {
                        continue;
                    };
                    for (index, argument) in crate::call_like::written_arguments(self.ast, node) {
                        let Ok(position) = i32::try_from(index) else {
                            continue;
                        };
                        let parameter = self.checker.get_type_at_position(signature, position);
                        held.push((argument, parameter));
                    }
                }
                SyntaxKind::ReturnStatement => {
                    let value = node.expression(self.ast);
                    let function = self.function_of(node);
                    if value.is_some() && function.is_some() && function.type_(self.ast).is_some() {
                        let signature = self.checker.get_signature_from_declaration(function);
                        let returned = self.checker.get_return_type_of_signature(signature);
                        held.push((value, returned));
                    }
                }
                _ => {}
            }
        }
        held
    }

    /// The function a `return` (`node`) returns from: its nearest
    /// function-like ancestor (an immediately invoked function too), none
    /// at the top level.
    fn function_of(&self, node: Node) -> Node {
        let mut node = node.parent(self.ast);
        while node.is_some() && !is_function_like(self.ast, node) {
            node = node.parent(self.ast);
        }
        node
    }

    /// Whether the value `node` may be an array another place holds: a
    /// name, a property or an element is; an array literal, `new` or a
    /// literal is not; a call's result is where its receiver or an
    /// argument of an array type may be (`get(strs)` gives `strs` back,
    /// `"a,b".split(",")` a fresh array), and a call of a function the
    /// script declares is; parentheses, `!`, a cast, `? :`
    /// and `&&`, `||`, `??` are their operands. A work list over the
    /// expression, each node once; anything else may be.
    fn holds_a_shared_array(&self, node: Node) -> bool {
        let mut pending = vec![node];
        while let Some(node) = pending.pop() {
            match node.kind(self.ast) {
                SyntaxKind::ParenthesizedExpression
                | SyntaxKind::NonNullExpression
                | SyntaxKind::AsExpression
                | SyntaxKind::TypeAssertionExpression
                | SyntaxKind::SatisfiesExpression => pending.push(node.expression(self.ast)),
                SyntaxKind::ConditionalExpression => {
                    pending.push(node.when_true(self.ast));
                    pending.push(node.when_false(self.ast));
                }
                SyntaxKind::BinaryExpression
                    if matches!(
                        node.operator_token(self.ast).kind(self.ast),
                        SyntaxKind::AmpersandAmpersandToken
                            | SyntaxKind::BarBarToken
                            | SyntaxKind::QuestionQuestionToken
                    ) =>
                {
                    pending.push(node.left(self.ast));
                    pending.push(node.right(self.ast));
                }
                SyntaxKind::ArrayLiteralExpression
                | SyntaxKind::NewExpression
                | SyntaxKind::StringLiteral
                | SyntaxKind::NoSubstitutionTemplateLiteral
                | SyntaxKind::NumericLiteral
                | SyntaxKind::TrueKeyword
                | SyntaxKind::FalseKeyword
                | SyntaxKind::NullKeyword => {}
                kind if super::is_call(kind) && self.calls_the_script(node) => return true,
                kind if super::is_call(kind) => {
                    let callee = crate::call_like::callee_of(self.ast, node);
                    let receiver = (callee.kind(self.ast) == SyntaxKind::PropertyAccessExpression)
                        .then(|| callee.expression(self.ast));
                    let operands: Vec<Node> = receiver
                        .into_iter()
                        .chain(
                            crate::call_like::written_arguments(self.ast, node)
                                .into_iter()
                                .map(|(_, argument)| argument),
                        )
                        .filter(|&operand| operand.is_some() && self.may_be_an_array(operand))
                        .collect();
                    pending.extend(operands);
                }
                _ => return true,
            }
        }
        false
    }

    /// Whether the call `node` runs a function the script declares, which
    /// may give back an array another place holds (a global one too).
    fn calls_the_script(&self, node: Node) -> bool {
        self.recorded_symbol(crate::call_like::callee_of(self.ast, node))
            .map(|symbol| self.checker.sym(symbol).value_declaration)
            .is_some_and(|declaration| {
                declaration.is_some() && get_source_file_of_node(self.ast, declaration) == self.root
            })
    }

    /// Whether the recorded type of the expression `node` has an array or
    /// tuple member (none recorded: it may).
    fn may_be_an_array(&self, node: Node) -> bool {
        self.facts(node).is_none_or(|facts| {
            self.constituents(facts.ty)
                .into_iter()
                .any(|member| self.checker.is_array_or_tuple_type(member))
        })
    }

    /// `nominal-enums` (O-31): the type `source` has the member `number`
    /// (a type parameter's by its base constraint), and `target` a member
    /// of a numeric enum; the row's rule makes `number` no numeric enum. (A
    /// place of `E | number` has no member of `E` left: the union's literal
    /// reduction takes the enum's members into `number`.)
    fn number_at_an_enum(&mut self, source: TypeId, target: TypeId) -> bool {
        let number = self.checker.number_type;
        if !self.constrained_constituents(source).contains(&number) {
            return false;
        }
        self.constituents(target).into_iter().any(|member| {
            let flags = self.checker.ty(member).flags;
            flags.intersects(TypeFlags::ENUM_LIKE) && flags.intersects(TypeFlags::NUMBER_LIKE)
        })
    }

    /// `array-invariance` (O-20): the type `source` has an array or tuple
    /// member, and `target` mutable array members, none of that member's
    /// element type (which would take it): the element type of the source,
    /// which the row's rule makes invariant.
    fn array_at_another_element(&mut self, source: TypeId, target: TypeId) -> Option<String> {
        // The held value's arrays and tuples, an intersection member's
        // parts among them (`string[] & { tag?: string }` is a `string[]`).
        let sources: Vec<TypeId> = self
            .constituents(source)
            .into_iter()
            .flat_map(|member| self.intersected(member))
            .filter(|&member| self.checker.is_array_or_tuple_type(member))
            .collect();
        // A place's mutable array types: its members', and an intersection
        // member's array parts (`number[] & { tag?: string }` holds an
        // array as `number[]`).
        let targets: Vec<TypeId> = self
            .constituents(target)
            .into_iter()
            .flat_map(|member| self.intersected(member))
            .filter(|&member| {
                self.checker.is_array_type(member) && !self.checker.is_readonly_array_type(member)
            })
            .collect();
        if targets.is_empty() {
            return None;
        }
        for &held in &sources {
            let element = self.element_type(held);
            // A member of the place of the same element type takes it.
            let mut same = false;
            for &place in &targets {
                let wanted = self.checker.get_element_type_of_array_type(place);
                same = same || self.checker.is_type_identical_to(element, wanted);
            }
            if !same {
                return Some(self.checker.type_to_string(element));
            }
        }
        None
    }

    /// The element type of the array or tuple type `t`: a tuple's is the
    /// union of its elements' (its number index type).
    fn element_type(&mut self, t: TypeId) -> TypeId {
        if self.checker.is_array_type(t) {
            return self.checker.get_element_type_of_array_type(t);
        }
        let number = self.checker.number_type;
        self.checker.get_index_type_of_type(t, number)
    }
}

/// Whether `operator` is a compound assignment's (`+=`, `%=`, `??=`, …).
fn is_compound_assignment(operator: SyntaxKind) -> bool {
    matches!(
        operator,
        SyntaxKind::PlusEqualsToken
            | SyntaxKind::MinusEqualsToken
            | SyntaxKind::AsteriskEqualsToken
            | SyntaxKind::AsteriskAsteriskEqualsToken
            | SyntaxKind::SlashEqualsToken
            | SyntaxKind::PercentEqualsToken
            | SyntaxKind::LessThanLessThanEqualsToken
            | SyntaxKind::GreaterThanGreaterThanEqualsToken
            | SyntaxKind::GreaterThanGreaterThanGreaterThanEqualsToken
            | SyntaxKind::AmpersandEqualsToken
            | SyntaxKind::BarEqualsToken
            | SyntaxKind::CaretEqualsToken
            | SyntaxKind::BarBarEqualsToken
            | SyntaxKind::AmpersandAmpersandEqualsToken
            | SyntaxKind::QuestionQuestionEqualsToken
    )
}
