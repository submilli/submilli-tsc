//! The repairs of members of classes and interfaces (`repairs`).

use super::{Edit, Repairs, Site, indent, is_function};
use crate::diagnostic::Help;
use crate::prelude::{ModifierFlags, Node, SignatureKind, SymbolId, SyntaxKind};

impl<'p> Repairs<'_, '_, 'p> {
    /// The class or interface around `node`.
    fn class_around(&mut self, node: Node) -> Option<Node> {
        self.around(node, |kind| {
            matches!(
                kind,
                SyntaxKind::ClassDeclaration
                    | SyntaxKind::ClassExpression
                    | SyntaxKind::InterfaceDeclaration
            )
        })
    }

    /// STC0037, by its row `rule`.
    pub(super) fn class_form(&mut self, rule: Option<&str>, site: Site<'p>) -> Option<Help> {
        match rule? {
            "super-call-value" => self.super_value(site),
            "new-target-function" => {
                self.rewrite(site, site.start, site.end, "undefined", "write its value")
            }
            "accessor-half-redefinition" => self.other_accessor(site),
            "static-method-value-this" => self.wrapped(site),
            _ => None,
        }
    }

    /// `const r = super(…);` as the statement `super(…);`.
    fn super_value(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let statement = self.around(site.node, |kind| {
            matches!(
                kind,
                SyntaxKind::VariableStatement
                    | SyntaxKind::ReturnStatement
                    | SyntaxKind::Block
                    | SyntaxKind::SourceFile
            )
        })?;
        let value = match statement.kind(ast) {
            SyntaxKind::VariableStatement => {
                let declarations = statement.declaration_list(ast).declarations(ast);
                let mut each = declarations.nodes(ast).iter();
                let (Some(declaration), None) = (each.next(), each.next()) else {
                    return None;
                };
                declaration.initializer(ast)
            }
            SyntaxKind::ReturnStatement => statement.expression(ast),
            _ => return None,
        };
        if value.is_nil() || self.start(value) != site.start || self.end(value) != site.end {
            return None;
        }
        let call = self.source(site, value)?;
        self.replace(
            site,
            statement,
            format!("{call};"),
            "write it as a statement, and read `this` for the instance",
        )
    }

    /// The accessor of the pair that a class overrides one half of, which
    /// calls the base's.
    fn other_accessor(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let accessor = self.around(site.node, |kind| {
            matches!(kind, SyntaxKind::GetAccessor | SyntaxKind::SetAccessor)
        })?;
        let name = accessor.name(ast);
        let written = self.source(site, name)?;
        let read = if name.kind(ast) == SyntaxKind::Identifier {
            format!("super.{written}")
        } else if name.kind(ast) == SyntaxKind::ComputedPropertyName {
            format!("super{written}")
        } else {
            format!("super[{written}]")
        };
        let inherited = self.inherited(accessor)?;
        let ty = self.checker.get_type_of_symbol(inherited);
        let ty = self.type_text(ty, accessor)?;
        let place = if self.is_static(accessor) {
            "static override"
        } else {
            "override"
        };
        let (text, half) = if accessor.kind(ast) == SyntaxKind::SetAccessor {
            (
                format!("{place} get {written}(): {ty} {{ return {read}; }}"),
                "getter",
            )
        } else {
            (
                format!("{place} set {written}(value: {ty}) {{ {read} = value; }}"),
                "setter",
            )
        };
        let at = self.start(accessor);
        self.rewrite(
            site,
            at,
            at,
            format!("{text}\n{}", indent(site.text, at)),
            format!("declare the {half} too"),
        )
    }

    /// STC0049: the accessor of an object literal as a method.
    pub(super) fn object_accessor(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let accessor = self.around(site.node, |kind| {
            matches!(kind, SyntaxKind::GetAccessor | SyntaxKind::SetAccessor)
        })?;
        // (A getter and a setter of one name cannot both be its method.)
        if self.is_merged(accessor) {
            return None;
        }
        let name = accessor.name(ast);
        let written = self.source(site, name)?;
        let arguments = if accessor.kind(ast) == SyntaxKind::GetAccessor {
            ""
        } else {
            "value"
        };
        self.rewrite(
            site,
            self.start(accessor),
            self.start(name),
            "",
            format!("the keyword, which makes it a method, called as `{written}({arguments})`"),
        )
    }

    /// STC0061: another name for the accessor.
    pub(super) fn constructor_accessor(&self, site: Site<'p>) -> Option<Help> {
        self.rewrite(
            site,
            site.start,
            site.end,
            "creator",
            "name the accessor otherwise (replace `creator` with the name)",
        )
    }

