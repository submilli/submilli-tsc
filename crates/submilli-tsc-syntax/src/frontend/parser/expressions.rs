//! Expressions, by precedence, with arrow functions, templates and literals.

use crate::frontend::prelude::*;

impl<'a> Parser<'a> {
    // Go: parser/parser.go:4105 parseExpression
    pub fn parse_expression(&mut self) -> Node {
        // Expression[in]:
        //      AssignmentExpression[in]
        //      Expression[in] , AssignmentExpression[in]

        // clear the decorator context when parsing Expression, as it should be unambiguous when parsing a decorator
        let save_context_flags = self.context_flags;
        self.context_flags = self.context_flags.without(NodeFlags::DECORATOR_CONTEXT);
        let pos = self.node_pos();
        let mut expr = self.parse_assignment_expression_or_higher();
        loop {
            let operator_token = self.parse_optional_token(SyntaxKind::CommaToken);
            if operator_token.is_nil() {
                break;
            }
            let right = self.parse_assignment_expression_or_higher();
            expr = self.make_binary_expression(expr, operator_token, right, pos);
        }
        self.context_flags = save_context_flags;
        expr
    }

    // Go: parser/parser.go:4126 parseExpressionAllowIn
    pub fn parse_expression_allow_in(&mut self) -> Node {
        self.do_in_context(
            NodeFlags::DISALLOW_IN_CONTEXT,
            false,
            &mut Self::parse_expression,
        )
    }

    // Go: parser/parser.go:4130 parseAssignmentExpressionOrHigher
    pub fn parse_assignment_expression_or_higher(&mut self) -> Node {
        self.parse_assignment_expression_or_higher_worker(
            true, /*allowReturnTypeInArrowFunction*/
        )
    }

    // Go: parser/parser.go:4134 parseAssignmentExpressionOrHigherWorker
    pub fn parse_assignment_expression_or_higher_worker(
        &mut self,
        allow_return_type_in_arrow_function: bool,
    ) -> Node {
        self.nested(|p| {
            p.parse_assignment_expression_or_higher_level(allow_return_type_in_arrow_function)
        })
    }

    /// The body of this Go function, one guarded level of the parser's
    /// recursion in (`Parser::nested`, D-070).
    fn parse_assignment_expression_or_higher_level(
        &mut self,
        allow_return_type_in_arrow_function: bool,
    ) -> Node {
        //  AssignmentExpression[in,yield]:
        //      1) ConditionalExpression[?in,?yield]
        //      2) LeftHandSideExpression = AssignmentExpression[?in,?yield]
        //      3) LeftHandSideExpression AssignmentOperator AssignmentExpression[?in,?yield]
        //      4) ArrowFunctionExpression[?in,?yield]
        //      5) AsyncArrowFunctionExpression[in,yield,await]
        //      6) [+Yield] YieldExpression[?In]
        //
        // Note: for ease of implementation we treat productions '2' and '3' as the same thing.
        // (i.e. they're both BinaryExpressions with an assignment operator in it).
        // First, do the simple check if we have a YieldExpression (production '6').
        if self.is_yield_expression() {
            return self.parse_yield_expression();
        }
        // Then, check if we have an arrow function (production '4' and '5') that starts with a parenthesized
        // parameter list or is an async arrow function.
        // AsyncArrowFunctionExpression:
        //      1) async[no LineTerminator here]AsyncArrowBindingIdentifier[?Yield][no LineTerminator here]=>AsyncConciseBody[?In]
        //      2) CoverCallExpressionAndAsyncArrowHead[?Yield, ?Await][no LineTerminator here]=>AsyncConciseBody[?In]
        // Production (1) of AsyncArrowFunctionExpression is parsed in "tryParseAsyncSimpleArrowFunctionExpression".
        // And production (2) is parsed in "tryParseParenthesizedArrowFunctionExpression".
        //
        // If we do successfully parse arrow-function, we must *not* recurse for productions 1, 2 or 3. An ArrowFunction is
        // not a LeftHandSideExpression, nor does it start a ConditionalExpression.  So we are done
        // with AssignmentExpression if we see one.
        let mut arrow_expression = self
            .try_parse_parenthesized_arrow_function_expression(allow_return_type_in_arrow_function);
        if arrow_expression.is_some() {
            return arrow_expression;
        }
        arrow_expression = self
            .try_parse_async_simple_arrow_function_expression(allow_return_type_in_arrow_function);
        if arrow_expression.is_some() {
            return arrow_expression;
        }
        // Now try to see if we're in production '1', '2' or '3'.  A conditional expression can
        // start with a LogicalOrExpression, while the assignment productions can only start with
        // LeftHandSideExpressions.
        //
        // So, first, we try to just parse out a BinaryExpression.  If we get something that is a
        // LeftHandSide or higher, then we can try to parse out the assignment expression part.
        // Otherwise, we try to parse out the conditional expression bit.  We want to allow any
        // binary expression here, so we pass in the 'lowest' precedence here so that it matches
        // and consumes anything.
        let pos = self.node_pos();
        let jsdoc = self.jsdoc_scanner_info();
        let expr = self.parse_binary_expression_or_higher(OperatorPrecedence::LOWEST);
        // To avoid a look-ahead, we did not handle the case of an arrow function with a single un-parenthesized
        // parameter ('x => ...') above. We handle it here by checking if the parsed expression was a single
        // identifier and the current token is an arrow.
        // PERF: parsefast2. The token test goes first: both tests are pure,
        // and a node kind read is a store access here.
        if self.token == SyntaxKind::EqualsGreaterThanToken
            && expr.kind(self.ast) == SyntaxKind::Identifier
        {
            return self.parse_simple_arrow_function_expression(
                pos,
                expr,
                allow_return_type_in_arrow_function,
                jsdoc,
                ModifierList::NIL, /*asyncModifier*/
            );
        }
        // Now see if we might be in cases '2' or '3'.
        // If the expression was a LHS expression, and we have an assignment operator, then
        // we're in '2' or '3'. Consume the assignment and return.
        //
        // Note: we call reScanGreaterToken so that we get an appropriately merged token
        // for cases like `> > =` becoming `>>=`
        // PERF: parsefast2. reScanGreaterToken changes only a `>` token. At
        // any other token that is not an assignment operator the Go test is
        // false, so the test of the token goes first and skips the read of
        // the node kind (a store access here) for most expressions.
        self.ensure(
            self.token == self.scanner.token(),
            "the parser's token is the scanner's",
        );
        if (self.token == SyntaxKind::GreaterThanToken || is_assignment_operator(self.token))
            && is_left_hand_side_expression(self.ast, expr)
            && is_assignment_operator(self.re_scan_greater_than_token())
        {
            let operator_token = self.parse_token_node();
            let right = self
                .parse_assignment_expression_or_higher_worker(allow_return_type_in_arrow_function);
            return self.make_binary_expression(expr, operator_token, right, pos);
        }
        // It wasn't an assignment or a lambda.  This is a conditional expression:
        self.parse_conditional_expression_rest(expr, pos, allow_return_type_in_arrow_function)
    }

    // Go: parser/parser.go:4203 isYieldExpression
    // PERF: parsefast2. The token test is inline; the rest (yield is rare)
    // is out of line.
    #[inline]
    pub fn is_yield_expression(&mut self) -> bool {
        self.token == SyntaxKind::YieldKeyword && self.is_yield_expression_at_yield()
    }

    /// `is_yield_expression` at a `yield` token.
    #[inline(never)]
    fn is_yield_expression_at_yield(&mut self) -> bool {
        if self.token == SyntaxKind::YieldKeyword {
            // If we have a 'yield' keyword, and this is a context where yield expressions are
            // allowed, then definitely parse out a yield expression.
            if self.in_yield_context() {
                return true;
            }

            // We're in a context where 'yield expr' is not allowed.  However, if we can
            // definitely tell that the user was trying to parse a 'yield expr' and not
            // just a normal expr that start with a 'yield' identifier, then parse out
            // a 'yield expr'.  We can then report an error later that they are only
            // allowed in generator expressions.
            //
            // for example, if we see 'yield(foo)', then we'll have to treat that as an
            // invocation expression of something called 'yield'.  However, if we have
            // 'yield foo' then that is not legal as a normal expression, so we can
            // definitely recognize this as a yield expression.
            //
            // for now we just check if the next token is an identifier.  More heuristics
            // can be added here later as necessary.  We just need to make sure that we
            // don't accidentally consume something legal.
            return self.look_ahead(
                &mut Self::next_token_is_identifier_or_keyword_or_literal_on_same_line,
            );
        }
        false
    }
}

// PORT: Go evaluates call arguments left to right. Rust cannot pass a
// `&mut self` call as an argument to another `&mut self` call, so each such
// argument is moved into a local first, in the Go order.

impl<'a> Parser<'a> {
    // Go: parser.go:4230 parseYieldExpression
    pub fn parse_yield_expression(&mut self) -> Node {
        let pos = self.node_pos();
        // YieldExpression[In] :
        //      yield
        //      yield [no LineTerminator here] [Lexical goal InputElementRegExp]AssignmentExpression[?In, Yield]
        //      yield [no LineTerminator here] * [Lexical goal InputElementRegExp]AssignmentExpression[?In, Yield]
        self.next_token();
        let result;
        if !self.has_preceding_line_break()
            && (self.token == SyntaxKind::AsteriskToken || self.is_start_of_expression())
        {
            let asterisk_token = self.parse_optional_token(SyntaxKind::AsteriskToken);
            let expression = self.parse_assignment_expression_or_higher();
            result = self
                .factory
                .new_yield_expression(asterisk_token, expression);
        } else {
            // if the next token is not on the same line as yield.  or we don't have an '*' or
            // the start of an expression, then this is just a simple "yield" expression.
            result = self.factory.new_yield_expression(
                Node::NIL, /*asteriskToken*/
                Node::NIL, /*expression*/
            );
        }
        self.finish_node(result, pos)
    }

    // Go: parser.go:4248 isParenthesizedArrowFunctionExpression
    pub fn is_parenthesized_arrow_function_expression(&mut self) -> Tristate {
        if self.token == SyntaxKind::OpenParenToken
            || self.token == SyntaxKind::LessThanToken
            || self.token == SyntaxKind::AsyncKeyword
        {
            let state = self.mark();
            let result = self.next_is_parenthesized_arrow_function_expression();
            self.rewind(state);
            return result;
        }
        if self.token == SyntaxKind::EqualsGreaterThanToken {
            // ERROR RECOVERY TWEAK:
            // If we see a standalone => try to parse it as an arrow function expression as that's
            // likely what the user intended to write.
            return Tristate::True;
        }
        // Definitely not a parenthesized arrow function.
        Tristate::False
    }

