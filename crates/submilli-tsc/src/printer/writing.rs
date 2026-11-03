//! Low-level writes, line terminators, and when comments and lines apply.

use crate::prelude::*;

impl<'a> Printer<'a> {
    // Go: printer/printer.go:282 writeAs
    pub(crate) fn write_as(&mut self, text: &str, write_kind: WriteKind) {
        match write_kind {
            WriteKind::NONE => self.writer().write(text),
            WriteKind::PARAMETER => self.write_parameter(text),
            WriteKind::KEYWORD => self.write_keyword(text),
            WriteKind::OPERATOR => self.write_operator(text),
            WriteKind::PROPERTY => self.write_property(text),
            WriteKind::PUNCTUATION => self.write_punctuation(text),
            WriteKind::STRING_LITERAL => self.writer().write_string_literal(text),
            WriteKind::COMMENT => self.write_comment(text),
            WriteKind::LITERAL => self.write_literal(text),
            _ => panic!("unexpected printer.WriteKind: {:?}", write_kind),
        }
    }

    // Go: printer/printer.go:307 write
    pub(crate) fn write(&mut self, text: &str) {
        self.write_as(text, self.write_kind);
    }

    // Go: printer/printer.go:311 setWriteKind
    pub(crate) fn set_write_kind(&mut self, kind: WriteKind) -> WriteKind {
        let previous = self.write_kind;
        self.write_kind = kind;
        previous
    }

    // Go: printer/printer.go:317 writeSymbol
    pub(crate) fn write_symbol(&mut self, text: &str, opt_symbol: SymbolId) {
        if opt_symbol.is_nil() {
            self.write(text);
        } else {
            self.writer().write_symbol(text, opt_symbol);
        }
    }

    // Go: printer/printer.go:325 writeLiteral
    pub(crate) fn write_literal(&mut self, text: &str) {
        self.writer().write_literal(text);
    }

    // Go: printer/printer.go:329 writePunctuation
    pub(crate) fn write_punctuation(&mut self, text: &str) {
        self.writer().write_punctuation(text);
    }

    // Go: printer/printer.go:333 writeOperator
    pub(crate) fn write_operator(&mut self, text: &str) {
        self.writer().write_operator(text);
    }

    // Go: printer/printer.go:337 writeKeyword
    pub(crate) fn write_keyword(&mut self, text: &str) {
        self.writer().write_keyword(text);
    }

    // Go: printer/printer.go:341 writeProperty
    pub(crate) fn write_property(&mut self, text: &str) {
        self.writer().write_property(text);
    }

    // Go: printer/printer.go:345 writeParameter
    pub(crate) fn write_parameter(&mut self, text: &str) {
        self.writer().write_parameter(text);
    }

    // Go: printer/printer.go:349 writeComment
    pub(crate) fn write_comment(&mut self, text: &str) {
        self.writer().write_comment(text);
    }

    // Go: printer/printer.go:353 writeSpace
    pub(crate) fn write_space(&mut self) {
        self.writer().write_space(" ");
    }

    // Go: printer/printer.go:357 writeLine
    pub(crate) fn write_line(&mut self) {
        self.writer().write_line();
    }

    // Go: printer/printer.go:361 writeLineRepeat
    pub(crate) fn write_line_repeat(&mut self, count: i32) {
        for _ in 0..count {
            self.write_line();
        }
    }

    // Go: printer/printer.go:367 writeLines
    pub(crate) fn write_lines(&mut self, text: &str) {
        let lines = split_lines(text);
        let indentation = guess_indentation(&lines);
        for line in lines {
            let mut line = line;
            if indentation > 0 {
                line = &line[indentation..];
            }
            if !line.is_empty() {
                self.write_line();
                self.write(line);
            }
        }
    }

    // Go: printer/printer.go:381 writeTrailingSemicolon
    pub(crate) fn write_trailing_semicolon(&mut self) {
        self.writer().write_trailing_semicolon(";");
    }