    /// STC0074: the parameters the overridden method declares past the
    /// override's own.
    pub(super) fn override_parameters(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let method = self.around_kind(site.node, SyntaxKind::MethodDeclaration)?;
        let inherited = self.inherited(method)?;
        let ty = self.checker.get_type_of_symbol(inherited);
        let signatures = self.checker.get_signatures_of_type(ty, SignatureKind::CALL);
        let &[signature] = signatures.as_ref() else {
            return None;
        };
        let own: Vec<&str> = {
            let mut names = Vec::new();
            for parameter in method.parameters(ast).iter() {
                let name = parameter.name(ast);
                if name.kind(ast) == SyntaxKind::ThisKeyword || name.text(ast) == "this" {
                    continue;
                }
                names.push(self.source(site, name)?);
            }
            names
        };
        let count = self.checker.get_parameter_count(signature);
        let required = self.checker.get_min_argument_count(signature);
        let mut added = Vec::new();
        for position in i32::try_from(own.len()).ok()?..count {
            let name = self
                .checker
                .get_parameter_name_at_position(signature, position);
            let ty = self.checker.get_type_at_position(signature, position);
            let ty = self.type_text(ty, method)?;
            // (A required one after the override's own optional one has to
            // be optional too.)
            let optional = position >= required
                || method.parameters(ast).last().is_some_and(|last| {
                    last.question_token(ast).is_some() || last.initializer(ast).is_some()
                });
            let (mark, ty) = if optional {
                ("?", ty.strip_suffix(" | undefined").unwrap_or(&ty))
            } else {
                ("", ty.as_str())
            };
            let name = if name.starts_with('_') {
                name
            } else {
                format!("_{name}")
            };
            // (The body may have one of the name.)
            if own.contains(&name.as_str()) || !self.named_within(site, method, &name)?.is_empty() {
                return None;
            }
            added.push(format!("{name}{mark}: {ty}"));
        }
        if added.is_empty() {
            return None;
        }
        let (at, before) = match method.parameters(ast).last() {
            Some(last) => (self.end(last), ", "),
            None => (self.parameters_end(site, method)?, ""),
        };
        self.rewrite(
            site,
            at,
            at,
            format!("{before}{}", added.join(", ")),
            "declare the parameters it does not read too",
        )
    }

    /// STC0078: the method as a field of a function's type, at its
    /// declaration.
    pub(super) fn method_slot(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let access = self.around(site.node, |kind| {
            matches!(
                kind,
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
            )
        })?;
        // (A field has no `super.m`.)
        if access.expression(ast).kind(ast) == SyntaxKind::SuperKeyword
            || !self.work.charge(super::QUESTION)
        {
            return None;
        }
        let symbol = self
            .checker
            .get_symbol_at_location(self.member_key(access)?, true);
        let (home, declaration) = self.only_declaration(site, symbol)?;
        // (The key of `o[k]` is a variable's.)
        if !matches!(
            declaration.kind(ast),
            SyntaxKind::MethodSignature | SyntaxKind::MethodDeclaration
        ) {
            return None;
        }
        let name = declaration.name(ast);
        let open = {
            let from = match declaration.type_parameters(ast).first() {
                Some(_) => return None,
                None => self.end(name),
            };
            self.token_after(home, from)
        };
        if !self.may_be_a_field(home, declaration)? {
            return None;
        }
        let question =
            declaration.question_token(ast).is_some() || home.text.get(open..)?.starts_with('?');
        if question {
            return None;
        }
        let close = self.parameters_end(home, declaration)?.checked_add(1)?;
        let parameters = self.part(home, open, close)?;
        let label = "declare it as a field of a function type";
        match declaration.kind(ast) {
            SyntaxKind::MethodSignature => {
                let result = declaration.type_(ast);
                let result = if result.is_nil() {
                    return None;
                } else {
                    self.source(home, result)?
                };
                let end = self.end(declaration.type_(ast));
                self.rewrite(
                    home,
                    self.end(name),
                    end,
                    format!(": {parameters} => {result}"),
                    label,
                )
            }
            SyntaxKind::MethodDeclaration => {
                let body = declaration.body(ast);
                if body.is_nil()
                    || declaration.asterisk_token(ast).is_some()
                    || self.has_modifier(
                        declaration,
                        ModifierFlags::ASYNC.union(ModifierFlags::OVERRIDE),
                    )
                {
                    return None;
                }
                let (before, after) =
                    if declaration.parent(ast).kind(ast) == SyntaxKind::ObjectLiteralExpression {
                        (": ", "")
                    } else {
                        (" = ", ";")
                    };
                self.composite(
                    home,
                    vec![
                        Edit::new(self.end(name), open, before),
                        Edit::insert(self.start(body), "=> "),
                        Edit::insert(self.end(body), after),
                    ],
                    label,
                )
            }
            _ => None,
        }
    }

