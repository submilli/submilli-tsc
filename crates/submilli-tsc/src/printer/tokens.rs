//! Emits tokens, literals and names.

use crate::gostd::debug::kind_string;
use crate::prelude::*;

impl<'a> Printer<'a> {
    //
    // Tokens/Keywords
    //

    // Go: printer/printer.go:923 writeTokenText
    pub(crate) fn write_token_text(
        &mut self,
        token: SyntaxKind,
        write_kind: WriteKind,
        pos: i32,
    ) -> i32 {
        // !!! emit leading and trailing comments
        // !!! emit leading and trailing source maps
        let token_string = token_to_string(token);
        self.write_as(token_string, write_kind);
        if position_is_synthesized(pos) {
            pos
        } else {
            pos + token_string.len() as i32
        }
    }

    // Go: printer/printer.go:935 emitToken
    pub(crate) fn emit_token(
        &mut self,
        token: SyntaxKind,
        pos: i32,
        write_kind: WriteKind,
        context_node: Node,
    ) -> i32 {
        self.emit_token_ex(token, pos, write_kind, context_node, TokenEmitFlags::NONE)
    }

    // Go: printer/printer.go:939 emitTokenEx
    pub(crate) fn emit_token_ex(
        &mut self,
        token: SyntaxKind,
        pos: i32,
        write_kind: WriteKind,
        context_node: Node,
        flags: TokenEmitFlags,
    ) -> i32 {
        let (state, pos) = self.enter_token(token, pos, context_node, flags);
        let pos = self.write_token_text(token, write_kind, pos);
        self.exit_token(token, pos, context_node, state);
        pos
    }

    // Go: printer/printer.go:946 emitKeywordNode
    pub(crate) fn emit_keyword_node(&mut self, node: Node) {
        self.emit_keyword_node_ex(node, TokenEmitFlags::NONE);
    }

    // Go: printer/printer.go:950 emitKeywordNodeEx
    pub(crate) fn emit_keyword_node_ex(&mut self, node: Node, flags: TokenEmitFlags) {
        if node.is_nil() {
            return;
        }

        let state = self.enter_token_node(node, flags);
        // PERF: printfast1. Go `writeTokenText(node.Kind, WriteKindKeyword,
        // node.Pos())` and drops the result, the only use of the position.
        // A factory node reads its position in the synthetic arena, so the
        // port writes the token text with no position read.
        self.write_as(token_to_string(node.kind(self.ast)), WriteKind::KEYWORD);
        self.exit_token_node(node, state);
    }

    // Go: printer/printer.go:960 emitPunctuationNode
    pub(crate) fn emit_punctuation_node(&mut self, node: Node) {
        self.emit_punctuation_node_ex(node, TokenEmitFlags::NONE);
    }

    // Go: printer/printer.go:964 emitPunctuationNodeEx
    pub(crate) fn emit_punctuation_node_ex(&mut self, node: Node, flags: TokenEmitFlags) {
        if node.is_nil() {
            return;
        }

        let state = self.enter_token_node(node, flags);
        self.write_token_text(
            node.kind(self.ast),
            WriteKind::PUNCTUATION,
            node.pos(self.ast),
        );
        self.exit_token_node(node, state);
    }

    // Go: printer/printer.go:974 emitTokenNode
    pub(crate) fn emit_token_node(&mut self, node: Node) {
        self.emit_token_node_ex(node, TokenEmitFlags::NONE);
    }

    // Go: printer/printer.go:978 emitTokenNodeEx
    pub(crate) fn emit_token_node_ex(&mut self, node: Node, flags: TokenEmitFlags) {
        if node.is_nil() {
            return;
        }

        if is_keyword_kind(node.kind(self.ast)) {
            self.emit_keyword_node_ex(node, flags);
        } else if is_punctuation_kind(node.kind(self.ast)) {
            self.emit_punctuation_node_ex(node, flags);
        } else {
            panic!("unexpected TokenNode: {}", kind_string(node.kind(self.ast)));
        }
    }

    //
    // Literals
    //

