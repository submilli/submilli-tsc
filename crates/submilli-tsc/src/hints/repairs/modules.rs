//! The repairs of imports, exports and scripts (`repairs`).

use super::{Edit, Repairs, Site};
use crate::diagnostic::Help;
use crate::module_rules::{Exported, exported_by_name};
use crate::prelude::{ModifierFlags, Node, NodeFlags, SyntaxKind};

/// The body of a function whose own the program does not give yet.
const NO_BODY: &str = " { throw new Error(\"not implemented\"); }";

impl<'p> Repairs<'_, '_, 'p> {
    /// STC0009: `import x = require("m");` as an import of the module's
    /// names, `import x = A.b;` as a `const`.
    pub(super) fn import_equals(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let import = self.around_kind(site.node, SyntaxKind::ImportEqualsDeclaration)?;
        if import.parent(ast) != site.root {
            return None;
        }
        let name = self.source(site, import.name(ast))?;
        let reference = import.module_reference(ast);
        let text = if reference.kind(ast) == SyntaxKind::ExternalModuleReference {
            let module = self.source(site, reference.expression(ast))?;
            format!("import * as {name} from {module};")
        } else {
            format!("const {name} = {};", self.source(site, reference)?)
        };
        let text = if self.has_modifier(import, ModifierFlags::EXPORT) {
            format!("{text}\nexport {{ {name} }};")
        } else {
            text
        };
        self.replace(site, import, text, "write it as")
    }

    /// STC0010: `export = x;` as a named export.
    pub(super) fn export_equals(&mut self, site: Site<'p>) -> Option<Help> {
        let export = self.around_kind(site.node, SyntaxKind::ExportAssignment)?;
        self.exported_value(site, export)
    }

    /// The export `export` of a value (`export = x`, `export default x`) as
    /// an export of its name, or of a name to choose.
    fn exported_value(&mut self, site: Site<'p>, export: Node) -> Option<Help> {
        let value = export.expression(self.ast);
        let written = self.source(site, value)?;
        if value.kind(self.ast) == SyntaxKind::Identifier {
            match exported_by_name(self.ast, self.checker, site.root, value) {
                Exported::Itself => {
                    return self.replace(
                        site,
                        export,
                        "",
                        "the default export, as the module exports the value by its name",
                    );
                }
                Exported::Another => {
                    let name = self.free_name(site, &format!("{written}Value"))?;
                    return self.replace(
                        site,
                        export,
                        format!("export {{ {written} as {name} }};"),
                        "export it by a name of its own",
                    );
                }
                Exported::Nothing => {}
            }
            return self.replace(
                site,
                export,
                format!("export {{ {written} }};"),
                "export it by its name",
            );
        }
        let name = self.free_name(site, "value")?;
        self.replace(
            site,
            export,
            format!("export const {name} = {written};"),
            format!("export it by a name (replace `{name}` with it)"),
        )
    }