    // Go: parser.go:4265 nextIsParenthesizedArrowFunctionExpression
    pub fn next_is_parenthesized_arrow_function_expression(&mut self) -> Tristate {
        if self.token == SyntaxKind::AsyncKeyword {
            self.next_token();
            if self.has_preceding_line_break() {
                return Tristate::False;
            }
            if self.token != SyntaxKind::OpenParenToken && self.token != SyntaxKind::LessThanToken {
                return Tristate::False;
            }
        }
        let first = self.token;
        let second = self.next_token();
        if first == SyntaxKind::OpenParenToken {
            if second == SyntaxKind::CloseParenToken {
                // Simple cases: "() =>", "(): ", and "() {".
                // This is an arrow function with no parameters.
                // The last one is not actually an arrow function,
                // but this is probably what the user intended.
                let third = self.next_token();
                return match third {
                    SyntaxKind::EqualsGreaterThanToken
                    | SyntaxKind::ColonToken
                    | SyntaxKind::OpenBraceToken => Tristate::True,
                    _ => Tristate::False,
                };
            }
            // If encounter "([" or "({", this could be the start of a binding pattern.
            // Examples:
            //      ([ x ]) => { }
            //      ({ x }) => { }
            //      ([ x ])
            //      ({ x })
            if second == SyntaxKind::OpenBracketToken || second == SyntaxKind::OpenBraceToken {
                return Tristate::Unknown;
            }
            // Simple case: "(..."
            // This is an arrow function with a rest parameter.
            if second == SyntaxKind::DotDotDotToken {
                return Tristate::True;
            }
            // Check for "(xxx yyy", where xxx is a modifier and yyy is an identifier. This
            // isn't actually allowed, but we want to treat it as a lambda so we can provide
            // a good error message.
            if is_modifier_kind(second)
                && second != SyntaxKind::AsyncKeyword
                && self.look_ahead(Parser::next_token_is_identifier)
            {
                if self.next_token() == SyntaxKind::AsKeyword {
                    // https://github.com/microsoft/TypeScript/issues/44466
                    return Tristate::False;
                }
                return Tristate::True;
            }
            // If we had "(" followed by something that's not an identifier,
            // then this definitely doesn't look like a lambda.  "this" is not
            // valid, but we want to parse it and then give a semantic error.
            if !self.is_identifier() && second != SyntaxKind::ThisKeyword {
                return Tristate::False;
            }
            match self.next_token() {
                SyntaxKind::ColonToken => {
                    // If we have something like "(a:", then we must have a
                    // type-annotated parameter in an arrow function expression.
                    return Tristate::True;
                }
                SyntaxKind::QuestionToken => {
                    self.next_token();
                    // If we have "(a?:" or "(a?," or "(a?=" or "(a?)" then it is definitely a lambda.
                    if self.token == SyntaxKind::ColonToken
                        || self.token == SyntaxKind::CommaToken
                        || self.token == SyntaxKind::EqualsToken
                        || self.token == SyntaxKind::CloseParenToken
                    {
                        return Tristate::True;
                    }
                    // Otherwise it is definitely not a lambda.
                    return Tristate::False;
                }
                SyntaxKind::CommaToken | SyntaxKind::EqualsToken | SyntaxKind::CloseParenToken => {
                    // If we have "(a," or "(a=" or "(a)" this *could* be an arrow function
                    return Tristate::Unknown;
                }
                _ => {}
            }
            // It is definitely not an arrow function
            Tristate::False
        } else {
            self.ensure(
                first == SyntaxKind::LessThanToken,
                "first == KindLessThanToken",
            );
            // If we have "<" not followed by an identifier,
            // then this definitely is not an arrow function.
            if !self.is_identifier() && self.token != SyntaxKind::ConstKeyword {
                return Tristate::False;
            }
            // This *could* be a parenthesized arrow function.
            Tristate::Unknown
        }
    }

    // Go: parser.go:4373 tryParseParenthesizedArrowFunctionExpression
    // PERF: parsefast2. isParenthesizedArrowFunctionExpression is False at
    // once for any token but `(`, `<`, `async` and `=>`, which is nearly
    // every expression. That test is inline; the rest is out of line.
    #[inline]
    pub fn try_parse_parenthesized_arrow_function_expression(
        &mut self,
        allow_return_type_in_arrow_function: bool,
    ) -> Node {
        if !matches!(
            self.token,
            SyntaxKind::OpenParenToken
                | SyntaxKind::LessThanToken
                | SyntaxKind::AsyncKeyword
                | SyntaxKind::EqualsGreaterThanToken
        ) {
            // `is_parenthesized_arrow_function_expression` gives False at
            // once at any other token.
            return Node::NIL;
        }
        self.try_parse_parenthesized_arrow_function_expression_at_start(
            allow_return_type_in_arrow_function,
        )
    }

    /// `try_parse_parenthesized_arrow_function_expression` at a token that
    /// can start one.
    #[inline(never)]
    fn try_parse_parenthesized_arrow_function_expression_at_start(
        &mut self,
        allow_return_type_in_arrow_function: bool,
    ) -> Node {
        let tristate = self.is_parenthesized_arrow_function_expression();
        if tristate == Tristate::False {
            // It's definitely not a parenthesized arrow function expression.
            return Node::NIL;
        }
        // If we definitely have an arrow function, then we can just parse one, not requiring a
        // following => or { token. Otherwise, we *might* have an arrow function.  Try to parse
        // it out, but don't allow any ambiguity, and return 'undefined' if this could be an
        // expression instead.
        if tristate == Tristate::True {
            return self.parse_parenthesized_arrow_function_expression(
                true, /*allowAmbiguity*/
                true, /*allowReturnTypeInArrowFunction*/
            );
        }
        let state = self.mark();
        let result = self.parse_possible_parenthesized_arrow_function_expression(
            allow_return_type_in_arrow_function,
        );
        if result.is_nil() {
            self.rewind(state);
        }
        result
    }

    // Go: parser.go:4394 parseParenthesizedArrowFunctionExpression
    pub fn parse_parenthesized_arrow_function_expression(
        &mut self,
        allow_ambiguity: bool,
        allow_return_type_in_arrow_function: bool,
    ) -> Node {
        let pos = self.node_pos();
        let jsdoc = self.jsdoc_scanner_info();
        let modifiers = self.parse_modifiers_for_arrow_function();
        let is_async = modifier_list_has_async(self.ast, modifiers);
        let signature_flags = if is_async {
            ParseFlags::AWAIT
        } else {
            ParseFlags::NONE
        };
        // Arrow functions are never generators.
        //
        // If we're speculatively parsing a signature for a parenthesized arrow function, then
        // we have to have a complete parameter list.  Otherwise we might see something like
        // a => (b => c)
        // And think that "(b =>" was actually a parenthesized arrow function with a missing
        // close paren.
        let type_parameters = self.parse_type_parameters();
        let parameters;
        if !self.parse_expected(SyntaxKind::OpenParenToken) {
            if !allow_ambiguity {
                return Node::NIL;
            }
            parameters = self.create_missing_list();
        } else {
            if !allow_ambiguity {
                let maybe_parameters =
                    self.parse_parameters_worker(signature_flags, allow_ambiguity);
                if maybe_parameters.is_nil() {
                    return Node::NIL;
                }
                parameters = maybe_parameters;
            } else {
                parameters = self.parse_parameters_worker(signature_flags, allow_ambiguity);
            }
            if !self.parse_expected(SyntaxKind::CloseParenToken) && !allow_ambiguity {
                return Node::NIL;
            }
        }
        let has_return_colon = self.token == SyntaxKind::ColonToken;
        let return_type = self.parse_return_type(SyntaxKind::ColonToken, false /*isType*/);
        if return_type.is_some()
            && !allow_ambiguity
            && type_has_arrow_function_blocking_parse_error(self.ast, return_type)
        {
            return Node::NIL;
        }
        // Parsing a signature isn't enough.
        // Parenthesized arrow signatures often look like other valid expressions.
        // For instance:
        //  - "(x = 10)" is an assignment expression parsed as a signature with a default parameter value.
        //  - "(x,y)" is a comma expression parsed as a signature with two parameters.
        //  - "a ? (b): c" will have "(b):" parsed as a signature with a return type annotation.
        //  - "a ? (b): function() {}" will too, since function() is a valid JSDoc function type.
        //  - "a ? (b): (function() {})" as well, but inside of a parenthesized type with an arbitrary amount of nesting.
        //
        // So we need just a bit of lookahead to ensure that it can only be a signature.
        // PORT: Go computes unwrappedType and never reads it. Kept for parity.
        let mut unwrapped_type = return_type;
        while unwrapped_type.is_some()
            && unwrapped_type.kind(self.ast) == SyntaxKind::ParenthesizedType
        {
            unwrapped_type = unwrapped_type.type_(self.ast); // Skip parens if need be
        }
        let _ = unwrapped_type;
        if !allow_ambiguity
            && self.token != SyntaxKind::EqualsGreaterThanToken
            && self.token != SyntaxKind::OpenBraceToken
        {
            // Returning undefined here will cause our caller to rewind to where we started from.
            return Node::NIL;
        }
        // If we have an arrow, then try to parse the body. Even if not, try to parse if we
        // have an opening brace, just in case we're in an error state.
        let last_token = self.token;
        let equals_greater_than_token =
            self.parse_expected_token(SyntaxKind::EqualsGreaterThanToken);
        let body = if last_token == SyntaxKind::EqualsGreaterThanToken
            || last_token == SyntaxKind::OpenBraceToken
        {
            self.parse_arrow_function_expression_body(is_async, allow_return_type_in_arrow_function)
        } else {
            self.parse_identifier()
        };
        // Given:
        //     x ? y => ({ y }) : z => ({ z })
        // We try to parse the body of the first arrow function by looking at:
        //     ({ y }) : z => ({ z })
        // This is a valid arrow function with "z" as the return type.
        //
        // But, if we're in the true side of a conditional expression, this colon
        // terminates the expression, so we cannot allow a return type if we aren't
        // certain whether or not the preceding text was parsed as a parameter list.
        //
        // For example,
        //     a() ? (b: number, c?: string): void => d() : e
        // is determined by isParenthesizedArrowFunctionExpression to unambiguously
        // be an arrow expression, so we allow a return type.
        if !allow_return_type_in_arrow_function && has_return_colon {
            // However, if the arrow function we were able to parse is followed by another colon
            // as in:
            //     a ? (x): string => x : null
            // Then allow the arrow function, and treat the second colon as terminating
            // the conditional expression. It's okay to do this because this code would
            // be a syntax error in JavaScript (as the second colon shouldn't be there).
            if self.token != SyntaxKind::ColonToken {
                return Node::NIL;
            }
        }
        let arrow = self.factory.new_arrow_function(
            modifiers,
            type_parameters,
            parameters,
            return_type,
            equals_greater_than_token,
            body,
        );
        let result = self.finish_node(arrow, pos);
        self.with_js_doc(result, jsdoc);
        result
    }