    // Go: printer/printer.go:385 increaseIndent
    pub(crate) fn increase_indent(&mut self) {
        self.writer().increase_indent();
    }

    // Go: printer/printer.go:389 decreaseIndent
    pub(crate) fn decrease_indent(&mut self) {
        self.writer().decrease_indent();
    }

    // Go: printer/printer.go:393 increaseIndentIf
    pub(crate) fn increase_indent_if(&mut self, indent_requested: bool) {
        if indent_requested {
            self.increase_indent();
        }
    }

    // Go: printer/printer.go:399 decreaseIndentIf
    pub(crate) fn decrease_indent_if(&mut self, indent_requested: bool) {
        if indent_requested {
            self.decrease_indent();
        }
    }

    // Go: printer/printer.go:405 writeLineOrSpace
    pub(crate) fn write_line_or_space(
        &mut self,
        parent_node: Node,
        prev_child_node: Node,
        next_child_node: Node,
    ) {
        if self.should_emit_on_single_line(parent_node) {
            self.write_space();
        } else if self.options.preserve_source_newlines {
            let lines = self.get_lines_between_nodes(parent_node, prev_child_node, next_child_node);
            if lines > 0 {
                self.write_line_repeat(lines);
            } else {
                self.write_space();
            }
        } else {
            self.write_line();
        }
    }

    // Go: printer/printer.go:420 writeLinesAndIndent
    pub(crate) fn write_lines_and_indent(
        &mut self,
        line_count: i32,
        write_space_if_not_indenting: bool,
    ) {
        if line_count > 0 {
            self.increase_indent();
            self.write_line_repeat(line_count);
        } else if write_space_if_not_indenting {
            self.write_space();
        }
    }

    // Go: printer/printer.go:429 writeLineSeparatorsAndIndentBefore
    pub(crate) fn write_line_separators_and_indent_before(
        &mut self,
        node: Node,
        parent: Node,
    ) -> bool {
        if self.options.preserve_source_newlines {
            let leading_newlines =
                self.get_leading_line_terminator_count(parent, node, ListFormat::NONE);
            if leading_newlines > 0 {
                self.write_lines_and_indent(
                    leading_newlines,
                    false, /*writeSpaceIfNotIndenting*/
                );
                return true;
            }
        }
        false
    }

    // Go: printer/printer.go:440 writeLineSeparatorsAfter
    pub(crate) fn write_line_separators_after(&mut self, node: Node, parent: Node) {
        if self.options.preserve_source_newlines {
            let trailing_newlines = self.get_closing_line_terminator_count(
                parent,
                node,
                ListFormat::NONE,
                TextRange::new(-1, -1), /*childrenTextRange*/
            );
            if trailing_newlines > 0 {
                self.write_line_repeat(trailing_newlines);
            }
        }
    }

    // Go: printer/printer.go:449 getLinesBetweenNodes
    pub(crate) fn get_lines_between_nodes(&self, parent: Node, node1: Node, node2: Node) -> i32 {
        if self.should_elide_indentation(parent) {
            return 0;
        }

        let parent = skip_synthesized_parentheses(self.ast, parent);
        let node1 = skip_synthesized_parentheses(self.ast, node1);
        let node2 = skip_synthesized_parentheses(self.ast, node2);

        // Always use a newline for synthesized code if the synthesizer desires it.
        if self.should_emit_on_new_line(node2, ListFormat::NONE) {
            return 1;
        }

        if self.current_source_file.is_some()
            && !node_is_synthesized(self.ast, parent)
            && !node_is_synthesized(self.ast, node1)
            && !node_is_synthesized(self.ast, node2)
        {
            let current_source_file = self.current_source_file;
            if self.options.preserve_source_newlines {
                return self.get_effective_lines(&|include_comments| {
                    get_lines_between_range_end_and_range_start(
                        self.ast,
                        node1.loc(self.ast),
                        node2.loc(self.ast),
                        current_source_file,
                        include_comments,
                    )
                });
            }
            return if range_end_is_on_same_line_as_range_start(
                self.ast,
                node1.loc(self.ast),
                node2.loc(self.ast),
                current_source_file,
            ) {
                0
            } else {
                1
            };
        }

        0
    }

