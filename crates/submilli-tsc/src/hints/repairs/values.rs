//! The repairs of expressions and calls (`repairs`).

use super::{Edit, REWRITTEN, Repairs, Site, is_function};
use crate::diagnostic::Help;
use crate::prelude::{Node, NodeFlags, SignatureKind, SymbolFlags, SyntaxKind, TypeFlags, TypeId};

impl<'p> Repairs<'_, '_, 'p> {
    /// STC0024, STC0058 and a static method read as a value (STC0037): a
    /// function that calls it, or that constructs the class.
    pub(super) fn wrapped(&mut self, site: Site<'p>) -> Option<Help> {
        let value = self.valued(site)?;
        if value.kind(self.ast) == SyntaxKind::TypeQuery {
            return self.class_type(site, value);
        }
        let written = self.source(site, value)?;
        let (signature, call, label) = match self.only_signature(value, SignatureKind::CALL) {
            Some(signature) => (
                signature,
                written.to_string(),
                "pass a function that calls it",
            ),
            None => (
                self.only_signature(value, SignatureKind::CONSTRUCT)?,
                format!("new {written}"),
                "pass a function that makes an instance",
            ),
        };
        let arrow = self.arrow(value, signature, &call)?;
        let arrow = if self.is_operand(value) {
            format!("({arrow})")
        } else {
            arrow
        };
        self.replace_value(site, value, arrow, label)
    }

    /// The type `typeof C` of a class, `query`, as the type of a function
    /// that makes an instance.
    fn class_type(&mut self, site: Site<'p>, query: Node) -> Option<Help> {
        let ast = self.ast;
        let signature = self.only_signature(query, SignatureKind::CONSTRUCT)?;
        let made = self.source(site, query.expr_name(ast))?;
        // (`(a: A) => C`: the arrow's text, whose body is a call.)
        let arrow = self.arrow(query, signature, made)?;
        let (parameters, _) = arrow.rsplit_once(" => ")?;
        let text = format!("{parameters} => {made}");
        let is_whole = matches!(
            query.parent(ast).kind(ast),
            SyntaxKind::VariableDeclaration
                | SyntaxKind::Parameter
                | SyntaxKind::PropertyDeclaration
                | SyntaxKind::PropertySignature
                | SyntaxKind::TypeAliasDeclaration
        );
        let text = if is_whole { text } else { format!("({text})") };
        self.replace(site, query, text, "take a function that makes an instance")
    }

    /// The expression the diagnostic is of: [`Self::spanned`], or the value
    /// of the declaration or the property it names.
    fn valued(&mut self, site: Site<'p>) -> Option<Node> {
        let ast = self.ast;
        let node = self.spanned(site)?;
        match node.kind(ast) {
            SyntaxKind::PropertyAssignment => return Some(node.initializer(ast)),
            SyntaxKind::BindingElement => return None,
            _ => {}
        }
        let parent = node.parent(ast);
        match parent.kind(ast) {
            SyntaxKind::VariableDeclaration | SyntaxKind::PropertyAssignment
                if parent.name(ast) == node =>
            {
                Some(parent.initializer(ast)).filter(|value| value.is_some())
            }
            SyntaxKind::Parameter
            | SyntaxKind::BindingElement
            | SyntaxKind::PropertyDeclaration
            | SyntaxKind::FunctionDeclaration
            | SyntaxKind::MethodDeclaration
                if parent.name(ast) == node =>
            {
                None
            }
            _ => Some(node),
        }
    }

    /// [`Repairs::replace`] of the value `node`, by its name where it is a
    /// shorthand property (`{ p }`).
    fn replace_value(
        &self,
        site: Site<'p>,
        node: Node,
        text: impl Into<String>,
        label: impl Into<String>,
    ) -> Option<Help> {
        let ast = self.ast;
        let parent = node.parent(ast);
        if parent.kind(ast) == SyntaxKind::ShorthandPropertyAssignment && parent.name(ast) == node {
            let name = node.text(ast);
            return self.replace(site, node, format!("{name}: {}", text.into()), label);
        }
        self.replace(site, node, text, label)
    }

    /// The expression whose text is exactly the diagnostic's.
    pub(super) fn spanned(&mut self, site: Site<'p>) -> Option<Node> {
        let ast = self.ast;
        let mut at = site.node;
        while at.is_some() && at != site.root {
            if !self.work.charge(1) {
                return None;
            }
            let (start, end) = (self.start(at), self.end(at));
            if start < site.start || end > site.end {
                return None;
            }
            if start == site.start && end == site.end {
                return Some(at);
            }
            at = at.parent(ast);
        }
        None
    }