    /// STC0011: a `const` of `require("m")` as an import, and an assignment
    /// to `module.exports` or a member of `exports` as a named export.
    pub(super) fn require(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let statement = self.around(site.node, |kind| {
            matches!(
                kind,
                SyntaxKind::VariableStatement
                    | SyntaxKind::ExpressionStatement
                    | SyntaxKind::Block
                    | SyntaxKind::SourceFile
            )
        })?;
        if statement.parent(ast) != site.root {
            return None;
        }
        if statement.kind(ast) == SyntaxKind::VariableStatement {
            let declarations = statement.declaration_list(ast).declarations(ast);
            let mut each = declarations.nodes(ast).iter();
            let (Some(declaration), None) = (each.next(), each.next()) else {
                return None;
            };
            let call = declaration.initializer(ast);
            if call.is_nil()
                || call.kind(ast) != SyntaxKind::CallExpression
                || self.source(site, call.expression(ast))? != "require"
            {
                return None;
            }
            let module = call.arguments(ast).first()?;
            if module.kind(ast) != SyntaxKind::StringLiteral {
                return None;
            }
            let module = self.source(site, module)?;
            let names = self.imported_names(site, declaration.name(ast))?;
            return self.replace(
                site,
                statement,
                format!("import {names} from {module};"),
                "import the module",
            );
        }
        if statement.kind(ast) != SyntaxKind::ExpressionStatement {
            return None;
        }
        let assignment = statement.expression(ast);
        if assignment.kind(ast) != SyntaxKind::BinaryExpression
            || assignment.operator_token(ast).kind(ast) != SyntaxKind::EqualsToken
        {
            return None;
        }
        let target = self.source(site, assignment.left(ast))?;
        let value = assignment.right(ast);
        let written = self.source(site, value)?;
        let text = if target == "module.exports" || target == "exports" {
            match value.kind(ast) {
                SyntaxKind::Identifier => format!("export {{ {written} }};"),
                // `module.exports = { a, b }`.
                SyntaxKind::ObjectLiteralExpression
                    if !value.properties(ast).is_empty()
                        && value.properties(ast).iter().all(|property| {
                            property.kind(ast) == SyntaxKind::ShorthandPropertyAssignment
                        }) =>
                {
                    format!("export {written};")
                }
                _ => return None,
            }
        } else {
            let name = target
                .strip_prefix("module.exports.")
                .or_else(|| target.strip_prefix("exports."))?;
            if assignment.left(ast).kind(ast) != SyntaxKind::PropertyAccessExpression
                || name.contains(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '$')))
            {
                return None;
            }
            if name == written {
                format!("export {{ {name} }};")
            } else if self.is_taken(site, name)? {
                return None;
            } else {
                format!("export const {name} = {written};")
            }
        };
        self.replace(site, statement, text, "export it by its name")
    }

    /// The names an import declares for what a `const` binds, `x` or a
    /// pattern of names alone.
    fn imported_names(&mut self, site: Site<'p>, name: Node) -> Option<String> {
        let ast = self.ast;
        match name.kind(ast) {
            SyntaxKind::Identifier => Some(format!("* as {}", self.source(site, name)?)),
            SyntaxKind::ObjectBindingPattern if !name.elements(ast).is_empty() => {
                let mut names = Vec::new();
                for element in name.elements(ast).iter() {
                    if element.dot_dot_dot_token(ast).is_some()
                        || element.initializer(ast).is_some()
                        || element.name(ast).kind(ast) != SyntaxKind::Identifier
                    {
                        return None;
                    }
                    let local = self.source(site, element.name(ast))?;
                    let exported = element.property_name(ast);
                    names.push(if exported.is_nil() {
                        local.to_string()
                    } else {
                        format!("{} as {local}", self.source(site, exported)?)
                    });
                }
                Some(format!("{{ {} }}", names.join(", ")))
            }
            _ => None,
        }
    }

    /// STC0014: a static import of the module, at the start of the file.
    pub(super) fn dynamic_import(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let call = self.around_kind(site.node, SyntaxKind::CallExpression)?;
        let module = call.arguments(ast).first()?;
        if module.kind(ast) != SyntaxKind::StringLiteral {
            return None;
        }
        let module = self.source(site, module)?;
        // A `const` of the module itself is the import.
        let value = call.parent(ast);
        let value = if value.kind(ast) == SyntaxKind::AwaitExpression {
            value
        } else {
            call
        };
        let declaration = value.parent(ast);
        let statement = declaration.parent(ast).parent(ast);
        if declaration.kind(ast) == SyntaxKind::VariableDeclaration
            && statement.is_some()
            && statement.kind(ast) == SyntaxKind::VariableStatement
            && statement.parent(ast) == site.root
            && statement
                .declaration_list(ast)
                .declarations(ast)
                .nodes(ast)
                .len()
                == 1
            && let Some(names) = self.imported_names(site, declaration.name(ast))
        {
            return self.replace(
                site,
                statement,
                format!("import {names} from {module};"),
                "import the module",
            );
        }
        let name: String = module
            .trim_matches(['"', '\''])
            .rsplit(['/', ':'])
            .next()
            .unwrap_or_default()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect();
        if !name.starts_with(|c: char| c.is_ascii_alphabetic()) {
            return None;
        }
        let name = self.free_name(site, &name)?;
        let start = usize::try_from(super::super::names::file_start(ast, site.root)).ok()?;
        self.rewrite(
            site,
            start,
            start,
            format!("import * as {name} from {module};\n"),
            format!(
                "import the module at the start of the file, and read `{name}` where the call is"
            ),
        )
    }

    /// STC0033: the export list without the global's name.
    pub(super) fn forgiven_export(&mut self, site: Site<'p>) -> Option<Help> {
        let specifier = self.around_kind(site.node, SyntaxKind::ExportSpecifier)?;
        self.without_specifier(
            site,
            specifier,
            "the name, which every module sees without it",
        )
    }

    /// The export list of `specifier` without it, and no list where it is
    /// the only one.
    fn without_specifier(&mut self, site: Site<'p>, specifier: Node, label: &str) -> Option<Help> {
        let ast = self.ast;
        let names = specifier.parent(ast);
        let elements: Vec<Node> = names.elements(ast).iter().collect();
        if elements.len() == 1 {
            let export = names.parent(ast);
            return self.rewrite(site, self.start(export), self.end(export), "", label);
        }
        if !self.work.charge_each(elements.len(), 1) {
            return None;
        }
        let at = elements.iter().position(|element| *element == specifier)?;
        // With the comma that parts it from the next, or from the one before.
        let (start, end) = match elements.get(at.saturating_add(1)) {
            Some(next) => (self.start(specifier), self.start(*next)),
            None => (
                at.checked_sub(1)
                    .and_then(|before| elements.get(before))
                    .map_or_else(|| self.start(specifier), |before| self.end(*before)),
                self.end(specifier),
            ),
        };
        self.rewrite(site, start, end, "", label)
    }

    /// STC0032: the declaration with its value, without `declare`; an
    /// ambient block is removed.
    pub(super) fn declare_in_script(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let statement = self.around(site.node, |kind| {
            matches!(
                kind,
                SyntaxKind::VariableStatement
                    | SyntaxKind::FunctionDeclaration
                    | SyntaxKind::ModuleDeclaration
                    | SyntaxKind::InterfaceDeclaration
                    | SyntaxKind::TypeAliasDeclaration
                    | SyntaxKind::SourceFile
            )
        })?;
        let declare = statement
            .modifiers(ast)
            .nodes(ast)
            .iter()
            .find(|modifier| modifier.kind(ast) == SyntaxKind::DeclareKeyword)?;
        let start = self.start(declare);
        let past = self.token_after(site, self.end(declare));
        let removed = Edit::remove(start, past);
        match statement.kind(ast) {
            SyntaxKind::VariableStatement => {
                let mut edits = vec![removed];
                let mut value = "0";
                for declaration in statement
                    .declaration_list(ast)
                    .declarations(ast)
                    .nodes(ast)
                    .iter()
                {
                    let written = declaration.type_(ast);
                    if written.is_nil()
                        || declaration.initializer(ast).is_some()
                        || self.is_unique_symbol(written)
                    {
                        return None;
                    }
                    let (initial, _) = self.initial(written);
                    value = initial;
                    edits.push(Edit::insert(self.end(written), format!(" = {initial}")));
                }
                self.composite(
                    site,
                    edits,
                    format!(
                        "give it its value without `declare` (replace {value_code} with it)",
                        value_code = crate::quoting::code(&value)
                    ),
                )
            }
            SyntaxKind::FunctionDeclaration => {
                // (An overloaded one has several declarations, of which one
                // has the body.)
                if self.is_merged(statement) {
                    return None;
                }
                let end = self.end(statement);
                let end = match site.text.get(..end)?.strip_suffix(';') {
                    Some(before) => before.len(),
                    None => end,
                };
                self.composite(
                    site,
                    vec![removed, Edit::new(end, self.end(statement), NO_BODY)],
                    "give it its body without `declare`",
                )
            }
            SyntaxKind::ModuleDeclaration => {
                self.rewrite(site, start, self.end(statement), "", "the ambient block")
            }
            SyntaxKind::InterfaceDeclaration | SyntaxKind::TypeAliasDeclaration => {
                self.composite(site, vec![removed], "write it without `declare`")
            }
            _ => None,
        }
    }

    /// Whether the type `written` is `unique symbol`.
    pub(super) fn is_unique_symbol(&self, written: Node) -> bool {
        let ast = self.ast;
        written.kind(ast) == SyntaxKind::TypeOperator
            && written.operator(ast) == SyntaxKind::UniqueKeyword
    }

    /// STC0115: the export by its name.
    pub(super) fn default_export(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let export = self.around(site.node, |kind| {
            matches!(
                kind,
                SyntaxKind::ExportAssignment
                    | SyntaxKind::ExportSpecifier
                    | SyntaxKind::NamespaceExport
                    | SyntaxKind::FunctionDeclaration
                    | SyntaxKind::ClassDeclaration
                    | SyntaxKind::InterfaceDeclaration
                    | SyntaxKind::SourceFile
            )
        })?;
        match export.kind(ast) {
            SyntaxKind::ExportAssignment => self.exported_value(site, export),
            SyntaxKind::NamespaceExport => {
                let name = self.free_name(site, "names")?;
                let label =
                    format!("export the namespace by a name of its own (replace `{name}` with it)");
                self.replace(site, export.name(ast), name, label)
            }
            SyntaxKind::ExportSpecifier => {
                let exported = export.property_name(ast);
                if exported.is_nil() || crate::module_rules::is_default(ast, exported) {
                    return None;
                }
                let name = self.source(site, exported)?;
                let own = export
                    .parent(ast)
                    .parent(ast)
                    .module_specifier(ast)
                    .is_nil();
                if own {
                    match exported_by_name(ast, self.checker, site.root, exported) {
                        Exported::Itself => {
                            return self.without_specifier(
                                site,
                                export,
                                "the default export, as the module exports the value by its name",
                            );
                        }
                        Exported::Another => {
                            let own = self.free_name(site, &format!("{name}Value"))?;
                            return self.replace(
                                site,
                                export,
                                format!("{name} as {own}"),
                                "export it by a name of its own",
                            );
                        }
                        Exported::Nothing => {}
                    }
                }
                self.replace(site, export, name, "export it by its name")
            }
            SyntaxKind::SourceFile => None,
            _ => {
                let default = export
                    .modifiers(ast)
                    .nodes(ast)
                    .iter()
                    .find(|modifier| modifier.kind(ast) == SyntaxKind::DefaultKeyword)?;
                let removed = Edit::remove(
                    self.start(default),
                    self.token_after(site, self.end(default)),
                );
                if export.name(ast).is_some() {
                    return self.rewrite(
                        site,
                        removed.start,
                        removed.end,
                        "",
                        "the keyword `default`, to export it by its name",
                    );
                }
                // `export default function (…)`: the name goes before the
                // type parameters or the `(`, or after `class`.
                let (keyword, name) = match export.kind(ast) {
                    SyntaxKind::ClassDeclaration => ("class", "Value"),
                    _ if export.asterisk_token(ast).is_some() => return None,
                    _ => ("function", "value"),
                };
                let name = self.free_name(site, name)?;
                let at = export
                    .modifiers(ast)
                    .nodes(ast)
                    .last()
                    .map_or(removed.end, |last| self.end(last));
                let at = self.token_after(site, at);
                if !site.text.get(at..)?.starts_with(keyword) {
                    return None;
                }
                let at = at.checked_add(keyword.len())?;
                let after = self.token_after(site, at);
                self.composite(
                    site,
                    vec![removed, Edit::new(at, after, format!(" {name}")), {
                        let space = if keyword == "class" { " " } else { "" };
                        Edit::insert(after, space)
                    }],
                    format!("export it by a name (replace `{name}` with it)"),
                )
            }
        }
    }

    /// STC0022: the program without the comment, and without its line where
    /// the line has nothing else.
    pub(super) fn directive(&mut self, site: Site<'p>) -> Option<Help> {
        let comment = site.text.get(site.start..site.end)?;
        if !comment.starts_with("//") && !comment.starts_with("/*") {
            return None;
        }
        let before = site.text.get(..site.start)?;
        let blanks = before
            .len()
            .checked_sub(before.trim_end_matches([' ', '\t']).len())?;
        self.work.spend(super::count(blanks));
        let line = site.start.checked_sub(blanks)?;
        let starts_line = line == 0 || site.text.get(..line)?.ends_with('\n');
        let after = site.text.get(site.end..)?;
        let line_end = [("\r\n", 2), ("\n", 1)]
            .into_iter()
            .find(|(end, _)| after.starts_with(end));
        let (start, end) = match line_end {
            Some((_, length)) if starts_line => (line, site.end.checked_add(length)?),
            _ => (site.start, site.end),
        };
        // (A comment of several lines ends the one before it.)
        let text = if comment.contains('\n') && !starts_line {
            "\n"
        } else {
            ""
        };
        self.rewrite(site, start, end, text, "the comment, which has no effect")
    }

    /// Whether the variable list `list` declares with `let` or `const`.
    pub(super) fn is_block_scoped(&self, list: Node) -> bool {
        list.flags(self.ast).intersects(NodeFlags::BLOCK_SCOPED)
    }

    /// Whether `node` has the modifiers `flags`.
    pub(super) fn has_modifier(&self, node: Node, flags: ModifierFlags) -> bool {
        node.modifier_flags(self.ast).intersects(flags)
    }
}
