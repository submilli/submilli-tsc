//! Identifiers and the rescans of the tokens around type arguments.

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

impl<'a> Parser<'a> {
    // Go: parser/parser.go:3041 newIdentifier
    pub fn new_identifier(&mut self, text: &str) -> Node {
        // Go `int` wraps (see `program::identifier_count`).
        self.identifier_count = self.identifier_count.wrapping_add(1);
        let id = self.factory.new_identifier(text);
        if text == "await" {
            self.statement_has_await_identifier = true;
        }
        id
    }

    // Go: parser/parser.go:3029 createMissingIdentifier
    pub fn create_missing_identifier(&mut self) -> Node {
        let id = self.new_identifier("");
        let pos = self.node_pos();
        self.finish_node(id, pos)
    }

    // Go: parser/parser.go:3033 parsePrivateIdentifier
    pub fn parse_private_identifier(&mut self) -> Node {
        let pos = self.node_pos();
        let text = self.scanner.token_value();
        self.next_token();
        let result = self.factory.new_private_identifier(text);
        self.finish_node(result, pos)
    }

    // Go: parser/parser.go:3040 reScanLessThanToken
    pub fn re_scan_less_than_token(&mut self) -> SyntaxKind {
        self.token = self.scanner.re_scan_less_than_token();
        self.token
    }

    // Go: parser/parser.go:3045 reScanGreaterThanToken
    pub fn re_scan_greater_than_token(&mut self) -> SyntaxKind {
        self.token = self.scanner.re_scan_greater_than_token();
        self.token
    }

    // Go: parser/parser.go:3050 reScanSlashToken
    pub fn re_scan_slash_token(&mut self) -> SyntaxKind {
        self.token = self.scanner.re_scan_slash_token(false);
        self.token
    }

    // Go: parser/parser.go:3055 reScanTemplateToken
    pub fn re_scan_template_token(&mut self, is_tagged_template: bool) -> SyntaxKind {
        self.token = self.scanner.re_scan_template_token(is_tagged_template);
        self.token
    }

    // Go: parser/parser.go:5862 parseIdentifierNameErrorOnUnicodeEscapeSequence
    pub fn parse_identifier_name_error_on_unicode_escape_sequence(&mut self) -> Node {
        if self.scanner.has_unicode_escape() || self.scanner.has_extended_unicode_escape() {
            self.parse_error_at_current_token(
                diag::Unicode_escape_sequence_cannot_appear_here,
                args![],
            );
        }
        self.create_identifier(token_is_identifier_or_keyword(self.token))
    }

    // Go: parser/parser.go:5869 parseBindingIdentifier
    pub fn parse_binding_identifier(&mut self) -> Node {
        self.parse_binding_identifier_with_diagnostic(None)
    }

    // Go: parser/parser.go:5873 parseBindingIdentifierWithDiagnostic
    pub fn parse_binding_identifier_with_diagnostic(
        &mut self,
        private_identifier_diagnostic_message: Option<&'static Message>,
    ) -> Node {
        let save_has_await_identifier = self.statement_has_await_identifier;
        let is_binding_identifier = self.is_binding_identifier();
        let id = self.create_identifier_with_diagnostic(
            is_binding_identifier,
            None, /*diagnosticMessage*/
            private_identifier_diagnostic_message,
        );
        self.statement_has_await_identifier = save_has_await_identifier;
        id
    }

    // Go: parser/parser.go:5880 parseIdentifierName
    pub fn parse_identifier_name(&mut self) -> Node {
        self.parse_identifier_name_with_diagnostic(None)
    }

    // Go: parser/parser.go:5884 parseIdentifierNameWithDiagnostic
    pub fn parse_identifier_name_with_diagnostic(
        &mut self,
        diagnostic_message: Option<&'static Message>,
    ) -> Node {
        self.create_identifier_with_diagnostic(
            token_is_identifier_or_keyword(self.token),
            diagnostic_message,
            None,
        )
    }

    // Go: parser/parser.go:5888 parseIdentifier
    pub fn parse_identifier(&mut self) -> Node {
        self.parse_identifier_with_diagnostic(None, None)
    }

    // Go: parser/parser.go:5892 parseIdentifierWithDiagnostic
    pub fn parse_identifier_with_diagnostic(
        &mut self,
        diagnostic_message: Option<&'static Message>,
        private_identifier_diagnostic_message: Option<&'static Message>,
    ) -> Node {
        let is_identifier = self.is_identifier();
        self.create_identifier_with_diagnostic(
            is_identifier,
            diagnostic_message,
            private_identifier_diagnostic_message,
        )
    }

    // Go: parser/parser.go:5896 createIdentifier
    pub fn create_identifier(&mut self, is_identifier: bool) -> Node {
        self.create_identifier_with_diagnostic(is_identifier, None, None)
    }

    // Go: parser/parser.go:5900 createIdentifierWithDiagnostic
    pub fn create_identifier_with_diagnostic(
        &mut self,
        is_identifier: bool,
        diagnostic_message: Option<&'static Message>,
        private_identifier_diagnostic_message: Option<&'static Message>,
    ) -> Node {
        if is_identifier {
            let pos = if self.scanner.has_preceding_js_doc_leading_asterisks() {
                self.scanner.token_start()
            } else {
                self.node_pos()
            };
            let text = self.scanner.token_value();
            self.next_token_without_check();
            let node = self.new_identifier(text);
            return self.finish_node(node, pos);
        }
        if self.token == SyntaxKind::PrivateIdentifier {
            if let Some(message) = private_identifier_diagnostic_message {
                self.parse_error_at_current_token(message, args![]);
            } else {
                self.parse_error_at_current_token(
                    diag::Private_identifiers_are_not_allowed_outside_class_bodies,
                    args![],
                );
            }
            return self.create_identifier(true /*isIdentifier*/);
        }
        // Only for end of file because the error gets reported incorrectly on embedded script tags.
        let report_at_current_position = self.token == SyntaxKind::EndOfFile;
        if let Some(message) = diagnostic_message {
            if report_at_current_position {
                let pos = self.scanner.token_full_start();
                self.parse_error_at(pos, pos, message, args![]);
            } else {
                self.parse_error_at_current_token(message, args![]);
            }
        } else if is_reserved_word(self.token) {
            let token_text = self.scanner.token_text().to_string();
            if report_at_current_position {
                let pos = self.scanner.token_full_start();
                self.parse_error_at(
                    pos,
                    pos,
                    diag::Identifier_expected_0_is_a_reserved_word_that_cannot_be_used_here,
                    args![token_text],
                );
            } else {
                self.parse_error_at_current_token(
                    diag::Identifier_expected_0_is_a_reserved_word_that_cannot_be_used_here,
                    args![token_text],
                );
            }
        } else if report_at_current_position {
            let pos = self.scanner.token_full_start();
            self.parse_error_at(pos, pos, diag::Identifier_expected, args![]);
        } else {
            self.parse_error_at_current_token(diag::Identifier_expected, args![]);
        }
        self.create_missing_identifier()
    }
}
