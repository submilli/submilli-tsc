//! The repairs that write a whole construct another way (`repairs`): a
//! namespace, a generator, evaluated source, a generic function value and a
//! function called where it is written.

use super::{Edit, Repairs, Site, indent, is_function};
use crate::ast::Ast;
use crate::diagnostic::Help;
use crate::prelude::{ModifierFlags, Node, SyntaxKind};

impl<'p> Repairs<'_, '_, 'p> {
    /// STC0006: the namespace as an object, where it declares nothing but
    /// constants and functions, none of which reads another by its name.
    pub(super) fn namespace(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let namespace = self.around_kind(site.node, SyntaxKind::ModuleDeclaration)?;
        let name = namespace.name(ast);
        let body = namespace.body(ast);
        if name.kind(ast) != SyntaxKind::Identifier
            || body.is_nil()
            || body.kind(ast) != SyntaxKind::ModuleBlock
            || self.has_modifier(namespace, ModifierFlags::AMBIENT)
        {
            return None;
        }
        // (One merged with a class, a function or another namespace: a
        // `const` of the name would be declared twice.)
        if self.is_merged(namespace) {
            return None;
        }
        // (Read by its name in one of its own values, or before it, it would
        // be a `const` read before it has its value.)
        let end = self.end(body);
        for node in self.named(site, name.text(ast))? {
            if node != name
                && self.start(node) < end
                && !self.is_member_name(node)
                && !self.is_later(node)?
            {
                return None;
            }
        }
        // The text of the block stays, comments with it: each statement loses
        // its keywords and takes a comma.
        let mut edits = Vec::new();
        for statement in body.statements(ast).iter() {
            if !self.has_modifier(statement, ModifierFlags::EXPORT) {
                return None;
            }
            match statement.kind(ast) {
                SyntaxKind::VariableStatement => {
                    let list = statement.declaration_list(ast);
                    if !list.flags(ast).intersects(crate::prelude::NodeFlags::CONST) {
                        return None;
                    }
                    let mut keywords = Some(self.start(statement));
                    let mut last = 0;
                    for declaration in list.declarations(ast).nodes(ast).iter() {
                        let name = declaration.name(ast);
                        self.unread_name(site, body, name)?;
                        let value = declaration.initializer(ast);
                        if value.is_nil() || declaration.type_(ast).is_some() {
                            return None;
                        }
                        if let Some(from) = keywords.take() {
                            edits.push(Edit::remove(from, self.start(name)));
                        }
                        edits.push(Edit::new(self.end(name), self.start(value), ": "));
                        // (A `const` has its literal's type, a member not.)
                        if is_literal(ast, value) {
                            edits.push(Edit::insert(self.end(value), " as const"));
                        }
                        last = self.end(value);
                    }
                    edits.push(Edit::new(last, self.end(statement), ","));
                }
                SyntaxKind::FunctionDeclaration
                    if statement.asterisk_token(ast).is_nil()
                        && !self.has_modifier(statement, ModifierFlags::ASYNC)
                        && statement.body(ast).is_some() =>
                {
                    let name = statement.name(ast);
                    self.unread_name(site, body, name)?;
                    edits.push(Edit::remove(self.start(statement), self.start(name)));
                    edits.push(Edit::insert(self.end(statement), ","));
                }
                _ => return None,
            }
        }
        if edits.is_empty() {
            return None;
        }
        let keyword = match namespace.modifiers(ast).nodes(ast).last() {
            Some(modifier) => {
                let end = self.end(modifier);
                self.token_after(site, end)
            }
            None => self.start(namespace),
        };
        edits.push(Edit::new(keyword, self.start(name), "const "));
        edits.push(Edit::insert(self.end(name), " ="));
        edits.push(Edit::insert(self.end(namespace), ";"));
        self.composite(site, edits, "declare an object")
    }

    /// Whether what holds `node` runs later than where it is written: the
    /// body of a function that is neither called where it is written nor given
    /// to a call, which may run it at once.
    fn is_later(&mut self, node: Node) -> Option<bool> {
        let ast = self.ast;
        let mut at = node;
        loop {
            let function = self.around(at, |kind| {
                is_function(kind) || kind == SyntaxKind::SourceFile
            })?;
            if !is_function(function.kind(ast)) {
                return Some(false);
            }
            at = function.parent(ast);
            while at.is_some() && at.kind(ast) == SyntaxKind::ParenthesizedExpression {
                if !self.work.charge(1) {
                    return None;
                }
                at = at.parent(ast);
            }
            if at.is_nil()
                || !matches!(
                    at.kind(ast),
                    SyntaxKind::CallExpression | SyntaxKind::NewExpression
                )
            {
                return Some(true);
            }
        }
    }