    /// Whether `node` is an operand of a larger expression, where a
    /// function or an operator has to be in parentheses.
    fn is_operand(&self, node: Node) -> bool {
        let ast = self.ast;
        let parent = node.parent(ast);
        match parent.kind(ast) {
            SyntaxKind::BinaryExpression => {
                parent.operator_token(ast).kind(ast) != SyntaxKind::EqualsToken
            }
            SyntaxKind::CallExpression
            | SyntaxKind::NewExpression
            | SyntaxKind::PropertyAccessExpression
            | SyntaxKind::ElementAccessExpression
            | SyntaxKind::NonNullExpression => parent.expression(ast) == node,
            SyntaxKind::ConditionalExpression => parent.condition(ast) == node,
            SyntaxKind::PrefixUnaryExpression
            | SyntaxKind::PostfixUnaryExpression
            | SyntaxKind::TypeOfExpression
            | SyntaxKind::VoidExpression
            | SyntaxKind::AwaitExpression
            | SyntaxKind::AsExpression
            | SyntaxKind::SatisfiesExpression => true,
            _ => false,
        }
    }

    /// STC0008: the element of an array taken out of it.
    pub(super) fn delete(&mut self, site: Site<'p>) -> Option<Help> {
        let (delete, access) = self.deleted(site)?;
        self.element_taken_out(site, delete, access)
    }

    /// STC0599: the element of an array taken out of it, or `undefined`
    /// assigned to the optional property.
    pub(super) fn delete_off(&mut self, site: Site<'p>) -> Option<Help> {
        let (delete, access) = self.deleted(site)?;
        self.element_taken_out(site, delete, access)
            .or_else(|| self.optional_unset(site, delete, access))
    }

