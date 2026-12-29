//! The repairs of variables, functions, enums, patterns and `try`
//! statements (`repairs`).

use super::{Edit, Repairs, Site, is_function};
use crate::diagnostic::Help;
use crate::prelude::{ModifierFlags, Node, SyntaxKind};

/// The scope of a `var`, were it a `let`, and where it is declared.
#[derive(Clone, Copy, Debug)]
struct Scope {
    start: usize,
    end: usize,
    declared: usize,
}

impl<'p> Repairs<'_, '_, 'p> {
    /// STC0005: the declaration without the decorator.
    pub(super) fn decorator(&mut self, site: Site<'p>) -> Option<Help> {
        let end = self.space_after(site, site.end);
        self.rewrite(site, site.start, end, "", "the decorator")
    }

    /// STC0007: `let`, where it binds every use of the name as the `var`
    /// did (I-748).
    pub(super) fn var(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let list = self.around_kind(site.node, SyntaxKind::VariableDeclarationList)?;
        let function = self.function_around(list)?;
        for declaration in list.declarations(ast).nodes(ast).iter() {
            for name in self.bound_names(declaration.name(ast))? {
                let text = name.text(ast);
                let known = self.lets.get(&(function, text)).copied();
                let may_be = match known {
                    Some(may_be) => may_be,
                    None => {
                        let may_be = self.may_be_let(site, function, text)?;
                        self.lets.insert((function, text), may_be);
                        may_be
                    }
                };
                if !may_be {
                    return None;
                }
            }
        }
        if site.text.get(site.start..site.end)? != "var" {
            return None;
        }
        self.rewrite(
            site,
            site.start,
            site.end,
            "let",
            "declare it in its block, which holds every use",
        )
    }

    /// The identifiers the binding name `name` declares.
    fn bound_names(&mut self, name: Node) -> Option<Vec<Node>> {
        let ast = self.ast;
        let mut names = Vec::new();
        let mut stack = vec![name];
        while let Some(name) = stack.pop() {
            if !self.work.charge(1) {
                return None;
            }
            if name.kind(ast) == SyntaxKind::Identifier {
                names.push(name);
            } else {
                for element in name.elements(ast).iter() {
                    if element.name(ast).is_some() {
                        stack.push(element.name(ast));
                    }
                }
            }
        }
        Some(names)
    }

    /// Whether every `var` of the name `name` in `function` may be a `let`:
    /// each has a value where it is declared, its scope as a `let` holds no
    /// other's, and each use of the name in the function is in one of the
    /// scopes, after the declaration. A use in a function made in a loop
    /// reads the one variable every turn shares, which a `let` does not
    /// have.
    fn may_be_let(&mut self, site: Site<'p>, function: Node, name: &str) -> Option<bool> {
        let ast = self.ast;
        let (from, to) = (self.start(function), self.end(function));
        let mut scopes: Vec<Scope> = Vec::new();
        let mut uses: Vec<(usize, Node)> = Vec::new();
        for node in self.named(site, name)? {
            let at = self.start(node);
            if at < from || at >= to || self.is_member_name(node) {
                continue;
            }
            uses.push((at, node));
            let parent = node.parent(ast);
            let declares = matches!(
                parent.kind(ast),
                SyntaxKind::VariableDeclaration | SyntaxKind::BindingElement
            ) && parent.name(ast) == node;
            if !declares {
                // Another declaration of the name (a parameter, a function).
                if parent.name(ast) == node {
                    return Some(false);
                }
                continue;
            }
            let declaration = self.around(parent, |kind| {
                matches!(
                    kind,
                    SyntaxKind::VariableDeclaration | SyntaxKind::Parameter
                )
            })?;
            let list = declaration.parent(ast);
            if list.kind(ast) != SyntaxKind::VariableDeclarationList
                || self.is_block_scoped(list)
                || self.function_around(list)? != function
            {
                return Some(false);
            }
            let holder = list.parent(ast);
            let is_iteration = matches!(
                holder.kind(ast),
                SyntaxKind::ForInStatement | SyntaxKind::ForOfStatement
            );
            if declaration.initializer(ast).is_nil() && !is_iteration {
                return Some(false);
            }
            let scope = if holder.kind(ast) == SyntaxKind::VariableStatement {
                // (`if (c) var x = 1;`: a `let` has to be in a list.)
                if !self.is_listed(holder) {
                    return Some(false);
                }
                let list = holder.parent(ast);
                if matches!(
                    list.kind(ast),
                    SyntaxKind::CaseClause | SyntaxKind::DefaultClause
                ) {
                    list.parent(ast)
                } else {
                    list
                }
            } else {
                holder
            };
            scopes.push(Scope {
                start: self.start(scope),
                end: self.end(scope),
                declared: self.start(declaration),
            });
        }
        scopes.sort_unstable_by_key(|scope| scope.start);
        if scopes
            .iter()
            .zip(scopes.iter().skip(1))
            .any(|(one, next)| next.start < one.end)
        {
            return Some(false);
        }
        for (at, node) in uses {
            let after = scopes.partition_point(|scope| scope.start <= at);
            let Some(scope) = after.checked_sub(1).and_then(|index| scopes.get(index)) else {
                return Some(false);
            };
            if at >= scope.end || at < scope.declared {
                return Some(false);
            }
            // In a function inside this one, in a loop around the variable.
            if self.function_around(node)? != function && self.is_in_loop(scope, site, function)? {
                return Some(false);
            }
        }
        Some(true)
    }

