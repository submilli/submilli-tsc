//! Emits leading, trailing, detached and synthesized comments.

use crate::prelude::*;

impl<'a> Printer<'a> {
    //
    // Comments
    //

    // Go: printer/printer.go:5291 emitCommentsBeforeNode
    pub(crate) fn emit_comments_before_node(&mut self, node: Node) -> Option<CommentState> {
        if !self.should_emit_comments(node) {
            return None;
        }

        let emit_flags = self.emit_context.emit_flags(node);
        let comment_range = self.emit_context.comment_range(node);
        let container_pos = self.container_pos;
        let container_end = self.container_end;
        let declaration_list_container_end = self.declaration_list_container_end;

        // Emit leading comments
        self.emit_leading_comments_of_node(node, emit_flags, comment_range);
        self.emit_leading_synthetic_comments_of_node(node, emit_flags);
        if emit_flags.intersects(EmitFlags::NO_NESTED_COMMENTS) {
            self.comments_disabled = true;
        }

        Some(CommentState {
            emit_flags,
            comment_range,
            container_pos,
            container_end,
            declaration_list_container_end,
        })
    }

    // Go: printer/printer.go:5314 emitCommentsAfterNode
    pub(crate) fn emit_comments_after_node(&mut self, node: Node, state: Option<CommentState>) {
        let Some(state) = state else {
            return;
        };

        let emit_flags = state.emit_flags;
        let comment_range = state.comment_range;
        let container_pos = state.container_pos;
        let container_end = state.container_end;
        let declaration_list_container_end = state.declaration_list_container_end;

        // Emit trailing comments
        if emit_flags.intersects(EmitFlags::NO_NESTED_COMMENTS) {
            self.comments_disabled = false;
        }

        self.emit_trailing_synthetic_comments_of_node(node, emit_flags);
        self.emit_trailing_comments_of_node(
            node,
            emit_flags,
            comment_range,
            container_pos,
            container_end,
            declaration_list_container_end,
        );

        // Preserve comments from erased type annotation
        let type_node = self.emit_context.get_type_node(node);
        if type_node.is_some() {
            self.emit_trailing_comments_of_node(
                node,
                emit_flags,
                type_node.loc(self.ast),
                container_pos,
                container_end,
                declaration_list_container_end,
            );
        }
    }

    // Go: printer/printer.go:5339 emitCommentsBeforeToken
    pub(crate) fn emit_comments_before_token(
        &mut self,
        token: SyntaxKind,
        mut pos: i32,
        context_node: Node,
        flags: TokenEmitFlags,
    ) -> (Option<CommentState>, i32) {
        if flags.intersects(TokenEmitFlags::NO_COMMENTS) || self.comments_disabled {
            // Still skip trivia so that the returned pos correctly identifies the token position.
            // This is needed for trailing source map positions (writeTokenText advances pos by token length).
            if self.current_source_file.is_some() && !position_is_synthesized(pos) {
                pos = skip_trivia(&self.current_source_file_text(), pos);
            }
            return (None, pos);
        }

        let start_pos = pos;
        if self.current_source_file.is_some() {
            pos = skip_trivia(&self.current_source_file_text(), start_pos);
        }

        let node = self.emit_context.parse_node(context_node);
        let is_similar_node = node.is_some() && node.kind(self.ast) == context_node.kind(self.ast);
        if !is_similar_node {
            return (None, pos);
        }

        if context_node.pos(self.ast) != start_pos {
            let indent_leading = flags.intersects(TokenEmitFlags::INDENT_LEADING_COMMENTS);
            let needs_indent = indent_leading
                && self.current_source_file.is_some()
                && !positions_are_on_same_line(self.ast, start_pos, pos, self.current_source_file);
            self.increase_indent_if(needs_indent);
            self.emit_leading_comments(start_pos, false /*elided*/);
            self.decrease_indent_if(needs_indent);
        }

        (Some(CommentState::default()), pos)
    }

    // Go: printer/printer.go:5371 emitCommentsAfterToken
    pub(crate) fn emit_comments_after_token(
        &mut self,
        token: SyntaxKind,
        pos: i32,
        context_node: Node,
        state: Option<CommentState>,
    ) {
        if state.is_none() {
            return;
        }

        if context_node.end(self.ast) != pos {
            self.emit_trailing_comments(pos, CommentSeparator::BEFORE);
        }
    }