    // Go: parser.go:4492 parseModifiersForArrowFunction
    pub fn parse_modifiers_for_arrow_function(&mut self) -> ModifierList {
        if self.token == SyntaxKind::AsyncKeyword {
            let pos = self.node_pos();
            self.next_token();
            let modifier = self.factory.new_modifier(SyntaxKind::AsyncKeyword);
            let modifier = self.finish_node(modifier, pos);
            // PORT: Go allocates the one-element slice from nodeSliceArena.
            return self.new_modifier_list(modifier.loc(self.ast), &[modifier]);
        }
        ModifierList::NIL
    }

    // Go: parser.go:4515 parseArrowFunctionExpressionBody
    pub fn parse_arrow_function_expression_body(
        &mut self,
        is_async: bool,
        allow_return_type_in_arrow_function: bool,
    ) -> Node {
        if self.token == SyntaxKind::OpenBraceToken {
            return self.parse_function_block(
                if is_async {
                    ParseFlags::AWAIT
                } else {
                    ParseFlags::NONE
                },
                None, /*diagnosticMessage*/
            );
        }
        if self.token != SyntaxKind::SemicolonToken
            && self.token != SyntaxKind::FunctionKeyword
            && self.token != SyntaxKind::ClassKeyword
            && self.is_start_of_statement()
            && !self.is_start_of_expression_statement()
        {
            // Check if we got a plain statement (i.e. no expression-statements, no function/class expressions/declarations)
            //
            // Here we try to recover from a potential error situation in the case where the
            // user meant to supply a block. For example, if the user wrote:
            //
            //  a =>
            //      let v = 0;
            //  }
            //
            // they may be missing an open brace.  Check to see if that's the case so we can
            // try to recover better.  If we don't do this, then the next close curly we see may end
            // up preemptively closing the containing construct.
            //
            // Note: even when 'IgnoreMissingOpenBrace' is passed, parseBody will still error.
            return self.parse_function_block(
                ParseFlags::IGNORE_MISSING_OPEN_BRACE
                    | if is_async {
                        ParseFlags::AWAIT
                    } else {
                        ParseFlags::NONE
                    },
                None, /*diagnosticMessage*/
            );
        }
        let save_context_flags = self.context_flags;
        self.set_context_flags(NodeFlags::AWAIT_CONTEXT, is_async);
        self.set_context_flags(NodeFlags::YIELD_CONTEXT, false);
        let node =
            self.parse_assignment_expression_or_higher_worker(allow_return_type_in_arrow_function);
        self.context_flags = save_context_flags;
        node
    }

    // Go: parser.go:4544 isStartOfExpressionStatement
    pub fn is_start_of_expression_statement(&mut self) -> bool {
        // As per the grammar, none of '{' or 'function' or 'class' can start an expression statement.
        self.token != SyntaxKind::OpenBraceToken
            && self.token != SyntaxKind::FunctionKeyword
            && self.token != SyntaxKind::ClassKeyword
            && self.token != SyntaxKind::AtToken
            && self.is_start_of_expression()
    }

    // Go: parser.go:4549 parsePossibleParenthesizedArrowFunctionExpression
    pub fn parse_possible_parenthesized_arrow_function_expression(
        &mut self,
        allow_return_type_in_arrow_function: bool,
    ) -> Node {
        let token_pos = self.scanner.token_start();
        if self.not_parenthesized_arrow.contains(&token_pos) {
            return Node::NIL;
        }
        let result = self.parse_parenthesized_arrow_function_expression(
            false, /*allowAmbiguity*/
            allow_return_type_in_arrow_function,
        );
        if result.is_nil() {
            self.not_parenthesized_arrow.insert(token_pos);
        }
        result
    }

    // Go: parser.go:4561 tryParseAsyncSimpleArrowFunctionExpression
    pub fn try_parse_async_simple_arrow_function_expression(
        &mut self,
        allow_return_type_in_arrow_function: bool,
    ) -> Node {
        // We do a check here so that we won't be doing unnecessarily call to "lookAhead"
        if self.token == SyntaxKind::AsyncKeyword
            && self.look_ahead(Parser::next_is_un_parenthesized_async_arrow_function)
        {
            let pos = self.node_pos();
            let jsdoc = self.jsdoc_scanner_info();
            let async_modifier = self.parse_modifiers_for_arrow_function();
            let expr = self.parse_binary_expression_or_higher(OperatorPrecedence::LOWEST);
            return self.parse_simple_arrow_function_expression(
                pos,
                expr,
                allow_return_type_in_arrow_function,
                jsdoc,
                async_modifier,
            );
        }
        Node::NIL
    }

    // Go: parser.go:4573 nextIsUnParenthesizedAsyncArrowFunction
    pub fn next_is_un_parenthesized_async_arrow_function(&mut self) -> bool {
        // AsyncArrowFunctionExpression:
        //      1) async[no LineTerminator here]AsyncArrowBindingIdentifier[?Yield][no LineTerminator here]=>AsyncConciseBody[?In]
        //      2) CoverCallExpressionAndAsyncArrowHead[?Yield, ?Await][no LineTerminator here]=>AsyncConciseBody[?In]
        if self.token == SyntaxKind::AsyncKeyword {
            self.next_token();
            // If the "async" is followed by "=>" token then it is not a beginning of an async arrow-function
            // but instead a simple arrow-function which will be parsed inside "parseAssignmentExpressionOrHigher"
            if self.has_preceding_line_break() || self.token == SyntaxKind::EqualsGreaterThanToken {
                return false;
            }
            // Check for un-parenthesized AsyncArrowFunction
            if !self.is_identifier() {
                return false;
            }
            self.next_token_without_check();
            return !self.has_preceding_line_break()
                && self.token == SyntaxKind::EqualsGreaterThanToken;
        }
        false
    }

    // Go: parser.go:4594 parseSimpleArrowFunctionExpression
    pub fn parse_simple_arrow_function_expression(
        &mut self,
        pos: i32,
        identifier: Node,
        allow_return_type_in_arrow_function: bool,
        jsdoc: JsdocScannerInfo,
        async_modifier: ModifierList,
    ) -> Node {
        self.ensure(
            self.token == SyntaxKind::EqualsGreaterThanToken,
            "parseSimpleArrowFunctionExpression should only have been called if we had a =>",
        );
        let parameter = self.factory.new_parameter_declaration(
            ModifierList::NIL, /*modifiers*/
            Node::NIL,         /*dotDotDotToken*/
            identifier,
            Node::NIL, /*questionToken*/
            Node::NIL, /*typeNode*/
            Node::NIL, /*initializer*/
        );
        let parameter = self.finish_node(parameter, identifier.pos(self.ast));
        let parameters = self.new_node_list(parameter.loc(self.ast), &[parameter]);
        let equals_greater_than_token =
            self.parse_expected_token(SyntaxKind::EqualsGreaterThanToken);
        let body = self.parse_arrow_function_expression_body(
            async_modifier.is_some(), /*isAsync*/
            allow_return_type_in_arrow_function,
        );
        let arrow = self.factory.new_arrow_function(
            async_modifier,
            NodeList::NIL, /*typeParameters*/
            parameters,
            Node::NIL,
            equals_greater_than_token,
            body,
        );
        let result = self.finish_node(arrow, pos);
        self.with_js_doc(result, jsdoc);
        result
    }

    // Go: parser.go:4605 parseConditionalExpressionRest
    // PERF: parsefast2. Most expressions are not conditional: the test of
    // the token is inline (parseOptionalToken takes nothing at another
    // token), and the rest is out of line.
    #[inline]
    pub fn parse_conditional_expression_rest(
        &mut self,
        left_operand: Node,
        pos: i32,
        allow_return_type_in_arrow_function: bool,
    ) -> Node {
        if self.token != SyntaxKind::QuestionToken {
            return left_operand;
        }
        self.parse_conditional_expression_rest_at_question(
            left_operand,
            pos,
            allow_return_type_in_arrow_function,
        )
    }

    /// `parse_conditional_expression_rest` at a `?` token.
    #[inline(never)]
    fn parse_conditional_expression_rest_at_question(
        &mut self,
        left_operand: Node,
        pos: i32,
        allow_return_type_in_arrow_function: bool,
    ) -> Node {
        // Note: we are passed in an expression which was produced from parseBinaryExpressionOrHigher.
        let question_token = self.parse_optional_token(SyntaxKind::QuestionToken);
        if question_token.is_nil() {
            return left_operand;
        }
        // Note: we explicitly 'allowIn' in the whenTrue part of the condition expression, and
        // we do not that for the 'whenFalse' part.
        let save_context_flags = self.context_flags;
        self.set_context_flags(NodeFlags::DISALLOW_IN_CONTEXT, false);
        let true_expression = self.parse_assignment_expression_or_higher_worker(
            false, /*allowReturnTypeInArrowFunction*/
        );
        self.context_flags = save_context_flags;
        let colon_token = self.parse_expected_token(SyntaxKind::ColonToken);
        let false_expression = if node_is_present(self.ast, colon_token) {
            self.parse_assignment_expression_or_higher_worker(allow_return_type_in_arrow_function)
        } else {
            self.create_missing_identifier()
        };
        let conditional = self.factory.new_conditional_expression(
            left_operand,
            question_token,
            true_expression,
            colon_token,
            false_expression,
        );
        self.finish_node(conditional, pos)
    }

    // Go: parser.go:4627 parseBinaryExpressionOrHigher
    pub fn parse_binary_expression_or_higher(&mut self, precedence: OperatorPrecedence) -> Node {
        let pos = self.node_pos();
        let left_operand = self.parse_unary_expression_or_higher();
        self.parse_binary_expression_rest(precedence, left_operand, pos)
    }

    // Go: parser.go:4642 parseBinaryExpressionRest
    pub fn parse_binary_expression_rest(
        &mut self,
        precedence: OperatorPrecedence,
        left_operand: Node,
        pos: i32,
    ) -> Node {
        self.nested(|p| p.parse_binary_expression_rest_level(precedence, left_operand, pos))
    }

