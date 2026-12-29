//! The repairs of types as written, of type predicates and of casts
//! (`repairs`).

use super::super::rank::count;
use super::{Edit, REWRITTEN, Repairs, Site, is_function};
use crate::diagnostic::Help;
use crate::prelude::{ModifierFlags, Node, SyntaxKind};

/// Whether a type of the kind `kind` is written in parentheses as the
/// member of a union that is an array's element.
pub(in crate::hints) const fn is_compound(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::FunctionType | SyntaxKind::ConstructorType | SyntaxKind::ConditionalType
    )
}

impl<'p> Repairs<'_, '_, 'p> {
    /// STC0019: of a brand's `unique symbol`, the literal type of the
    /// brand's name (I-427, D-496).
    pub(super) fn symbol_brand(&mut self, site: Site<'p>) -> Option<Help> {
        const LABEL: &str = "for a brand, use a string literal";
        let ast = self.ast;
        let unique = self.around_kind(site.node, SyntaxKind::TypeOperator)?;
        if !self.is_unique_symbol(unique) {
            return None;
        }
        let holder = unique.parent(ast);
        if holder.kind(ast) == SyntaxKind::PropertySignature {
            let brand = self.brand_of(holder)?;
            let name = self.brand_name(site, brand)?;
            let start = self.start(brand);
            let mut edits = vec![
                Edit::insert(start, ""),
                Edit::new(self.start(unique), self.end(unique), format!("\"{name}\"")),
                Edit::insert(self.end(brand), ""),
            ];
            edits.extend(self.plain_key(holder));
            return self.composite(site, edits, LABEL);
        }
        // `declare const brand: unique symbol;`, the key of a brand after it.
        if holder.kind(ast) != SyntaxKind::VariableDeclaration {
            return None;
        }
        let statement = self.around_kind(holder, SyntaxKind::VariableStatement)?;
        // (Another variable of the statement, or another module, needs it.)
        if statement
            .declaration_list(ast)
            .declarations(ast)
            .nodes(ast)
            .len()
            != 1
            || self.has_modifier(statement, ModifierFlags::EXPORT)
        {
            return None;
        }
        let mut edits = vec![Edit::remove(self.start(statement), {
            let end = self.end(statement);
            self.token_after(site, end)
        })];
        let key = holder.name(ast);
        for node in self.named(site, key.text(ast))? {
            if node == key {
                continue;
            }
            let name = node.parent(ast);
            if name.kind(ast) != SyntaxKind::ComputedPropertyName {
                return None;
            }
            let brand = self.brand_of(name.parent(ast))?;
            edits.extend(self.plain_key(name.parent(ast)));
            edits.push(Edit::insert(self.end(brand), ""));
        }
        (edits.len() > 1).then_some(())?;
        self.composite(site, edits, LABEL)
    }

    /// The string key `__brand` for the computed one of `member`.
    fn plain_key(&self, member: Node) -> Option<Edit> {
        let name = member.name(self.ast);
        (name.kind(self.ast) == SyntaxKind::ComputedPropertyName)
            .then(|| Edit::new(self.start(name), self.end(name), "__brand"))
    }

    /// The intersection with a primitive that the member `member` of an
    /// object type brands.
    fn brand_of(&mut self, member: Node) -> Option<Node> {
        let ast = self.ast;
        let object = member.parent(ast);
        let brand = object.parent(ast);
        let is_brand = member.kind(ast) == SyntaxKind::PropertySignature
            && object.kind(ast) == SyntaxKind::TypeLiteral
            && brand.kind(ast) == SyntaxKind::IntersectionType
            && brand.types(ast).nodes(ast).iter().any(|ty| {
                matches!(
                    ty.kind(ast),
                    SyntaxKind::NumberKeyword
                        | SyntaxKind::StringKeyword
                        | SyntaxKind::BooleanKeyword
                        | SyntaxKind::BigIntKeyword
                )
            });
        is_brand.then_some(brand)
    }