    /// Whether the method `method` may be a field that holds an arrow
    /// function: its body reads nothing of a method's own, no class of the
    /// program overrides it or reads it off `super`, and no field is given a
    /// value by it, which may run before its own is there.
    fn may_be_a_field(&mut self, home: Site<'p>, method: Node) -> Option<bool> {
        let ast = self.ast;
        let body = method.body(ast);
        let holder = method.parent(ast);
        let is_literal = holder.kind(ast) == SyntaxKind::ObjectLiteralExpression;
        if body.is_some() {
            let owns = |node: Node| {
                let kind = node.kind(ast);
                is_function(kind) && kind != SyntaxKind::ArrowFunction
            };
            let reads =
                self.nodes_within(body, owns)?
                    .into_iter()
                    .any(|node| match node.kind(ast) {
                        SyntaxKind::SuperKeyword => true,
                        SyntaxKind::ThisKeyword => is_literal,
                        SyntaxKind::Identifier => node.text(ast) == "arguments",
                        _ => false,
                    });
            if reads {
                return Some(false);
            }
        }
        if is_literal || holder.kind(ast) == SyntaxKind::InterfaceDeclaration {
            return Some(true);
        }
        if !self.work.charge(super::QUESTION) {
            return None;
        }
        if self.inherited(method).is_some() {
            return Some(false);
        }
        if self.fields_may_call(method)? {
            return Some(false);
        }
        let name = method.name(ast);
        if name.kind(ast) != SyntaxKind::Identifier {
            return Some(true);
        }
        // (A class of another module may extend it too.)
        let mut named = Vec::new();
        for root in self.files.roots() {
            if !self.work.charge(1) {
                return None;
            }
            named.extend(self.named(Site { root, ..home }, name.text(ast))?);
        }
        for node in named {
            let parent = node.parent(ast);
            let is_apart = node == name
                || match parent.kind(ast) {
                    SyntaxKind::MethodDeclaration => {
                        parent.parent(ast).kind(ast) == SyntaxKind::ObjectLiteralExpression
                    }
                    SyntaxKind::PropertyAccessExpression => {
                        parent.expression(ast).kind(ast) != SyntaxKind::SuperKeyword
                            && self
                                .around(parent, |kind| {
                                    is_function(kind)
                                        || matches!(
                                            kind,
                                            SyntaxKind::PropertyDeclaration
                                                | SyntaxKind::SourceFile
                                        )
                                })?
                                .kind(ast)
                                != SyntaxKind::PropertyDeclaration
                    }
                    _ => true,
                };
            if !is_apart {
                return Some(false);
            }
        }
        Some(true)
    }

    /// Whether a field of the class of `method` may call it where it is made: its
    /// value has the object, or for a static method the class, at hand. As a
    /// field, the method is there only once the fields before it are.
    fn fields_may_call(&mut self, method: Node) -> Option<bool> {
        let ast = self.ast;
        let class = method.parent(ast);
        if !matches!(
            class.kind(ast),
            SyntaxKind::ClassDeclaration | SyntaxKind::ClassExpression
        ) {
            return Some(false);
        }
        let is_static = self.is_static(method);
        let named = class.name(ast);
        for member in class.members(ast).iter() {
            if !self.work.charge(1) {
                return None;
            }
            let value = match member.kind(ast) {
                SyntaxKind::PropertyDeclaration if self.is_static(member) == is_static => {
                    member.initializer(ast)
                }
                SyntaxKind::ClassStaticBlockDeclaration if is_static => member.body(ast),
                _ => continue,
            };
            let has_it = self
                .nodes_within(value, |_| false)?
                .into_iter()
                .any(|node| {
                    node.kind(ast) == SyntaxKind::ThisKeyword
                        || is_static
                            && named.is_some()
                            && node.kind(ast) == SyntaxKind::Identifier
                            && node.text(ast) == named.text(ast)
                });
            if has_it {
                return Some(true);
            }
        }
        Some(false)
    }