    /// The body of this Go function, one guarded level of the parser's
    /// recursion in (`Parser::nested`, D-070).
    fn parse_binary_expression_rest_level(
        &mut self,
        precedence: OperatorPrecedence,
        mut left_operand: Node,
        pos: i32,
    ) -> Node {
        let mut last_operand = left_operand;
        loop {
            // We either have a binary operator here, or we're finished.  We call
            // reScanGreaterToken so that we merge token sequences like > and = into >=
            let operator = self.re_scan_greater_than_token();
            let new_precedence = get_binary_operator_precedence(operator);
            // Check the precedence to see if we should "take" this operator
            // - For left associative operator (all operator but **), consume the operator,
            //   recursively call the function below, and parse binaryExpression as a rightOperand
            //   of the caller if the new precedence of the operator is greater then or equal to the current precedence.
            //   For example:
            //      a - b - c;
            //            ^token; leftOperand = b. Return b to the caller as a rightOperand
            //      a * b - c
            //            ^token; leftOperand = b. Return b to the caller as a rightOperand
            //      a - b * c;
            //            ^token; leftOperand = b. Return b * c to the caller as a rightOperand
            // - For right associative operator (**), consume the operator, recursively call the function
            //   and parse binaryExpression as a rightOperand of the caller if the new precedence of
            //   the operator is strictly grater than the current precedence
            //   For example:
            //      a ** b ** c;
            //             ^^token; leftOperand = b. Return b ** c to the caller as a rightOperand
            //      a - b ** c;
            //            ^^token; leftOperand = b. Return b ** c to the caller as a rightOperand
            //      a ** b - c
            //             ^token; leftOperand = b. Return b to the caller as a rightOperand
            if !should_consume_binary_operator(operator, new_precedence, precedence) {
                break;
            }
            if operator == SyntaxKind::InKeyword && self.in_disallow_in_context() {
                break;
            }
            if operator == SyntaxKind::AsKeyword || operator == SyntaxKind::SatisfiesKeyword {
                // Make sure we *do* perform ASI for constructs like this:
                //    var x = foo
                //    as (Bar)
                // This should be parsed as an initialized variable, followed
                // by a function call to 'as' with the argument 'Bar'
                if self.has_preceding_line_break() {
                    break;
                } else {
                    self.next_token();
                    // When we have 'a ## b as SomeType $$ c' or 'a ## b satisfies SomeType $$ c', where ## and $$
                    // are binary operators, we want to stop parsing when $$ would bind before ## after erasing the
                    // assertion. See https://github.com/microsoft/TypeScript/issues/63527.
                    let mut last_precedence = OperatorPrecedence::HIGHEST;
                    if is_binary_expression(self.ast, last_operand) {
                        last_precedence = get_binary_operator_precedence(
                            last_operand.operator_token(self.ast).kind(self.ast),
                        );
                    }
                    if operator == SyntaxKind::SatisfiesKeyword {
                        let type_node = self.parse_type();
                        left_operand = self.make_satisfies_expression(left_operand, type_node);
                    } else {
                        let type_node = self.parse_type();
                        left_operand = self.make_as_expression(left_operand, type_node);
                    }
                    // Stop if the next operator would bind before the last operator when the assertion is erased.
                    let next_operator = self.re_scan_greater_than_token();
                    let next_precedence = get_binary_operator_precedence(next_operator);
                    if should_consume_binary_operator(
                        next_operator,
                        next_precedence,
                        last_precedence,
                    ) {
                        break;
                    }
                }
            } else {
                let operator_token = self.parse_token_node();
                let right = self.parse_binary_expression_or_higher(new_precedence);
                left_operand =
                    self.make_binary_expression(left_operand, operator_token, right, pos);
                last_operand = left_operand;
            }
        }
        left_operand
    }

    // Go: parser.go:4713 makeSatisfiesExpression
    pub fn make_satisfies_expression(&mut self, expression: Node, type_node: Node) -> Node {
        let node = self.factory.new_satisfies_expression(expression, type_node);
        self.finish_node(node, expression.pos(self.ast))
    }

    // Go: parser.go:4717 makeAsExpression
    pub fn make_as_expression(&mut self, left: Node, right: Node) -> Node {
        let node = self.factory.new_as_expression(left, right);
        self.finish_node(node, left.pos(self.ast))
    }

    // Go: parser.go:4721 makeBinaryExpression
    pub fn make_binary_expression(
        &mut self,
        left: Node,
        operator_token: Node,
        right: Node,
        pos: i32,
    ) -> Node {
        let node = self
            .factory
            .new_binary_expression(left, operator_token, right);
        self.finish_node(node, pos)
    }

    // Go: parser.go:4725 parseUnaryExpressionOrHigher
    pub fn parse_unary_expression_or_higher(&mut self) -> Node {
        // ES7 UpdateExpression:
        //      1) LeftHandSideExpression[?Yield]
        //      2) LeftHandSideExpression[?Yield][no LineTerminator here]++
        //      3) LeftHandSideExpression[?Yield][no LineTerminator here]--
        //      4) ++UnaryExpression[?Yield]
        //      5) --UnaryExpression[?Yield]
        if self.is_update_expression() {
            let pos = self.node_pos();
            let update_expression = self.parse_update_expression();
            if self.token == SyntaxKind::AsteriskAsteriskToken {
                return self.parse_binary_expression_rest(
                    get_binary_operator_precedence(self.token),
                    update_expression,
                    pos,
                );
            }
            return update_expression;
        }
        // ES7 UnaryExpression:
        //      1) UpdateExpression[?yield]
        //      2) delete UpdateExpression[?yield]
        //      3) void UpdateExpression[?yield]
        //      4) typeof UpdateExpression[?yield]
        //      5) + UpdateExpression[?yield]
        //      6) - UpdateExpression[?yield]
        //      7) ~ UpdateExpression[?yield]
        //      8) ! UpdateExpression[?yield]
        let unary_operator = self.token;
        let simple_unary_expression = self.parse_simple_unary_expression();
        if self.token == SyntaxKind::AsteriskAsteriskToken {
            let pos = skip_trivia(self.source_text, simple_unary_expression.pos(self.ast));
            let end = simple_unary_expression.end(self.ast);
            if simple_unary_expression.kind(self.ast) == SyntaxKind::TypeAssertionExpression {
                self.parse_error_at(
                    pos,
                    end,
                    diag::A_type_assertion_expression_is_not_allowed_in_the_left_hand_side_of_an_exponentiation_expression_Consider_enclosing_the_expression_in_parentheses,
                    args![],
                );
            } else {
                self.ensure(
                    is_keyword_or_punctuation(unary_operator),
                    "a unary operator is a keyword or punctuation",
                );
                self.parse_error_at(
                    pos,
                    end,
                    diag::An_unary_expression_with_the_0_operator_is_not_allowed_in_the_left_hand_side_of_an_exponentiation_expression_Consider_enclosing_the_expression_in_parentheses,
                    args![token_to_string(unary_operator)],
                );
            }
        }
        simple_unary_expression
    }

    // Go: parser.go:4764 isUpdateExpression
    pub fn is_update_expression(&self) -> bool {
        match self.token {
            SyntaxKind::PlusToken
            | SyntaxKind::MinusToken
            | SyntaxKind::TildeToken
            | SyntaxKind::ExclamationToken
            | SyntaxKind::DeleteKeyword
            | SyntaxKind::TypeOfKeyword
            | SyntaxKind::VoidKeyword
            | SyntaxKind::AwaitKeyword
            | SyntaxKind::LessThanToken => false,
            _ => true,
        }
    }

    // Go: parser.go:4774 parseUpdateExpression
    pub fn parse_update_expression(&mut self) -> Node {
        let pos = self.node_pos();
        if self.token == SyntaxKind::PlusPlusToken || self.token == SyntaxKind::MinusMinusToken {
            let operator = self.token;
            self.next_token();
            let operand = self.parse_left_hand_side_expression_or_higher();
            let node = self.factory.new_prefix_unary_expression(operator, operand);
            return self.finish_node(node, pos);
        }
        let expression = self.parse_left_hand_side_expression_or_higher();
        if (self.token == SyntaxKind::PlusPlusToken || self.token == SyntaxKind::MinusMinusToken)
            && !self.has_preceding_line_break()
        {
            let operator = self.token;
            self.next_token();
            let node = self
                .factory
                .new_postfix_unary_expression(expression, operator);
            return self.finish_node(node, pos);
        }
        expression
    }

    // Go: parser.go:5119 parseSimpleUnaryExpression
    pub fn parse_simple_unary_expression(&mut self) -> Node {
        self.nested(Self::parse_simple_unary_expression_level)
    }

    /// The body of this Go function, one guarded level of the parser's
    /// recursion in (`Parser::nested`, D-070).
    fn parse_simple_unary_expression_level(&mut self) -> Node {
        match { self.token } {
            SyntaxKind::PlusToken
            | SyntaxKind::MinusToken
            | SyntaxKind::TildeToken
            | SyntaxKind::ExclamationToken => self.parse_prefix_unary_expression(),
            SyntaxKind::DeleteKeyword => self.parse_delete_expression(),
            SyntaxKind::TypeOfKeyword => self.parse_type_of_expression(),
            SyntaxKind::VoidKeyword => self.parse_void_expression(),
            SyntaxKind::LessThanToken => {
                // // This is modified UnaryExpression grammar in TypeScript
                // //  UnaryExpression (modified):
                // //      < type > UnaryExpression
                self.parse_type_assertion()
            }
            // PORT: Go falls through from the await case to the default case.
            SyntaxKind::AwaitKeyword if self.is_await_expression() => self.parse_await_expression(),
            _ => self.parse_update_expression(),
        }
    }

    // Go: parser.go:5149 parsePrefixUnaryExpression
    pub fn parse_prefix_unary_expression(&mut self) -> Node {
        let pos = self.node_pos();
        let operator = self.token;
        self.next_token();
        let operand = self.parse_simple_unary_expression();
        let node = self.factory.new_prefix_unary_expression(operator, operand);
        self.finish_node(node, pos)
    }

    // Go: parser.go:5156 parseDeleteExpression
    pub fn parse_delete_expression(&mut self) -> Node {
        let pos = self.node_pos();
        self.next_token();
        let expression = self.parse_simple_unary_expression();
        let node = self.factory.new_delete_expression(expression);
        self.finish_node(node, pos)
    }

    // Go: parser.go:5162 parseTypeOfExpression
    pub fn parse_type_of_expression(&mut self) -> Node {
        let pos = self.node_pos();
        self.next_token();
        let expression = self.parse_simple_unary_expression();
        let node = self.factory.new_type_of_expression(expression);
        self.finish_node(node, pos)
    }

    // Go: parser.go:5168 parseVoidExpression
    pub fn parse_void_expression(&mut self) -> Node {
        let pos = self.node_pos();
        self.next_token();
        let expression = self.parse_simple_unary_expression();
        let node = self.factory.new_void_expression(expression);
        self.finish_node(node, pos)
    }

    // Go: parser.go:5174 isAwaitExpression
    pub fn is_await_expression(&mut self) -> bool {
        if self.token == SyntaxKind::AwaitKeyword {
            if self.in_await_context() {
                return true;
            }
            // here we are using similar heuristics as 'isYieldExpression'
            return self
                .look_ahead(Parser::next_token_is_identifier_or_keyword_or_literal_on_same_line);
        }
        false
    }

    // Go: parser.go:5185 parseAwaitExpression
    pub fn parse_await_expression(&mut self) -> Node {
        let pos = self.node_pos();
        self.next_token();
        let expression = self.parse_simple_unary_expression();
        let node = self.factory.new_await_expression(expression);
        self.finish_node(node, pos)
    }

    // Go: parser.go:5191 parseTypeAssertion
    pub fn parse_type_assertion(&mut self) -> Node {
        let pos = self.node_pos();
        self.parse_expected(SyntaxKind::LessThanToken);
        let type_node = self.parse_type();
        self.parse_expected(SyntaxKind::GreaterThanToken);
        let expression = self.parse_simple_unary_expression();
        let node = self.factory.new_type_assertion(type_node, expression);
        self.finish_node(node, pos)
    }