    /// The name of the alias that is the brand `brand`, else `Brand`.
    fn brand_name(&mut self, site: Site<'p>, brand: Node) -> Option<&'p str> {
        let ast = self.ast;
        let alias = brand.parent(ast);
        if alias.kind(ast) == SyntaxKind::TypeAliasDeclaration {
            self.source(site, alias.name(ast))
        } else {
            Some("Brand")
        }
    }

    /// STC0051: the type of a function that makes the value.
    pub(super) fn construct_signature(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let signature = self.around(site.node, |kind| {
            matches!(
                kind,
                SyntaxKind::ConstructorType | SyntaxKind::ConstructSignature
            )
        })?;
        let start = self.start(signature);
        let written = site.text.get(start..)?;
        // (`abstract new () => T` too.)
        let start = if signature.kind(ast) == SyntaxKind::ConstructorType
            && written.starts_with("abstract")
        {
            self.token_after(site, start.checked_add("abstract".len())?)
        } else {
            start
        };
        if !site.text.get(start..)?.starts_with("new") {
            return None;
        }
        let end = self.token_after(site, start.checked_add("new".len())?);
        self.rewrite(
            site,
            self.start(signature),
            end,
            "",
            "the keyword `new`, to take a function that makes the value",
        )
    }

    /// STC0052: an array of every element's type.
    pub(super) fn tuple_rest(&mut self, site: Site<'p>) -> Option<Help> {
        let tuple = self.around_kind(site.node, SyntaxKind::TupleType)?;
        let array = self.array_of(site, tuple)?;
        self.replace(
            site,
            tuple,
            array,
            "write an array, where the places of the elements tell nothing",
        )
    }

    /// The array type of the elements of the tuple type `tuple`:
    /// `(string | number)[]`.
    fn array_of(&mut self, site: Site<'p>, tuple: Node) -> Option<String> {
        let ast = self.ast;
        let mut parts: Vec<String> = Vec::new();
        let mut known = rustc_hash::FxHashSet::default();
        for element in tuple.elements(ast).iter() {
            let (ty, is_rest, is_optional) = match element.kind(ast) {
                SyntaxKind::NamedTupleMember => (
                    element.type_(ast),
                    element.dot_dot_dot_token(ast).is_some(),
                    element.question_token(ast).is_some(),
                ),
                SyntaxKind::RestType => (element.type_(ast), true, false),
                SyntaxKind::OptionalType => (element.type_(ast), false, true),
                _ => (element, false, false),
            };
            let ty = if is_rest {
                if ty.kind(ast) != SyntaxKind::ArrayType {
                    return None;
                }
                ty.element_type(ast)
            } else {
                ty
            };
            let ty = if ty.kind(ast) == SyntaxKind::ParenthesizedType {
                ty.type_(ast)
            } else {
                ty
            };
            let written = self.source(site, ty)?;
            if !self.work.charge(count(written.len()).saturating_add(1)) {
                return None;
            }
            let written = if is_compound(ty.kind(ast)) {
                format!("({written})")
            } else {
                written.to_string()
            };
            let absent = is_optional.then(|| "undefined".to_string());
            for part in std::iter::once(written).chain(absent) {
                if known.insert(part.clone()) {
                    parts.push(part);
                }
            }
            // (More than one edit writes: told before the rest is read.)
            if parts.len() > REWRITTEN {
                return None;
            }
        }
        match parts.as_slice() {
            [] => None,
            [one] if one.ends_with(|c: char| c.is_alphanumeric()) && !one.contains(' ') => {
                Some(format!("{one}[]"))
            }
            _ => Some(format!("({})[]", parts.join(" | "))),
        }
    }

    /// STC0064: `undefined` for `void`.
    pub(super) fn void_position(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        (site.text.get(site.start..site.end)? == "void").then_some(())?;
        // (A plain call passes a `this` parameter `void`, which `undefined`
        // does not hold.)
        let parameter = self.around(site.node, |kind| {
            kind == SyntaxKind::Parameter || is_function(kind) || kind == SyntaxKind::SourceFile
        })?;
        if parameter.kind(ast) == SyntaxKind::Parameter && parameter.name(ast).text(ast) == "this" {
            return None;
        }
        self.rewrite(
            site,
            site.start,
            site.end,
            "undefined",
            "where the value is absent, write",
        )
    }

    /// STC0065: `unknown` for `any`; a catch variable without its type.
    pub(super) fn any(&mut self, site: Site<'p>) -> Option<Help> {
        (site.text.get(site.start..site.end)? == "any").then_some(())?;
        let ast = self.ast;
        let variable = site.node.parent(ast);
        if variable.kind(ast) == SyntaxKind::VariableDeclaration
            && variable.type_(ast) == site.node
            && variable.parent(ast).kind(ast) == SyntaxKind::CatchClause
        {
            let name = self.source(site, variable.name(ast))?;
            return self.replace(
                site,
                variable,
                name,
                "catch every error, `unknown` until it is tested (`e: RangeError`, an error class, catches its errors alone)",
            );
        }
        // (A rest parameter's type is an array's.)
        let is_rest = variable.kind(ast) == SyntaxKind::Parameter
            && variable.type_(ast) == site.node
            && variable.dot_dot_dot_token(ast).is_some();
        self.rewrite(
            site,
            site.start,
            site.end,
            if is_rest { "unknown[]" } else { "unknown" },
            "where the type is not known, write",
        )
    }

    /// STC0077: the type of the parameter for its `typeof`.
    pub(super) fn typeof_parameter(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let query = self.around(site.node, |kind| {
            kind == SyntaxKind::TypeQuery || is_function(kind) || kind == SyntaxKind::SourceFile
        })?;
        if query.kind(ast) != SyntaxKind::TypeQuery
            || self.start(query) != site.start
            || query.expr_name(ast).kind(ast) != SyntaxKind::Identifier
        {
            return None;
        }
        let name = query.expr_name(ast).text(ast);
        let function = query.parent(ast);
        let function = self.around(function, |kind| {
            is_function(kind)
                || matches!(
                    kind,
                    SyntaxKind::MethodSignature
                        | SyntaxKind::CallSignature
                        | SyntaxKind::FunctionType
                        | SyntaxKind::SourceFile
                )
        })?;
        if function == site.root {
            return None;
        }
        let parameter = function.parameters(ast).iter().find(|parameter| {
            let own = parameter.name(ast);
            own.kind(ast) == SyntaxKind::Identifier && own.text(ast) == name
        })?;
        let ty = parameter.type_(ast);
        // (Its own type holds the query: there is no type to write.)
        if ty.is_nil() || (self.start(ty) <= site.start && self.end(ty) >= site.end) {
            return None;
        }
        let written = self.source(site, ty)?;
        let is_part = matches!(
            query.parent(ast).kind(ast),
            SyntaxKind::ArrayType
                | SyntaxKind::IndexedAccessType
                | SyntaxKind::TypeOperator
                | SyntaxKind::UnionType
                | SyntaxKind::IntersectionType
                | SyntaxKind::OptionalType
                | SyntaxKind::ConditionalType
        );
        let is_operator = is_compound(ty.kind(ast))
            || matches!(
                ty.kind(ast),
                SyntaxKind::UnionType
                    | SyntaxKind::IntersectionType
                    | SyntaxKind::TypeOperator
                    | SyntaxKind::InferType
            );
        self.replace(
            site,
            query,
            if is_part && is_operator {
                format!("({written})")
            } else {
                written.to_string()
            },
            format!("write the type of `{name}` itself"),
        )
    }

    /// STC0082, STC0083, STC0084: another name for a local that hides the
    /// parameter, and the function without its predicate.
    pub(super) fn predicate(&mut self, site: Site<'p>) -> Vec<Help> {
        let ast = self.ast;
        let function = self.around(site.node, |kind| {
            is_function(kind) || kind == SyntaxKind::SourceFile
        });
        let Some(function) = function.filter(|function| *function != site.root) else {
            return Vec::new();
        };
        [
            self.hidden_parameter(site, function),
            self.without_predicate(site, function),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    /// The note of a local of the function `function` that has the name of
    /// the parameter its predicate is of.
    fn hidden_parameter(&mut self, site: Site<'p>, function: Node) -> Option<Help> {
        let ast = self.ast;
        let predicate = function.type_(ast);
        if predicate.is_nil() || predicate.kind(ast) != SyntaxKind::TypePredicate {
            return None;
        }
        let body = function.body(ast);
        let parameter = predicate.parameter_name(ast);
        if body.is_nil() || parameter.kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        let name = parameter.text(ast);
        let hides = self
            .named_within(site, body, name)?
            .into_iter()
            .any(|node| {
                let parent = node.parent(ast);
                matches!(
                    parent.kind(ast),
                    SyntaxKind::VariableDeclaration
                        | SyntaxKind::BindingElement
                        | SyntaxKind::FunctionDeclaration
                        | SyntaxKind::ClassDeclaration
                ) && parent.name(ast) == node
            });
        hides.then(|| Help::Note {
            text: format!(
                "a local `{name}` of the function hides its parameter `{name}`, and a test of the local tells nothing of the parameter: rename the local"
            ),
        })
    }

    /// The function `function` without its predicate.
    fn without_predicate(&mut self, site: Site<'p>, function: Node) -> Option<Help> {
        let ast = self.ast;
        let predicate = function.type_(ast);
        if predicate.is_nil() || predicate.kind(ast) != SyntaxKind::TypePredicate {
            return None;
        }
        let (text, label) = if predicate.asserts_modifier(ast).is_some() {
            (
                "void",
                "or let the function claim nothing, and test the value where it is used",
            )
        } else {
            (
                "boolean",
                "or let the function claim nothing of its argument, and test the value where it is used",
            )
        };
        self.replace(site, predicate, text, label)
    }

    /// STC0088: the result `boolean`, written.
    pub(super) fn inferred_guard(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let function = self.around(site.node, |kind| {
            is_function(kind) || kind == SyntaxKind::SourceFile
        })?;
        if function == site.root || function.type_(ast).is_some() {
            return None;
        }
        let at = self.parameters_end(site, function)?.checked_add(1)?;
        self.rewrite(site, at, at, ": boolean", "write its return type")
    }

    /// STC0087: the target without the cast.
    pub(super) fn cast_target(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let cast = self.around(site.node, |kind| {
            matches!(
                kind,
                SyntaxKind::AsExpression
                    | SyntaxKind::TypeAssertionExpression
                    | SyntaxKind::SatisfiesExpression
                    | SyntaxKind::SourceFile
            )
        })?;
        if cast == site.root {
            return None;
        }
        // The target itself, past every cast and pair of parentheses in it.
        let mut target = cast.expression(ast);
        while matches!(
            target.kind(ast),
            SyntaxKind::AsExpression
                | SyntaxKind::TypeAssertionExpression
                | SyntaxKind::SatisfiesExpression
                | SyntaxKind::ParenthesizedExpression
        ) {
            if !self.work.charge(1) {
                return None;
            }
            target = target.expression(ast);
        }
        let written = self.source(site, target)?;
        let mut whole = cast;
        while matches!(
            whole.parent(ast).kind(ast),
            SyntaxKind::AsExpression
                | SyntaxKind::TypeAssertionExpression
                | SyntaxKind::SatisfiesExpression
                | SyntaxKind::ParenthesizedExpression
        ) {
            if !self.work.charge(1) {
                return None;
            }
            whole = whole.parent(ast);
        }
        self.replace(site, whole, written, "write to the target itself")
    }

    /// STC0090: a `Map` of the same keys and values.
    pub(super) fn record_keys(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let record = self.around_kind(site.node, SyntaxKind::TypeReference)?;
        if self.source(site, record.type_name(ast))? != "Record" {
            return None;
        }
        self.replace(
            site,
            record.type_name(ast),
            "Map",
            "keep the values in a map",
        )
    }

    /// STC0092: the tuple's declaration as an array.
    pub(super) fn tuple_mutator(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let call = self.around_kind(site.node, SyntaxKind::CallExpression)?;
        let callee = call.expression(ast);
        if callee.kind(ast) != SyntaxKind::PropertyAccessExpression {
            return None;
        }
        let (home, tuple) = self.declared_type(site, callee.expression(ast))?;
        if tuple.kind(ast) != SyntaxKind::TupleType {
            return None;
        }
        let array = self.array_of(home, tuple)?;
        self.replace(home, tuple, array, "declare it as an array")
    }

    /// The type written at the one declaration of the variable, parameter
    /// or property that `reference` names, with its file.
    fn declared_type(&mut self, site: Site<'p>, reference: Node) -> Option<(Site<'p>, Node)> {
        let ast = self.ast;
        let name = match reference.kind(ast) {
            SyntaxKind::Identifier => reference,
            SyntaxKind::PropertyAccessExpression => reference.name(ast),
            _ => return None,
        };
        if !self.work.charge(super::QUESTION) {
            return None;
        }
        let symbol = self.checker.get_symbol_at_location(name, true);
        let (home, declaration) = self.only_declaration(site, symbol)?;
        if !matches!(
            declaration.kind(ast),
            SyntaxKind::VariableDeclaration
                | SyntaxKind::Parameter
                | SyntaxKind::PropertyDeclaration
                | SyntaxKind::PropertySignature
        ) {
            return None;
        }
        let written = declaration.type_(ast);
        written.is_some().then_some((home, written))
    }

    /// STC0069: the target's declaration with the type of the result.
    pub(super) fn update_write(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let update = self.around(site.node, |kind| {
            matches!(
                kind,
                SyntaxKind::PostfixUnaryExpression
                    | SyntaxKind::PrefixUnaryExpression
                    | SyntaxKind::BinaryExpression
                    | SyntaxKind::SourceFile
            )
        })?;
        let target = match update.kind(ast) {
            SyntaxKind::BinaryExpression => update.left(ast),
            SyntaxKind::SourceFile => return None,
            _ => update.operand(ast),
        };
        if !self.work.charge(super::QUESTION) {
            return None;
        }
        let result = self.checker.get_type_at_location(update);
        let result = self.checker.get_base_type_of_literal_type(result);
        let (home, written) = self.declared_type(site, target)?;
        let result = self.type_text(result, written)?;
        self.replace(
            home,
            written,
            result,
            "declare the target with the type of the result",
        )
    }

    /// STC0174: a bound of named fields for the type parameter.
    pub(super) fn generic_copy(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let spread = self.around(site.node, |kind| {
            matches!(
                kind,
                SyntaxKind::SpreadAssignment | SyntaxKind::BindingElement | SyntaxKind::SourceFile
            )
        })?;
        if spread.kind(ast) != SyntaxKind::SpreadAssignment {
            return None;
        }
        let (home, written) = self.declared_type(site, spread.expression(ast))?;
        if written.kind(ast) != SyntaxKind::TypeReference
            || written.type_arguments(ast).first().is_some()
        {
            return None;
        }
        let symbol = self
            .checker
            .get_symbol_at_location(written.type_name(ast), true);
        let (home, parameter) = self.only_declaration(home, symbol)?;
        if parameter.kind(ast) != SyntaxKind::TypeParameter || parameter.constraint(ast).is_some() {
            return None;
        }
        let at = self.end(parameter.name(ast));
        self.rewrite(
            home,
            at,
            at,
            " extends { id: string }",
            "bound it by the fields its values have (replace `id: string` with them)",
        )
    }

    /// STC0127: a type argument the answer is checked against.
    pub(super) fn host_generic(&mut self, site: Site<'p>) -> Option<Help> {
        let ast = self.ast;
        let written = site.text.get(site.start..site.end)?;
        let label = "name the type of the value (replace `{ value: string }` with it)";
        if matches!(written, "unknown" | "any" | "{}") {
            return self.rewrite(site, site.start, site.end, "{ value: string }", label);
        }
        let call = self.around(site.node, |kind| {
            matches!(kind, SyntaxKind::CallExpression | SyntaxKind::SourceFile)
        })?;
        if call == site.root
            || call.type_arguments(ast).first().is_some()
            || self.end(call.expression(ast)) != site.end
        {
            return None;
        }
        self.rewrite(site, site.end, site.end, "<{ value: string }>", label)
    }
}