    /// The member of the base of the class of `member` that has its name.
    fn inherited(&mut self, member: Node) -> Option<SymbolId> {
        let ast = self.ast;
        let class = member.parent(ast);
        if !matches!(
            class.kind(ast),
            SyntaxKind::ClassDeclaration | SyntaxKind::ClassExpression
        ) {
            return None;
        }
        let class = self.checker.get_symbol_of_declaration(class);
        let symbol = self.checker.get_symbol_of_declaration(member);
        if class.is_nil() || symbol.is_nil() {
            return None;
        }
        let declared = self.checker.get_declared_type_of_symbol(class);
        let base = if self.is_static(member) {
            self.checker.get_base_constructor_type_of_class(declared)
        } else {
            *self.checker.get_base_types(declared).first()?
        };
        let key = self.checker.sym(symbol).name.clone();
        let inherited = self.checker.get_property_of_type(base, &key);
        inherited.is_some().then_some(inherited)
    }

    /// Whether the symbol of `declaration` has another declaration.
    pub(super) fn is_merged(&mut self, declaration: Node) -> bool {
        let symbol = self.checker.get_symbol_of_declaration(declaration);
        symbol.is_some() && self.checker.sym(symbol).declarations.len() > 1
    }

    /// The name or the key that the access `access` reads by.
    fn member_key(&self, access: Node) -> Option<Node> {
        let ast = self.ast;
        let key = if access.kind(ast) == SyntaxKind::PropertyAccessExpression {
            access.name(ast)
        } else {
            access.argument_expression(ast)
        };
        key.is_some().then_some(key)
    }

    /// The one declaration of `symbol`, and its file as a place of a
    /// repair: a file of the caller's whose text is the program's.
    pub(super) fn only_declaration(
        &mut self,
        site: Site<'p>,
        symbol: SymbolId,
    ) -> Option<(Site<'p>, Node)> {
        if symbol.is_nil() {
            return None;
        }
        let &[declaration] = &self.checker.sym(symbol).declarations[..] else {
            return None;
        };
        Some((self.home(site, declaration)?, declaration))
    }