    // Go: parser.go:5222 parseLeftHandSideExpressionOrHigher
    pub fn parse_left_hand_side_expression_or_higher(&mut self) -> Node {
        // Original Ecma:
        // LeftHandSideExpression: See 11.2
        //      NewExpression
        //      CallExpression
        //
        // Our simplification:
        //
        // LeftHandSideExpression: See 11.2
        //      MemberExpression
        //      CallExpression
        //
        // See comment in parseMemberExpressionOrHigher on how we replaced NewExpression with
        // MemberExpression to make our lives easier.
        //
        // to best understand the below code, it's important to see how CallExpression expands
        // out into its own productions:
        //
        // CallExpression:
        //      MemberExpression Arguments
        //      CallExpression Arguments
        //      CallExpression[Expression]
        //      CallExpression.IdentifierName
        //      import (AssignmentExpression)
        //      super Arguments
        //      super.IdentifierName
        //
        // Because of the recursion in these calls, we need to bottom out first. There are three
        // bottom out states we can run into: 1) We see 'super' which must start either of
        // the last two CallExpression productions. 2) We see 'import' which must start import call.
        // 3)we have a MemberExpression which either completes the LeftHandSideExpression,
        // or starts the beginning of the first four CallExpression productions.
        let pos = self.node_pos();
        let expression;
        if self.token == SyntaxKind::ImportKeyword {
            if self.look_ahead(Parser::next_token_is_open_paren_or_less_than) {
                // We don't want to eagerly consume all import keyword as import call expression so we look ahead to find "("
                // For example:
                //      var foo3 = require("subfolder
                //      import * as foo1 from "module-from-node
                // We want this import to be a statement rather than import call expression
                self.source_flags = self.source_flags | NodeFlags::POSSIBLY_CONTAINS_DYNAMIC_IMPORT;
                expression = self.parse_keyword_expression();
            } else if self.look_ahead(Parser::next_token_is_dot) {
                // This is an 'import.*' metaproperty (i.e. 'import.meta')
                self.next_token(); // advance past the 'import'
                self.next_token(); // advance past the dot
                let name = self.parse_import_meta_property_name();
                let node = self
                    .factory
                    .new_meta_property(SyntaxKind::ImportKeyword, name);
                expression = self.finish_node(node, pos);
                if is_import_phase_meta_property(self.ast, expression) {
                    if self.token == SyntaxKind::OpenParenToken
                        || self.token == SyntaxKind::LessThanToken
                    {
                        self.source_flags =
                            self.source_flags | NodeFlags::POSSIBLY_CONTAINS_DYNAMIC_IMPORT;
                    }
                } else {
                    self.source_flags =
                        self.source_flags | NodeFlags::POSSIBLY_CONTAINS_IMPORT_META;
                }
            } else {
                expression = self.parse_member_expression_or_higher();
            }
        } else if self.token == SyntaxKind::SuperKeyword {
            expression = self.parse_super_expression();
        } else {
            expression = self.parse_member_expression_or_higher();
        }
        // Now, we *may* be complete.  However, we might have consumed the start of a
        // CallExpression or OptionalExpression.  As such, we need to consume the rest
        // of it here to be complete.
        self.parse_call_expression_rest(pos, expression)
    }

    // Go: parser.go:5291 nextTokenIsDot
    pub fn next_token_is_dot(&mut self) -> bool {
        self.next_token() == SyntaxKind::DotToken
    }

    // Go: parser.go:5295 parseImportMetaPropertyName (ts#63915)
    pub fn parse_import_meta_property_name(&mut self) -> Node {
        if matches!(
            self.token,
            SyntaxKind::DeferKeyword | SyntaxKind::SourceKeyword
        ) && self.current_import_phase_modifier() == SyntaxKind::Unknown
        {
            self.parse_error_at_current_token(
                diag::Keywords_cannot_contain_escape_characters,
                args![],
            );
        }
        self.parse_identifier_name()
    }

    // Go: parser.go:5274 parseSuperExpression
    pub fn parse_super_expression(&mut self) -> Node {
        let pos = self.node_pos();
        let mut expression = self.parse_keyword_expression();
        if self.token == SyntaxKind::LessThanToken {
            let start_pos = self.node_pos();
            let type_arguments = self.try_parse_type_arguments_in_expression();
            if type_arguments.is_some() {
                let end = self.node_pos();
                self.parse_error_at(
                    start_pos,
                    end,
                    diag::X_super_may_not_use_type_arguments,
                    args![],
                );
                if !self.is_template_start_of_tagged_template() {
                    let node = self
                        .factory
                        .new_expression_with_type_arguments(expression, type_arguments);
                    expression = self.finish_node(node, pos);
                }
            }
        }
        if self.token == SyntaxKind::OpenParenToken
            || self.token == SyntaxKind::DotToken
            || self.token == SyntaxKind::OpenBracketToken
        {
            return expression;
        }
        // If we have seen "super" it must be followed by '(' or '.'.
        // If it wasn't then just try to parse out a '.' and report an error.
        self.parse_error_at_current_token(
            diag::X_super_must_be_followed_by_an_argument_list_or_member_access,
            args![],
        );
        // private names will never work with `super` (`super.#foo`), but that's a semantic error, not syntactic
        let name = self.parse_right_side_of_dot(
            true, /*allowIdentifierNames*/
            true, /*allowPrivateIdentifiers*/
            true, /*allowUnicodeEscapeSequenceInIdentifierName*/
        );
        let node = self.factory.new_property_access_expression(
            expression,
            Node::NIL, /*questionDotToken*/
            name,
            NodeFlags::NONE,
        );
        self.finish_node(node, pos)
    }

    // Go: parser.go:5297 isTemplateStartOfTaggedTemplate
    pub fn is_template_start_of_tagged_template(&self) -> bool {
        self.token == SyntaxKind::NoSubstitutionTemplateLiteral
            || self.token == SyntaxKind::TemplateHead
    }

    // Go: parser.go:5301 tryParseTypeArgumentsInExpression
    // PERF: parsefast2. The member and call expression loops call this for
    // nearly every expression, and nearly every call returns at the first
    // test. The test is inline and the speculative parse is out of line, so
    // that return does not pay for the large frame of the parse.
    #[inline]
    pub fn try_parse_type_arguments_in_expression(&mut self) -> NodeList {
        // TypeArguments must not be parsed in JSON files to avoid ambiguity with binary operators.
        // Check the cheap preconditions before saving the parser state: unless the current token is `<`
        // (or `<<`, which reScanLessThanToken would split), there is nothing to speculatively parse and
        // the mark/rewind would be a no-op.
        if self.context_flags.intersects(NodeFlags::JSON_FILE)
            || (self.token != SyntaxKind::LessThanToken
                && self.token != SyntaxKind::LessThanLessThanToken)
        {
            return NodeList::NIL;
        }
        self.try_parse_type_arguments_in_expression_at_less_than()
    }

    /// The part of `try_parse_type_arguments_in_expression` after its first
    /// test.
    #[inline(never)]
    fn try_parse_type_arguments_in_expression_at_less_than(&mut self) -> NodeList {
        let state = self.mark();
        if self.re_scan_less_than_token() == SyntaxKind::LessThanToken {
            self.next_token();
            let type_arguments =
                self.parse_delimited_list(ParsingContext::TypeArguments, Parser::parse_type);
            // If it doesn't have the closing `>` then it's definitely not an type argument list.
            if self.re_scan_greater_than_token() == SyntaxKind::GreaterThanToken {
                self.next_token();
                // We successfully parsed a type argument list. The next token determines whether we want to
                // treat it as such. If the type argument list is followed by `(` or a template literal, as in
                // `f<number>(42)`, we favor the type argument interpretation even though JavaScript would view
                // it as a relational expression.
                if self.can_follow_type_arguments_in_expression() {
                    return type_arguments;
                }
            }
        }
        self.rewind(state);
        NodeList::NIL
    }

    // Go: parser.go:5329 canFollowTypeArgumentsInExpression
    pub fn can_follow_type_arguments_in_expression(&mut self) -> bool {
        match self.token {
            // These tokens can follow a type argument list in a call expression:
            // foo<x>(
            // foo<T> `...`
            // foo<T> `...${100}...`
            SyntaxKind::OpenParenToken
            | SyntaxKind::NoSubstitutionTemplateLiteral
            | SyntaxKind::TemplateHead => return true,
            // A type argument list followed by `<` never makes sense, and a type argument list followed
            // by `>` is ambiguous with a (re-scanned) `>>` operator, so we disqualify both. Also, in
            // this context, `+` and `-` are unary operators, not binary operators.
            SyntaxKind::LessThanToken
            | SyntaxKind::GreaterThanToken
            | SyntaxKind::PlusToken
            | SyntaxKind::MinusToken => return false,
            _ => {}
        }
        // We favor the type argument list interpretation when it is immediately followed by
        // a line break, a binary operator, or something that can't start an expression.
        self.has_preceding_line_break()
            || self.is_binary_operator()
            || !self.is_start_of_expression()
    }

    // Go: parser.go:5348 parseMemberExpressionOrHigher
    pub fn parse_member_expression_or_higher(&mut self) -> Node {
        // Note: to make our lives simpler, we decompose the NewExpression productions and
        // place ObjectCreationExpression and FunctionExpression into PrimaryExpression.
        // like so:
        //
        //   PrimaryExpression : See 11.1
        //      this
        //      Identifier
        //      Literal
        //      ArrayLiteral
        //      ObjectLiteral
        //      (Expression)
        //      FunctionExpression
        //      new MemberExpression Arguments?
        //
        //   MemberExpression : See 11.2
        //      PrimaryExpression
        //      MemberExpression[Expression]
        //      MemberExpression.IdentifierName
        //
        //   CallExpression : See 11.2
        //      MemberExpression
        //      CallExpression Arguments
        //      CallExpression[Expression]
        //      CallExpression.IdentifierName
        //
        // Technically this is ambiguous.  i.e. CallExpression defines:
        //
        //   CallExpression:
        //      CallExpression Arguments
        //
        // If you see: "new Foo()"
        //
        // Then that could be treated as a single ObjectCreationExpression, or it could be
        // treated as the invocation of "new Foo".  We disambiguate that in code (to match
        // the original grammar) by making sure that if we see an ObjectCreationExpression
        // we always consume arguments if they are there. So we treat "new Foo()" as an
        // object creation only, and not at all as an invocation.  Another way to think
        // about this is that for every "new" that we see, we will consume an argument list if
        // it is there as part of the *associated* object creation node.  Any additional
        // argument lists we see, will become invocation expressions.
        //
        // Because there are no other places in the grammar now that refer to FunctionExpression
        // or ObjectCreationExpression, it is safe to push down into the PrimaryExpression
        // production.
        //
        // Because CallExpression and MemberExpression are left recursive, we need to bottom out
        // of the recursion immediately.  So we parse out a primary expression to start with.
        let pos = self.node_pos();
        let expression = self.parse_primary_expression();
        self.parse_member_expression_rest(pos, expression, true /*allowOptionalChain*/)
    }