    /// The text of `name`, where nothing else in `within` is an identifier
    /// of it.
    fn unread_name(&mut self, site: Site<'p>, within: Node, name: Node) -> Option<&'p str> {
        let ast = self.ast;
        if name.is_nil() || name.kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        let (start, end) = (self.start(within), self.end(within));
        for node in self.named(site, name.text(ast))? {
            let at = self.start(node);
            if node != name && at >= start && at < end && !self.is_member_name(node) {
                return None;
            }
        }
        self.source(site, name)
    }

    /// STC0013: the expression a literal of `eval` holds.
    pub(super) fn evaluated(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let call = site.node.parent(ast);
        if call.is_nil()
            || call.kind(ast) != SyntaxKind::CallExpression
            || call.expression(ast) != site.node
            || site.text.get(site.start..site.end)? != "eval"
        {
            return None;
        }
        let code = call.arguments(ast).first()?;
        if !matches!(
            code.kind(ast),
            SyntaxKind::StringLiteral | SyntaxKind::NoSubstitutionTemplateLiteral
        ) {
            return None;
        }
        let written = self.source(site, code)?;
        let inner = written.get(1..written.len().checked_sub(1)?)?;
        // (One expression, as far as its text tells: no escape, statement or
        // comment.)
        if inner.trim().is_empty()
            || inner.contains(['\\', ';', '\n', '{', '='])
            || inner.contains("//")
            || inner.contains("/*")
        {
            return None;
        }
        self.replace(site, call, format!("({inner})"), "write the code itself")
    }

    /// STC0016: a function that returns the array of what the generator
    /// yields, where its body yields in statements of their own and ends.
    pub(super) fn generator(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let function = self.around(site.node, is_function)?;
        let star = function.asterisk_token(ast);
        let result = function.type_(ast);
        let body = function.body(ast);
        if star.is_nil()
            || self.start(star) != site.start
            || result.is_nil()
            || body.is_nil()
            || result.kind(ast) != SyntaxKind::TypeReference
            || self.end(function).checked_sub(self.start(function))? > super::REWRITTEN
            || !matches!(
                self.source(site, result.type_name(ast))?,
                "Generator" | "Iterable" | "Iterator" | "IterableIterator"
            )
            || !self.named_within(site, function, "items")?.is_empty()
        {
            return None;
        }
        let element = result.type_arguments(ast).first()?;
        let element = self.source(site, element)?;
        let element = if element.contains([' ', '(']) {
            format!("({element})[]")
        } else {
            format!("{element}[]")
        };
        let mut edits = vec![
            Edit::remove(site.start, site.end),
            Edit::new(self.start(result), self.end(result), element.clone()),
        ];
        for node in self.nodes_within(body, |node| is_function(node.kind(ast)))? {
            match node.kind(ast) {
                SyntaxKind::YieldExpression => {
                    let value = node.expression(ast);
                    if node.parent(ast).kind(ast) != SyntaxKind::ExpressionStatement
                        || value.is_nil()
                    {
                        return None;
                    }
                    let spread = if node.asterisk_token(ast).is_some() {
                        "..."
                    } else {
                        ""
                    };
                    edits.push(Edit::new(
                        self.start(node),
                        self.start(value),
                        format!("items.push({spread}"),
                    ));
                    edits.push(Edit::insert(self.end(node), ")"));
                }
                SyntaxKind::ReturnStatement => {
                    if node.expression(ast).is_some() {
                        return None;
                    }
                    edits.push(Edit::new(self.start(node), self.end(node), "return items;"));
                }
                // One that never ends has no array.
                SyntaxKind::WhileStatement | SyntaxKind::DoStatement
                    if is_literal(ast, node.expression(ast)) =>
                {
                    return None;
                }
                SyntaxKind::ForStatement
                    if node.condition(ast).is_nil() || is_literal(ast, node.condition(ast)) =>
                {
                    return None;
                }
                _ => {}
            }
        }
        let open = self.start(body).checked_add(1)?;
        let close = self.end(body).checked_sub(1)?;
        edits.push(Edit::insert(open, format!(" const items: {element} = [];")));
        // (After a statement of no `;`, on a line of its own.)
        let ends = site.text.get(open..close)?.trim_end().ends_with([';', '}']);
        let returned = if ends {
            "return items; "
        } else {
            "\nreturn items; "
        };
        edits.push(Edit::insert(close, returned));
        self.lines(site, edits, "return an array of the values")
    }

    /// The identifiers of the text `name` in `within`.
    pub(super) fn named_within(
        &mut self,
        site: Site<'p>,
        within: Node,
        name: &str,
    ) -> Option<Vec<Node>> {
        let (start, end) = (self.start(within), self.end(within));
        let mut found = self.named(site, name)?;
        found.retain(|node| (start..end).contains(&self.start(*node)));
        Some(found)
    }

    /// STC0050: a generic arrow function that a `const` of the file holds, as
    /// a function's declaration.
    pub(super) fn generic_closure(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let arrow = self.around(site.node, |kind| {
            is_function(kind) || kind == SyntaxKind::SourceFile
        })?;
        if arrow.kind(ast) != SyntaxKind::ArrowFunction
            || self.has_modifier(arrow, ModifierFlags::ASYNC)
        {
            return None;
        }
        let declaration = arrow.parent(ast);
        let statement = declaration.parent(ast).parent(ast);
        if declaration.kind(ast) != SyntaxKind::VariableDeclaration
            || declaration.type_(ast).is_some()
            || declaration.name(ast).kind(ast) != SyntaxKind::Identifier
            || statement.is_nil()
            || statement.parent(ast) != site.root
            || declaration.parent(ast).declarations(ast).nodes(ast).len() != 1
            // (A function's name takes no other value.)
            || !declaration
                .parent(ast)
                .flags(ast)
                .intersects(crate::prelude::NodeFlags::CONST)
        {
            return None;
        }
        let name = self.source(site, declaration.name(ast))?;
        let arrow_token = arrow.equals_greater_than_token(ast);
        let head = self
            .part(site, self.start(arrow), self.start(arrow_token))?
            .trim_end();
        let body = arrow.body(ast);
        // (A comment that no part repeats would be lost.)
        for (from, to) in [
            (self.end(declaration.name(ast)), self.start(arrow)),
            (self.start(arrow_token), self.start(body)),
        ] {
            let between = self.part(site, from, to)?;
            if between.contains("//") || between.contains("/*") {
                return None;
            }
        }
        let written = self.source(site, body)?;
        let body = if body.kind(ast) == SyntaxKind::Block {
            written.to_string()
        } else {
            format!("{{ return {written}; }}")
        };
        let list = declaration.parent(ast);
        self.rewrite(
            site,
            self.start(list),
            self.end(statement),
            format!("function {name}{head} {body}"),
            "declare a function",
        )
    }

    /// STC0080 of row `self-referencing-iife`: the function declared in a
    /// statement of its own, and called after it.
    pub(super) fn called_in_place(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        if site.node.kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        // (Reported at the name's use in the function's own body.)
        let mut function = self.function_around(site.node)?;
        while function != site.root
            && (function.kind(ast) != SyntaxKind::FunctionExpression
                || function.name(ast).is_nil()
                || function.name(ast).text(ast) != site.node.text(ast))
        {
            function = self.function_around(function)?;
        }
        if function == site.root {
            return None;
        }
        let held = function.parent(ast);
        let call = held.parent(ast);
        let statement = call.parent(ast);
        if held.kind(ast) != SyntaxKind::ParenthesizedExpression
            || call.is_nil()
            || call.kind(ast) != SyntaxKind::CallExpression
            || call.expression(ast) != held
            || statement.kind(ast) != SyntaxKind::ExpressionStatement
            || !self.is_listed(statement)
        {
            return None;
        }
        let written = self.source(site, function)?;
        let name = self.source(site, function.name(ast))?;
        // (The name would be the block's then: another use of it outside the
        // function is of another.)
        if self.named(site, name)?.len() != self.named_within(site, function, name)?.len() {
            return None;
        }
        let arguments = self.part(site, self.end(held), self.end(call))?;
        let before = indent(site.text, self.start(statement));
        self.replace(
            site,
            statement,
            format!("{written}\n{before}{name}{arguments};"),
            "declare the function, then call it",
        )
    }

    /// STC0025 of a form whose refusal has no note of its own: the way to
    /// write it that is built.
    pub(super) fn not_lowered(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let node = self.around(site.node, |kind| {
            matches!(
                kind,
                SyntaxKind::GetAccessor
                    | SyntaxKind::SetAccessor
                    | SyntaxKind::FunctionDeclaration
                    | SyntaxKind::SourceFile
            )
        })?;
        if self.start(node) != site.start {
            return None;
        }
        let text = match node.kind(ast) {
            SyntaxKind::GetAccessor | SyntaxKind::SetAccessor
                if node.body(ast).is_nil()
                    && matches!(
                        node.parent(ast).kind(ast),
                        SyntaxKind::InterfaceDeclaration | SyntaxKind::TypeLiteral
                    ) =>
            {
                "declare a property in the accessor's place (`v: number`; `readonly v: number` where it is only read): a class implements it by a pair of accessors too"
            }
            SyntaxKind::FunctionDeclaration if !self.is_listed(node) => {
                "write the branch as a block that holds the function (`{ function f() { … } }`), or declare the function before the statement"
            }
            _ => return None,
        };
        Some(Help::Note {
            text: text.to_string(),
        })
    }
}

/// Whether `value` writes a literal of one value: `"a"`, `1`, `-1`, `true`.
fn is_literal(ast: &Ast, value: Node) -> bool {
    let value = crate::prelude::skip_parentheses(ast, value);
    let is_plain = |kind| {
        matches!(
            kind,
            SyntaxKind::StringLiteral
                | SyntaxKind::NoSubstitutionTemplateLiteral
                | SyntaxKind::NumericLiteral
                | SyntaxKind::BigIntLiteral
                | SyntaxKind::TrueKeyword
                | SyntaxKind::FalseKeyword
        )
    };
    // (`!0` is no literal, and `!0 as const` no constant: TS1355.)
    is_plain(value.kind(ast))
        || value.kind(ast) == SyntaxKind::PrefixUnaryExpression
            && value.operator(ast) != SyntaxKind::ExclamationToken
            && is_plain(value.operand(ast).kind(ast))
}