    /// Whether the variable declared at `scope` is in a loop of `function`.
    fn is_in_loop(&mut self, scope: &Scope, site: Site<'p>, function: Node) -> Option<bool> {
        let ast = self.ast;
        let name = self
            .named(
                site,
                site.text
                    .get(scope.declared..)?
                    .split(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '$')))
                    .next()?,
            )?
            .into_iter()
            .find(|node| self.start(*node) == scope.declared);
        // (A pattern: in a loop as far as this tells.)
        let Some(name) = name else {
            return Some(true);
        };
        let mut at = name;
        while at.is_some() && at != function {
            if !self.work.charge(1) {
                return None;
            }
            if matches!(
                at.kind(ast),
                SyntaxKind::ForStatement
                    | SyntaxKind::ForInStatement
                    | SyntaxKind::ForOfStatement
                    | SyntaxKind::WhileStatement
                    | SyntaxKind::DoStatement
            ) {
                return Some(true);
            }
            at = at.parent(ast);
        }
        Some(false)
    }

    /// STC0015: the function without `async` and its own `await`s, its
    /// `Promise<T>` result as `T`; an `await` of no such function without
    /// the keyword.
    pub(super) fn synchronous(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let written = site.text.get(site.start..site.end)?;
        if written != "async" {
            let awaited = self.around_kind(site.node, SyntaxKind::AwaitExpression)?;
            if self.start(awaited) != site.start {
                return None;
            }
            let value = self.start(awaited.expression(ast));
            return self.rewrite(
                site,
                site.start,
                value,
                "",
                "the keyword, to read the result itself",
            );
        }
        let function = self.around(site.node, is_function)?;
        let mut edits = vec![Edit::remove(site.start, self.token_after(site, site.end))];
        let result = function.type_(ast);
        if result.is_some()
            && result.kind(ast) == SyntaxKind::TypeReference
            && self.source(site, result.type_name(ast))? == "Promise"
            && let Some(inner) = result.type_arguments(ast).first()
        {
            edits.push(Edit::remove(self.start(result), self.start(inner)));
            edits.push(Edit::remove(self.end(inner), self.end(result)));
        }
        let body = function.body(ast);
        // (Too long a function to write out: told before it is walked.)
        if self.end(function).checked_sub(site.start)? > super::REWRITTEN || body.is_nil() {
            return None;
        }
        for node in self.nodes_within(body, |node| is_function(node.kind(ast)))? {
            if node.kind(ast) == SyntaxKind::AwaitExpression {
                edits.push(Edit::remove(
                    self.start(node),
                    self.start(node.expression(ast)),
                ));
            } else if node.kind(ast) == SyntaxKind::ForOfStatement
                && node.await_modifier(ast).is_some()
            {
                let modifier = node.await_modifier(ast);
                edits.push(Edit::remove(
                    self.start(modifier),
                    self.token_after(site, self.end(modifier)),
                ));
            }
        }
        self.lines(site, edits, "write it synchronously")
    }

    /// STC0017: a `const`, released in a `finally`.
    pub(super) fn using(&mut self, site: Site<'p>) -> Option<Help> {
        site.text
            .get(site.start..site.end)?
            .ends_with("using")
            .then_some(())?;
        self.rewrite(
            site,
            site.start,
            site.end,
            "const",
            "declare it with `const`, and release it in a `finally`",
        )
    }

    /// STC0018: the implementation alone, without the overload signatures
    /// before it.
    pub(super) fn overloads(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let first = self.around(site.node, |kind| {
            is_function(kind) || kind == SyntaxKind::SourceFile
        })?;
        if first == site.root || first.body(ast).is_some() {
            return None;
        }
        let parent = first.parent(ast);
        let siblings = match parent.kind(ast) {
            SyntaxKind::ClassDeclaration | SyntaxKind::ClassExpression => parent.members(ast),
            _ => parent.statements(ast),
        };
        let mut found = false;
        let mut edits = Vec::new();
        for sibling in siblings.iter() {
            if !self.work.charge(1) {
                return None;
            }
            found |= sibling == first;
            if !found {
                continue;
            }
            // (An overload set stands together, or it is the pin's error.)
            if sibling.kind(ast) != first.kind(ast) {
                return None;
            }
            if sibling.body(ast).is_some() {
                return self.composite(
                    site,
                    edits,
                    "the overload signatures, to keep the implementation's alone",
                );
            }
            // (The comments between them stay.)
            let end = self.end(sibling);
            edits.push(Edit::remove(
                self.start(sibling),
                self.space_after(site, end),
            ));
        }
        None
    }

    /// STC0046: `ns` for the name `namespace`, at each of its uses in the
    /// file, where no other file has it.
    pub(super) fn reserved_name(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let name = self.free_name(site, "ns")?;
        let mut edits = Vec::new();
        for node in self.named(site, "namespace")? {
            if self.is_member_name(node) {
                continue;
            }
            let parent = node.parent(ast);
            let text = match parent.kind(ast) {
                SyntaxKind::ShorthandPropertyAssignment => format!("namespace: {name}"),
                SyntaxKind::BindingElement
                    if parent.property_name(ast).is_nil()
                        && parent.dot_dot_dot_token(ast).is_nil()
                        && parent.parent(ast).kind(ast) == SyntaxKind::ObjectBindingPattern =>
                {
                    format!("namespace: {name}")
                }
                SyntaxKind::ImportSpecifier if parent.property_name(ast).is_nil() => {
                    format!("namespace as {name}")
                }
                SyntaxKind::ImportSpecifier if parent.property_name(ast) == node => continue,
                SyntaxKind::ExportSpecifier => {
                    let export = parent.parent(ast).parent(ast);
                    if export.module_specifier(ast).is_some() {
                        continue;
                    }
                    if parent.property_name(ast).is_nil() {
                        format!("{name} as namespace")
                    } else if parent.property_name(ast) == node {
                        name.clone()
                    } else {
                        continue;
                    }
                }
                _ => {
                    // (Another module imports it by the name.)
                    if parent.name(ast) == node && self.is_exported(parent)? {
                        return None;
                    }
                    name.clone()
                }
            };
            edits.push(Edit::new(self.start(node), self.end(node), text));
        }
        self.lines(site, edits, "rename it")
    }

    /// Whether the declaration `node`, or the statement it is of, is
    /// exported where it is written.
    fn is_exported(&mut self, node: Node) -> Option<bool> {
        let ast = self.ast;
        let statement = self.around(node, |kind| {
            matches!(
                kind,
                SyntaxKind::VariableStatement | SyntaxKind::Parameter | SyntaxKind::SourceFile
            ) || is_function(kind)
        })?;
        Some(
            self.has_modifier(node, ModifierFlags::EXPORT)
                || statement.kind(ast) == SyntaxKind::VariableStatement
                    && self.has_modifier(statement, ModifierFlags::EXPORT),
        )
    }

    /// STC0054: a property written on a function as a variable of its own.
    pub(super) fn function_property(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let access = self.around_kind(site.node, SyntaxKind::PropertyAccessExpression)?;
        let function = access.expression(ast);
        if function.kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        let member = self.source(site, access.name(ast))?;
        let mut letters = member.chars();
        let first = letters.next()?;
        let name = format!(
            "{}{}{}",
            self.source(site, function)?,
            first.to_uppercase(),
            letters.as_str()
        );
        let assignment = access.parent(ast);
        let statement = assignment.parent(ast);
        let is_declaration = assignment.kind(ast) == SyntaxKind::BinaryExpression
            && assignment.left(ast) == access
            && assignment.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
            && statement.kind(ast) == SyntaxKind::ExpressionStatement
            && self.is_listed(statement)
            && !self.is_taken(site, &name)?;
        let text = if is_declaration {
            format!("let {name}")
        } else {
            name.clone()
        };
        let read = self.source(site, access)?;
        self.replace(
            site,
            access,
            text,
            format!("keep the value in a variable of its own, `{name}`, wherever `{read}` is"),
        )
    }

    /// STC0055: a rest parameter in place of `arguments`, in a function that
    /// declares no parameter.
    pub(super) fn arguments_object(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let owns = |kind| is_function(kind) && kind != SyntaxKind::ArrowFunction;
        let function = self.around(site.node, owns)?;
        // (`typeof arguments` in the signature of a function of no body.)
        if function.body(ast).is_nil()
            || !function.parameters(ast).is_empty()
            || self.end(function).checked_sub(self.start(function))? > super::REWRITTEN
        {
            return None;
        }
        let open = self.parameters_end(site, function)?;
        let name = self.free_name(site, "args")?;
        let mut edits = vec![Edit::insert(open, format!("...{name}: unknown[]"))];
        for node in self.nodes_within(function.body(ast), |node| owns(node.kind(ast)))? {
            if node.kind(ast) == SyntaxKind::Identifier
                && node.text(ast) == "arguments"
                && !self.is_member_name(node)
            {
                let text = if node.parent(ast).kind(ast) == SyntaxKind::ShorthandPropertyAssignment
                {
                    format!("arguments: {name}")
                } else {
                    name.clone()
                };
                edits.push(Edit::new(self.start(node), self.end(node), text));
            }
        }
        self.lines(site, edits, "declare a rest parameter and read it")
    }

    /// STC0057: a string for every member of an enum of both kinds.
    pub(super) fn mixed_enum(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let declaration = self.around_kind(site.node, SyntaxKind::EnumDeclaration)?;
        if self.start(declaration.name(ast)) != site.start {
            return None;
        }
        let mut edits = Vec::new();
        for member in declaration.members(ast).iter() {
            let value = member.initializer(ast);
            if value.is_some()
                && matches!(
                    value.kind(ast),
                    SyntaxKind::StringLiteral | SyntaxKind::NoSubstitutionTemplateLiteral
                )
            {
                continue;
            }
            let name = member.name(ast);
            let written = self.source(site, name)?;
            let text = if name.kind(ast) == SyntaxKind::Identifier {
                format!("\"{written}\"")
            } else {
                written.to_string()
            };
            edits.push(if value.is_nil() {
                Edit::insert(self.end(name), format!(" = {text}"))
            } else {
                Edit::new(self.start(value), self.end(value), text)
            });
        }
        self.lines(site, edits, "give every member a string")
    }

    /// STC0062: an initial value, or a type that holds `undefined`.
    pub(super) fn required_initializer(&mut self, site: Site<'p>) -> Vec<Help> {
        let ast = self.ast;
        let Some(declaration) = self.around_kind(site.node, SyntaxKind::VariableDeclaration) else {
            return Vec::new();
        };
        self.initializers(site, declaration.type_(ast), "")
    }

    /// The initial value of a declaration of the type written `written`, and
    /// the type with `undefined`, with the value `after` where that needs
    /// one.
    pub(super) fn initializers(&mut self, site: Site<'p>, written: Node, after: &str) -> Vec<Help> {
        let ast = self.ast;
        if written.is_nil() {
            return Vec::new();
        }
        let end = self.end(written);
        let (value, label) = self.initial(written);
        let mut helps: Vec<Help> = self
            .rewrite(site, end, end, format!(" = {value}"), label)
            .into_iter()
            .collect();
        if !super::types::is_compound(written.kind(ast)) {
            helps.extend(self.rewrite(
                site,
                end,
                end,
                format!(" | undefined{after}"),
                "or declare that it may hold no value: each read then handles `undefined`",
            ));
        }
        helps
    }

    /// STC0063: a variable's declaration without the `!`; a field's too, where
    /// its type holds `undefined`, else with an initial value or a type that
    /// holds `undefined`.
    pub(super) fn definite_assertion(&mut self, site: Site<'p>) -> Vec<Help> {
        let ast = self.ast;
        if site.text.get(site.start..site.end) != Some("!") {
            return Vec::new();
        }
        let field = self
            .around(site.node, |kind| {
                matches!(
                    kind,
                    SyntaxKind::PropertyDeclaration | SyntaxKind::VariableDeclaration
                )
            })
            .filter(|around| around.kind(ast) == SyntaxKind::PropertyDeclaration)
            .map(|field| field.type_(ast));
        if let Some(written) = field
            && !crate::declaration_rules::needs_no_initializer(self.checker, written)
        {
            return self.definite_field(site, written);
        }
        self.rewrite(site, site.start, site.end, "", "the `!`")
            .into_iter()
            .collect()
    }

    /// The repairs of a field of the type written `written` whose `!` is at
    /// `site`: each writes the type again without the `!` before it.
    fn definite_field(&mut self, site: Site<'p>, written: Node) -> Vec<Help> {
        let ast = self.ast;
        let end = self.end(written);
        let Some(annotation) = self.part(site, site.end, end) else {
            return Vec::new();
        };
        let (value, label) = self.initial(written);
        let mut helps: Vec<Help> = self
            .rewrite(
                site,
                site.start,
                end,
                format!("{annotation} = {value}"),
                label,
            )
            .into_iter()
            .collect();
        if !super::types::is_compound(written.kind(ast)) {
            helps.extend(self.rewrite(
                site,
                site.start,
                end,
                format!("{annotation} | undefined"),
                "or declare that it may hold no value: each read then handles `undefined`",
            ));
        }
        helps
    }

    /// STC0371: the clause without its variable, which its block reads
    /// nowhere beside the function, where no written type of it filters what
    /// the clause catches.
    pub(super) fn catch_block_function(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let clause = self.around_kind(site.node, SyntaxKind::CatchClause)?;
        let variable = clause.variable_declaration(ast);
        if variable.is_nil()
            || variable.name(ast).kind(ast) != SyntaxKind::Identifier
            || variable.type_(ast).is_some()
        {
            return None;
        }
        let from = self.start(clause).checked_add("catch".len())?;
        let to = self.start(clause.block(ast));
        self.rewrite(site, from, to, " ", "leave the clause's variable out")
    }

    /// STC0042: the clause that no error reaches before the first one that
    /// takes its errors too, or the `try` without a clause that repeats one.
    pub(super) fn unreachable_catch(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let clause = self.around_kind(site.node, SyntaxKind::CatchClause)?;
        let statement = clause.parent(ast);
        let own = self.caught(clause)?;
        let mut catching = None;
        let clauses = std::iter::once(statement.catch_clause(ast))
            .chain(statement.later_catch_clauses(ast).nodes(ast).iter());
        for earlier in clauses {
            if earlier == clause {
                break;
            }
            let taken = self.caught(earlier)?;
            // (A clause that takes what this one takes: moved before it, this
            // one would leave it nothing.)
            let is_same = match (own, taken) {
                (None, _) => true,
                (Some(own), Some(taken)) => {
                    self.checker.is_type_assignable_in_profile(own, taken)
                        && self.checker.is_type_assignable_in_profile(taken, own)
                }
                (Some(_), None) => false,
            };
            if is_same {
                catching = None;
                break;
            }
            let takes = match (own, taken) {
                (Some(own), Some(taken)) => self.checker.is_type_assignable_in_profile(own, taken),
                _ => true,
            };
            if takes {
                catching = catching.or(Some(earlier));
            }
        }
        let from = site.text.get(..self.start(clause))?.trim_end().len();
        let Some(catching) = catching else {
            return self.rewrite(
                site,
                from,
                self.end(clause),
                "",
                "the clause, which never runs",
            );
        };
        let text = self.source(site, clause)?;
        // (The space before the clause goes with it.)
        self.composite(
            site,
            vec![
                Edit::insert(self.start(catching), format!("{text} ")),
                Edit::remove(from, self.end(clause)),
            ],
            "move it before the clause that catches its errors too",
        )
    }

    /// The type of the errors that the clause `clause` catches; an inner
    /// `None` where it catches every one.
    fn caught(&mut self, clause: Node) -> Option<Option<crate::prelude::TypeId>> {
        let ast = self.ast;
        if !self.work.charge(super::QUESTION) {
            return None;
        }
        let variable = clause.variable_declaration(ast);
        if variable.is_nil() || variable.type_(ast).is_nil() {
            return Some(None);
        }
        // (`Error` is every error's class.)
        let written = variable.type_(ast);
        if written.kind(ast) == SyntaxKind::TypeReference
            && written.type_name(ast).kind(ast) == SyntaxKind::Identifier
            && written.type_name(ast).text(ast) == "Error"
        {
            return Some(None);
        }
        let ty = self.checker.get_type_from_type_node(written);
        let is_every = self
            .checker
            .ty(ty)
            .flags
            .intersects(crate::prelude::TypeFlags::ANY_OR_UNKNOWN);
        Some((!is_every).then_some(ty))
    }

    /// STC0044: `undefined` for the hole.
    pub(super) fn array_hole(&self, site: Site<'p>) -> Option<Help> {
        let text = site.text.get(site.start..site.end)?;
        self.rewrite(
            site,
            site.start,
            site.end,
            format!("undefined{text}"),
            "write the element",
        )
    }

    /// STC0060: the properties of the pattern an object rest assigns to, in
    /// the pattern around it.
    pub(super) fn rest_pattern(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let rest = self.around(site.node, |kind| {
            matches!(kind, SyntaxKind::SpreadAssignment | SyntaxKind::SourceFile)
        })?;
        if rest == site.root {
            return None;
        }
        let pattern = rest.expression(ast);
        if pattern.kind(ast) != SyntaxKind::ObjectLiteralExpression {
            return None;
        }
        let properties = pattern.properties(ast);
        let (first, last) = (properties.first()?, properties.last()?);
        let written = self.part(site, self.start(first), self.end(last))?;
        self.replace(
            site,
            rest,
            written,
            "assign the properties in the pattern itself",
        )
    }

    /// Whether `member` has the modifier `static`.
    pub(super) fn is_static(&self, member: Node) -> bool {
        self.has_modifier(member, ModifierFlags::STATIC)
    }
}