    // Go: parser.go:5401 parseMemberExpressionRest
    pub fn parse_member_expression_rest(
        &mut self,
        pos: i32,
        mut expression: Node,
        allow_optional_chain: bool,
    ) -> Node {
        loop {
            let mut question_dot_token = Node::NIL;
            let is_property_access;
            if allow_optional_chain && self.is_start_of_optional_property_or_element_access_chain()
            {
                question_dot_token = self.parse_expected_token(SyntaxKind::QuestionDotToken);
                is_property_access = token_is_identifier_or_keyword(self.token);
            } else {
                is_property_access = self.parse_optional(SyntaxKind::DotToken);
            }
            if is_property_access {
                expression =
                    self.parse_property_access_expression_rest(pos, expression, question_dot_token);
                continue;
            }
            // when in the [Decorator] context, we do not parse ElementAccess as it could be part of a ComputedPropertyName
            if (question_dot_token.is_some() || !self.in_decorator_context())
                && self.parse_optional(SyntaxKind::OpenBracketToken)
            {
                expression =
                    self.parse_element_access_expression_rest(pos, expression, question_dot_token);
                continue;
            }
            if self.is_template_start_of_tagged_template() {
                // Absorb type arguments into TemplateExpression when preceding expression is ExpressionWithTypeArguments
                if question_dot_token.is_nil()
                    && is_expression_with_type_arguments(self.ast, expression)
                {
                    let original_expression = expression.expression(self.ast);
                    let original_type_arguments = expression.type_argument_list(self.ast);
                    expression = self.parse_tagged_template_rest(
                        pos,
                        original_expression,
                        question_dot_token,
                        original_type_arguments,
                    );
                    self.unparse_expression_with_type_arguments(
                        original_expression,
                        original_type_arguments,
                        expression,
                    );
                } else {
                    expression = self.parse_tagged_template_rest(
                        pos,
                        expression,
                        question_dot_token,
                        NodeList::NIL, /*typeArguments*/
                    );
                }
                continue;
            }
            if question_dot_token.is_nil() {
                if self.token == SyntaxKind::ExclamationToken && !self.has_preceding_line_break() {
                    self.next_token();
                    let node = self
                        .factory
                        .new_non_null_expression(expression, NodeFlags::NONE);
                    expression = self.finish_node(node, pos);
                    continue;
                }
                let type_arguments = self.try_parse_type_arguments_in_expression();
                if type_arguments.is_some() {
                    let node = self
                        .factory
                        .new_expression_with_type_arguments(expression, type_arguments);
                    expression = self.finish_node(node, pos);
                    continue;
                }
            }
            return expression;
        }
    }

    // Go: parser.go:5447 isStartOfOptionalPropertyOrElementAccessChain
    pub fn is_start_of_optional_property_or_element_access_chain(&mut self) -> bool {
        self.token == SyntaxKind::QuestionDotToken
            && self
                .look_ahead(Parser::next_token_is_identifier_or_keyword_or_open_bracket_or_template)
    }

    // Go: parser.go:5451 nextTokenIsIdentifierOrKeywordOrOpenBracketOrTemplate
    pub fn next_token_is_identifier_or_keyword_or_open_bracket_or_template(&mut self) -> bool {
        self.next_token();
        token_is_identifier_or_keyword(self.token)
            || self.token == SyntaxKind::OpenBracketToken
            || self.is_template_start_of_tagged_template()
    }

    // Go: parser.go:5456 parsePropertyAccessExpressionRest
    pub fn parse_property_access_expression_rest(
        &mut self,
        pos: i32,
        expression: Node,
        question_dot_token: Node,
    ) -> Node {
        let name = self.parse_right_side_of_dot(
            true, /*allowIdentifierNames*/
            true, /*allowPrivateIdentifiers*/
            true, /*allowUnicodeEscapeSequenceInIdentifierName*/
        );
        // PERF: parsefast2. One store read for the Go reads of
        // `expression.Flags` and `expression.Kind` below. The kind of a node
        // does not change.
        let (expression_kind, expression_flags) = parsed_kind_and_flags(self.ast, expression);
        let is_optional_chain = question_dot_token.is_some()
            || self.try_reparse_optional_chain_of(expression, expression_kind, expression_flags);
        let property_access = self.factory.new_property_access_expression(
            expression,
            question_dot_token,
            name,
            if is_optional_chain {
                NodeFlags::OPTIONAL_CHAIN
            } else {
                NodeFlags::NONE
            },
        );
        if is_optional_chain && is_private_identifier(self.ast, name) {
            let loc = self.skip_range_trivia(name.loc(self.ast));
            self.parse_error_at_range(
                loc,
                diag::An_optional_chain_cannot_contain_private_identifiers,
                args![],
            );
        }
        if expression_kind == SyntaxKind::ExpressionWithTypeArguments {
            let type_arguments = expression.type_argument_list(self.ast);
            if type_arguments.is_some() {
                // Positions of the text: the list follows its `<` and is
                // closed by a `>`.
                let loc = TextRange::new(
                    type_arguments.pos(self.ast).saturating_sub(1),
                    skip_trivia(self.source_text, type_arguments.end(self.ast)).saturating_add(1),
                );
                self.parse_error_at_range(
                    loc,
                    diag::An_instantiation_expression_cannot_be_followed_by_a_property_access,
                    args![],
                );
            }
        }
        self.finish_node(property_access, pos)
    }

    // Go: parser.go:5473 tryReparseOptionalChain
    pub fn try_reparse_optional_chain(&mut self, node: Node) -> bool {
        let (kind, flags) = parsed_kind_and_flags(self.ast, node);
        self.try_reparse_optional_chain_of(node, kind, flags)
    }

    /// `try_reparse_optional_chain` of `node`, whose Go `Kind` is `kind` and
    /// `Flags` are `flags`.
    // PERF: parsefast2. The callers read the kind and flags once
    // (`parsed_kind_and_flags`) and use the kind again.
    pub fn try_reparse_optional_chain_of(
        &mut self,
        mut node: Node,
        kind: SyntaxKind,
        flags: NodeFlags,
    ) -> bool {
        if flags.intersects(NodeFlags::OPTIONAL_CHAIN) {
            return true;
        }
        // check for an optional chain in a non-null expression
        if kind == SyntaxKind::NonNullExpression {
            let mut expr = node.expression(self.ast);
            while is_non_null_expression(self.ast, expr)
                && !expr.flags(self.ast).intersects(NodeFlags::OPTIONAL_CHAIN)
            {
                expr = expr.expression(self.ast);
            }
            if expr.flags(self.ast).intersects(NodeFlags::OPTIONAL_CHAIN) {
                // this is part of an optional chain. Walk down from `node` to `expression` and set the flag.
                while is_non_null_expression(self.ast, node) {
                    set_node_flags(
                        self.ast,
                        node,
                        node.flags(self.ast) | NodeFlags::OPTIONAL_CHAIN,
                    );
                    node = node.expression(self.ast);
                }
                return true;
            }
        }
        false
    }

    // Go: parser.go:5495 parseElementAccessExpressionRest
    pub fn parse_element_access_expression_rest(
        &mut self,
        pos: i32,
        expression: Node,
        question_dot_token: Node,
    ) -> Node {
        let mut argument_expression = self.create_missing_identifier();
        if self.token == SyntaxKind::CloseBracketToken {
            let node_pos = self.node_pos();
            self.parse_error_at(
                node_pos,
                node_pos,
                diag::An_element_access_expression_should_take_an_argument,
                args![],
            );
        } else {
            argument_expression = self.parse_expression_allow_in();
        }
        self.parse_expected(SyntaxKind::CloseBracketToken);
        let is_optional_chain =
            question_dot_token.is_some() || self.try_reparse_optional_chain(expression);
        let node = self.factory.new_element_access_expression(
            expression,
            question_dot_token,
            argument_expression,
            if is_optional_chain {
                NodeFlags::OPTIONAL_CHAIN
            } else {
                NodeFlags::NONE
            },
        );
        self.finish_node(node, pos)
    }

    // Go: parser.go:5507 parseCallExpressionRest
    pub fn parse_call_expression_rest(&mut self, pos: i32, mut expression: Node) -> Node {
        loop {
            expression = self
                .parse_member_expression_rest(pos, expression, true /*allowOptionalChain*/);
            let mut type_arguments = NodeList::NIL;
            let question_dot_token = self.parse_optional_token(SyntaxKind::QuestionDotToken);
            if question_dot_token.is_some() {
                type_arguments = self.try_parse_type_arguments_in_expression();
                if self.is_template_start_of_tagged_template() {
                    expression = self.parse_tagged_template_rest(
                        pos,
                        expression,
                        question_dot_token,
                        type_arguments,
                    );
                    continue;
                }
            }
            if type_arguments.is_some() || self.token == SyntaxKind::OpenParenToken {
                // PERF: parsefast2. One store read for the Go reads of
                // `expression.Kind` here and `expression.Flags` in
                // tryReparseOptionalChain. The argument list does not change
                // the flags of `expression`.
                let (mut kind, mut flags) = parsed_kind_and_flags(self.ast, expression);
                // Absorb type arguments into CallExpression when preceding expression is ExpressionWithTypeArguments
                if question_dot_token.is_nil() && kind == SyntaxKind::ExpressionWithTypeArguments {
                    type_arguments = expression.type_argument_list(self.ast);
                    expression = expression.expression(self.ast);
                    (kind, flags) = parsed_kind_and_flags(self.ast, expression);
                }
                let inner = expression;
                let argument_list = self.parse_argument_list();
                self.ensure(
                    flags == expression.flags(self.ast),
                    "the flags read before the arguments are the callee's",
                );
                let is_optional_chain = question_dot_token.is_some()
                    || self.try_reparse_optional_chain_of(expression, kind, flags);
                let node = self.factory.new_call_expression(
                    expression,
                    question_dot_token,
                    type_arguments,
                    argument_list,
                    if is_optional_chain {
                        NodeFlags::OPTIONAL_CHAIN
                    } else {
                        NodeFlags::NONE
                    },
                );
                expression = self.finish_node(node, pos);
                // PERF: parsefast2. Go runs unparseExpressionWithTypeArguments
                // here. `inner` and the type arguments are children of the
                // call, so `finish_node` (overrideParentInImmediateChildren)
                // already set their parents to it, and the Go writes keep
                // them. Each write is a store access here, so it is skipped.
                self.ensure(
                    inner.parent(self.ast) == expression
                        && (type_arguments.is_nil()
                            || type_arguments
                                .nodes(self.ast)
                                .iter()
                                .all(|a| a.parent(self.ast) == expression)),
                    "finish_node set the parents that Go's unparse would",
                );
                continue;
            }
            if question_dot_token.is_some() {
                // We parsed `?.` but then failed to parse anything, so report a missing identifier here.
                self.parse_error_at_current_token(diag::Identifier_expected, args![]);
                let name = self.create_missing_identifier();
                let node = self.factory.new_property_access_expression(
                    expression,
                    question_dot_token,
                    name,
                    NodeFlags::OPTIONAL_CHAIN,
                );
                expression = self.finish_node(node, pos);
            }
            break;
        }
        expression
    }

