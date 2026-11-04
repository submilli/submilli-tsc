//! Modifiers and decorators.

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

use crate::frontend::prelude::*;
use smallvec::SmallVec;

impl<'a> Parser<'a> {
    // Go: parser/parser.go:3908 parseModifiers
    pub fn parse_modifiers(&mut self) -> ModifierList {
        self.parse_modifiers_ex(false, false, false)
    }

    // Go: parser/parser.go:3912 parseModifiersEx
    pub fn parse_modifiers_ex(
        &mut self,
        allow_decorators: bool,
        permit_const_as_modifier: bool,
        stop_on_start_of_class_static_block: bool,
    ) -> ModifierList {
        let mut has_leading_modifier = false;
        let mut has_trailing_decorator = false;
        let mut has_trailing_modifier = false;
        let mut has_static_modifier = false;
        // Decorators should be contiguous in a list of modifiers but can potentially appear in two places (i.e., `[...leadingDecorators, ...leadingModifiers, ...trailingDecorators, ...trailingModifiers]`).
        // The leading modifiers *should* only contain `export` and `default` when trailingDecorators are present, but we'll handle errors for any other leading modifiers in the checker.
        // It is illegal to have both leadingDecorators and trailingDecorators, but we will report that as a grammar check in the checker.
        // parse leading decorators
        let pos = self.node_pos();
        // PERF: `new_modifier_list` copies the nodes out, so the scratch list
        // stays on the stack.
        let mut list: SmallVec<[Node; 16]> = SmallVec::new();
        loop {
            if allow_decorators && self.token == SyntaxKind::AtToken && !has_trailing_modifier {
                let decorator = self.parse_decorator();
                list.push(decorator);
                if has_leading_modifier {
                    has_trailing_decorator = true;
                }
            } else {
                let modifier = self.try_parse_modifier(
                    has_static_modifier,
                    permit_const_as_modifier,
                    stop_on_start_of_class_static_block,
                );
                if modifier.is_nil() {
                    break;
                }
                if modifier.kind(self.ast) == SyntaxKind::StaticKeyword {
                    has_static_modifier = true;
                }
                list.push(modifier);
                if has_trailing_decorator {
                    has_trailing_modifier = true;
                } else {
                    has_leading_modifier = true;
                }
            }
        }
        if !list.is_empty() {
            let end = self.node_pos();
            // PORT: Go `p.nodeSliceArena.Clone(list)` copies into an arena slice.
            return self.new_modifier_list(TextRange::new(pos, end), &list);
        }
        ModifierList::NIL
    }

    // Go: parser/parser.go:3952 parseDecorator
    pub fn parse_decorator(&mut self) -> Node {
        let pos = self.node_pos();
        self.parse_expected(SyntaxKind::AtToken);
        let expression = self.do_in_context(
            NodeFlags::DECORATOR_CONTEXT,
            true,
            &mut Self::parse_decorator_expression,
        );
        let result = self.factory.new_decorator(expression);
        self.finish_node(result, pos)
    }

    // Go: parser/parser.go:3959 parseDecoratorExpression
    pub fn parse_decorator_expression(&mut self) -> Node {
        if self.in_await_context() && self.token == SyntaxKind::AwaitKeyword {
            // `@await` is disallowed in an [Await] context, but can cause parsing to go off the rails
            // This simply parses the missing identifier and moves on.
            let pos = self.node_pos();
            let await_expression =
                self.parse_identifier_with_diagnostic(Some(diag::Expression_expected), None);
            self.next_token();
            let member_expression = self.parse_member_expression_rest(
                pos,
                await_expression,
                true, /*allowOptionalChain*/
            );
            return self.parse_call_expression_rest(pos, member_expression);
        }
        self.parse_left_hand_side_expression_or_higher()
    }

    // Go: parser/parser.go:3972 tryParseModifier
    pub fn try_parse_modifier(
        &mut self,
        has_seen_static_modifier: bool,
        permit_const_as_modifier: bool,
        stop_on_start_of_class_static_block: bool,
    ) -> Node {
        let pos = self.node_pos();
        let kind = self.token;
        if self.token == SyntaxKind::ConstKeyword && permit_const_as_modifier {
            // We need to ensure that any subsequent modifiers appear on the same line
            // so that when 'const' is a standalone declaration, we don't issue an error.
            if !self.look_ahead(&mut Self::next_token_is_on_same_line_and_can_follow_modifier) {
                return Node::NIL;
            } else {
                self.next_token();
            }
        } else if stop_on_start_of_class_static_block
            && self.token == SyntaxKind::StaticKeyword
            && self.look_ahead(&mut Self::next_token_is_open_brace)
        {
            return Node::NIL;
        } else if has_seen_static_modifier && self.token == SyntaxKind::StaticKeyword {
            return Node::NIL;
        } else if !self.parse_any_contextual_modifier() {
            return Node::NIL;
        }
        let result = self.factory.new_modifier(kind);
        self.finish_node(result, pos)
    }

    // Go: parser/parser.go:3995 parseContextualModifier
    pub fn parse_contextual_modifier(&mut self, t: SyntaxKind) -> bool {
        let state = self.mark();
        if self.token == t && self.next_token_can_follow_modifier() {
            return true;
        }
        self.rewind(state);
        false
    }