    // Go: printer/printer.go:5382 emitDetachedCommentsBeforeStatementList
    pub(crate) fn emit_detached_comments_before_statement_list(
        &mut self,
        node: Node,
        detached_range: TextRange,
    ) -> Option<CommentState> {
        if !self.should_emit_detached_comments(node) {
            return None;
        }

        let emit_flags = self.emit_context.emit_flags(node);
        let container_pos = self.container_pos;
        let container_end = self.container_end;
        let declaration_list_container_end = self.declaration_list_container_end;
        let skip_leading_comments = position_is_synthesized(detached_range.pos())
            || emit_flags.intersects(EmitFlags::NO_LEADING_COMMENTS);

        if !skip_leading_comments {
            self.emit_detached_comments_and_update_comments_info(detached_range);
        }

        if emit_flags.intersects(EmitFlags::NO_NESTED_COMMENTS) {
            self.comments_disabled = true;
        }

        Some(CommentState {
            emit_flags,
            comment_range: detached_range,
            container_pos,
            container_end,
            declaration_list_container_end,
        })
    }

    // Go: printer/printer.go:5404 emitDetachedCommentsAfterStatementList
    pub(crate) fn emit_detached_comments_after_statement_list(
        &mut self,
        node: Node,
        detached_range: TextRange,
        state: Option<CommentState>,
    ) {
        let Some(state) = state else {
            return;
        };

        let emit_flags = state.emit_flags;
        let skip_trailing_comments = self.comments_disabled
            || position_is_synthesized(detached_range.end())
            || emit_flags.intersects(EmitFlags::NO_TRAILING_COMMENTS);

        if !skip_trailing_comments {
            let has_written_comment =
                self.emit_leading_comments(detached_range.end(), false /*elided*/);
            if has_written_comment && !self.writer_mut().is_at_start_of_line() {
                self.write_line();
            }
        }
    }

    // Go: printer/printer.go:5420 emitLeadingCommentsOfNode
    pub(crate) fn emit_leading_comments_of_node(
        &mut self,
        node: Node,
        emit_flags: EmitFlags,
        comment_range: TextRange,
    ) {
        let pos = comment_range.pos();
        let end = comment_range.end();

        // Save current container state on the stack.
        if (!position_is_synthesized(pos) || !position_is_synthesized(end)) && pos != end {
            let skip_leading_comments = position_is_synthesized(pos)
                || emit_flags.intersects(EmitFlags::NO_LEADING_COMMENTS);
            let skip_trailing_comments = position_is_synthesized(end)
                || emit_flags.intersects(EmitFlags::NO_TRAILING_COMMENTS);

            // Emit leading comments if the position is not synthesized and the node
            // has not opted out from emitting leading comments.
            if !skip_leading_comments {
                self.emit_leading_comments(
                    pos,
                    node.kind(self.ast) == SyntaxKind::NotEmittedStatement, /*elided*/
                );
            }

            if !skip_leading_comments
                || (pos >= 0 && emit_flags.intersects(EmitFlags::NO_LEADING_COMMENTS))
            {
                // Advance the container position if comments get emitted or if they've been disabled explicitly using NoLeadingComments.
                self.container_pos = pos;
            }

            if !skip_trailing_comments
                || (end >= 0 && emit_flags.intersects(EmitFlags::NO_TRAILING_COMMENTS))
            {
                // Advance the container end if comments get emitted or if they've been disabled explicitly using NoTrailingComments.
                self.container_end = end;

                // To avoid invalid comment emit in a down-level binding pattern, we
                // keep track of the last declaration list container's end
                if node.kind(self.ast) == SyntaxKind::VariableDeclarationList {
                    self.declaration_list_container_end = end;
                }
            }
        }
    }

    // Go: printer/printer.go:5455 emitTrailingCommentsOfNode
    pub(crate) fn emit_trailing_comments_of_node(
        &mut self,
        node: Node,
        emit_flags: EmitFlags,
        comment_range: TextRange,
        container_pos: i32,
        container_end: i32,
        declaration_list_container_end: i32,
    ) {
        let pos = comment_range.pos();
        let end = comment_range.end();
        let skip_trailing_comments =
            end < 0 || emit_flags.intersects(EmitFlags::NO_TRAILING_COMMENTS);
        if (!position_is_synthesized(pos) || !position_is_synthesized(end)) && pos != end {
            // Restore previous container state.
            self.container_pos = container_pos;
            self.container_end = container_end;
            self.declaration_list_container_end = declaration_list_container_end;

            // Emit trailing comments if the position is not synthesized and the node
            // has not opted out from emitting leading comments and is an emitted node.
            if !skip_trailing_comments && node.kind(self.ast) != SyntaxKind::NotEmittedStatement {
                self.emit_trailing_comments(end, CommentSeparator::BEFORE);
            }
        }
    }

