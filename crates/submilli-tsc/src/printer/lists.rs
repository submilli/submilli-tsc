//! Emits lists of nodes, and the node and token enter and exit hooks.

use crate::flags_macros::go_enum;
use crate::flags_macros::go_flags;
use crate::prelude::*;

// Go: scanner/scanner.go:2799 GetLeadingCommentRanges

impl<'a> Printer<'a> {
    // Go: scanner/scanner.go:2799 GetLeadingCommentRanges
    pub(crate) fn get_leading_comment_ranges(&self, text: &str, pos: i32) -> Vec<CommentRange> {
        crate::frontend::scanner::get_leading_comment_ranges(
            self.emit_context.factory().as_node_factory(),
            text,
            pos,
        )
    }

    // Go: scanner/scanner.go:2814 iterateCommentRanges (an iter.Seq in Go). The
    // hot printer paths take each range through a callback: no Vec is returned by
    // value (effectemit1).
    #[inline]
    pub(crate) fn for_each_leading_comment_range(
        &self,
        text: &str,
        pos: i32,
        yield_: impl FnMut(CommentRange) -> bool,
    ) {
        crate::frontend::scanner::for_each_comment_range(
            self.emit_context.factory().as_node_factory(),
            text,
            pos,
            false,
            yield_,
        );
    }

    #[inline]
    pub(crate) fn for_each_trailing_comment_range(
        &self,
        text: &str,
        pos: i32,
        yield_: impl FnMut(CommentRange) -> bool,
    ) {
        crate::frontend::scanner::for_each_comment_range(
            self.emit_context.factory().as_node_factory(),
            text,
            pos,
            true,
            yield_,
        );
    }