    // Go: printer/printer.go:482 getEffectiveLines
    pub(crate) fn get_effective_lines(&self, get_line_difference: &dyn Fn(bool) -> i32) -> i32 {
        // If 'preserveSourceNewlines' is disabled, we should never call this function
        // because it could be more expensive than alternative approximations.
        if !self.options.preserve_source_newlines {
            panic!("Should not be called when preserveSourceNewlines is false");
        }
        // We start by measuring the line difference from a position to its adjacent comments,
        // so that this is counted as a one-line difference, not two:
        //
        //   node1;
        //   // NODE2 COMMENT
        //   node2;
        let lines = get_line_difference(true /*includeComments*/);
        if lines == 0 {
            // However, if the line difference considering comments was 0, we might have this:
            //
            //   node1; // NODE2 COMMENT
            //   node2;
            //
            // in which case we should be ignoring node2's comment, so this too is counted as
            // a one-line difference, not zero.
            return get_line_difference(false /*includeComments*/);
        }
        lines
    }

    // Go: printer/printer.go:508 getLeadingLineTerminatorCount
    pub(crate) fn get_leading_line_terminator_count(
        &self,
        parent_node: Node,
        first_child: Node,
        format: ListFormat,
    ) -> i32 {
        if format.intersects(ListFormat::PRESERVE_LINES) || self.options.preserve_source_newlines {
            if format.intersects(ListFormat::PREFER_NEW_LINE) {
                return 1;
            }

            if first_child.is_nil() {
                return if parent_node.is_nil()
                    || self.current_source_file.is_some()
                        && range_is_on_single_line(
                            self.ast,
                            parent_node.loc(self.ast),
                            self.current_source_file,
                        )
                {
                    0
                } else {
                    1
                };
            }
            if self.next_list_element_pos > 0
                && first_child.pos(self.ast) == self.next_list_element_pos
            {
                // If this child starts at the beginning of a list item in a parent list, its leading
                // line terminators have already been written as the separating line terminators of the
                // parent list. Example:
                //
                // class Foo {
                //   constructor() {}
                //   public foo() {}
                // }
                //
                // The outer list is the list of class members, with one line terminator between the
                // constructor and the method. The constructor is written, the separating line terminator
                // is written, and then we start emitting the method. Its modifiers ([public]) constitute an inner
                // list, so we look for its leading line terminators. If we didn't know that we had already
                // written a newline as part of the parent list, it would appear that we need to write a
                // leading newline to start the modifiers.
                return 0;
            }
            if self.current_source_file.is_some()
                && parent_node.is_some()
                && !position_is_synthesized(parent_node.pos(self.ast))
                && !node_is_synthesized(self.ast, first_child)
                && (first_child.parent(self.ast).is_nil()/*|| getOriginalNode(firstChild.Parent) == getOriginalNode(parentNode)*/)
            {
                let current_source_file = self.current_source_file;
                if self.options.preserve_source_newlines {
                    return self.get_effective_lines(&|include_comments| {
                        get_lines_between_position_and_preceding_non_whitespace_character(
                            self.ast,
                            first_child.pos(self.ast),
                            parent_node.pos(self.ast),
                            current_source_file,
                            include_comments,
                        )
                    });
                }
                return if range_start_positions_are_on_same_line(
                    self.ast,
                    parent_node.loc(self.ast),
                    first_child.loc(self.ast),
                    current_source_file,
                ) {
                    0
                } else {
                    1
                };
            }
            if self.should_emit_on_new_line(first_child, format) {
                return 1;
            }
        }
        if format.intersects(ListFormat::MULTI_LINE) {
            1
        } else {
            0
        }
    }