    // Go: parser/parser.go:4004 parseAnyContextualModifier
    pub fn parse_any_contextual_modifier(&mut self) -> bool {
        let state = self.mark();
        if is_modifier_kind(self.token) && self.next_token_can_follow_modifier() {
            return true;
        }
        self.rewind(state);
        false
    }

    // Go: parser/parser.go:4013 nextTokenCanFollowModifier
    pub fn next_token_can_follow_modifier(&mut self) -> bool {
        match self.token {
            SyntaxKind::ConstKeyword => {
                // 'const' is only a modifier if followed by 'enum'.
                self.next_token() == SyntaxKind::EnumKeyword
            }
            SyntaxKind::ExportKeyword => {
                self.next_token();
                if self.token == SyntaxKind::DefaultKeyword {
                    return self.look_ahead(&mut Self::next_token_can_follow_default_keyword);
                }
                if self.token == SyntaxKind::TypeKeyword {
                    return self.look_ahead(&mut Self::next_token_can_follow_export_modifier);
                }
                self.can_follow_export_modifier()
            }
            SyntaxKind::DefaultKeyword => self.next_token_can_follow_default_keyword(),
            SyntaxKind::StaticKeyword => {
                self.next_token();
                self.can_follow_modifier()
            }
            SyntaxKind::GetKeyword | SyntaxKind::SetKeyword => {
                self.next_token();
                self.can_follow_get_or_set_keyword()
            }
            _ => self.next_token_is_on_same_line_and_can_follow_modifier(),
        }
    }

    // Go: parser/parser.go:4040 nextTokenCanFollowDefaultKeyword
    pub fn next_token_can_follow_default_keyword(&mut self) -> bool {
        match self.next_token() {
            SyntaxKind::ClassKeyword
            | SyntaxKind::FunctionKeyword
            | SyntaxKind::InterfaceKeyword
            | SyntaxKind::AtToken => true,
            SyntaxKind::AbstractKeyword => {
                self.look_ahead(&mut Self::next_token_is_class_keyword_on_same_line)
            }
            SyntaxKind::AsyncKeyword => {
                self.look_ahead(&mut Self::next_token_is_function_keyword_on_same_line)
            }
            _ => false,
        }
    }

    // Go: parser/parser.go:4052 nextTokenIsIdentifierOrKeyword
    pub fn next_token_is_identifier_or_keyword(&mut self) -> bool {
        token_is_identifier_or_keyword(self.next_token())
    }

    // Go: parser/parser.go:4060 nextTokenIsIdentifierOrKeywordOnSameLine
    pub fn next_token_is_identifier_or_keyword_on_same_line(&mut self) -> bool {
        self.next_token_is_identifier_or_keyword() && !self.has_preceding_line_break()
    }

    // Go: parser/parser.go:4064 nextTokenIsIdentifierOrKeywordOrLiteralOnSameLine
    pub fn next_token_is_identifier_or_keyword_or_literal_on_same_line(&mut self) -> bool {
        (self.next_token_is_identifier_or_keyword()
            || self.token == SyntaxKind::NumericLiteral
            || self.token == SyntaxKind::BigIntLiteral
            || self.token == SyntaxKind::StringLiteral)
            && !self.has_preceding_line_break()
    }

    // Go: parser/parser.go:4068 nextTokenIsClassKeywordOnSameLine
    pub fn next_token_is_class_keyword_on_same_line(&mut self) -> bool {
        self.next_token() == SyntaxKind::ClassKeyword && !self.has_preceding_line_break()
    }

    // Go: parser/parser.go:4072 nextTokenIsFunctionKeywordOnSameLine
    pub fn next_token_is_function_keyword_on_same_line(&mut self) -> bool {
        self.next_token() == SyntaxKind::FunctionKeyword && !self.has_preceding_line_break()
    }

    // Go: parser/parser.go:4076 nextTokenCanFollowExportModifier
    pub fn next_token_can_follow_export_modifier(&mut self) -> bool {
        self.next_token();
        self.can_follow_export_modifier()
    }

    // Go: parser/parser.go:4081 canFollowExportModifier
    pub fn can_follow_export_modifier(&mut self) -> bool {
        self.token == SyntaxKind::AtToken
            || self.token != SyntaxKind::AsteriskToken
                && self.token != SyntaxKind::AsKeyword
                && self.token != SyntaxKind::OpenBraceToken
                && self.can_follow_modifier()
    }

    // Go: parser/parser.go:4085 canFollowModifier
    pub fn can_follow_modifier(&mut self) -> bool {
        self.token == SyntaxKind::OpenBracketToken
            || self.token == SyntaxKind::OpenBraceToken
            || self.token == SyntaxKind::AsteriskToken
            || self.token == SyntaxKind::DotDotDotToken
            || self.is_literal_property_name()
    }

    // Go: parser/parser.go:4089 canFollowGetOrSetKeyword
    pub fn can_follow_get_or_set_keyword(&mut self) -> bool {
        self.token == SyntaxKind::OpenBracketToken || self.is_literal_property_name()
    }

    // Go: parser/parser.go:4093 nextTokenIsOnSameLineAndCanFollowModifier
    pub fn next_token_is_on_same_line_and_can_follow_modifier(&mut self) -> bool {
        self.next_token();
        if self.has_preceding_line_break() {
            return false;
        }
        self.can_follow_modifier()
    }

    // Go: parser/parser.go:4101 nextTokenIsOpenBrace
    pub fn next_token_is_open_brace(&mut self) -> bool {
        self.next_token() == SyntaxKind::OpenBraceToken
    }
}