    /// The file of `declaration` as a place of a repair.
    pub(super) fn home(&mut self, site: Site<'p>, declaration: Node) -> Option<Site<'p>> {
        let root = crate::ast::get_source_file_of_node(self.ast, declaration);
        if root == site.root {
            return Some(site);
        }
        if root.is_nil() || !self.files.is_source(root) {
            return None;
        }
        let file = self.files.file_of(root)?;
        let text = self.files.caller_text(file)?;
        if !self.work.charge_each(text.len(), 1)
            || crate::frontend::diagnosticwriter::FileLike::Source(root).text(self.ast) != *text
        {
            return None;
        }
        Some(Site::of_file(root, file, text))
    }

    /// STC0113: the function without a `this` parameter it does not read.
    pub(super) fn this_parameter(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let parameter = self.around_kind(site.node, SyntaxKind::Parameter)?;
        if self.start(parameter) != site.start {
            return None;
        }
        let function = parameter.parent(ast);
        if function.body(ast).is_some() {
            let owns = |kind| {
                is_function(kind) && kind != SyntaxKind::ArrowFunction
                    || matches!(
                        kind,
                        SyntaxKind::ClassDeclaration | SyntaxKind::ClassExpression
                    )
            };
            let reads = self
                .nodes_within(function.body(ast), |node| owns(node.kind(ast)))?
                .into_iter()
                .any(|node| node.kind(ast) == SyntaxKind::ThisKeyword);
            if reads {
                return None;
            }
        }
        // (One past the first is another error, TS2680.)
        let mut parameters = function.parameters(ast).iter();
        if parameters.next() != Some(parameter) {
            return None;
        }
        // (With the comma after it, not a comment before the next.)
        let mut end = self.end(parameter);
        let comma = self.token_after(site, end);
        if site.text.get(comma..)?.starts_with(',') {
            end = self.space_after(site, comma.checked_add(1)?);
        }
        self.rewrite(
            site,
            site.start,
            end,
            "",
            "the parameter, which the function does not read",
        )
    }

    /// STC0114: another name for the interface.
    pub(super) fn merged_interface(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let class = self.class_around(site.node)?;
        let name = class.name(ast);
        if name.is_nil() {
            return None;
        }
        let written = self.source(site, name)?;
        let mut interfaces = self
            .named(site, name.text(ast))?
            .into_iter()
            .filter(|node| {
                let parent = node.parent(ast);
                parent.kind(ast) == SyntaxKind::InterfaceDeclaration
                    && parent.name(ast) == *node
                    && parent.parent(ast) == class.parent(ast)
            });
        let interface = interfaces.next()?;
        // (Several are to be renamed together, which is no one edit.)
        if interfaces.next().is_some() {
            return None;
        }
        let shape = self.free_name(site, &format!("{written}Shape"))?;
        self.replace(
            site,
            interface,
            shape,
            "give the interface a name of its own",
        )
    }

    /// STC0116: a value for the static field.
    pub(super) fn static_field(&mut self, site: Site<'p>) -> Vec<Help> {
        let ast = self.ast;
        let Some(field) = self.around_kind(site.node, SyntaxKind::PropertyDeclaration) else {
            return Vec::new();
        };
        let written = field.type_(ast);
        let question = field.postfix_token(ast);
        if question.is_some() && question.kind(ast) == SyntaxKind::QuestionToken {
            let mut edits = vec![Edit::remove(self.start(question), self.end(question))];
            if !written.is_nil() {
                let close = if super::types::is_compound(written.kind(ast)) {
                    edits.push(Edit::insert(self.start(written), "("));
                    ")"
                } else {
                    ""
                };
                let value = if field.initializer(ast).is_nil() {
                    " | undefined = undefined"
                } else {
                    " | undefined"
                };
                edits.push(Edit::insert(self.end(written), format!("{close}{value}")));
            }
            return self
                .composite(site, edits, "declare that it may hold no value")
                .into_iter()
                .collect();
        }
        self.initializers(site, written, " = undefined")
    }

    /// STC0117: another name for the method.
    pub(super) fn to_string_method(&mut self, site: Site<'p>) -> Option<Help> {
        (site.text.get(site.start..site.end)? == "toString").then_some(())?;
        let name = self.free_name(site, "format")?;
        let label = format!("rename it, and call it by its name (replace `{name}` with the name)");
        self.rewrite(site, site.start, site.end, name, label)
    }

    /// STC0118: a getter beside the setter.
    pub(super) fn setter_only(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let access = self.around(site.node, |kind| {
            matches!(
                kind,
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
            )
        })?;
        // (An error of a value that has the setter is at no access of it.)
        if self.start(access) != site.start || self.end(access) != site.end {
            return None;
        }
        if !self.work.charge(super::QUESTION) {
            return None;
        }
        let symbol = self
            .checker
            .get_symbol_at_location(self.member_key(access)?, true);
        let (home, setter) = self.only_declaration(site, symbol)?;
        // (Beside a setter with no body, a getter has none either, and in an
        // object literal it is no repair: STC0049.)
        if setter.kind(ast) != SyntaxKind::SetAccessor
            || setter.body(ast).is_nil()
            || setter.parent(ast).kind(ast) == SyntaxKind::ObjectLiteralExpression
        {
            return None;
        }
        let name = self.source(home, setter.name(ast))?;
        let parameter = setter.parameters(ast).first()?;
        let ty = parameter.type_(ast);
        let ty = if ty.is_nil() {
            return None;
        } else {
            self.source(home, ty)?
        };
        // Where the setter stores its value: `this.v = value;`, its one
        // statement.
        let stored = self.stored_by(home, setter, parameter);
        let (value, label) = match stored {
            Some(stored) => (stored, "declare a getter beside the setter"),
            None => (
                "value".to_string(),
                "declare a getter beside the setter (replace `value` with what it reads)",
            ),
        };
        let place = if self.is_static(setter) {
            "static "
        } else {
            ""
        };
        let at = self.start(setter);
        let before = indent(home.text, at);
        self.rewrite(
            home,
            at,
            at,
            format!("{place}get {name}(): {ty} {{ return {value}; }}\n{before}"),
            label,
        )
    }

    /// The member the setter `setter` assigns its parameter to, in its one
    /// statement.
    fn stored_by(&mut self, site: Site<'p>, setter: Node, parameter: Node) -> Option<String> {
        let ast = self.ast;
        let body = setter.body(ast);
        if body.is_nil() {
            return None;
        }
        let statements = body.statements(ast);
        let mut each = statements.iter();
        let (Some(statement), None) = (each.next(), each.next()) else {
            return None;
        };
        if statement.kind(ast) != SyntaxKind::ExpressionStatement {
            return None;
        }
        let assignment = statement.expression(ast);
        if assignment.kind(ast) != SyntaxKind::BinaryExpression
            || assignment.operator_token(ast).kind(ast) != SyntaxKind::EqualsToken
            || assignment.left(ast).kind(ast) != SyntaxKind::PropertyAccessExpression
            || self.source(site, assignment.right(ast))?
                != self.source(site, parameter.name(ast))?
        {
            return None;
        }
        Some(self.source(site, assignment.left(ast))?.to_string())
    }
}