    // Go: printer/printer.go:1007 emitLiteral
    // Emits literals of the following kinds
    //
    //	SyntaxKindNumericLiteral
    //	SyntaxKindBigIntLiteral
    //	SyntaxKindStringLiteral
    //	SyntaxKindNoSubstitutionTemplateLiteral
    //	SyntaxKindRegularExpressionLiteral
    //	SyntaxKindTemplateHead
    //	SyntaxKindTemplateMiddle
    //	SyntaxKindTemplateTail
    pub(crate) fn emit_literal(&mut self, node: Node, flags: GetLiteralTextFlags) {
        let mut flags = flags;
        // Add NeverAsciiEscape flag if the printer option is set
        if self.options.never_ascii_escape {
            flags |= GetLiteralTextFlags::NEVER_ASCII_ESCAPE;
        }
        if self.options.terminate_unterminated_literals {
            flags |= GetLiteralTextFlags::TERMINATE_UNTERMINATED_LITERALS;
        }

        let text = self.get_literal_text_of_node_cow(node, Node::NIL /*sourceFile*/, flags);

        // !!! Printer option to control source map emit, which causes us to use a different write method on the
        // emit text writer:

        ////if (
        ////	(printerOptions.sourceMap || printerOptions.inlineSourceMap)
        ////	&& (node.kind === SyntaxKindStringLiteral || isTemplateLiteralKind(node.kind))
        ////) {
        ////	writeLiteral(text);
        ////} else {

        // Quick info expects all literals to be called with writeStringLiteral, as there's no specific type for
        // numberLiterals
        self.writer().write_string_literal(&text);

        // }
    }