    // PORT: shorthand for Go `p.writer` method calls. Panics on a nil writer,
    // like Go.
    pub(crate) fn writer_mut(&self) -> std::cell::RefMut<'_, dyn EmitTextWriter> {
        self.writer.as_ref().expect("nil writer").borrow_mut()
    }

    //
    // Lists
    //

    // Go: printer/printer.go:4726 emitList
    pub(crate) fn emit_list(
        &mut self,
        emit: fn(&mut Printer<'a>, Node),
        parent_node: Node,
        children: NodeList,
        mut format: ListFormat,
    ) {
        if self.should_emit_on_multiple_lines(parent_node) {
            format |= ListFormat::PREFER_NEW_LINE | ListFormat::INDENTED;
        }

        self.emit_list_range(
            emit,
            parent_node,
            children,
            format,
            -1, /*start*/
            -1, /*count*/
        );
    }

    // Go: printer/printer.go:4734 emitListRange
    pub(crate) fn emit_list_range(
        &mut self,
        emit: fn(&mut Printer<'a>, Node),
        parent_node: Node,
        children: NodeList,
        format: ListFormat,
        mut start: i32,
        mut count: i32,
    ) {
        let is_nil = children.is_nil();

        let mut length: i32 = 0;
        if !is_nil {
            length = children.nodes(self.ast).len() as i32;
        }

        if start < 0 {
            start = 0;
        }

        if count < 0 {
            count = length - start;
        }

        if is_nil && format.intersects(ListFormat::OPTIONAL_IF_NIL) {
            return;
        }

        let is_empty = is_nil || start >= length || count <= 0;
        if is_empty && format.intersects(ListFormat::OPTIONAL_IF_EMPTY) {
            if let Some(f) = &self.print_handlers.on_before_emit_node_list {
                f(children);
            }
            if let Some(f) = &self.print_handlers.on_after_emit_node_list {
                f(children);
            }
            return;
        }

        if format.intersects(ListFormat::BRACKETS_MASK) {
            self.write_punctuation(get_opening_bracket(format));
            if is_empty && !is_nil {
                self.emit_trailing_comments(children.pos(self.ast), CommentSeparator::BEFORE); // Emit comments within empty lists
            }
        }

        if let Some(f) = &self.print_handlers.on_before_emit_node_list {
            f(children);
        }

        if is_empty {
            // Write a line terminator if the parent node was multi-line
            if format.intersects(ListFormat::MULTI_LINE)
                && !(self.options.preserve_source_newlines
                    && (parent_node.is_nil()
                        || self.current_source_file.is_some()
                            && range_is_on_single_line(
                                self.ast,
                                parent_node.loc(self.ast),
                                self.current_source_file,
                            )))
            {
                self.write_line();
            } else if format.intersects(ListFormat::SPACE_BETWEEN_BRACES)
                && !format.intersects(ListFormat::NO_SPACE_IF_EMPTY)
            {
                self.write_space();
            }
        } else {
            let end = (start + count).min(length);

            // PERF: printfast1. Go slices `children.Nodes` and reads
            // `children.Loc`. A factory list gives its nodes and its range
            // in one arena read, not one read per node.
            let (nodes, children_loc) = match children.synthetic_list() {
                Some(list) => crate::ast::synthetic::synthetic_list_nodes_and_loc(self.ast, list),
                None => (children.nodes(self.ast).to_vec(), children.loc(self.ast)),
            };
            // Go `children.HasTrailingComma()` (ast.go:139) from the nodes
            // and range read above.
            let list_has_trailing_comma = nodes
                .last()
                .is_some_and(|last| last.end(self.ast) < children_loc.end());
            let has_trailing_comma =
                self.has_trailing_comma(parent_node, children, list_has_trailing_comma);
            self.emit_list_items(
                emit,
                parent_node,
                &nodes[start as usize..end as usize],
                format,
                has_trailing_comma,
                children_loc,
            );
        }

        if let Some(f) = &self.print_handlers.on_after_emit_node_list {
            f(children);
        }

        if format.intersects(ListFormat::BRACKETS_MASK) {
            if is_empty && !is_nil {
                self.emit_leading_comments(children.end(self.ast), false /*elided*/); // Emit comments within empty lists
            }
            self.write_punctuation(get_closing_bracket(format));
        }
    }

    // Go: printer/printer.go:4801 hasTrailingComma
    // PERF: printfast1. The caller passes Go `children.HasTrailingComma()`
    // (`list_has_trailing_comma`): `emit_list_range` has the nodes and range
    // of the list, so it needs no second read of a factory list.
    pub(crate) fn has_trailing_comma(
        &mut self,
        parent_node: Node,
        children: NodeList,
        list_has_trailing_comma: bool,
    ) -> bool {
        // NodeList.HasTrailingComma() is unreliable on transformed nodes as some nodes may have been removed. In the event
        // we believe we may need to emit a trailing comma, we must first look to the respective node list on the original
        // node first.
        if !list_has_trailing_comma {
            return false;
        }

        let original_parent = self.emit_context.most_original(parent_node);
        if original_parent == parent_node {
            // if this node is the original node, we can trust the result
            return true;
        }

        if original_parent.kind(self.ast) != parent_node.kind(self.ast) {
            // if the original node is some other kind of node, we cannot correlate the list
            return false;
        }

        // find the respective node list on the original parent
        let mut original_list = children;
        match original_parent.kind(self.ast) {
            SyntaxKind::ObjectLiteralExpression => {
                original_list = original_parent.property_list(self.ast);
            }
            SyntaxKind::ArrayLiteralExpression => {
                original_list = original_parent.element_list(self.ast);
            }
            SyntaxKind::CallExpression | SyntaxKind::NewExpression => {
                if children == parent_node.type_argument_list(self.ast) {
                    original_list = original_parent.type_argument_list(self.ast);
                } else if children == parent_node.argument_list(self.ast) {
                    original_list = original_parent.argument_list(self.ast);
                }
            }
            SyntaxKind::Constructor
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::GetAccessor
            | SyntaxKind::SetAccessor
            | SyntaxKind::FunctionDeclaration
            | SyntaxKind::FunctionExpression
            | SyntaxKind::ArrowFunction
            | SyntaxKind::FunctionType
            | SyntaxKind::ConstructorType
            | SyntaxKind::CallSignature
            | SyntaxKind::ConstructSignature => {
                if children == parent_node.type_parameter_list(self.ast) {
                    original_list = original_parent.type_parameter_list(self.ast);
                } else if children == parent_node.parameter_list(self.ast) {
                    original_list = original_parent.parameter_list(self.ast);
                }
            }
            SyntaxKind::ClassDeclaration
            | SyntaxKind::ClassExpression
            | SyntaxKind::InterfaceDeclaration
            | SyntaxKind::TypeAliasDeclaration => {
                if children == parent_node.type_parameter_list(self.ast) {
                    original_list = original_parent.type_parameter_list(self.ast);
                }
            }
            SyntaxKind::ObjectBindingPattern | SyntaxKind::ArrayBindingPattern => {
                if children == parent_node.element_list(self.ast) {
                    original_list = original_parent.element_list(self.ast);
                }
            }
            SyntaxKind::NamedImports | SyntaxKind::NamedExports => {
                original_list = original_parent.element_list(self.ast);
            }
            SyntaxKind::ImportAttributes => {
                // PORT: Go `AsImportAttributes().Attributes`. The accessor name
                // matches the one `signatures.rs` and `declarations.rs` use.
                original_list = original_parent.attribute_list(self.ast);
            }
            _ => {}
        }

        // if we have the original list, we can use it's result.
        if original_list.is_some() {
            return original_list.has_trailing_comma(self.ast);
        }

        false
    }

    // Go: printer/printer.go:4875 writeDelimiter
    pub(crate) fn write_delimiter(&mut self, format: ListFormat) {
        let delimiter = format & ListFormat::DELIMITERS_MASK;
        if delimiter == ListFormat::NONE {
            // no delimiter for this format
        } else if delimiter == ListFormat::COMMA_DELIMITED {
            self.write_punctuation(",");
        } else if delimiter == ListFormat::BAR_DELIMITED {
            self.write_space();
            self.write_punctuation("|");
        } else if delimiter == ListFormat::ASTERISK_DELIMITED {
            self.write_space();
            self.write_punctuation("*");
            self.write_space();
        } else if delimiter == ListFormat::AMPERSAND_DELIMITED {
            self.write_space();
            self.write_punctuation("&");
        }
    }

    // Emits a list without brackets or raising events.
    //
    // NOTE: You probably don't want to call this directly and should be using `emitList` instead.
    // Go: printer/printer.go:4897 emitListItems
    pub(crate) fn emit_list_items(
        &mut self,
        emit: fn(&mut Printer<'a>, Node),
        parent_node: Node,
        children: &[Node],
        format: ListFormat,
        has_trailing_comma: bool,
        children_text_range: TextRange,
    ) {
        // Write the opening line terminator or leading whitespace.
        let may_emit_intervening_comments = !format.intersects(ListFormat::NO_INTERVENING_COMMENTS);
        let mut should_emit_intervening_comments = may_emit_intervening_comments;

        let mut leading_line_terminator_count = 0;
        if !children.is_empty() {
            leading_line_terminator_count =
                self.get_leading_line_terminator_count(parent_node, children[0], format);
        }
        if leading_line_terminator_count > 0 {
            for _ in 0..leading_line_terminator_count {
                self.write_line();
            }
            should_emit_intervening_comments = false;
        } else if format.intersects(ListFormat::SPACE_BETWEEN_BRACES) {
            self.write_space();
        }

        // Increase the indent, if requested.
        if format.intersects(ListFormat::INDENTED) {
            self.increase_indent();
        }

        let parent_end = greatest_end(self.ast, -1, &[&parent_node]);

        // Emit each child.
        let mut previous_sibling = Node::NIL;
        // PERF: printfast1. `previous_sibling.End()`, read with its `Pos`
        // before its emit. Go reads its `Loc` again; a factory node reads
        // it in the synthetic arena. The printer moves no list node: a debug
        // build asserts that the emit kept the end.
        let mut previous_end = 0;
        let mut should_decrease_indent_after_emit = false;
        for &child in children {
            // Write the delimiter if this is not the first node.
            if format.intersects(ListFormat::ASTERISK_DELIMITED) {
                // always write JSDoc in the format "\n *"
                self.write_line();
                self.write_delimiter(format);
            } else if previous_sibling.is_some() {
                // i.e
                //      function commentedParameters(
                //          /* Parameter a */
                //          a
                //          /* End of parameter a */ -> this comment isn't considered to be trailing comment of parameter "a" due to newline
                //          ,
                if format.intersects(ListFormat::DELIMITERS_MASK) && previous_end != parent_end {
                    if !self.comments_disabled
                        && self.should_emit_trailing_comments(previous_sibling)
                    {
                        self.emit_leading_comments(previous_end, false /*elided*/);
                    }
                }

                self.write_delimiter(format);

                // Write either a line terminator or whitespace to separate the elements.
                let separating_line_terminator_count =
                    self.get_separating_line_terminator_count(previous_sibling, child, format);
                if separating_line_terminator_count > 0 {
                    // If a synthesized node in a single-line list starts on a new
                    // line, we should increase the indent.
                    if format & (ListFormat::LINES_MASK | ListFormat::INDENTED)
                        == ListFormat::SINGLE_LINE
                    {
                        self.increase_indent();
                        should_decrease_indent_after_emit = true;
                    }

                    if should_emit_intervening_comments
                        && format.intersects(ListFormat::DELIMITERS_MASK)
                        && !position_is_synthesized(child.pos(self.ast))
                        && self.should_emit_leading_comments(child)
                    {
                        let comment_range = self.emit_context.comment_range(child);
                        self.emit_trailing_comments_of_position(
                            comment_range.pos(),
                            format.intersects(ListFormat::SPACE_BETWEEN_SIBLINGS),
                            true, /*forceNoNewline*/
                        );
                    }

                    for _ in 0..separating_line_terminator_count {
                        self.write_line();
                    }

                    should_emit_intervening_comments = false;
                } else if format.intersects(ListFormat::SPACE_BETWEEN_SIBLINGS) {
                    self.write_space();
                }
            }

            // Emit this child.
            if should_emit_intervening_comments && self.should_emit_leading_comments(child) {
                let comment_range = self.emit_context.comment_range(child);
                self.emit_trailing_comments_of_position(
                    comment_range.pos(),
                    false, /*prefixSpace*/
                    false, /*forceNoNewline*/
                );
            } else {
                should_emit_intervening_comments = may_emit_intervening_comments;
            }

            let child_loc = child.loc(self.ast);
            self.next_list_element_pos = child_loc.pos();
            emit(self, child);
            debug_assert_eq!(
                child.end(self.ast),
                child_loc.end(),
                "the emit of a list child moved its end"
            );

            if should_decrease_indent_after_emit {
                self.decrease_indent();
                should_decrease_indent_after_emit = false;
            }

            previous_sibling = child;
            previous_end = child_loc.end();
        }

        // Write a trailing comma, if requested.
        let skip_trailing_comments =
            self.comments_disabled || !self.should_emit_trailing_comments(previous_sibling);
        let emit_trailing_comma = has_trailing_comma
            && format.intersects(ListFormat::ALLOW_TRAILING_COMMA)
            && format.intersects(ListFormat::COMMA_DELIMITED);
        if emit_trailing_comma {
            if previous_sibling.is_some() && !skip_trailing_comments {
                self.emit_token(
                    SyntaxKind::CommaToken,
                    previous_end,
                    WriteKind::PUNCTUATION,
                    previous_sibling,
                );
            } else {
                self.write_punctuation(",");
            }
        }

        // Emit any trailing comment of the last element in the list
        // i.e
        //       var array = [...
        //          2
        //          /* end of element 2 */
        //       ];
        if previous_sibling.is_some()
            && parent_end != previous_end
            && format.intersects(ListFormat::DELIMITERS_MASK)
            && !skip_trailing_comments
        {
            let comments_pos = if emit_trailing_comma && children_text_range.end() > 0 {
                children_text_range.end()
            } else {
                previous_end
            };
            self.emit_leading_comments(comments_pos, false /*elided*/);
        }

        // Decrease the indent, if requested.
        if format.intersects(ListFormat::INDENTED) {
            self.decrease_indent();
        }

        // Write the closing line terminator or closing whitespace.
        let last_child = children.last().copied().unwrap_or(Node::NIL);
        let closing_line_terminator_count = self.get_closing_line_terminator_count(
            parent_node,
            last_child,
            format,
            children_text_range,
        );
        if closing_line_terminator_count > 0 {
            for _ in 0..closing_line_terminator_count {
                self.write_line();
            }
        } else if format.intersects(ListFormat::SPACE_AFTER_LIST | ListFormat::SPACE_BETWEEN_BRACES)
        {
            self.write_space();
        }
    }

    //
    // Scoped operations
    //

    // Go: printer/printer.go:6155 enterNode
    pub(crate) fn enter_node(&mut self, node: Node) -> PrinterState {
        let mut state = PrinterState::default();

        if let Some(f) = &self.print_handlers.on_before_emit_node {
            f(node);
        }

        state.comment_state = self.emit_comments_before_node(node);
        state
    }

    // Go: printer/printer.go:6167 exitNode
    pub(crate) fn exit_node(&mut self, node: Node, previous_state: PrinterState) {
        self.emit_comments_after_node(node, previous_state.comment_state);

        if let Some(f) = &self.print_handlers.on_after_emit_node {
            f(node);
        }
    }

    // Go: printer/printer.go:6176 enterTokenNode
    pub(crate) fn enter_token_node(&mut self, node: Node, flags: TokenEmitFlags) -> PrinterState {
        let mut state = PrinterState::default();

        if let Some(f) = &self.print_handlers.on_before_emit_token {
            f(node);
        }

        if !flags.intersects(TokenEmitFlags::NO_COMMENTS) {
            state.comment_state = self.emit_comments_before_node(node);
        }
        state
    }

    // Go: printer/printer.go:6192 exitTokenNode
    pub(crate) fn exit_token_node(&mut self, node: Node, previous_state: PrinterState) {
        self.emit_comments_after_node(node, previous_state.comment_state);

        if let Some(f) = &self.print_handlers.on_after_emit_token {
            f(node);
        }
    }

    // Go: printer/printer.go:6211 enterToken
    pub(crate) fn enter_token(
        &mut self,
        token: SyntaxKind,
        pos: i32,
        context_node: Node,
        flags: TokenEmitFlags,
    ) -> (PrinterState, i32) {
        let mut state = PrinterState::default();
        let (comment_state, pos) = self.emit_comments_before_token(token, pos, context_node, flags);
        state.comment_state = comment_state;
        (state, pos)
    }

    // Go: printer/printer.go:6218 exitToken
    pub(crate) fn exit_token(
        &mut self,
        token: SyntaxKind,
        pos: i32,
        context_node: Node,
        previous_state: PrinterState,
    ) {
        self.emit_comments_after_token(token, pos, context_node, previous_state.comment_state);
    }
}

// Go: printer/printer.go:5515 formatSynthesizedComment
pub(crate) fn format_synthesized_comment(comment: &SynthesizedComment) -> String {
    if comment.kind == SyntaxKind::MultiLineCommentTrivia {
        return format!("/*{}*/", comment.text);
    }
    format!("//{}", comment.text)
}

// Go: printer/printer.go:5757 commentSeparator
go_enum!(CommentSeparator, u32 {
    NONE = 0; // commentSeparatorNone
    BEFORE = 1; // commentSeparatorBefore
    AFTER = 2; // commentSeparatorAfter
});

// Go: printer/printer.go:6201 tokenEmitFlags
go_flags!(TokenEmitFlags, u32 {
    NO_COMMENTS = 1 << 0; // tefNoComments
    INDENT_LEADING_COMMENTS = 1 << 1; // tefIndentLeadingComments
    NO_SOURCE_MAPS = 1 << 2; // tefNoSourceMaps

    NONE = 0; // tefNone
});

// Go: printer/printer.go:6223 ListFormat
go_flags!(ListFormat, i32 {
    NONE = 0; // LFNone

    // Line separators
    SINGLE_LINE = 0; // Prints the list on a single line (default).
    MULTI_LINE = 1 << 0; // Prints the list on multiple lines.
    PRESERVE_LINES = 1 << 1; // Prints the list using line preservation if possible.
    LINES_MASK = ListFormat::SINGLE_LINE.0 | ListFormat::MULTI_LINE.0 | ListFormat::PRESERVE_LINES.0;

    // Delimiters
    NOT_DELIMITED = 0; // There is no delimiter between list items (default).
    BAR_DELIMITED = 1 << 2; // Each list item is space-and-bar (" |") delimited.
    AMPERSAND_DELIMITED = 1 << 3; // Each list item is space-and-ampersand (" &") delimited.
    COMMA_DELIMITED = 1 << 4; // Each list item is comma (",") delimited.
    ASTERISK_DELIMITED = 1 << 5; // Each list item is asterisk ("\n *") delimited, used with JSDoc.
    DELIMITERS_MASK = ListFormat::BAR_DELIMITED.0 | ListFormat::AMPERSAND_DELIMITED.0 | ListFormat::COMMA_DELIMITED.0 | ListFormat::ASTERISK_DELIMITED.0;

    ALLOW_TRAILING_COMMA = 1 << 6; // Write a trailing comma (",") if present.

    // Whitespace
    INDENTED = 1 << 7; // The list should be indented.
    SPACE_BETWEEN_BRACES = 1 << 8; // Inserts a space after the opening brace and before the closing brace.
    SPACE_BETWEEN_SIBLINGS = 1 << 9; // Inserts a space between each sibling node.

    // Brackets/Braces
    BRACES = 1 << 10; // The list is surrounded by "{" and "}".
    PARENTHESIS = 1 << 11; // The list is surrounded by "(" and ")".
    ANGLE_BRACKETS = 1 << 12; // The list is surrounded by "<" and ">".
    SQUARE_BRACKETS = 1 << 13; // The list is surrounded by "[" and "]".
    BRACKETS_MASK = ListFormat::BRACES.0 | ListFormat::PARENTHESIS.0 | ListFormat::ANGLE_BRACKETS.0 | ListFormat::SQUARE_BRACKETS.0;

    OPTIONAL_IF_NIL = 1 << 14; // Do not emit brackets if the list is nil.
    OPTIONAL_IF_EMPTY = 1 << 15; // Do not emit brackets if the list is empty.
    OPTIONAL = ListFormat::OPTIONAL_IF_NIL.0 | ListFormat::OPTIONAL_IF_EMPTY.0;

    // Other
    PREFER_NEW_LINE = 1 << 16; // Prefer adding a LineTerminator between synthesized nodes.
    NO_TRAILING_NEW_LINE = 1 << 17; // Do not emit a trailing NewLine for a MultiLine list.
    NO_INTERVENING_COMMENTS = 1 << 18; // Do not emit comments between each node
    NO_SPACE_IF_EMPTY = 1 << 19; // If the literal is empty, do not add spaces between braces.
    SINGLE_ELEMENT = 1 << 20;
    SPACE_AFTER_LIST = 1 << 21; // Add space after list

    // Precomputed Formats
    MODIFIERS = ListFormat::SINGLE_LINE.0 | ListFormat::SPACE_BETWEEN_SIBLINGS.0 | ListFormat::NO_INTERVENING_COMMENTS.0 | ListFormat::SPACE_AFTER_LIST.0;
    HERITAGE_CLAUSES = ListFormat::SINGLE_LINE.0 | ListFormat::SPACE_BETWEEN_SIBLINGS.0;
    SINGLE_LINE_TYPE_LITERAL_MEMBERS = ListFormat::SINGLE_LINE.0 | ListFormat::SPACE_BETWEEN_BRACES.0 | ListFormat::SPACE_BETWEEN_SIBLINGS.0;
    MULTI_LINE_TYPE_LITERAL_MEMBERS = ListFormat::MULTI_LINE.0 | ListFormat::INDENTED.0 | ListFormat::OPTIONAL_IF_EMPTY.0;

    SINGLE_LINE_TUPLE_TYPE_ELEMENTS = ListFormat::COMMA_DELIMITED.0 | ListFormat::SPACE_BETWEEN_SIBLINGS.0 | ListFormat::SINGLE_LINE.0;
    MULTI_LINE_TUPLE_TYPE_ELEMENTS = ListFormat::COMMA_DELIMITED.0 | ListFormat::INDENTED.0 | ListFormat::SPACE_BETWEEN_SIBLINGS.0 | ListFormat::MULTI_LINE.0;
    UNION_TYPE_CONSTITUENTS = ListFormat::BAR_DELIMITED.0 | ListFormat::SPACE_BETWEEN_SIBLINGS.0 | ListFormat::SINGLE_LINE.0;
    INTERSECTION_TYPE_CONSTITUENTS = ListFormat::AMPERSAND_DELIMITED.0 | ListFormat::SPACE_BETWEEN_SIBLINGS.0 | ListFormat::SINGLE_LINE.0;
    OBJECT_BINDING_PATTERN_ELEMENTS = ListFormat::SINGLE_LINE.0 | ListFormat::ALLOW_TRAILING_COMMA.0 | ListFormat::SPACE_BETWEEN_BRACES.0 | ListFormat::COMMA_DELIMITED.0 | ListFormat::SPACE_BETWEEN_SIBLINGS.0 | ListFormat::NO_SPACE_IF_EMPTY.0;
    ARRAY_BINDING_PATTERN_ELEMENTS = ListFormat::SINGLE_LINE.0 | ListFormat::ALLOW_TRAILING_COMMA.0 | ListFormat::COMMA_DELIMITED.0 | ListFormat::SPACE_BETWEEN_SIBLINGS.0 | ListFormat::NO_SPACE_IF_EMPTY.0;
    OBJECT_LITERAL_EXPRESSION_PROPERTIES = ListFormat::PRESERVE_LINES.0 | ListFormat::COMMA_DELIMITED.0 | ListFormat::SPACE_BETWEEN_SIBLINGS.0 | ListFormat::SPACE_BETWEEN_BRACES.0 | ListFormat::INDENTED.0 | ListFormat::BRACES.0 | ListFormat::NO_SPACE_IF_EMPTY.0;
    IMPORT_ATTRIBUTES = ListFormat::PRESERVE_LINES.0 | ListFormat::COMMA_DELIMITED.0 | ListFormat::SPACE_BETWEEN_SIBLINGS.0 | ListFormat::SPACE_BETWEEN_BRACES.0 | ListFormat::INDENTED.0 | ListFormat::BRACES.0 | ListFormat::NO_SPACE_IF_EMPTY.0;
    ARRAY_LITERAL_EXPRESSION_ELEMENTS = ListFormat::PRESERVE_LINES.0 | ListFormat::COMMA_DELIMITED.0 | ListFormat::SPACE_BETWEEN_SIBLINGS.0 | ListFormat::ALLOW_TRAILING_COMMA.0 | ListFormat::INDENTED.0 | ListFormat::SQUARE_BRACKETS.0;
    COMMA_LIST_ELEMENTS = ListFormat::COMMA_DELIMITED.0 | ListFormat::SPACE_BETWEEN_SIBLINGS.0 | ListFormat::SINGLE_LINE.0;
    CALL_EXPRESSION_ARGUMENTS = ListFormat::COMMA_DELIMITED.0 | ListFormat::SPACE_BETWEEN_SIBLINGS.0 | ListFormat::SINGLE_LINE.0 | ListFormat::PARENTHESIS.0;
    NEW_EXPRESSION_ARGUMENTS = ListFormat::COMMA_DELIMITED.0 | ListFormat::SPACE_BETWEEN_SIBLINGS.0 | ListFormat::SINGLE_LINE.0 | ListFormat::PARENTHESIS.0 | ListFormat::OPTIONAL_IF_NIL.0;
    TEMPLATE_EXPRESSION_SPANS = ListFormat::SINGLE_LINE.0 | ListFormat::NO_INTERVENING_COMMENTS.0;
    SINGLE_LINE_BLOCK_STATEMENTS = ListFormat::SPACE_BETWEEN_BRACES.0 | ListFormat::SPACE_BETWEEN_SIBLINGS.0 | ListFormat::SINGLE_LINE.0;
    MULTI_LINE_BLOCK_STATEMENTS = ListFormat::INDENTED.0 | ListFormat::MULTI_LINE.0;
    VARIABLE_DECLARATION_LIST = ListFormat::COMMA_DELIMITED.0 | ListFormat::SPACE_BETWEEN_SIBLINGS.0 | ListFormat::SINGLE_LINE.0;
    SINGLE_LINE_FUNCTION_BODY_STATEMENTS = ListFormat::SINGLE_LINE.0 | ListFormat::SPACE_BETWEEN_SIBLINGS.0 | ListFormat::SPACE_BETWEEN_BRACES.0;
    MULTI_LINE_FUNCTION_BODY_STATEMENTS = ListFormat::MULTI_LINE.0;
    CLASS_HERITAGE_CLAUSES = ListFormat::SINGLE_LINE.0;
    CLASS_MEMBERS = ListFormat::INDENTED.0 | ListFormat::MULTI_LINE.0;
    INTERFACE_MEMBERS = ListFormat::INDENTED.0 | ListFormat::MULTI_LINE.0;
    ENUM_MEMBERS = ListFormat::COMMA_DELIMITED.0 | ListFormat::INDENTED.0 | ListFormat::MULTI_LINE.0;
    CASE_BLOCK_CLAUSES = ListFormat::INDENTED.0 | ListFormat::MULTI_LINE.0;
    NAMED_IMPORTS_OR_EXPORTS_ELEMENTS = ListFormat::COMMA_DELIMITED.0 | ListFormat::SPACE_BETWEEN_SIBLINGS.0 | ListFormat::ALLOW_TRAILING_COMMA.0 | ListFormat::SINGLE_LINE.0 | ListFormat::SPACE_BETWEEN_BRACES.0 | ListFormat::NO_SPACE_IF_EMPTY.0;
    CASE_OR_DEFAULT_CLAUSE_STATEMENTS = ListFormat::INDENTED.0 | ListFormat::MULTI_LINE.0 | ListFormat::NO_TRAILING_NEW_LINE.0 | ListFormat::OPTIONAL_IF_EMPTY.0;
    HERITAGE_CLAUSE_TYPES = ListFormat::COMMA_DELIMITED.0 | ListFormat::SPACE_BETWEEN_SIBLINGS.0 | ListFormat::SINGLE_LINE.0;
    SOURCE_FILE_STATEMENTS = ListFormat::MULTI_LINE.0 | ListFormat::NO_TRAILING_NEW_LINE.0;
    DECORATORS = ListFormat::MULTI_LINE.0 | ListFormat::OPTIONAL.0 | ListFormat::SPACE_AFTER_LIST.0;
    TYPE_ARGUMENTS = ListFormat::COMMA_DELIMITED.0 | ListFormat::SPACE_BETWEEN_SIBLINGS.0 | ListFormat::SINGLE_LINE.0 | ListFormat::ANGLE_BRACKETS.0 | ListFormat::OPTIONAL.0;
    TYPE_PARAMETERS = ListFormat::COMMA_DELIMITED.0 | ListFormat::SPACE_BETWEEN_SIBLINGS.0 | ListFormat::SINGLE_LINE.0 | ListFormat::ANGLE_BRACKETS.0 | ListFormat::OPTIONAL.0;
    PARAMETERS = ListFormat::COMMA_DELIMITED.0 | ListFormat::SPACE_BETWEEN_SIBLINGS.0 | ListFormat::SINGLE_LINE.0 | ListFormat::PARENTHESIS.0;
    SINGLE_ARROW_PARAMETER = ListFormat::COMMA_DELIMITED.0 | ListFormat::SPACE_BETWEEN_SIBLINGS.0 | ListFormat::SINGLE_LINE.0;
    INDEX_SIGNATURE_PARAMETERS = ListFormat::COMMA_DELIMITED.0 | ListFormat::SPACE_BETWEEN_SIBLINGS.0 | ListFormat::SINGLE_LINE.0 | ListFormat::INDENTED.0 | ListFormat::SQUARE_BRACKETS.0;
    JS_DOC_COMMENT = ListFormat::MULTI_LINE.0 | ListFormat::ASTERISK_DELIMITED.0;
    IMPORT_CLAUSE_ENTRIES = ListFormat::IMPORT_ATTRIBUTES.0; // Deprecated: Use LFImportAttributes
});

// Go: printer/printer.go:6313 getOpeningBracket
pub(crate) fn get_opening_bracket(format: ListFormat) -> &'static str {
    let brackets = format & ListFormat::BRACKETS_MASK;
    if brackets == ListFormat::BRACES {
        "{"
    } else if brackets == ListFormat::PARENTHESIS {
        "("
    } else if brackets == ListFormat::ANGLE_BRACKETS {
        "<"
    } else if brackets == ListFormat::SQUARE_BRACKETS {
        "["
    } else {
        panic!("Unexpected bracket: {:?}", brackets)
    }
}

// Go: printer/printer.go:6328 getClosingBracket
pub(crate) fn get_closing_bracket(format: ListFormat) -> &'static str {
    let brackets = format & ListFormat::BRACKETS_MASK;
    if brackets == ListFormat::BRACES {
        "}"
    } else if brackets == ListFormat::PARENTHESIS {
        ")"
    } else if brackets == ListFormat::ANGLE_BRACKETS {
        ">"
    } else if brackets == ListFormat::SQUARE_BRACKETS {
        "]"
    } else {
        panic!("Unexpected bracket: {:?}", brackets)
    }
}