    // Go: printer/printer.go:5473 emitLeadingSyntheticCommentsOfNode
    pub(crate) fn emit_leading_synthetic_comments_of_node(
        &mut self,
        node: Node,
        emit_flags: EmitFlags,
    ) {
        if emit_flags.intersects(EmitFlags::NO_LEADING_COMMENTS) {
            return;
        }
        let synth = self.emit_context.get_synthetic_leading_comments(node);
        for c in &synth {
            self.emit_leading_synthesized_comment(c);
        }
    }

    // Go: printer/printer.go:5483 emitLeadingSynthesizedComment
    pub(crate) fn emit_leading_synthesized_comment(&mut self, comment: &SynthesizedComment) {
        if comment.has_leading_new_line || comment.kind == SyntaxKind::SingleLineCommentTrivia {
            self.writer_mut().write_line();
        }
        self.write_synthesized_comment(comment);
        if comment.has_trailing_new_line || comment.kind == SyntaxKind::SingleLineCommentTrivia {
            self.writer_mut().write_line();
        } else {
            self.writer_mut().write_space(" ");
        }
    }

    // Go: printer/printer.go:5495 emitTrailingSyntheticCommentsOfNode
    pub(crate) fn emit_trailing_synthetic_comments_of_node(
        &mut self,
        node: Node,
        emit_flags: EmitFlags,
    ) {
        if emit_flags.intersects(EmitFlags::NO_TRAILING_COMMENTS) {
            return;
        }
        let synth = self.emit_context.get_synthetic_trailing_comments(node);
        for c in &synth {
            self.emit_trailing_synthesized_comment(c);
        }
    }

    // Go: printer/printer.go:5505 emitTrailingSynthesizedComment
    pub(crate) fn emit_trailing_synthesized_comment(&mut self, comment: &SynthesizedComment) {
        if !self.writer_mut().is_at_start_of_line() {
            self.writer_mut().write_space(" ");
        }
        self.write_synthesized_comment(comment);
        if comment.has_trailing_new_line {
            self.writer_mut().write_line();
        }
    }

    // Go: printer/printer.go:5522 writeSynthesizedComment
    pub(crate) fn write_synthesized_comment(&mut self, comment: &SynthesizedComment) {
        let text = format_synthesized_comment(comment);
        let mut line_map: Vec<i32> = Vec::new();
        if comment.kind == SyntaxKind::MultiLineCommentTrivia {
            line_map = compute_ecma_line_starts(&text);
        }
        self.write_comment_range_worker(
            &text,
            &line_map,
            comment.kind,
            TextRange::new(0, text.len() as i32),
        );
    }

    // Go: printer/printer.go:5531 emitLeadingComments
    pub(crate) fn emit_leading_comments(&mut self, mut pos: i32, elided: bool) -> bool {
        // Emit the leading comments only if the container's pos doesn't match because the container should take care of emitting these comments
        if self.comments_disabled
            || self.current_source_file.is_nil()
            || position_is_synthesized(pos)
            || pos == self.container_pos
        {
            return false;
        }

        let mut triple_slash = Tristate::Unknown;
        if !elided {
            if pos == 0
                && self.current_source_file.is_some()
                && source_file_is_declaration_file(self.ast, self.current_source_file)
            {
                triple_slash = Tristate::False;
            }
        } else if pos == 0 {
            // If the node will not be emitted in JS, remove all the comments(normal, pinned and ///) associated with the node,
            // unless it is a triple slash comment at the top of the file.
            // For Example:
            //      /// <reference-path ...>
            //      declare var x;
            //      /// <reference-path ...>
            //      interface F {}
            //  The first /// will NOT be removed while the second one will be removed even though both node will not be emitted
            triple_slash = Tristate::True;
        } else {
            return false;
        }

        // skip detached comments
        if !self.detached_comments_info.is_empty() {
            if let Some(info) = self.detached_comments_info.last() {
                if info.node_pos == pos {
                    pos = self
                        .detached_comments_info
                        .pop()
                        .expect("detached comments info")
                        .detached_comment_end_pos;
                }
            }
        }

        let mut comments: Vec<CommentRange> = Vec::new();
        {
            let text = self.current_source_file_text();
            self.for_each_leading_comment_range(&text, pos, |comment| {
                if self.should_write_comment(comment)
                    && self.should_emit_comment_if_triple_slash(comment, triple_slash)
                {
                    comments.push(comment);
                }
                true
            });
        }

        if !comments.is_empty()
            && self.should_emit_new_line_before_leading_comment_of_position(pos, comments[0].pos())
        {
            self.write_line();
        }

        // Leading comments are emitted as /*leading comment1*/space/*leading comment*/space
        self.emit_comments(&comments, CommentSeparator::AFTER)
    }