    // Go: printer/printer.go:1035 emitNumericLiteral
    pub(crate) fn emit_numeric_literal(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_literal(node, GetLiteralTextFlags::NONE);
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:1041 emitBigIntLiteral
    pub(crate) fn emit_big_int_literal(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_literal(node, GetLiteralTextFlags::NONE); // TODO: Preserve numeric literal separators after Strada migration
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:1047 emitStringLiteral
    pub(crate) fn emit_string_literal(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_literal(node, GetLiteralTextFlags::NONE);
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:1053 emitNoSubstitutionTemplateLiteral
    pub(crate) fn emit_no_substitution_template_literal(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_literal(node, GetLiteralTextFlags::NONE);
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:1059 emitRegularExpressionLiteral
    pub(crate) fn emit_regular_expression_literal(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_literal(node, GetLiteralTextFlags::NONE);
        self.exit_node(node, state);
    }

    //
    // Pseudo-literals
    //

    // Go: printer/printer.go:1069 emitTemplateHead
    pub(crate) fn emit_template_head(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_literal(node, GetLiteralTextFlags::NONE);
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:1075 emitTemplateMiddle
    pub(crate) fn emit_template_middle(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_literal(node, GetLiteralTextFlags::NONE);
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:1081 emitTemplateTail
    pub(crate) fn emit_template_tail(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_literal(node, GetLiteralTextFlags::NONE);
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:1087 emitTemplateMiddleTail
    pub(crate) fn emit_template_middle_tail(&mut self, node: Node) {
        match node.kind(self.ast) {
            SyntaxKind::TemplateMiddle => self.emit_template_middle(node),
            SyntaxKind::TemplateTail => self.emit_template_tail(node),
            _ => {}
        }
    }

    //
    // Snippet Elements
    //

    // Go: printer/printer.go:1100 emitSnippetNode
    pub(crate) fn emit_snippet_node(&mut self, node: Node, snippet_element: &SnippetElement) {
        match snippet_element.kind {
            SnippetKind::TAB_STOP => self.emit_tab_stop(node, snippet_element),
            kind => panic!("Unhandled snippet element kind: {}", kind.0),
        }
    }

    // Go: printer/printer.go:1109 emitTabStop
    pub(crate) fn emit_tab_stop(&mut self, node: Node, snippet_element: &SnippetElement) {
        debug_assert!(
            node.kind(self.ast) == SyntaxKind::EmptyStatement,
            "Snippet tab stops can only be emitted on empty statements"
        );
        self.writer()
            .raw_write(&format!("${}", snippet_element.order));
    }

    //
    // Names
    //

    // Go: printer/printer.go:1118 emitIdentifierText
    pub(crate) fn emit_identifier_text(&mut self, node: Node) {
        // PERF: printfast1. Go evaluates `GetSourceFileOfNode` for its
        // `debug.Assert` in every build. It only reads, so a release build
        // skips the parent walk.
        debug_assert!({
            let f = get_source_file_of_node(self.ast, node);
            f.is_nil()
                || self.current_source_file.is_nil()
                || source_file_file_name(self.ast, f)
                    == source_file_file_name(self.ast, self.current_source_file)
        });
        if is_synthetic_node(node) && self.write_factory_name_text(node) {
            return;
        }
        let text = self.get_text_of_node_cow(node, false /*includeTrivia*/);

        let symbol = self
            .id_to_symbol
            .as_ref()
            .and_then(|id_to_symbol| id_to_symbol.get(&node).copied());
        if let Some(symbol) = symbol {
            self.write_symbol(&text, symbol);
            return;
        }
        self.write(&text);
    }

    /// `emitIdentifierText` of factory name `node` when Go `getTextOfNode`
    /// (printer.go:230) gives `node.Text()`: the name has no auto-generate
    /// record and Go `canUseSourceFile` is false. Writes the text of its
    /// node data. False, with nothing written, in any other case.
    // PERF: printfast1. `Node::text` of a factory name interns the text of
    // its node data at each read (`scoped_node_text`). Go reads a field.
    // Type text (`typeToString`) prints its names here.
    // PORT: the tests are the ones of the Identifier arm of
    // `get_text_of_node_worker` (`has_auto_generate_info`,
    // `can_use_source_file`), so the two cannot differ.
    fn write_factory_name_text(&mut self, node: Node) -> bool {
        if !matches!(
            node.kind(self.ast),
            SyntaxKind::Identifier | SyntaxKind::PrivateIdentifier
        ) || self.emit_context.has_auto_generate_info(node)
            || can_use_source_file(self.ast, self.current_source_file, node)
        {
            return false;
        }
        let symbol = self
            .id_to_symbol
            .as_ref()
            .and_then(|id_to_symbol| id_to_symbol.get(&node).copied());
        with_ast_data(self.ast, node, |data| {
            let text = match data {
                crate::astdata::NodeData::Identifier(d) => d.text.as_str(),
                crate::astdata::NodeData::PrivateIdentifier(d) => d.text.as_str(),
                _ => return false,
            };
            // `Node::text` of an empty data text reads the store name.
            if text.is_empty() {
                return false;
            }
            match symbol {
                Some(symbol) => self.write_symbol(text, symbol),
                None => self.write(text),
            }
            true
        })
    }

    // Go: printer/printer.go:1132 emitIdentifierName
    pub(crate) fn emit_identifier_name(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_identifier_text(node);
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:1138 emitIdentifierNameNode
    pub(crate) fn emit_identifier_name_node(&mut self, node: Node) {
        if node.is_nil() {
            return;
        }
        self.emit_identifier_name(node);
    }

    // Go: printer/printer.go:1145 getUniqueHelperName
    pub(crate) fn get_unique_helper_name(&mut self, name: &str) -> Node {
        let helper_name = self
            .unique_helper_names
            .as_ref()
            .and_then(|names| names.get(name).copied())
            .unwrap_or(Node::NIL);
        if helper_name.is_nil() {
            let helper_name = self.emit_context.factory.new_unique_name_ex(
                name,
                AutoGenerateOptions {
                    flags: GeneratedIdentifierFlags::FILE_LEVEL
                        | GeneratedIdentifierFlags::OPTIMISTIC,
                    ..Default::default()
                },
            );
            self.generate_name(helper_name);
            // PORT: Go writes to a nil map would panic; callers only reach
            // here with a non-nil map.
            self.unique_helper_names
                .as_mut()
                .expect("assignment to entry in nil map")
                .insert(name.to_string(), helper_name);
            return helper_name;
        }
        self.emit_context.factory.clone_node(helper_name)
    }

    // Go: printer/printer.go:1156 emitIdentifierReference
    pub(crate) fn emit_identifier_reference(&mut self, node: Node) {
        let mut node = node;
        if (self.external_helpers_module_name.is_some() || self.unique_helper_names.is_some())
            && self
                .emit_context
                .emit_flags(node)
                .intersects(EmitFlags::HELPER_NAME)
        {
            if self.external_helpers_module_name.is_some() {
                // Substitute `__helper` with `tslib_1.__helper`
                let factory = &self.emit_context.factory;
                let helper = factory.new_property_access_expression(
                    factory.clone_node(self.external_helpers_module_name),
                    Node::NIL, /*questionDotToken*/
                    factory.clone_node(node),
                    NodeFlags::NONE,
                );
                self.emit_context
                    .assign_comment_and_source_map_ranges(helper, node);
                self.emit_property_access_expression(helper);
                return;
            }
            if self.unique_helper_names.is_some() {
                // Substitute `__helper` with `__helper_1` if there is a conflict in an ES module.
                let helper_name = self.get_unique_helper_name(node.text(self.ast));
                self.emit_context
                    .assign_comment_and_source_map_ranges(helper_name, node);
                node = helper_name;
            }
        }

        let state = self.enter_node(node);
        self.emit_identifier_text(node);
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:1184 emitBindingIdentifier
    pub(crate) fn emit_binding_identifier(&mut self, node: Node) {
        let mut node = node;
        if self.unique_helper_names.is_some()
            && self
                .emit_context
                .emit_flags(node)
                .intersects(EmitFlags::HELPER_NAME)
        {
            // Substitute `__helper` with `__helper_1` if there is a conflict in an ES module.
            let helper_name = self.get_unique_helper_name(node.text(self.ast));
            self.emit_context
                .assign_comment_and_source_map_ranges(helper_name, node);
            node = helper_name;
        }

        let state = self.enter_node(node);
        self.emit_identifier_text(node);
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:1198 emitLabelIdentifier
    pub(crate) fn emit_label_identifier(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_identifier_text(node);
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:1204 emitPrivateIdentifier
    pub(crate) fn emit_private_identifier(&mut self, node: Node) {
        let state = self.enter_node(node);
        let text = self.get_text_of_node_cow(node, false /*includeTrivia*/);
        self.write(&text);
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:1210 emitQualifiedName
    pub(crate) fn emit_qualified_name(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_entity_name(node.left(self.ast));
        self.write_punctuation(".");
        self.emit_member_name(node.right(self.ast));
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:1218 emitComputedPropertyName
    pub(crate) fn emit_computed_property_name(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.write_punctuation("[");
        self.emit_expression(
            node.expression(self.ast),
            OperatorPrecedence::DISALLOW_COMMA,
        );
        self.write_punctuation("]");
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:1226 emitEntityName
    pub(crate) fn emit_entity_name(&mut self, node: Node) {
        match node.kind(self.ast) {
            SyntaxKind::Identifier => self.emit_identifier_reference(node),
            SyntaxKind::QualifiedName => self.emit_qualified_name(node),
            SyntaxKind::PropertyAccessExpression => {
                // TypeQuery nodes may have PropertyAccessExpression as exprName (e.g. typeof foo.x).
                // TS's emitter handles this via generic emit(); we dispatch to expression emitter here.
                self.emit_expression(node, OperatorPrecedence::DISALLOW_COMMA);
            }
            kind => panic!("unexpected EntityName: {}", kind_string(kind)),
        }
    }

    // Go: printer/printer.go:1241 emitBindingName
    pub(crate) fn emit_binding_name(&mut self, node: Node) {
        if node.is_nil() {
            return;
        }

        match node.kind(self.ast) {
            SyntaxKind::Identifier => self.emit_binding_identifier(node),
            SyntaxKind::ObjectBindingPattern => self.emit_object_binding_pattern(node),
            SyntaxKind::ArrayBindingPattern => self.emit_array_binding_pattern(node),
            kind => panic!("unexpected BindingName: {}", kind_string(kind)),
        }
    }

    // Go: printer/printer.go:1258 emitPropertyName
    pub(crate) fn emit_property_name(&mut self, node: Node) {
        if node.is_nil() {
            return;
        }

        let saved_write_kind = self.write_kind;
        self.write_kind = WriteKind::PROPERTY;

        match node.kind(self.ast) {
            SyntaxKind::Identifier => self.emit_identifier_name(node),
            SyntaxKind::PrivateIdentifier => self.emit_private_identifier(node),
            SyntaxKind::StringLiteral => self.emit_string_literal(node),
            SyntaxKind::NoSubstitutionTemplateLiteral => {
                self.emit_no_substitution_template_literal(node)
            }
            SyntaxKind::NumericLiteral => self.emit_numeric_literal(node),
            SyntaxKind::BigIntLiteral => self.emit_big_int_literal(node),
            SyntaxKind::ComputedPropertyName => self.emit_computed_property_name(node),
            kind => panic!("unexpected PropertyName: {}", kind_string(kind)),
        }

        self.write_kind = saved_write_kind;
    }

    // Go: printer/printer.go:1288 emitMemberName
    pub(crate) fn emit_member_name(&mut self, node: Node) {
        if node.is_nil() {
            return;
        }

        match node.kind(self.ast) {
            SyntaxKind::Identifier => self.emit_identifier_name(node),
            SyntaxKind::PrivateIdentifier => self.emit_private_identifier(node),
            kind => panic!("unexpected MemberName: {}", kind_string(kind)),
        }
    }

    // Go: printer/printer.go:1303 emitModuleName
    pub(crate) fn emit_module_name(&mut self, node: Node) {
        if node.is_nil() {
            return;
        }

        match node.kind(self.ast) {
            SyntaxKind::Identifier => self.emit_binding_identifier(node),
            SyntaxKind::StringLiteral => self.emit_string_literal(node),
            kind => panic!("unexpected ModuleName: {}", kind_string(kind)),
        }
    }

    // Go: printer/printer.go:1318 emitModuleExportName
    pub(crate) fn emit_module_export_name(&mut self, node: Node) {
        if node.is_nil() {
            return;
        }

        match node.kind(self.ast) {
            SyntaxKind::Identifier => self.emit_identifier_name(node),
            SyntaxKind::StringLiteral => self.emit_string_literal(node),
            kind => panic!("unexpected ModuleExportName: {}", kind_string(kind)),
        }
    }

    // Go: printer/printer.go:1333 emitImportAttributeName
    pub(crate) fn emit_import_attribute_name(&mut self, node: Node) {
        match node.kind(self.ast) {
            SyntaxKind::Identifier => self.emit_identifier_name(node),
            SyntaxKind::StringLiteral => self.emit_string_literal(node),
            kind => panic!("unexpected ImportAttributeName: {}", kind_string(kind)),
        }
    }

    // Go: printer/printer.go:1344 emitNestedModuleName
    pub(crate) fn emit_nested_module_name(&mut self, node: Node) {
        if node.is_nil() {
            return;
        }

        match node.kind(self.ast) {
            SyntaxKind::Identifier => self.emit_identifier_name(node),
            SyntaxKind::StringLiteral => self.emit_string_literal(node),
            kind => panic!("unexpected ModuleName: {}", kind_string(kind)),
        }
    }
}

// PORT: Go compares `*ast.NodeList` pointers. Two handles name the same list
// when both are nil, or both point at the same list in the same file.
pub(crate) fn same_node_list(ast: &Ast, a: NodeList, b: NodeList) -> bool {
    match (a.list_ptr(ast), b.list_ptr(ast)) {
        (None, None) => true,
        (Some(x), Some(y)) => a.file() == b.file() && x == y,
        _ => false,
    }
}

// Go: stringutil/util.go:87 SplitLines
// PORT: the stringutil package has no port yet; this private copy serves writeLines.
pub(crate) fn split_lines(text: &str) -> Vec<&str> {
    let bytes = text.as_bytes();
    let mut lines = Vec::with_capacity(text.matches('\n').count() + 1); // preallocate
    let mut start = 0;
    let mut pos = 0;
    while pos < bytes.len() {
        match bytes[pos] {
            b'\r' => {
                if pos + 1 < bytes.len() && bytes[pos + 1] == b'\n' {
                    lines.push(&text[start..pos]);
                    pos += 2;
                    start = pos;
                    continue;
                }
                // fallthrough
                lines.push(&text[start..pos]);
                pos += 1;
                start = pos;
                continue;
            }
            b'\n' => {
                lines.push(&text[start..pos]);
                pos += 1;
                start = pos;
                continue;
            }
            _ => {}
        }
        pos += 1;
    }
    if start < bytes.len() {
        lines.push(&text[start..]);
    }
    lines
}

// Go: stringutil/util.go:115 GuessIndentation
// PORT: the stringutil package has no port yet; this private copy serves writeLines.
pub(crate) fn guess_indentation(lines: &[&str]) -> usize {
    const MAX_SMI_X86: usize = 0x3fff_ffff;
    let mut indentation = MAX_SMI_X86;
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let mut i = 0;
        while i < line.len() && i < indentation {
            let Some(ch) = line[i..].chars().next() else {
                break;
            };
            if !is_white_space_like(ch) {
                break;
            }
            i += ch.len_utf8();
        }
        if i < indentation {
            indentation = i;
        }
        if indentation == 0 {
            return 0;
        }
    }
    if indentation == MAX_SMI_X86 {
        return 0;
    }
    indentation
}