    // Go: printer/printer.go:564 getSeparatingLineTerminatorCount
    pub(crate) fn get_separating_line_terminator_count(
        &self,
        previous_node: Node,
        next_node: Node,
        format: ListFormat,
    ) -> i32 {
        if format.intersects(ListFormat::PRESERVE_LINES) || self.options.preserve_source_newlines {
            if previous_node.is_nil() || next_node.is_nil() {
                return 0;
            }
            if self.current_source_file.is_some()
                && !node_is_synthesized(self.ast, previous_node)
                && !node_is_synthesized(self.ast, next_node)
            {
                let current_source_file = self.current_source_file;
                if self.options.preserve_source_newlines
                    && sibling_node_positions_are_comparable(
                        self.ast,
                        &self.emit_context,
                        previous_node,
                        next_node,
                    )
                {
                    return self.get_effective_lines(&|include_comments| {
                        get_lines_between_range_end_and_range_start(
                            self.ast,
                            previous_node.loc(self.ast),
                            next_node.loc(self.ast),
                            current_source_file,
                            include_comments,
                        )
                    });
                } else if !self.options.preserve_source_newlines
                    && original_nodes_have_same_parent(
                        self.ast,
                        &self.emit_context,
                        previous_node,
                        next_node,
                    )
                {
                    // If `preserveSourceNewlines` is `false` we do not intend to preserve the effective lines between the
                    // previous and next node. Instead we naively check whether nodes are on separate lines within the
                    // same node parent. If so, we intend to preserve a single line terminator. This is less precise and
                    // expensive than checking with `preserveSourceNewlines` as above, but the goal is not to preserve the
                    // effective source lines between two sibling nodes.
                    return if range_end_is_on_same_line_as_range_start(
                        self.ast,
                        previous_node.loc(self.ast),
                        next_node.loc(self.ast),
                        current_source_file,
                    ) {
                        0
                    } else {
                        1
                    };
                }
                // If the two nodes are not comparable, add a line terminator based on the format that can indicate
                // whether new lines are preferred or not.
                return if format.intersects(ListFormat::PREFER_NEW_LINE) {
                    1
                } else {
                    0
                };
            } else if self.should_emit_on_new_line(previous_node, format)
                || self.should_emit_on_new_line(next_node, format)
            {
                return 1;
            }
        } else if self.should_emit_on_new_line(next_node, ListFormat::NONE) {
            return 1;
        }
        if format.intersects(ListFormat::MULTI_LINE) {
            1
        } else {
            0
        }
    }

    // Go: printer/printer.go:604 getClosingLineTerminatorCount
    pub(crate) fn get_closing_line_terminator_count(
        &self,
        parent_node: Node,
        last_child: Node,
        format: ListFormat,
        children_text_range: TextRange,
    ) -> i32 {
        if format.intersects(ListFormat::PRESERVE_LINES) || self.options.preserve_source_newlines {
            if format.intersects(ListFormat::PREFER_NEW_LINE) {
                return 1;
            }
            if last_child.is_nil() {
                return if parent_node.is_nil()
                    || self.current_source_file.is_some()
                        && range_is_on_single_line(
                            self.ast,
                            parent_node.loc(self.ast),
                            self.current_source_file,
                        )
                {
                    0
                } else {
                    1
                };
            }
            if self.current_source_file.is_some()
                && parent_node.is_some()
                && !position_is_synthesized(parent_node.pos(self.ast))
                && !node_is_synthesized(self.ast, last_child)
                && (last_child.parent(self.ast).is_nil()
                    || last_child.parent(self.ast) == parent_node)
            {
                let current_source_file = self.current_source_file;
                if self.options.preserve_source_newlines {
                    let end =
                        greatest_end(self.ast, last_child.end(self.ast), &[&children_text_range]);
                    return self.get_effective_lines(&|include_comments| {
                        get_lines_between_position_and_next_non_whitespace_character(
                            self.ast,
                            end,
                            parent_node.end(self.ast),
                            current_source_file,
                            include_comments,
                        )
                    });
                }
                return if range_end_positions_are_on_same_line(
                    self.ast,
                    parent_node.loc(self.ast),
                    last_child.loc(self.ast),
                    current_source_file,
                ) {
                    0
                } else {
                    1
                };
            }
            if self.should_emit_on_new_line(last_child, format) {
                return 1;
            }
        }
        if format.intersects(ListFormat::MULTI_LINE)
            && !format.intersects(ListFormat::NO_TRAILING_NEW_LINE)
        {
            return 1;
        }
        0
    }