    // Go: printer/printer.go:5578 shouldEmitCommentIfTripleSlash
    pub(crate) fn should_emit_comment_if_triple_slash(
        &self,
        comment: CommentRange,
        triple_slash: Tristate,
    ) -> bool {
        match triple_slash {
            Tristate::True => self.is_triple_slash_comment(comment),
            Tristate::False => !self.is_triple_slash_comment(comment),
            _ => true,
        }
    }

    // Go: printer/printer.go:5589 shouldEmitNewLineBeforeLeadingCommentOfPosition
    pub(crate) fn should_emit_new_line_before_leading_comment_of_position(
        &self,
        pos: i32,
        comment_pos: i32,
    ) -> bool {
        // If the leading comments start on different line than the start of node, write new line
        if self.current_source_file.is_nil() || pos == comment_pos {
            return false;
        }
        let line_map = self.current_line_map();
        compute_line_of_position(&line_map, pos) != compute_line_of_position(&line_map, comment_pos)
    }

    // Go: printer/printer.go:5596 emitLeadingCommentsOfPosition
    pub(crate) fn emit_leading_comments_of_position(&mut self, pos: i32) {
        if self.comments_disabled || pos == -1 {
            return;
        }

        self.emit_leading_comments(pos, false /*elided*/);
    }

    // Go: printer/printer.go:5604 emitTrailingComments
    pub(crate) fn emit_trailing_comments(&mut self, pos: i32, comment_separator: CommentSeparator) {
        if self.comments_disabled {
            return;
        }
        // Emit the trailing comments only if the container's end doesn't match because the container should take care of emitting these comments
        if self.comments_disabled
            || self.current_source_file.is_nil()
            || self.container_end != -1
                && (pos == self.container_end || pos == self.declaration_list_container_end)
        {
            return;
        }

        let mut comments: Vec<CommentRange> = Vec::new();
        {
            let text = self.current_source_file_text();
            self.for_each_trailing_comment_range(&text, pos, |comment| {
                if self.should_write_comment(comment) {
                    comments.push(comment);
                }
                true
            });
        }

        // trailing comments are normally emitted as space/*trailing comment1*/space/*trailing comment2*/
        self.emit_comments(&comments, comment_separator);
    }

    // Go: printer/printer.go:5624 emitTrailingCommentsOfPosition
    pub(crate) fn emit_trailing_comments_of_position(
        &mut self,
        pos: i32,
        prefix_space: bool,
        force_no_newline: bool,
    ) {
        if self.comments_disabled || self.current_source_file.is_nil() {
            return;
        }
        if self.container_end != -1
            && (pos == self.container_end || pos == self.declaration_list_container_end)
        {
            return;
        }

        let mut comments = Vec::new();
        {
            let text = self.current_source_file_text();
            self.for_each_trailing_comment_range(&text, pos, |c| {
                comments.push(c);
                true
            });
        }
        if comments.is_empty() {
            return;
        }

        for comment in comments {
            if prefix_space {
                if !self.should_write_comment(comment) {
                    continue;
                }
                if !self.writer_mut().is_at_start_of_line() {
                    self.write_space();
                }
                self.emit_comment(comment);
                if comment.has_trailing_new_line {
                    self.write_line();
                }
                continue;
            }

            self.emit_comment(comment);
            if force_no_newline {
                if comment.kind == SyntaxKind::SingleLineCommentTrivia {
                    self.write_line();
                }
            } else if comment.has_trailing_new_line {
                self.write_line();
            } else {
                self.write_space();
            }
        }
    }

    // Go: printer/printer.go:5669 emitDetachedCommentsAndUpdateCommentsInfo
    pub(crate) fn emit_detached_comments_and_update_comments_info(
        &mut self,
        text_range: TextRange,
    ) {
        if self.current_source_file.is_nil() {
            return;
        }
        if let Some(current_detached_comment_info) = self.emit_detached_comments(text_range) {
            self.detached_comments_info
                .push(current_detached_comment_info);
        }
    }