    /// The `delete` of `site` where its value is dropped (it is a statement),
    /// and the access that it removes, of no optional chain.
    fn deleted(&mut self, site: Site<'p>) -> Option<(Node, Node)> {
        let ast = self.ast;
        let delete = self.around_kind(site.node, SyntaxKind::DeleteExpression)?;
        let access = crate::prelude::skip_parentheses(ast, delete.expression(ast));
        // (An edit that starts with one of these would go on with a statement
        // before it that has no `;`.)
        let is_edited = matches!(
            access.kind(ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        ) && !access.flags(ast).intersects(NodeFlags::OPTIONAL_CHAIN)
            && delete.parent(ast).kind(ast) == SyntaxKind::ExpressionStatement
            && !self.source(site, access)?.starts_with(['(', '[', '`', '/']);
        is_edited.then_some((delete, access))
    }

    /// The array element `access`, which `delete` removes, taken out of its
    /// array.
    fn element_taken_out(&mut self, site: Site<'p>, delete: Node, access: Node) -> Option<Help> {
        let ast = self.ast;
        // (The value of a `delete` is a boolean, a splice's the elements; a
        // negative index is none to a `delete`, and the last ones' to a
        // splice. A comma's operands would be two arguments of it.)
        if access.kind(ast) != SyntaxKind::ElementAccessExpression {
            return None;
        }
        let argument = access.argument_expression(ast);
        let index = crate::ast::skip_outer_expressions(
            ast,
            argument,
            crate::prelude::OuterExpressionKinds::OEK_ALL,
        );
        if index.kind(ast) == SyntaxKind::PrefixUnaryExpression
            || (argument.kind(ast) == SyntaxKind::BinaryExpression
                && argument.operator_token(ast).kind(ast) == SyntaxKind::CommaToken)
            || !self.work.charge(super::QUESTION)
        {
            return None;
        }
        let list = access.expression(ast);
        let ty = self.recorded_type(list)?;
        // (The index of a `for…in` is a string.)
        let index = self.recorded_type(argument)?;
        if !self.checker.is_array_type(ty)
            || self.checker.is_readonly_array_type(ty)
            || !self
                .checker
                .is_type_assignable_to_kind(index, TypeFlags::NUMBER_LIKE)
        {
            return None;
        }
        let list = self.source(site, list)?;
        let index = self.source(site, argument)?;
        self.replace(
            site,
            delete,
            format!("{list}.splice({index}, 1)"),
            "take the element out of the array, which moves the ones after it",
        )
    }

    /// `undefined` assigned to the optional property `access`, which `delete`
    /// removes, of a receiver whose member a write may set: a class's own
    /// `this`, or a value of one object type (a write through a union is row
    /// `union-member-write`'s error, and one of a type parameter's member
    /// takes the caller's type), at its declared type (a write through a
    /// narrowed one may be row `narrowed-this-member-write`'s).
    fn optional_unset(&mut self, site: Site<'p>, delete: Node, access: Node) -> Option<Help> {
        let ast = self.ast;
        if !self.work.charge(super::QUESTION) {
            return None;
        }
        let member = self.checker.typed_facts().expression(access)?.symbol?;
        let flags = self.checker.sym(member).flags;
        if !flags.contains(SymbolFlags::PROPERTY | SymbolFlags::OPTIONAL)
            || self.checker.is_readonly_symbol_exported(member)
            || !self.is_written_as_declared(access.expression(ast))
        {
            return None;
        }
        let place = self.source(site, access)?;
        self.replace(
            site,
            delete,
            format!("{place} = undefined"),
            "assign `undefined`: a read gives `undefined`, and the object keeps the key (for `in` and `Object.keys`)",
        )
    }

    /// The type the check recorded of the expression `node`, out of its
    /// parentheses: a question about a type that walks no flow again.
    fn recorded_type(&self, node: Node) -> Option<TypeId> {
        self.checker
            .typed_facts()
            .expression(crate::ast::skip_parentheses(self.ast, node))
            .map(|facts| facts.ty)
    }

    /// Whether `receiver` is a class's own `this`, or a value of one object
    /// type which no test narrowed but to a value (out of `undefined` and
    /// `null`).
    fn is_written_as_declared(&mut self, receiver: Node) -> bool {
        let ast = self.ast;
        let mut value = receiver;
        while matches!(
            value.kind(ast),
            SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression
        ) {
            value = value.expression(ast);
        }
        let Some(ty) = self.recorded_type(receiver) else {
            return false;
        };
        if value.kind(ast) == SyntaxKind::ThisKeyword {
            return self.checker.is_this_type_parameter(ty);
        }
        if !self.checker.ty(ty).flags.intersects(TypeFlags::OBJECT) {
            return false;
        }
        let named = self
            .checker
            .typed_facts()
            .expression(value)
            .and_then(|facts| facts.symbol);
        // (A call's or an element's value has no name to narrow by.)
        named.is_none_or(|named| {
            let declared = self.checker.get_type_of_symbol(named);
            self.checker.get_non_nullable_type(declared) == ty
        })
    }

    /// STC0038: a value of the program's own in place of the write.
    pub(super) fn namespace_write(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let access = self.spanned(site)?;
        let assignment = access.parent(ast);
        if access.kind(ast) != SyntaxKind::PropertyAccessExpression
            || assignment.kind(ast) != SyntaxKind::BinaryExpression
            || assignment.left(ast) != access
            || assignment.operator_token(ast).kind(ast) != SyntaxKind::EqualsToken
            || assignment.parent(ast).kind(ast) != SyntaxKind::ExpressionStatement
            || !self.is_listed(assignment.parent(ast))
        {
            return None;
        }
        let written = self.source(site, access)?;
        let name = self.source(site, access.name(ast))?;
        if self.is_taken(site, name)? {
            return None;
        }
        self.replace(
            site,
            access,
            format!("const {name}"),
            format!("declare one of the program's own, and use `{name}` where `{written}` was"),
        )
    }

    /// STC0091: the elements of a tuple one by one.
    pub(super) fn spread_position(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let spread = self.around(site.node, |kind| {
            matches!(kind, SyntaxKind::SpreadElement | SyntaxKind::SourceFile)
        })?;
        if spread == site.root || !self.work.charge(super::QUESTION) {
            return None;
        }
        let list = spread.expression(ast);
        if !self.is_plain_path(list)? {
            return None;
        }
        let ty = self.checker.get_type_at_location(list);
        let count = self.fixed_length(ty)?;
        let list = self.source(site, list)?;
        let elements: Vec<String> = (0..count).map(|at| format!("{list}[{at}]")).collect();
        self.replace(
            site,
            spread,
            elements.join(", "),
            "pass the elements one by one",
        )
    }

    /// The count of elements of the tuple type `ty`, optional ones too, where
    /// it has no rest and is short.
    fn fixed_length(&mut self, ty: TypeId) -> Option<usize> {
        if !self.checker.is_tuple_type(ty) {
            return None;
        }
        let target = self.checker.ty(ty).target();
        let infos = &self.checker.ty(target).as_tuple_type().element_infos;
        let is_fixed = infos.iter().all(|info| {
            !info
                .flags
                .intersects(crate::prelude::ElementFlags::VARIABLE)
        });
        (is_fixed && infos.len() <= 16).then_some(infos.len())
    }

    /// STC0027: the global by its own name, and the runtime's clock for
    /// JavaScript's.
    pub(super) fn absent_global(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let name = self.spanned(site)?;
        let parent = name.parent(ast);
        match site.text.get(site.start..site.end)? {
            "globalThis" if parent.kind(ast) == SyntaxKind::PropertyAccessExpression => {
                let member = parent.name(ast);
                if crate::global_scope::CHECKER_ONLY.contains(&member.text(ast))
                    || !self.work.charge(super::QUESTION)
                {
                    return None;
                }
                // (Its name alone may be another's here.)
                let global = crate::namespace_rules::global_value(self.checker, member.text(ast))?;
                let named = self.checker.resolve_name(
                    parent,
                    member.text(ast),
                    SymbolFlags::VALUE,
                    None,
                    false,
                    false,
                );
                if named != global {
                    return None;
                }
                let member = self.source(site, member)?;
                self.replace(site, parent, member, "a global is read by its name alone")
            }
            "Date"
                if parent.kind(ast) == SyntaxKind::NewExpression
                    && parent.arguments(ast).is_empty() =>
            {
                self.replace(site, parent, "Temporal.Now.instant()", "for the time now")
            }
            "Date"
                if parent.kind(ast) == SyntaxKind::PropertyAccessExpression
                    && parent.name(ast).text(ast) == "now"
                    && parent.parent(ast).kind(ast) == SyntaxKind::CallExpression =>
            {
                self.replace(
                    site,
                    parent.parent(ast),
                    "Temporal.Now.instant().epochMilliseconds",
                    "for the milliseconds now",
                )
            }
            _ => None,
        }
    }

    /// STC0040: the array of that length, with a value at each index.
    pub(super) fn array_constructor(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let call = self.spanned(site)?;
        let length = call.arguments(ast).first()?;
        // (The count of a spread's arguments is not known: they are the
        // elements, or a length.)
        if length.kind(ast) == SyntaxKind::SpreadElement || !self.work.charge(super::QUESTION) {
            return None;
        }
        let ty = self.checker.get_type_at_location(length);
        if !self
            .checker
            .is_type_assignable_to(ty, self.checker.number_type)
        {
            return None;
        }
        let written = self.source(site, length)?;
        let element = match call.type_arguments(ast).first() {
            Some(written) => Some(self.checker.get_type_from_type_node(written)),
            None => self.element_expected(call),
        };
        self.filled(
            site,
            call,
            ("Array.from", &format!("{{ length: {written} }}")),
            element,
        )
    }

    /// The element type of the array type expected of `node`.
    fn element_expected(&mut self, node: Node) -> Option<TypeId> {
        if !self.work.charge(super::QUESTION) {
            return None;
        }
        let expected = self
            .checker
            .get_contextual_type(node, crate::prelude::ContextFlags::NONE);
        if expected.is_nil() || !self.checker.is_array_type(expected) {
            return None;
        }
        self.checker.get_type_arguments(expected).first().copied()
    }

    /// `node` as `<maker>(<source>, (_, i) => <value>)`, the value one of the
    /// type `element`; the maker is `Array.from`, or a value of its type.
    fn filled(
        &mut self,
        site: Site<'p>,
        node: Node,
        (maker, source): (&str, &str),
        element: Option<TypeId>,
    ) -> Option<Help> {
        let value = element.and_then(|element| self.value_of(element));
        let (value, label) = match value {
            Some(value) => (
                value,
                format!(
                    "give each element a value, here {value_code}",
                    value_code = crate::quoting::code(&value)
                ),
            ),
            None => (
                "value",
                "give each element a value (replace `value` with the one at `i`)".to_string(),
            ),
        };
        self.replace(
            site,
            node,
            format!("{maker}({source}, (_, i) => {value})"),
            label,
        )
    }

    /// STC0128: the elements made by a callback, or the callback's
    /// parameter as the source gives it.
    pub(super) fn array_from(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let call = self.around_kind(site.node, SyntaxKind::CallExpression)?;
        let mut arguments = call.arguments(ast).iter();
        let source = arguments.next()?;
        let Some(callback) = arguments.next() else {
            if source.kind(ast) != SyntaxKind::ObjectLiteralExpression {
                return self.source_element(site, source, call.type_arguments(ast).first()?);
            }
            let written = self.source(site, source)?;
            let element = match call.type_arguments(ast).first() {
                Some(written) => Some(self.checker.get_type_from_type_node(written)),
                None => self.element_expected(call),
            };
            // (`from?.(…)` stays one.)
            let mut maker = self.source(site, call.expression(ast))?.to_string();
            if call.question_dot_token(ast).is_some() {
                maker.push_str("?.");
            }
            return self.filled(site, call, (&maker, written), element);
        };
        if !matches!(
            callback.kind(ast),
            SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression
        ) || call.type_arguments(ast).first().is_some()
        {
            return None;
        }
        let parameter = callback.parameters(ast).first()?;
        let written = parameter.type_(ast);
        if written.is_nil() {
            return None;
        }
        self.rewrite(
            site,
            self.end(parameter.name(ast)),
            self.end(written),
            "",
            "the parameter's type, which the source gives",
        )
    }

    /// The type argument `written` of an `Array.from` as the element type of
    /// its source `source`, of one type.
    fn source_element(&mut self, site: Site<'p>, source: Node, written: Node) -> Option<Help> {
        if source.kind(self.ast) == SyntaxKind::SpreadElement || !self.work.charge(super::QUESTION)
        {
            return None;
        }
        let ty = self.checker.get_type_at_location(source);
        if self.checker.ty(ty).flags.intersects(TypeFlags::UNION) {
            return None;
        }
        let element = crate::array_rules::iterated_type(self.checker, ty)?;
        let element = self.type_text(element, written)?;
        self.replace(
            site,
            written,
            element,
            "write the type of the source's elements",
        )
    }

    /// STC0041: a value where the read may have none.
    pub(super) fn stored_read(&mut self, site: Site<'p>) -> Option<Help> {
        let read = self.valued(site)?;
        // (A template's text is not missing: the value in it is. A value is
        // no target of `+=` or `++`.)
        if read.kind(self.ast) == SyntaxKind::TemplateExpression
            || crate::ast::is_write_access(self.ast, read)
        {
            return None;
        }
        let written = self.source(site, read)?;
        if !self.work.charge(super::QUESTION) {
            return None;
        }
        let ty = self.checker.get_type_at_location(read);
        let ty = self.checker.get_non_nullable_type(ty);
        let (value, label) = match self.value_of(ty) {
            Some(value) => (value, "use a value in place of a missing one".to_string()),
            None => (
                "value",
                "use a value in place of a missing one (replace `value` with it)".to_string(),
            ),
        };
        let text = format!("({written} ?? {value})");
        self.replace_value(site, read, text, label)
    }

    /// The text of `value` as one argument of a call: a comma expression in
    /// parentheses.
    fn as_argument(&mut self, site: Site<'p>, value: Node) -> Option<String> {
        let ast = self.ast;
        let written = self.source(site, value)?;
        let is_list = value.kind(ast) == SyntaxKind::BinaryExpression
            && value.operator_token(ast).kind(ast) == SyntaxKind::CommaToken;
        Some(if is_list {
            format!("({written})")
        } else {
            written.to_string()
        })
    }

    /// STC0043: an `Error` of the value.
    pub(super) fn thrown(&mut self, site: Site<'p>) -> Option<Help> {
        let value = self.spanned(site)?;
        let written = self.as_argument(site, value)?;
        if !self.work.charge(super::QUESTION) {
            return None;
        }
        let ty = self.checker.get_type_at_location(value);
        let text = if self
            .checker
            .is_type_assignable_to(ty, self.checker.string_type)
        {
            format!("new Error({written})")
        } else {
            format!("new Error(String({written}))")
        };
        self.replace(site, value, text, "throw an `Error`")
    }

    /// STC0045: the invalid escapes with their backslash escaped.
    pub(super) fn template_escape(&mut self, site: Site<'p>) -> Option<Help> {
        let written = self.part(site, site.start, site.end)?;
        let mut edits = Vec::new();
        let mut rest = written;
        while let Some(found) = rest.find('\\') {
            let after = rest.get(found.checked_add(1)?..)?;
            let at = site
                .start
                .checked_add(written.len().checked_sub(rest.len())?)?
                .checked_add(found)?;
            if is_invalid_escape(after) {
                edits.push(Edit::insert(at, "\\"));
            }
            let mut letters = after.chars();
            letters.next();
            rest = letters.as_str();
        }
        edits.push(Edit::insert(site.start, ""));
        edits.push(Edit::insert(site.end, ""));
        if edits.len() == 2 {
            return None;
        }
        self.composite(site, edits, "escape the backslash")
    }

    /// STC0047: a call with the parts and the values.
    pub(super) fn tagged_template(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let tagged = self.around_kind(site.node, SyntaxKind::TaggedTemplateExpression)?;
        // (With its type arguments.)
        let template = tagged.template(ast);
        let tag = self
            .part(site, self.start(tagged), self.start(template))?
            .trim_end();
        if tag.contains("//") {
            return None;
        }
        let mut parts = Vec::new();
        let mut values = Vec::new();
        if template.kind(ast) == SyntaxKind::TemplateExpression {
            parts.push(quoted(template.head(ast).text(ast)));
            for span in template.template_spans(ast).nodes(ast).iter() {
                values.push(self.as_argument(site, span.expression(ast))?);
                parts.push(quoted(span.literal(ast).text(ast)));
            }
        } else {
            parts.push(quoted(template.text(ast)));
        }
        if !self.work.charge_each(
            parts.iter().map(String::len).fold(0, usize::saturating_add),
            1,
        ) {
            return None;
        }
        let mut arguments = vec![format!("[{}]", parts.join(", "))];
        arguments.extend(values);
        let text = format!("{tag}({})", arguments.join(", "));
        if text.len() > REWRITTEN {
            return None;
        }
        self.replace(
            site,
            tagged,
            text,
            "call the function with the parts and the values",
        )
    }

    /// STC0066: both of the values a loose comparison would match.
    pub(super) fn nullish_equality(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let comparison = self.around_kind(site.node, SyntaxKind::BinaryExpression)?;
        let is_nullish = |node: Node| {
            node.kind(ast) == SyntaxKind::NullKeyword
                || node.kind(ast) == SyntaxKind::Identifier && node.text(ast) == "undefined"
        };
        let (left, right) = (comparison.left(ast), comparison.right(ast));
        let operand = if is_nullish(right) { left } else { right };
        if !self.is_plain_path(operand)? {
            return None;
        }
        let written = self.source(site, operand)?;
        let text = if comparison.operator_token(ast).kind(ast) == SyntaxKind::EqualsEqualsToken {
            format!("({written} === null || {written} === undefined)")
        } else {
            format!("({written} !== null && {written} !== undefined)")
        };
        self.replace(site, comparison, text, "test for both values")
    }

    /// Whether `node` is a variable or a path of named members from one, which
    /// reading it twice does not change.
    fn is_plain_path(&mut self, node: Node) -> Option<bool> {
        let ast = self.ast;
        let mut at = node;
        loop {
            if !self.work.charge(1) {
                return None;
            }
            match at.kind(ast) {
                SyntaxKind::Identifier | SyntaxKind::ThisKeyword => return Some(true),
                SyntaxKind::PropertyAccessExpression => at = at.expression(ast),
                _ => return Some(false),
            }
        }
    }

    /// STC0067: both operands as numbers.
    pub(super) fn relational(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let comparison = self.around_kind(site.node, SyntaxKind::BinaryExpression)?;
        let mut edits = Vec::new();
        for operand in [comparison.left(ast), comparison.right(ast)] {
            if !self.work.charge(super::QUESTION) {
                return None;
            }
            let ty = self.checker.get_type_at_location(operand);
            let flags = self.checker.ty(ty).flags;
            if flags.intersects(TypeFlags::NUMBER_LIKE) {
                continue;
            }
            // (`Number` of a bigint may be another number.)
            if self.checker.maybe_type_of_kind(ty, TypeFlags::BIG_INT_LIKE) {
                return None;
            }
            if !self.is_converted(ty) {
                return None;
            }
            edits.push(Edit::insert(self.start(operand), "Number("));
            edits.push(Edit::insert(self.end(operand), ")"));
        }
        self.composite(site, edits, "compare numbers")
    }

    /// STC0068: the operand as a number.
    pub(super) fn unary(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let unary = self.around_kind(site.node, SyntaxKind::PrefixUnaryExpression)?;
        let operand = crate::prelude::skip_parentheses(ast, unary.operand(ast));
        if !self.work.charge(super::QUESTION) {
            return None;
        }
        let ty = self.checker.get_type_at_location(operand);
        if !self.is_converted(ty) {
            return None;
        }
        let written = self.source(site, operand)?;
        let sign = match unary.operator(ast) {
            SyntaxKind::PlusToken => "",
            SyntaxKind::MinusToken => "-",
            SyntaxKind::TildeToken => "~",
            _ => return None,
        };
        self.replace(
            site,
            unary,
            format!("{sign}Number({written})"),
            "convert the value to a number",
        )
    }

    /// Whether `Number(value)` takes each value of the type `ty`.
    fn is_converted(&mut self, ty: TypeId) -> bool {
        let primitives = TypeFlags::STRING_LIKE
            .union(TypeFlags::NUMBER_LIKE)
            .union(TypeFlags::BOOLEAN_LIKE)
            .union(TypeFlags::BIG_INT_LIKE);
        let ty = self.checker.get_base_constraint_or_type(ty);
        let members = if self.checker.ty(ty).flags.intersects(TypeFlags::UNION) {
            self.checker.ty(ty).types()
        } else {
            &[ty][..]
        };
        members
            .iter()
            .all(|&member| self.checker.ty(member).flags.intersects(primitives))
    }

    /// STC0075: the write under a test of the value's kind.
    pub(super) fn union_write(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let access = self.spanned(site)?;
        if access.kind(ast) != SyntaxKind::PropertyAccessExpression {
            return None;
        }
        let value = access.expression(ast);
        if !self.is_plain_path(value)? {
            return None;
        }
        let statement = self.around(access, |kind| {
            is_function(kind)
                || matches!(
                    kind,
                    SyntaxKind::ExpressionStatement | SyntaxKind::SourceFile
                )
        })?;
        if statement.kind(ast) != SyntaxKind::ExpressionStatement {
            return None;
        }
        let (name, literal) = self.discriminant(value, access.name(ast).text(ast))?;
        let written = self.source(site, value)?;
        let write = self.source(site, statement)?;
        let tested = format!("if ({written}.{name} === {literal}) {{ {write} }}");
        self.replace(
            site,
            statement,
            // (An `else` after it is of the `if` around it.)
            if self.is_listed(statement) {
                tested
            } else {
                format!("{{ {tested} }}")
            },
            format!("write it where the value is known, here of the {name} {literal_code}, and once for each other", literal_code = crate::quoting::code(&literal)),
        )
    }

    /// A member that tells the members of the union type of `value` apart
    /// by a literal, but `written`, and the first one's literal.
    fn discriminant(&mut self, value: Node, written: &str) -> Option<(String, String)> {
        if !self.work.charge(super::QUESTION) {
            return None;
        }
        let ty = self.checker.get_type_at_location(value);
        if !self.checker.ty(ty).flags.intersects(TypeFlags::UNION) {
            return None;
        }
        let members = self.checker.ty(ty).types().to_vec();
        let first = *members.first()?;
        for property in self.checker.get_properties_of_type(first).to_vec() {
            if !self.work.charge_each(members.len(), 8) {
                return None;
            }
            let name = self.checker.sym(property).name.clone();
            let shown = self.checker.symbol_to_string(property);
            if shown == written
                || !crate::scanner_util::is_identifier_text(
                    &shown,
                    crate::prelude::LanguageVariant::STANDARD,
                )
            {
                continue;
            }
            let literal = self.checker.get_type_of_symbol(property);
            let apart = members.iter().enumerate().all(|(index, &member)| {
                let own = self.checker.get_property_of_type(member, &name);
                if own.is_nil() {
                    return false;
                }
                let ty = self.checker.get_type_of_symbol(own);
                self.checker.ty(ty).flags.intersects(
                    TypeFlags::STRING_LITERAL
                        .union(TypeFlags::NUMBER_LITERAL)
                        .union(TypeFlags::BOOLEAN_LITERAL),
                ) && (index == 0 || ty != literal)
            });
            if apart {
                return Some((shown, self.type_text(literal, value)?));
            }
        }
        None
    }

    /// STC0089: the nearest depth whose type is known.
    pub(super) fn flat_depth(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let call = self.around_kind(site.node, SyntaxKind::CallExpression)?;
        let depth = call.arguments(ast).first()?;
        let written = self.source(site, depth)?;
        let (text, label) = if written.parse::<f64>().is_ok_and(|depth| depth > 20.0) {
            ("20", "flatten twenty levels")
        } else if depth.kind(ast) == SyntaxKind::PrefixUnaryExpression
            && depth.operator(ast) == SyntaxKind::MinusToken
            && depth.operand(ast).kind(ast) == SyntaxKind::NumericLiteral
        {
            ("0", "copy the array")
        } else {
            return None;
        };
        self.replace(site, depth, text, label)
    }

    /// STC0125: the forms of a regular expression that have another
    /// spelling.
    pub(super) fn regex(&self, site: Site<'p>) -> Option<Help> {
        let text = match site.text.get(site.start..site.end)? {
            "[]" => "[^\\s\\S]",
            "[^]" => "[\\s\\S]",
            _ => return None,
        };
        self.rewrite(site, site.start, site.end, text, "write the class")
    }

    /// STC0126: a spread of the value that was to be the prototype.
    pub(super) fn prototype(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let property = site.node.parent(ast);
        if property.is_nil()
            || property.kind(ast) != SyntaxKind::PropertyAssignment
            || property.name(ast) != site.node
            || property.initializer(ast).kind(ast) == SyntaxKind::NullKeyword
        {
            return None;
        }
        let value = property.initializer(ast);
        let written = self.source(site, value)?;
        let written = if value.kind(ast) == SyntaxKind::Identifier {
            format!("...{written}")
        } else {
            format!("...({written})")
        };
        let label = "copy the properties of the value";
        let mut before = None;
        let mut first = None;
        for own in property.parent(ast).properties(ast).iter() {
            if own == property || !self.work.charge(1) {
                break;
            }
            first = first.or(Some(own));
            before = Some(own);
        }
        let (Some(first), Some(before)) = (first, before) else {
            return self.replace(site, property, written, label);
        };
        // The object's own properties hide the prototype's, so the copy goes
        // before them: the value runs before theirs then.
        if !self.is_plain_path(value)? {
            return None;
        }
        // The property goes with the comma before it; where a comment is
        // between them, that stays, and the comma after goes.
        let (from, to) = (self.end(before), self.start(property));
        let removed = if self.part(site, from, to)?.trim() == "," {
            Edit::remove(from, self.end(property))
        } else {
            let end = self.end(property);
            let next = self.token_after(site, end);
            let is_comma = site.text.get(next..)?.starts_with(',');
            Edit::remove(to, if is_comma { next.checked_add(1)? } else { end })
        };
        self.composite(
            site,
            vec![
                Edit::insert(self.start(first), format!("{written}, ")),
                removed,
            ],
            label,
        )
    }

    /// STC0155: the array as one element.
    pub(super) fn concat_element(&mut self, site: Site<'p>) -> Option<Help> {
        let value = self.spanned(site)?;
        if value.kind(self.ast) == SyntaxKind::SpreadElement {
            return None;
        }
        let written = self.source(site, value)?;
        self.replace(site, value, format!("[{written}]"), "add it as one element")
    }

    /// STC0156: the method that gives a new array.
    pub(super) fn tuple_order(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let call = self.around_kind(site.node, SyntaxKind::CallExpression)?;
        let callee = call.expression(ast);
        if callee.kind(ast) != SyntaxKind::PropertyAccessExpression {
            return None;
        }
        let name = callee.name(ast);
        let copying = match name.text(ast) {
            "reverse" => "toReversed",
            "sort" => "toSorted",
            _ => return None,
        };
        self.replace(site, name, copying, "make a new array, and use the result")
    }

    /// STC0173: a copy of its own kind.
    pub(super) fn spread_built_in(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let spread = self.around(site.node, |kind| {
            matches!(kind, SyntaxKind::SpreadAssignment | SyntaxKind::SourceFile)
        })?;
        let literal = spread.parent(ast);
        if spread == site.root
            || literal.kind(ast) != SyntaxKind::ObjectLiteralExpression
            || literal.properties(ast).len() != 1
        {
            return None;
        }
        let value = spread.expression(ast);
        let written = self.source(site, value)?;
        if !self.work.charge(super::QUESTION) {
            return None;
        }
        let ty = self.checker.get_type_at_location(value);
        if !self.checker.is_array_or_tuple_type(ty) {
            return None;
        }
        self.replace(site, literal, format!("[...{written}]"), "copy the array")
    }

    /// STC0175: a new object of both.
    pub(super) fn object_assign(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let call = self.around_kind(site.node, SyntaxKind::CallExpression)?;
        // (A statement's call is for the write to its target.)
        if call.parent(ast).kind(ast) == SyntaxKind::ExpressionStatement
            || self.source(site, call.expression(ast))? != "Object.assign"
        {
            return None;
        }
        let mut parts = Vec::new();
        for argument in call.arguments(ast).iter() {
            if argument.kind(ast) == SyntaxKind::SpreadElement {
                return None;
            }
            parts.push(format!("...{}", self.source(site, argument)?));
        }
        let text = format!("{{ {} }}", parts.join(", "));
        if text.len() > REWRITTEN {
            return None;
        }
        let text = if self.starts_body(call)? {
            format!("({text})")
        } else {
            text
        };
        self.replace(site, call, text, "make a new object, which has both types")
    }

    /// Whether `node` starts an arrow function's body or a statement, where
    /// a `{` opens a block.
    fn starts_body(&mut self, node: Node) -> Option<bool> {
        let ast = self.ast;
        let start = self.start(node);
        let mut at = node;
        loop {
            if !self.work.charge(1) {
                return None;
            }
            let parent = at.parent(ast);
            match parent.kind(ast) {
                SyntaxKind::ArrowFunction => return Some(parent.body(ast) == at),
                SyntaxKind::ExpressionStatement => return Some(true),
                _ if parent.is_nil() || self.start(parent) != start => return Some(false),
                _ => at = parent,
            }
        }
    }
}

/// Whether the escape a backslash makes with `after`, the text past it, is
/// invalid in a template.
fn is_invalid_escape(after: &str) -> bool {
    let hexadecimal = |text: &str, count: usize| {
        text.len() >= count
            && text
                .bytes()
                .take(count)
                .all(|byte| byte.is_ascii_hexdigit())
    };
    let mut letters = after.chars();
    match letters.next() {
        Some('x') => !hexadecimal(letters.as_str(), 2),
        Some('u') => match letters.as_str().strip_prefix('{') {
            Some(code) => code
                .split_once('}')
                .and_then(|(code, _)| code_point(code))
                .is_none_or(|code| code > 0x10_FFFF),
            None => !hexadecimal(letters.as_str(), 4),
        },
        Some('0') => letters.next().is_some_and(|next| next.is_ascii_digit()),
        Some('1'..='9') => true,
        _ => false,
    }
}

/// The number that the hexadecimal digits of `code` write.
fn code_point(code: &str) -> Option<u32> {
    if code.is_empty() {
        return None;
    }
    code.chars().try_fold(0_u32, |value, digit| {
        let (zero, ten) = match digit {
            '0'..='9' => ('0', 0),
            'a'..='f' => ('a', 10),
            'A'..='F' => ('A', 10),
            _ => return None,
        };
        let digit = u32::from(digit).checked_sub(u32::from(zero))?;
        value.checked_mul(16)?.checked_add(digit)?.checked_add(ten)
    })
}

/// `text`, a template's part, as a string literal.
fn quoted(text: &str) -> String {
    let mut written = String::from("\"");
    for c in crate::sources::text_of(text).chars() {
        match c {
            '"' => written.push_str("\\\""),
            '\\' => written.push_str("\\\\"),
            '\n' => written.push_str("\\n"),
            '\r' => written.push_str("\\r"),
            '\t' => written.push_str("\\t"),
            // (`\0` before a digit is an octal escape.)
            c if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') => {
                written.push_str(&format!("\\u{:04x}", u32::from(c)));
            }
            c => written.push(c),
        }
    }
    written.push('"');
    written
}