    // Go: printer/printer.go:638 writeCommentRange
    pub(crate) fn write_comment_range(&mut self, comment: CommentRange) {
        if self.current_source_file.is_nil() {
            return;
        }

        let text = self.current_source_file_text();
        let line_map = self.current_line_map();
        self.write_comment_range_worker(&text, &line_map, comment.kind, comment.text_range);
    }

    // Go: printer/printer.go:648 writeCommentRangeWorker
    pub(crate) fn write_comment_range_worker(
        &mut self,
        text: &str,
        line_map: &[i32],
        kind: SyntaxKind,
        loc: TextRange,
    ) {
        if kind == SyntaxKind::MultiLineCommentTrivia {
            let indent_size = get_default_indent_size();
            let first_line = compute_line_of_position(line_map, loc.pos());
            let line_count = line_map.len() as i32;
            let mut first_comment_line_indent: i32 = -1;
            let mut pos = loc.pos();
            let mut current_line = first_line;
            while pos < loc.end() {
                let next_line_start: i32 = if current_line + 1 == line_count {
                    text.len() as i32 + 1
                } else {
                    line_map[(current_line + 1) as usize]
                };

                if pos != loc.pos() {
                    // If we are not emitting first line, we need to write the spaces to adjust the alignment
                    if first_comment_line_indent == -1 {
                        first_comment_line_indent =
                            calculate_indent(text, line_map[first_line as usize], loc.pos());
                    }

                    // These are number of spaces writer is going to write at current indent
                    let current_writer_indent_spacing = self.writer().get_indent() * indent_size;

                    // Number of spaces we want to be writing
                    // eg: Assume writer indent
                    // module m {
                    //         /* starts at character 9 this is line 1
                    //    * starts at character pos 4 line                        --1  = 8 - 8 + 3
                    //   More left indented comment */                            --2  = 8 - 8 + 2
                    //     class c { }
                    // }
                    // module m {
                    //     /* this is line 1 -- Assume current writer indent 8
                    //      * line                                                --3 = 8 - 4 + 5
                    //            More right indented comment */                  --4 = 8 - 4 + 11
                    //     class c { }
                    // }
                    let spaces_to_emit = current_writer_indent_spacing - first_comment_line_indent
                        + calculate_indent(text, pos, next_line_start);
                    if spaces_to_emit > 0 {
                        let mut number_of_single_spaces_to_emit = spaces_to_emit % indent_size;
                        let indent_size_space_string = get_indent_string(
                            (spaces_to_emit - number_of_single_spaces_to_emit) / indent_size,
                            indent_size,
                        );

                        // Write indent size string ( in eg 1: = "", 2: "" , 3: string with 8 spaces 4: string with 12 spaces
                        self.writer().raw_write(&indent_size_space_string);

                        // Emit the single spaces (in eg: 1: 3 spaces, 2: 2 spaces, 3: 1 space, 4: 3 spaces)
                        while number_of_single_spaces_to_emit > 0 {
                            self.writer().raw_write(" ");
                            number_of_single_spaces_to_emit -= 1;
                        }
                    } else {
                        // No spaces to emit write empty string
                        self.writer().raw_write("");
                    }
                }

                // Write the comment line text
                let mut end = loc.end().min(next_line_start);
                let mut scan = pos;
                while scan < end {
                    // Go: utf8.DecodeRuneInString(text[scan:end])
                    let Some(ch) = text[scan as usize..end as usize].chars().next() else {
                        break;
                    };
                    if is_line_break(ch) {
                        end = scan;
                        break;
                    }
                    scan += ch.len_utf8() as i32;
                }
                // PORT: Go `strings.TrimSpace` trims Unicode White_Space, as `str::trim` does.
                let current_line_text = text[pos as usize..end as usize].trim();
                if !current_line_text.is_empty() {
                    self.write_comment(current_line_text);
                    if end != loc.end() {
                        self.write_line();
                    }
                } else {
                    // Empty string - make sure we write empty line
                    self.writer().write_line_force(true);
                }

                pos = next_line_start;
                current_line += 1;
            }
        } else {
            // Single line comment of style //....
            self.write_comment(&text[loc.pos() as usize..loc.end() as usize]);
        }
    }