    // Go: parser.go:5543 parseArgumentList
    pub fn parse_argument_list(&mut self) -> NodeList {
        self.parse_expected(SyntaxKind::OpenParenToken);
        let result = self.parse_delimited_list(
            ParsingContext::ArgumentExpressions,
            Parser::parse_argument_expression,
        );
        self.parse_expected(SyntaxKind::CloseParenToken);
        result
    }

    // Go: parser.go:5550 parseArgumentExpression
    pub fn parse_argument_expression(&mut self) -> Node {
        self.do_in_context(
            NodeFlags::DISALLOW_IN_CONTEXT | NodeFlags::DECORATOR_CONTEXT,
            false,
            Parser::parse_argument_or_array_literal_element,
        )
    }

    // Go: parser.go:5554 parseArgumentOrArrayLiteralElement
    pub fn parse_argument_or_array_literal_element(&mut self) -> Node {
        match self.token {
            SyntaxKind::DotDotDotToken => self.parse_spread_element(),
            SyntaxKind::CommaToken => {
                let node = self.factory.new_omitted_expression();
                let pos = self.node_pos();
                self.finish_node(node, pos)
            }
            _ => self.parse_assignment_expression_or_higher(),
        }
    }

    // Go: parser.go:5564 parseSpreadElement
    pub fn parse_spread_element(&mut self) -> Node {
        let pos = self.node_pos();
        self.parse_expected(SyntaxKind::DotDotDotToken);
        let expression = self.parse_assignment_expression_or_higher();
        let node = self.factory.new_spread_element(expression);
        self.finish_node(node, pos)
    }

    // Go: parser.go:5571 parseTaggedTemplateRest
    pub fn parse_tagged_template_rest(
        &mut self,
        pos: i32,
        tag: Node,
        question_dot_token: Node,
        type_arguments: NodeList,
    ) -> Node {
        let template;
        if self.token == SyntaxKind::NoSubstitutionTemplateLiteral {
            self.re_scan_template_token(true /*isTaggedTemplate*/);
            template = self.parse_literal_expression();
        } else {
            template = self.parse_template_expression(true /*isTaggedTemplate*/);
        }
        let is_optional_chain = question_dot_token.is_some()
            || tag.flags(self.ast).intersects(NodeFlags::OPTIONAL_CHAIN);
        let node = self.factory.new_tagged_template_expression(
            tag,
            question_dot_token,
            type_arguments,
            template,
            if is_optional_chain {
                NodeFlags::OPTIONAL_CHAIN
            } else {
                NodeFlags::NONE
            },
        );
        self.finish_node(node, pos)
    }
}

// Go: parser.go:4503 typeHasArrowFunctionBlockingParseError
// If true, we should abort parsing an error function.
// PORT: Go recurses into the return type of a function type and into a
// parenthesized type, each in tail position; this loops instead, so no
// walk of the tree depends on the parser's nesting bound (D-070).
pub fn type_has_arrow_function_blocking_parse_error(ast: &Ast, node: Node) -> bool {
    let mut node = node;
    loop {
        match node.kind(ast) {
            SyntaxKind::TypeReference => return node_is_missing(ast, node.type_name(ast)),
            SyntaxKind::FunctionType | SyntaxKind::ConstructorType => {
                if is_missing_node_list(ast, node.parameter_list(ast)) {
                    return true;
                }
                node = node.type_(ast);
            }
            SyntaxKind::ParenthesizedType => node = node.type_(ast),
            _ => return false,
        }
    }
}

// Go: parser.go:4635 shouldConsumeBinaryOperator
// shouldConsumeBinaryOperator reports whether an operator binds before the operator represented by currentPrecedence.
// At equal precedence, only the right-associative exponentiation operator binds first.
#[must_use]
pub fn should_consume_binary_operator(
    operator: SyntaxKind,
    operator_precedence: OperatorPrecedence,
    current_precedence: OperatorPrecedence,
) -> bool {
    if operator_precedence > current_precedence {
        return true;
    }
    operator_precedence == current_precedence && operator == SyntaxKind::AsteriskAsteriskToken
}

impl<'a> Parser<'a> {
    // Go: parser/parser.go:5583 parseTemplateExpression
    pub fn parse_template_expression(&mut self, is_tagged_template: bool) -> Node {
        let pos = self.node_pos();
        let head = self.parse_template_head(is_tagged_template);
        let spans = self.parse_template_spans(is_tagged_template);
        let node = self.factory.new_template_expression(head, spans);
        self.finish_node(node, pos)
    }

    // Go: parser/parser.go:5588 parseTemplateSpans
    pub fn parse_template_spans(&mut self, is_tagged_template: bool) -> NodeList {
        let pos = self.node_pos();
        let mut list: Vec<Node> = Vec::new();
        loop {
            let span = self.parse_template_span(is_tagged_template);
            list.push(span);
            if span.literal(self.ast).kind(self.ast) != SyntaxKind::TemplateMiddle {
                break;
            }
        }
        let end = self.node_pos();
        self.new_node_list(TextRange::new(pos, end), &list)
    }

    // Go: parser/parser.go:5601 parseTemplateSpan
    pub fn parse_template_span(&mut self, is_tagged_template: bool) -> Node {
        let pos = self.node_pos();
        let expression = self.parse_expression_allow_in();
        let literal = self.parse_literal_of_template_span(is_tagged_template);
        let node = self.factory.new_template_span(expression, literal);
        self.finish_node(node, pos)
    }

    // Go: parser/parser.go:5608 parsePrimaryExpression
    // PORT: Go `fallthrough` from NoSubstitutionTemplateLiteral into the
    // literal case is one arm with a kind check. Go `break` out of the switch
    // leaves the match and reaches the final identifier parse.
    pub fn parse_primary_expression(&mut self) -> Node {
        self.nested(Self::parse_primary_expression_level)
    }

    /// The body of this Go function, one guarded level of the parser's
    /// recursion in (`Parser::nested`, D-070).
    fn parse_primary_expression_level(&mut self) -> Node {
        match self.token {
            SyntaxKind::NoSubstitutionTemplateLiteral
            | SyntaxKind::NumericLiteral
            | SyntaxKind::BigIntLiteral
            | SyntaxKind::StringLiteral => {
                if self.token == SyntaxKind::NoSubstitutionTemplateLiteral
                    && self
                        .scanner
                        .token_flags()
                        .intersects(TokenFlags::IS_INVALID)
                {
                    self.re_scan_template_token(false /*isTaggedTemplate*/);
                }
                return self.parse_literal_expression();
            }
            SyntaxKind::ThisKeyword
            | SyntaxKind::SuperKeyword
            | SyntaxKind::NullKeyword
            | SyntaxKind::TrueKeyword
            | SyntaxKind::FalseKeyword => {
                return self.parse_keyword_expression();
            }
            SyntaxKind::OpenParenToken => {
                return self.parse_parenthesized_expression();
            }
            SyntaxKind::OpenBracketToken => {
                return self.parse_array_literal_expression();
            }
            SyntaxKind::OpenBraceToken => {
                return self.parse_object_literal_expression();
            }
            SyntaxKind::AsyncKeyword => {
                // Async arrow functions are parsed earlier in parseAssignmentExpressionOrHigher.
                // If we encounter `async [no LineTerminator here] function` then this is an async
                // function; otherwise, its an identifier.
                if self.look_ahead(Parser::next_token_is_function_keyword_on_same_line) {
                    return self.parse_function_expression();
                }
            }
            SyntaxKind::AtToken => {
                return self.parse_decorated_expression();
            }
            SyntaxKind::ClassKeyword => {
                return self.parse_class_expression();
            }
            SyntaxKind::FunctionKeyword => {
                return self.parse_function_expression();
            }
            SyntaxKind::NewKeyword => {
                return self.parse_new_expression_or_new_dot_target();
            }
            SyntaxKind::SlashToken | SyntaxKind::SlashEqualsToken => {
                if self.re_scan_slash_token() == SyntaxKind::RegularExpressionLiteral {
                    return self.parse_literal_expression();
                }
            }
            SyntaxKind::TemplateHead => {
                return self.parse_template_expression(false /*isTaggedTemplate*/);
            }
            SyntaxKind::PrivateIdentifier => {
                return self.parse_private_identifier();
            }
            _ => {}
        }
        self.parse_identifier_with_diagnostic(Some(diag::Expression_expected), None)
    }

    // Go: parser/parser.go:5653 parseParenthesizedExpression
    pub fn parse_parenthesized_expression(&mut self) -> Node {
        let pos = self.node_pos();
        let jsdoc = self.jsdoc_scanner_info();
        self.parse_expected(SyntaxKind::OpenParenToken);
        let expression = self.parse_expression_allow_in();
        self.parse_expected(SyntaxKind::CloseParenToken);
        let node = self.factory.new_parenthesized_expression(expression);
        let result = self.finish_node(node, pos);
        self.with_js_doc(result, jsdoc);
        result
    }

    // Go: parser/parser.go:5664 parseArrayLiteralExpression
    pub fn parse_array_literal_expression(&mut self) -> Node {
        let pos = self.node_pos();
        let open_bracket_position = self.scanner.token_start();
        let open_bracket_parsed = self.parse_expected(SyntaxKind::OpenBracketToken);
        let multi_line = self.has_preceding_line_break();
        let elements = self.parse_delimited_list(
            ParsingContext::ArrayLiteralMembers,
            Parser::parse_argument_or_array_literal_element,
        );
        self.parse_expected_matching_brackets(
            SyntaxKind::OpenBracketToken,
            SyntaxKind::CloseBracketToken,
            open_bracket_parsed,
            open_bracket_position,
        );
        let node = self
            .factory
            .new_array_literal_expression(elements, multi_line);
        self.finish_node(node, pos)
    }

    // Go: parser/parser.go:5674 parseObjectLiteralExpression
    pub fn parse_object_literal_expression(&mut self) -> Node {
        let pos = self.node_pos();
        let open_brace_position = self.scanner.token_start();
        let open_brace_parsed = self.parse_expected(SyntaxKind::OpenBraceToken);
        let multi_line = self.has_preceding_line_break();
        let properties = self.parse_delimited_list(
            ParsingContext::ObjectLiteralMembers,
            Parser::parse_object_literal_element,
        );
        self.parse_expected_matching_brackets(
            SyntaxKind::OpenBraceToken,
            SyntaxKind::CloseBraceToken,
            open_brace_parsed,
            open_brace_position,
        );
        let node = self
            .factory
            .new_object_literal_expression(properties, multi_line);
        self.finish_node(node, pos)
    }