    // Go: printer/printer.go:5678 emitDetachedComments
    // PORT: Go returns `(result, hasResult)`; this returns `Some(result)`
    // when `hasResult` is true.
    pub(crate) fn emit_detached_comments(
        &mut self,
        text_range: TextRange,
    ) -> Option<DetachedCommentsInfo> {
        if self.current_source_file.is_nil() {
            return None;
        }

        let text = self.current_source_file_text();
        let line_map = &*self.current_line_map();

        let mut leading_comments: Vec<CommentRange> = Vec::new();
        if self.comments_disabled {
            // removeComments is true, only reserve pinned comment at the top of file
            // For example:
            //      /*! Pinned Comment */
            //
            //      var x = 10;
            if text_range.pos() == 0 {
                for comment in self.get_leading_comment_ranges(&text, text_range.pos()) {
                    if is_pinned_comment(&text, comment) {
                        leading_comments.push(comment);
                    }
                }
            }
        } else {
            // removeComments is false, just get detached as normal and bypass the process to filter comment
            leading_comments = self.get_leading_comment_ranges(&text, text_range.pos());
        }

        let mut result = None;
        if !leading_comments.is_empty() {
            let mut detached_comments: Vec<CommentRange> = Vec::new();
            let mut last_comment: Option<CommentRange> = None;
            for (i, &comment) in leading_comments.iter().enumerate() {
                if i > 0 {
                    let last_comment_line = compute_line_of_position(
                        line_map,
                        last_comment.expect("last comment").end(),
                    );
                    let comment_line = compute_line_of_position(line_map, comment.pos());

                    if comment_line >= last_comment_line + 2 {
                        // There was a blank line between the last comment and this comment.  This
                        // comment is not part of the copyright comments.  Return what we have so
                        // far.
                        break;
                    }
                }

                detached_comments.push(comment);
                last_comment = Some(comment);
            }

            if !detached_comments.is_empty() {
                // All comments look like they could have been part of the copyright header.  Make
                // sure there is at least one blank line between it and the node.  If not, it's not
                // a copyright header.
                let last_detached_end = detached_comments.last().expect("detached comment").end();
                let last_comment_line = compute_line_of_position(line_map, last_detached_end);
                let node_line =
                    compute_line_of_position(line_map, skip_trivia(&text, text_range.pos()));
                if node_line >= last_comment_line + 2 {
                    // Valid detachedComments

                    // Filter to only comments that should be written (e.g., JSDoc-style in declaration emit)
                    let mut comments_to_emit: Vec<CommentRange> = Vec::new();
                    for &comment in &detached_comments {
                        if self.should_write_comment(comment) {
                            comments_to_emit.push(comment);
                        }
                    }

                    if !comments_to_emit.is_empty() {
                        if self.should_emit_new_line_before_leading_comment_of_position(
                            text_range.pos(),
                            comments_to_emit[0].pos(),
                        ) {
                            self.write_line();
                        }

                        self.emit_comments(&comments_to_emit, CommentSeparator::AFTER);
                    }
                    result = Some(DetachedCommentsInfo {
                        node_pos: text_range.pos(),
                        detached_comment_end_pos: last_detached_end,
                    });
                }
            }
        }
        result
    }

    // Go: printer/printer.go:5765 emitComments
    pub(crate) fn emit_comments(
        &mut self,
        comments: &[CommentRange],
        comment_separator: CommentSeparator,
    ) -> bool {
        let mut intervening_separator = false;
        if comments.is_empty() {
            return false;
        }

        if comment_separator == CommentSeparator::BEFORE {
            self.write_space();
        }

        for &comment in comments {
            if intervening_separator {
                self.write_space();
                intervening_separator = false;
            }

            self.emit_comment(comment);

            if comment.kind == SyntaxKind::SingleLineCommentTrivia
                || comment.has_trailing_new_line && comment_separator != CommentSeparator::NONE
            {
                self.write_line();
            } else {
                intervening_separator = comment_separator != CommentSeparator::NONE;
            }
        }

        if intervening_separator && comment_separator == CommentSeparator::AFTER {
            self.write_space();
        }

        true
    }

    // Go: printer/printer.go:5797 emitComment
    pub(crate) fn emit_comment(&mut self, comment: CommentRange) {
        self.write_comment_range(comment);
    }

    // Go: printer/printer.go:5803 isTripleSlashComment
    pub(crate) fn is_triple_slash_comment(&self, comment: CommentRange) -> bool {
        self.current_source_file.is_some()
            && is_recognized_triple_slash_comment(&self.current_source_file_text(), comment)
    }
}