    //
    // Custom emit behavior stubs (i.e., from `EmitNode`, `EmitFlags`, etc.)
    //

    // Go: printer/printer.go:742 shouldEmitComments
    pub(crate) fn should_emit_comments(&self, node: Node) -> bool {
        !self.comments_disabled
            && self.current_source_file.is_some()
            && !is_source_file(self.ast, node)
    }

    // Go: printer/printer.go:748 shouldWriteComment
    pub(crate) fn should_write_comment(&self, comment: CommentRange) -> bool {
        !self.options.only_print_js_doc_style
            || self.current_source_file.is_some()
                && is_js_doc_like_text(&self.current_source_file_text(), comment)
            || self.current_source_file.is_some()
                && is_pinned_comment(&self.current_source_file_text(), comment)
    }

    // Go: printer/printer.go:754 shouldEmitIndented
    pub(crate) fn should_emit_indented(&self, node: Node) -> bool {
        self.emit_context
            .emit_flags(node)
            .intersects(EmitFlags::INDENTED)
    }

    // Go: printer/printer.go:758 shouldElideIndentation
    pub(crate) fn should_elide_indentation(&self, node: Node) -> bool {
        self.emit_context
            .emit_flags(node)
            .intersects(EmitFlags::NO_INDENTATION)
    }

    // Go: printer/printer.go:762 shouldEmitOnSingleLine
    pub(crate) fn should_emit_on_single_line(&self, node: Node) -> bool {
        self.emit_context
            .emit_flags(node)
            .intersects(EmitFlags::SINGLE_LINE)
    }

    // Go: printer/printer.go:766 shouldEmitOnMultipleLines
    pub(crate) fn should_emit_on_multiple_lines(&self, node: Node) -> bool {
        self.emit_context
            .emit_flags(node)
            .intersects(EmitFlags::MULTI_LINE)
    }

    // Go: printer/printer.go:770 shouldEmitBlockFunctionBodyOnSingleLine
    pub(crate) fn should_emit_block_function_body_on_single_line(&self, body: Node) -> bool {
        // We must emit a function body as a single-line body in the following case:
        // * The body has NodeEmitFlags.SingleLine specified.

        // We must emit a function body as a multi-line body in the following cases:
        // * The body is explicitly marked as multi-line.
        // * A non-synthesized body's start and end position are on different lines.
        // * Any statement in the body starts on a new line.

        if self.should_emit_on_single_line(body) {
            return true;
        }

        if body.multi_line(self.ast) {
            return false;
        }

        if !node_is_synthesized(self.ast, body)
            && self.current_source_file.is_some()
            && !range_is_on_single_line(self.ast, body.loc(self.ast), self.current_source_file)
        {
            return false;
        }

        let statements = body.statements(self.ast);
        if self.get_leading_line_terminator_count(
            body,
            statements.first().unwrap_or(Node::NIL),
            ListFormat::PRESERVE_LINES,
        ) > 0
            || self.get_closing_line_terminator_count(
                body,
                statements.last().unwrap_or(Node::NIL),
                ListFormat::PRESERVE_LINES,
                body.statement_list(self.ast).loc(self.ast),
            ) > 0
        {
            return false;
        }

        let mut previous_statement = Node::NIL;
        for statement in statements.iter() {
            if self.get_separating_line_terminator_count(
                previous_statement,
                statement,
                ListFormat::PRESERVE_LINES,
            ) > 0
            {
                return false;
            }

            previous_statement = statement;
        }

        true
    }