    // Go: parser/parser.go:5684 parseObjectLiteralElement
    pub fn parse_object_literal_element(&mut self) -> Node {
        let pos = self.node_pos();
        let jsdoc = self.jsdoc_scanner_info();
        if self.parse_optional(SyntaxKind::DotDotDotToken) {
            let expression = self.parse_assignment_expression_or_higher();
            let node = self.factory.new_spread_assignment(expression);
            let result = self.finish_node(node, pos);
            self.with_js_doc(result, jsdoc);
            return result;
        }
        let modifiers = self.parse_modifiers_ex(
            true,  /*allowDecorators*/
            false, /*permitConstAsModifier*/
            false, /*stopOnStartOfClassStaticBlock*/
        );
        if self.parse_contextual_modifier(SyntaxKind::GetKeyword) {
            return self.parse_accessor_declaration(
                pos,
                jsdoc,
                modifiers,
                SyntaxKind::GetAccessor,
                ParseFlags::NONE,
            );
        }
        if self.parse_contextual_modifier(SyntaxKind::SetKeyword) {
            return self.parse_accessor_declaration(
                pos,
                jsdoc,
                modifiers,
                SyntaxKind::SetAccessor,
                ParseFlags::NONE,
            );
        }
        let asterisk_token = self.parse_optional_token(SyntaxKind::AsteriskToken);
        let token_is_identifier = self.is_identifier();
        let name = self.parse_property_name();
        // Disallowing of optional property assignments and definite assignment assertion happens in the grammar checker.
        let mut postfix_token = self.parse_optional_token(SyntaxKind::QuestionToken);
        // Decorators, Modifiers, questionToken, and exclamationToken are not supported by property assignments and are reported in the grammar checker
        if postfix_token.is_nil() {
            postfix_token = self.parse_optional_token(SyntaxKind::ExclamationToken);
        }
        if asterisk_token.is_some()
            || self.token == SyntaxKind::OpenParenToken
            || self.token == SyntaxKind::LessThanToken
        {
            return self.parse_method_declaration(
                pos,
                jsdoc,
                modifiers,
                asterisk_token,
                name,
                postfix_token,
                None, /*diagnosticMessage*/
            );
        }
        // check if it is short-hand property assignment or normal property assignment
        // NOTE: if token is EqualsToken it is interpreted as CoverInitializedName production
        // CoverInitializedName[Yield] :
        //     IdentifierReference[?Yield] Initializer[In, ?Yield]
        // this is necessary because ObjectLiteral productions are also used to cover grammar for ObjectAssignmentPattern
        let node;
        let is_shorthand_property_assignment =
            token_is_identifier && self.token != SyntaxKind::ColonToken;
        if is_shorthand_property_assignment {
            let equals_token = self.parse_optional_token(SyntaxKind::EqualsToken);
            let mut initializer = Node::NIL;
            if equals_token.is_some() {
                initializer = self.do_in_context(
                    NodeFlags::DISALLOW_IN_CONTEXT,
                    false,
                    Parser::parse_assignment_expression_or_higher,
                );
            }
            node = self.factory.new_shorthand_property_assignment(
                modifiers,
                name,
                postfix_token,
                equals_token,
                initializer,
            );
        } else {
            self.parse_expected(SyntaxKind::ColonToken);
            let initializer = self.do_in_context(
                NodeFlags::DISALLOW_IN_CONTEXT,
                false,
                Parser::parse_assignment_expression_or_higher,
            );
            node =
                self.factory
                    .new_property_assignment(modifiers, name, postfix_token, initializer);
        }
        self.finish_node(node, pos);
        self.with_js_doc(node, jsdoc);
        node
    }

    // Go: parser/parser.go:5736 parseFunctionExpression
    pub fn parse_function_expression(&mut self) -> Node {
        // GeneratorExpression:
        //      function* BindingIdentifier [Yield][opt](FormalParameters[Yield]){ GeneratorBody }
        //
        // FunctionExpression:
        //      function BindingIdentifier[opt](FormalParameters){ FunctionBody }
        let save_contex_flags = self.context_flags;
        self.set_context_flags(NodeFlags::DECORATOR_CONTEXT, false);
        let pos = self.node_pos();
        let jsdoc = self.jsdoc_scanner_info();
        let modifiers = self.parse_modifiers();
        self.parse_expected(SyntaxKind::FunctionKeyword);
        let asterisk_token = self.parse_optional_token(SyntaxKind::AsteriskToken);
        let is_generator = asterisk_token.is_some();
        let is_async = modifier_list_has_async(self.ast, modifiers);
        let signature_flags = (if is_generator {
            ParseFlags::YIELD
        } else {
            ParseFlags::NONE
        }) | (if is_async {
            ParseFlags::AWAIT
        } else {
            ParseFlags::NONE
        });
        let name = if is_generator && is_async {
            self.do_in_context(
                NodeFlags::YIELD_CONTEXT | NodeFlags::AWAIT_CONTEXT,
                true,
                Parser::parse_optional_binding_identifier,
            )
        } else if is_generator {
            self.do_in_context(
                NodeFlags::YIELD_CONTEXT,
                true,
                Parser::parse_optional_binding_identifier,
            )
        } else if is_async {
            self.do_in_context(
                NodeFlags::AWAIT_CONTEXT,
                true,
                Parser::parse_optional_binding_identifier,
            )
        } else {
            self.parse_optional_binding_identifier()
        };
        let type_parameters = self.parse_type_parameters();
        let parameters = self.parse_parameters(signature_flags);
        let return_type = self.parse_return_type(SyntaxKind::ColonToken, false /*isType*/);
        let body = self.parse_function_block(signature_flags, None /*diagnosticMessage*/);
        self.context_flags = save_contex_flags;
        let result = self.factory.new_function_expression(
            modifiers,
            asterisk_token,
            name,
            type_parameters,
            parameters,
            return_type,
            body,
        );
        self.finish_node(result, pos);
        self.with_js_doc(result, jsdoc);
        result
    }

    // Go: parser/parser.go:5775 parseOptionalBindingIdentifier
    pub fn parse_optional_binding_identifier(&mut self) -> Node {
        if self.is_binding_identifier() {
            return self.parse_binding_identifier();
        }
        Node::NIL
    }

    // Go: parser/parser.go:5782 parseDecoratedExpression
    pub fn parse_decorated_expression(&mut self) -> Node {
        let pos = self.node_pos();
        let jsdoc = self.jsdoc_scanner_info();
        let modifiers = self.parse_modifiers_ex(
            true,  /*allowDecorators*/
            false, /*permitConstAsModifier*/
            false, /*stopOnStartOfClassStaticBlock*/
        );
        if self.token == SyntaxKind::ClassKeyword {
            return self.parse_class_declaration_or_expression(
                pos,
                jsdoc,
                modifiers,
                SyntaxKind::ClassExpression,
            );
        }
        let error_pos = self.node_pos();
        self.parse_error_at(error_pos, error_pos, diag::Expression_expected, args![]);
        let node = self.factory.new_missing_declaration(modifiers);
        self.finish_node(node, pos)
    }

    // Go: parser/parser.go:5793 unparseExpressionWithTypeArguments
    pub fn unparse_expression_with_type_arguments(
        &mut self,
        expression: Node,
        type_arguments: NodeList,
        result: Node,
    ) {
        // force overwrite the `.Parent` of the expression and type arguments to erase the fact that they may have originally been parsed as an ExpressionWithTypeArguments and be parented to such
        if expression.is_some() {
            set_node_parent(self.ast, expression, result);
        }
        if !type_arguments.is_nil() {
            for a in type_arguments.nodes(self.ast).iter() {
                set_node_parent(self.ast, a, result);
            }
        }
    }

    // Go: parser/parser.go:5805 parseNewExpressionOrNewDotTarget
    pub fn parse_new_expression_or_new_dot_target(&mut self) -> Node {
        let pos = self.node_pos();
        self.parse_expected(SyntaxKind::NewKeyword);
        if self.parse_optional(SyntaxKind::DotToken) {
            let name = self.parse_identifier_name();
            let node = self.factory.new_meta_property(SyntaxKind::NewKeyword, name);
            return self.finish_node(node, pos);
        }
        let expression_pos = self.node_pos();
        let primary = self.parse_primary_expression();
        let mut expression = self.parse_member_expression_rest(
            expression_pos,
            primary,
            false, /*allowOptionalChain*/
        );
        let mut type_arguments = NodeList::NIL;
        // Absorb type arguments into NewExpression when preceding expression is ExpressionWithTypeArguments
        if expression.kind(self.ast) == SyntaxKind::ExpressionWithTypeArguments {
            type_arguments = expression.type_argument_list(self.ast);
            expression = expression.expression(self.ast);
        }
        if self.token == SyntaxKind::QuestionDotToken {
            let text = get_text_of_node_from_source_text(
                self.ast,
                self.source_text,
                expression,
                false, /*includeTrivia*/
            );
            self.parse_error_at_current_token(
                diag::Invalid_optional_chain_from_new_expression_Did_you_mean_to_call_0,
                args![text],
            );
        }
        let mut argument_list = NodeList::NIL;
        if self.token == SyntaxKind::OpenParenToken {
            argument_list = self.parse_argument_list();
        }
        let node = self
            .factory
            .new_new_expression(expression, type_arguments, argument_list);
        let result = self.finish_node(node, pos);
        self.unparse_expression_with_type_arguments(expression, type_arguments, result);
        result
    }

    // Go: parser/parser.go:5832 parseKeywordExpression
    pub fn parse_keyword_expression(&mut self) -> Node {
        let pos = self.node_pos();
        let result = self.factory.new_keyword_expression(self.token);
        self.next_token();
        self.finish_node(result, pos)
    }

    // Go: parser/parser.go:5839 parseLiteralExpression
    pub fn parse_literal_expression(&mut self) -> Node {
        let pos = self.node_pos();
        let text = self.scanner.token_value();
        self.charge_text(text);
        let token_flags = self.scanner.token_flags();
        let result = match self.token {
            SyntaxKind::StringLiteral => self.factory.new_string_literal(text, token_flags),
            SyntaxKind::NumericLiteral => self.factory.new_numeric_literal(text, token_flags),
            SyntaxKind::BigIntLiteral => self.factory.new_big_int_literal(text, token_flags),
            SyntaxKind::RegularExpressionLiteral => self
                .factory
                .new_regular_expression_literal(text, token_flags),
            SyntaxKind::NoSubstitutionTemplateLiteral => self
                .factory
                .new_no_substitution_template_literal(text, token_flags),
            // Go panics: the callers are at a literal token.
            _ => {
                self.fail("Unhandled case in parseLiteralExpression");
                self.factory.new_string_literal(text, token_flags)
            }
        };
        self.next_token();
        self.finish_node(result, pos)
    }
}