    // Go: printer/printer.go:808 shouldEmitOnNewLine
    pub(crate) fn should_emit_on_new_line(&self, node: Node, format: ListFormat) -> bool {
        if self
            .emit_context
            .emit_flags(node)
            .intersects(EmitFlags::START_ON_NEW_LINE)
        {
            return true;
        }
        format.intersects(ListFormat::PREFER_NEW_LINE)
    }

    // Go: printer/printer.go:832 shouldEmitLeadingComments
    pub(crate) fn should_emit_leading_comments(&self, node: Node) -> bool {
        !self
            .emit_context
            .emit_flags(node)
            .intersects(EmitFlags::NO_LEADING_COMMENTS)
    }

    // Go: printer/printer.go:836 shouldEmitTrailingComments
    pub(crate) fn should_emit_trailing_comments(&self, node: Node) -> bool {
        !self
            .emit_context
            .emit_flags(node)
            .intersects(EmitFlags::NO_TRAILING_COMMENTS)
    }

    // Go: printer/printer.go:840 shouldEmitNestedComments
    pub(crate) fn should_emit_nested_comments(&self, node: Node) -> bool {
        !self
            .emit_context
            .emit_flags(node)
            .intersects(EmitFlags::NO_NESTED_COMMENTS)
    }

    // Go: printer/printer.go:844 shouldEmitDetachedComments
    pub(crate) fn should_emit_detached_comments(&self, node: Node) -> bool {
        if !is_source_file(self.ast, node) {
            return true;
        }

        let file = node;

        // Emit detached comment if there are no prologue directives or if the first node is synthesized.
        // The synthesized node will have no leading comment so some comments may be missed.
        let statements = file.statements(self.ast);
        statements.is_empty()
            || !is_prologue_directive(self.ast, statements.get(0))
            || node_is_synthesized(self.ast, statements.get(0))
    }

    // Go: printer/printer.go:872 shouldEmitIndirectCall
    pub(crate) fn should_emit_indirect_call(&self, node: Node) -> bool {
        self.emit_context
            .emit_flags(node)
            .intersects(EmitFlags::INDIRECT_CALL)
    }

    // Go: printer/printer.go:876 shouldAllowTrailingComma
    pub(crate) fn should_allow_trailing_comma(&self, node: Node, list: NodeList) -> bool {
        if self.current_source_file.is_nil()
            || source_file_script_kind(self.ast, self.current_source_file) == ScriptKind::JSON
        {
            return false;
        }

        match node.kind(self.ast) {
            SyntaxKind::ObjectLiteralExpression => true,
            SyntaxKind::ArrayLiteralExpression
            | SyntaxKind::ArrowFunction
            | SyntaxKind::Constructor
            | SyntaxKind::GetAccessor
            | SyntaxKind::SetAccessor
            | SyntaxKind::TypeAliasDeclaration
            | SyntaxKind::FunctionType
            | SyntaxKind::ConstructorType
            | SyntaxKind::CallSignature
            | SyntaxKind::ConstructSignature
            | SyntaxKind::TaggedTemplateExpression
            | SyntaxKind::ObjectBindingPattern
            | SyntaxKind::ArrayBindingPattern
            | SyntaxKind::NamedImports
            | SyntaxKind::NamedExports
            | SyntaxKind::ImportAttributes => true,
            SyntaxKind::ClassExpression
            | SyntaxKind::ClassDeclaration
            | SyntaxKind::InterfaceDeclaration => {
                // PORT: Go compares `*NodeList` pointers. NodeList handles
                // are compared by list identity.
                same_node_list(self.ast, list, node.type_parameter_list(self.ast))
            }
            SyntaxKind::FunctionDeclaration
            | SyntaxKind::FunctionExpression
            | SyntaxKind::MethodDeclaration => true,
            SyntaxKind::CallExpression => true,
            SyntaxKind::NewExpression => true,
            _ => false,
        }
    }
}
