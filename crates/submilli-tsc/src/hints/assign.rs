//! The hints of an assignment (TS2322, TS2741, TS2739, TS2740, TS2353,
//! TS2561, and TS2345's field difference): the runtime's assignment
//! mismatch family (`docs/diagnostics-parity.tsv`).
//!
//! The value and the type it was checked against are those of the node
//! the pin reports at: a declaration's name (its initializer against its
//! declared type), an assignment's target (the value assigned against the
//! target's type), else an expression (an argument, a returned value, a
//! property of a literal the check elaborated into) against the type the
//! check recorded it was checked against, or its contextual type. Where
//! both are object types (no array, tuple or function), the help is the
//! field-level difference: the fields the target requires that the value
//! lacks, the fields whose types differ (expected and actual), and the
//! fields a fresh object literal has that the target does not. An excess
//! property (TS2353, TS2561) also gets its near miss and the target's
//! fields. A place that no declaration gives its type (`fixed_places`) says
//! what it takes.

use submilli_front_end::compiler_error::CompilerFailure;

use super::rank::count;
use super::{CANDIDATES, Hinter, candidates, shown_name};
use crate::ast::try_get_property_name_text;
use crate::diagnostic::{CandidateKind, Help, Mismatch, Related};
use std::collections::BTreeSet;

use crate::prelude::{
    ContextFlags, Name, Node, ObjectFlags, SignatureKind, SymbolFlags, SymbolId, SyntaxKind,
    Ternary, TypeFlags, TypeId,
};
use crate::sources::text_of;

/// The work of each property a difference reads, and of each relation it
/// asks.
const FIELD: u64 = 64;
pub(super) const RELATION: u64 = 512;

/// The most members of a union a difference or a field list reads.
const MEMBERS: usize = 32;

/// The prelude's arrays of a regex match.
const MATCH_ARRAYS: [&str; 2] = ["RegExpMatchArray", "RegExpExecArray"];

/// The codes of a property the value lacks, whose target's declaration
/// the help lifts (the runtime's definition of the type).
const MISSING_CODES: [i32; 3] = [2741, 2739, 2740];

/// A value and the type the check related it to.
pub(super) struct Checked {
    pub(super) source: TypeId,
    pub(super) target: TypeId,
    /// The value's expression.
    pub(super) value: Node,
}

impl Hinter<'_, '_, '_, '_> {
    /// The hints of the assignment diagnostic `diagnostic` reports at
    /// `node`.
    pub(super) fn assignment(
        &mut self,
        diagnostic: &crate::prelude::Diagnostic,
        node: Node,
        related: &mut Vec<Related>,
    ) -> Result<Vec<Help>, CompilerFailure> {
        self.checker.begin_query();
        if matches!(diagnostic.code, 2353 | 2561) {
            return self.excess(diagnostic, node, related);
        }
        if diagnostic.code == 2322
            && diagnostic.submilli_rule.is_none()
            && let Some(text) = self.fixed_place(node)
        {
            return Ok(vec![Help::Note { text }]);
        }
        let Some(checked) = self.checked_against(node) else {
            return Ok(Vec::new());
        };
        if let Some(note) = self.match_array_note(&checked) {
            return Ok(vec![note]);
        }
        // (A row's error of an assignment's value is of the assignment's
        // target, whose members these are not: `rows` says so, I-800.)
        if diagnostic.submilli_rule.is_some()
            && super::rows::is_assignment(
                self.ast,
                crate::ast::skip_parentheses(self.ast, checked.value),
            )
        {
            return Ok(Vec::new());
        }
        let Some(diff) = self.diff(checked.source, checked.target) else {
            // (A row's error has the row's repair, `rows`.)
            if diagnostic.submilli_rule.is_some() {
                return Ok(Vec::new());
            }
            let root = crate::ast::get_source_file_of_node(self.ast, checked.value);
            return self.conversions(root, &checked);
        };
        let note = self.spread_note(checked.value, &diff);
        let mut helps = vec![diff.help()];
        if MISSING_CODES.contains(&diagnostic.code) {
            let target = self.checker.get_non_nullable_type(checked.target);
            helps.extend(self.lifted_help(target)?);
        }
        helps.extend(note);
        related.extend(self.expected_declaration(checked.target)?);
        Ok(helps)
    }

    /// The repair of a regex match at an array of strings (`const words:
    /// string[] = s.match(/\w+/g) ?? []`): the elements of a match array
    /// are `string | undefined` (row `match-array-elements`, O-122).
    pub(super) fn match_array_note(&mut self, checked: &Checked) -> Option<Help> {
        let checker = &mut *self.checker;
        let source = checker.ty(checked.source);
        let parts = if source.flags.intersects(TypeFlags::UNION) {
            source.types().iter().take(MEMBERS).copied().collect()
        } else {
            vec![checked.source]
        };
        let is_match = parts.into_iter().any(|part| {
            let symbol = checker.ty(part).symbol;
            symbol.is_some()
                && MATCH_ARRAYS.iter().any(|name| {
                    symbol == checker.get_global_symbol_exported(name, SymbolFlags::TYPE, None)
                })
        });
        if !is_match {
            return None;
        }
        // (`string[] | null`, an optional parameter's `string[] | undefined`.)
        let target = checker.get_non_nullable_type(checked.target);
        if !checker.is_array_type(target) {
            return None;
        }
        let element = checker.get_element_type_of_array_type(target);
        let (string, undefined) = (checker.string_type, checker.undefined_type);
        if !checker.is_type_assignable_to_exported(string, element)
            || checker.is_type_assignable_to_exported(undefined, element)
        {
            return None;
        }
        Some(Help::Note {
            text: "an element of a regex match is `string | undefined`, as a group that took no part in the match is `undefined`: `[...match].filter((part) => part !== undefined)` gives a `string[]`, `Array.from(match, (part) => part ?? \"\")` one with a value for each group".to_string(),
        })
    }

    /// The runtime's repair of a field a spread may leave out (`{ ...p }`
    /// of a `p` that may lack it, or has it optional): give it a value
    /// after the spread. Only for a field the type of one of the
    /// literal's spreads names (of a union, one of its members).
    fn spread_note(&mut self, value: Node, diff: &Diff) -> Option<Help> {
        let ast = self.ast;
        let literal = crate::ast::skip_parentheses(ast, value);
        if literal.kind(ast) != SyntaxKind::ObjectLiteralExpression {
            return None;
        }
        let spreads: Vec<TypeId> = literal
            .properties(ast)
            .iter()
            .filter(|property| property.kind(ast) == SyntaxKind::SpreadAssignment)
            .filter_map(|spread| self.recorded(spread.expression(ast)))
            .collect();
        for (shown, key) in &diff.left_out {
            for &spread in &spreads {
                if self.names_field(spread, key)? {
                    return Some(Help::Note {
                        text: format!(
                            "a spread may leave `{shown}` out: give `{shown}` a value after the spread (`{{ ...value, {shown}: … }}`)"
                        ),
                    });
                }
            }
        }
        None
    }

    /// Whether the type `ty` (of a union, one of its members) has the
    /// field `key`; `None` past the budget.
    fn names_field(&mut self, ty: TypeId, key: &Name) -> Option<bool> {
        let parts = if self.checker.ty(ty).flags.intersects(TypeFlags::UNION) {
            self.checker.ty(ty).types().to_vec()
        } else {
            vec![ty]
        };
        if !self.work.charge_each(parts.len(), FIELD) {
            return None;
        }
        for part in parts {
            let apparent = self.checker.get_apparent_type(part);
            if !self.checker.get_property_of_type(apparent, key).is_nil() {
                return Some(true);
            }
        }
        Some(false)
    }

    /// The value and the type it was checked against at `node`, where
    /// the pin reports an assignment's error: a declaration (or its name)
    /// with an initializer, against its declared type; an assignment's
    /// target, against its type; a `return` (whose keyword the pin
    /// reports at) and a literal's property (its name), whose value is
    /// checked against its contextual type; any other expression, against
    /// the type its check recorded it was checked against, else its
    /// contextual type.
    pub(super) fn checked_against(&mut self, node: Node) -> Option<Checked> {
        let ast = self.ast;
        if is_initialized_declaration(ast, node) {
            return self.initialized(node);
        }
        if node.kind(ast) == SyntaxKind::ReturnStatement {
            return self.against_contextual(node.expression(ast));
        }
        let parent = node.parent(ast);
        match parent.kind(ast) {
            _ if is_initialized_declaration(ast, parent) && parent.name(ast) == node => {
                self.initialized(parent)
            }
            SyntaxKind::PropertyAssignment if parent.name(ast) == node => {
                self.against_contextual(parent.initializer(ast))
            }
            // A logical assignment's target (`??=`, `||=`, `&&=`): the
            // value, whose contextual type is the target's.
            SyntaxKind::BinaryExpression
                if parent.left(ast) == node
                    && matches!(
                        parent.operator_token(ast).kind(ast),
                        SyntaxKind::QuestionQuestionEqualsToken
                            | SyntaxKind::BarBarEqualsToken
                            | SyntaxKind::AmpersandAmpersandEqualsToken
                    ) =>
            {
                self.against_contextual(parent.right(ast))
            }
            // An assignment's target: the value against the target's type.
            SyntaxKind::BinaryExpression
                if parent.left(ast) == node
                    && parent.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken =>
            {
                let value = parent.right(ast);
                Some(Checked {
                    source: self.recorded(value)?,
                    target: self.recorded(node)?,
                    value,
                })
            }
            _ => self.against_contextual(node),
        }
    }

    /// The initializer of the declaration `declaration` and its declared
    /// type.
    fn initialized(&mut self, declaration: Node) -> Option<Checked> {
        let value = declaration.initializer(self.ast);
        let source = self.recorded(value)?;
        let symbol = self.checker.get_symbol_of_declaration(declaration);
        if symbol.is_nil() {
            return None;
        }
        Some(Checked {
            source,
            target: self.checker.get_type_of_symbol(symbol),
            value,
        })
    }

    /// The expression `node`'s type and the type its check recorded it
    /// was checked against, else its contextual type.
    fn against_contextual(&mut self, node: Node) -> Option<Checked> {
        if node.is_nil() {
            return None;
        }
        let facts = self.checker.typed_facts().expression(node).copied()?;
        if facts.ty.is_nil() {
            return None;
        }
        let target = match facts.contextual.filter(|ty| !ty.is_nil()) {
            Some(target) => target,
            None => {
                // The query walks up the expressions around the node.
                if !self.work.charge(RELATION) {
                    return None;
                }
                let contextual = self.checker.get_contextual_type(node, ContextFlags::NONE);
                (!contextual.is_nil()).then_some(contextual)?
            }
        };
        Some(Checked {
            source: facts.ty,
            target,
            value: node,
        })
    }

    /// The type the check recorded for the expression `node`.
    fn recorded(&self, node: Node) -> Option<TypeId> {
        self.checker
            .typed_facts()
            .expression(node)
            .map(|facts| facts.ty)
            .filter(|ty| !ty.is_nil())
    }

    /// Whether `ty` is an object type a field difference is shown of: an
    /// object or an intersection, no array, tuple or function.
    fn diffable(&mut self, ty: TypeId) -> bool {
        let flags = self.checker.ty(ty).flags;
        if !flags.intersects(TypeFlags::OBJECT | TypeFlags::INTERSECTION) {
            return false;
        }
        if self.checker.is_array_or_tuple_type(ty) {
            return false;
        }
        // An intersection with a primitive or a type parameter (a brand,
        // `string & { __brand: "id" }`) is no object a field repairs.
        if flags.intersects(TypeFlags::INTERSECTION) {
            let members = self.checker.ty(ty).types().to_vec();
            if !self.work.charge_each(members.len(), FIELD) {
                return false;
            }
            if members
                .iter()
                .any(|&member| !self.checker.ty(member).flags.intersects(TypeFlags::OBJECT))
            {
                return false;
            }
        }
        let apparent = self.checker.get_apparent_type(ty);
        self.checker
            .get_signatures_of_type(apparent, SignatureKind::CALL)
            .is_empty()
            && self
                .checker
                .get_signatures_of_type(apparent, SignatureKind::CONSTRUCT)
                .is_empty()
    }

    /// The field-level difference of the value of type `source` and the
    /// type `target` it was checked against (without its `null` and
    /// `undefined`), where both are object types (of a union value, each
    /// member's, merged: a field one member lacks is missing); `None`
    /// where they are not or nothing differs field by field.
    pub(super) fn field_diff(&mut self, source: TypeId, target: TypeId) -> Option<Help> {
        self.diff(source, target).map(|diff| diff.help())
    }

    /// The difference [`Self::field_diff`] shows, as gathered.
    fn diff(&mut self, source: TypeId, target: TypeId) -> Option<Diff> {
        let target = self.checker.get_non_nullable_type(target);
        if !self.diffable(target) {
            return None;
        }
        let sources = if self.checker.ty(source).flags.intersects(TypeFlags::UNION) {
            let members = self.checker.ty(source).types().to_vec();
            if members.len() > MEMBERS || !self.work.charge_each(members.len(), FIELD) {
                return None;
            }
            members
        } else {
            vec![source]
        };
        let mut diff = Diff::default();
        for member in sources {
            if !self.diffable(member) {
                return None;
            }
            self.diff_member(member, target, &mut diff);
        }
        if self.work.spent() || diff.is_empty() {
            return None;
        }
        Some(diff)
    }

    /// Adds to `diff` the difference of the value of type `source` (no
    /// union) and `target`.
    fn diff_member(&mut self, source: TypeId, target: TypeId, diff: &mut Diff) {
        let wanted = self.checker.get_properties_of_type(target).to_vec();
        if !self.work.charge_each(wanted.len(), FIELD) {
            return;
        }
        for property in wanted {
            let name = self.checker.sym(property).name.clone();
            let Some(shown) = self.field_shown(property) else {
                continue;
            };
            let found = self.checker.get_property_of_type(source, &name);
            let expected = self.checker.get_type_of_symbol(property);
            // (An array and an iterator have what the prelude's `Iterable` asks
            // under another name, or by themselves, and a written `iterator`
            // would repair nothing.)
            if found.is_nil()
                && self
                    .checker
                    .hook_iterable_member(source, found, property)
                    .is_some()
            {
                continue;
            }
            if found.is_nil() {
                let optional = self
                    .checker
                    .sym(property)
                    .flags
                    .intersects(SymbolFlags::OPTIONAL);
                if !optional
                    && diff.missing.len() < CANDIDATES
                    && !diff.missing_names.contains(&shown)
                {
                    let Some(written) = self.written_type(expected) else {
                        return;
                    };
                    diff.left_out(&shown, &name);
                    diff.missing.push(format!("{shown}: {written}"));
                    diff.missing_names.insert(shown);
                }
                continue;
            }
            if diff.mismatched.len() >= CANDIDATES
                || diff
                    .mismatched
                    .iter()
                    .any(|mismatch| mismatch.name == shown)
                || !self.work.charge(RELATION)
            {
                continue;
            }
            let actual = self.checker.get_type_of_symbol(found);
            if self.checker.is_type_assignable_in_profile(actual, expected) {
                continue;
            }
            // Optional where the target requires it (a spread's field).
            let optional = |flags: SymbolFlags| flags.intersects(SymbolFlags::OPTIONAL);
            if optional(self.checker.sym(found).flags)
                && !optional(self.checker.sym(property).flags)
            {
                diff.left_out(&shown, &name);
            }
            let (Some(expected), Some(actual)) =
                (self.written_type(expected), self.written_type(actual))
            else {
                return;
            };
            diff.mismatched.push(Mismatch {
                name: shown,
                expected,
                actual,
            });
        }
        for name in self.extra_fields(source, target) {
            if !diff.extra.contains(&name) && diff.extra.len() < CANDIDATES {
                diff.extra.push(name);
            }
        }
    }

    /// The fields a fresh object literal of type `source` has that
    /// `target` has not, where `target` has no index signature (whose
    /// keys every field may be).
    fn extra_fields(&mut self, source: TypeId, target: TypeId) -> Vec<String> {
        let fresh = self
            .checker
            .ty(source)
            .object_flags
            .intersects(ObjectFlags::FRESH_LITERAL);
        if !fresh || !self.checker.get_index_infos_of_type(target).is_empty() {
            return Vec::new();
        }
        let written = self.checker.get_properties_of_type(source).to_vec();
        if !self.work.charge_each(written.len(), FIELD) {
            return Vec::new();
        }
        let mut extra = Vec::new();
        for property in written {
            if extra.len() >= CANDIDATES {
                break;
            }
            let name = self.checker.sym(property).name.clone();
            if !self.checker.get_property_of_type(target, &name).is_nil() {
                continue;
            }
            if let Some(shown) = self.field_shown(property) {
                extra.push(shown);
            }
        }
        extra
    }

    /// The name a program writes the field `property` by: a symbol key
    /// as the pin names it (`[k]`); none for another of the checker's
    /// own names.
    fn field_shown(&mut self, property: SymbolId) -> Option<String> {
        let name = &self.checker.sym(property).name;
        if !name.is_internal() {
            return Some(shown_name(&text_of(self.ast.names.text(name))));
        }
        if !self.work.charge(FIELD) {
            return None;
        }
        let written = self.checker.symbol_to_string(property);
        self.work.spend(count(written.len()));
        written.starts_with('[').then_some(written)
    }

    /// The related location of the declaration of the expected type
    /// `target` (an interface, a class or an alias the caller's file
    /// declares).
    pub(super) fn expected_declaration(
        &mut self,
        target: TypeId,
    ) -> Result<Option<Related>, CompilerFailure> {
        let target = self.checker.get_non_nullable_type(target);
        let data = self.checker.ty(target);
        let symbol = match data.alias.as_ref().map(|alias| alias.symbol) {
            Some(alias) if alias.is_some() => alias,
            _ => data.symbol,
        };
        if symbol.is_nil()
            || !self
                .checker
                .sym(symbol)
                .flags
                .intersects(SymbolFlags::INTERFACE | SymbolFlags::CLASS | SymbolFlags::TYPE_ALIAS)
            || self.nameless_class(symbol)
        {
            return Ok(None);
        }
        let Some(declaration) = self.checker.sym(symbol).declarations.first().copied() else {
            return Ok(None);
        };
        let name = declaration.name(self.ast);
        if name.is_nil() {
            return Ok(None);
        }
        let Some(span) = self.span_of(name)? else {
            return Ok(None);
        };
        let shown = text_of(self.ast.names.text(&self.checker.sym(symbol).name));
        Ok(Some(Related {
            span,
            message: format!(
                "the expected type {shown_code} is declared here",
                shown_code = crate::quoting::code(&shown)
            ),
        }))
    }

    /// The hints of an object literal's excess property (TS2353, TS2561)
    /// at its name `node`: the near miss (the pin's TS2561 suggestion,
    /// else the runtime's), the runtime's repairs (rename it to the near
    /// miss, or remove it), the target's fields ranked (of a union, every
    /// member's), and the field difference of the literal and the target.
    fn excess(
        &mut self,
        diagnostic: &crate::prelude::Diagnostic,
        node: Node,
        related: &mut Vec<Related>,
    ) -> Result<Vec<Help>, CompilerFailure> {
        let ast = self.ast;
        let property = node.parent(ast);
        let literal = property.parent(ast);
        if literal.kind(ast) != SyntaxKind::ObjectLiteralExpression || property.name(ast) != node {
            return Ok(Vec::new());
        }
        let Some(excess) = try_get_property_name_text(ast, node).map(|name| text_of(&name)) else {
            return Ok(Vec::new());
        };
        let Some(mut checked) = self.checked_against(literal) else {
            return Ok(Vec::new());
        };
        let mut target = self.excess_target(checked.source, checked.target);
        let mut fields = self.field_names(target);
        // Under `satisfies`, a field its type has is reported by the
        // check of the value around it (a declaration's, an
        // assignment's): against that one's type.
        if fields.iter().any(|(name, _)| *name == excess) {
            let mut outer = literal;
            loop {
                self.work.spend(1);
                let parent = outer.parent(ast);
                let wraps = match parent.kind(ast) {
                    SyntaxKind::SatisfiesExpression | SyntaxKind::ParenthesizedExpression => {
                        parent.expression(ast) == outer
                    }
                    _ => false,
                };
                if !wraps {
                    break;
                }
                outer = parent;
            }
            if outer == literal {
                return Ok(Vec::new());
            }
            let Some(around) = self.checked_against(outer) else {
                return Ok(Vec::new());
            };
            checked = around;
            target = self.excess_target(checked.source, checked.target);
            fields = self.field_names(target);
        }
        // The keys the literal writes: no near miss, as a rename to one
        // would write it twice.
        let properties = literal.properties(ast);
        if !self.work.charge_each(properties.len(), FIELD) {
            return Ok(Vec::new());
        }
        let written: BTreeSet<String> = properties
            .iter()
            .filter_map(|each| {
                let name = each.name(ast);
                (!name.is_nil())
                    .then(|| try_get_property_name_text(ast, name))
                    .flatten()
                    .map(|name| text_of(&name))
            })
            .collect();
        let mut helps = Vec::new();
        let pins = (diagnostic.code == 2561)
            .then(|| diagnostic.message_args.get(2).cloned())
            .flatten();
        let near = pins.or_else(|| {
            super::rank::closest_match(
                &excess,
                fields
                    .iter()
                    .map(|(name, _)| name.as_str())
                    .filter(|name| !written.contains(*name)),
                &mut self.work,
            )
            .map(str::to_string)
        });
        if let Some(near) = &near {
            let shown = shown_name(near);
            helps.push(Help::DidYouMean {
                name: shown.clone(),
            });
            // A shorthand property keeps its value under the new name.
            let replacement = if property.kind(ast) == SyntaxKind::ShorthandPropertyAssignment {
                format!("{shown}: {}", text_of(node.text(ast)))
            } else {
                shown
            };
            if !written.contains(near)
                && let Some(span) = self.span_of(node)?
            {
                helps.push(Help::Rewrite {
                    span,
                    replacement,
                    label: format!("rename `{}`", shown_name(&excess)),
                });
            }
        }
        helps.extend(self.removal(literal, property, &excess)?);
        let total = fields.len();
        let ranked =
            super::rank::ranked(&excess, fields, |(name, _)| name.as_str(), &mut self.work);
        let items = ranked
            .into_iter()
            .take(CANDIDATES)
            .map(|(name, method)| {
                let shown = shown_name(&name);
                if method { format!("{shown}()") } else { shown }
            })
            .collect();
        helps.extend(candidates(CandidateKind::Members, items, total));
        // The excess field itself is the diagnostic's: the others.
        if let Some(mut diff) = self.diff(checked.source, target) {
            let reported = shown_name(&excess);
            diff.extra.retain(|extra| *extra != reported);
            if !diff.is_empty() {
                helps.push(diff.help());
            }
        }
        related.extend(self.expected_declaration(target)?);
        Ok(helps)
    }

    /// The rewrite removing the property `property` of the object literal
    /// `literal`, with the comma that separates it from the next one (or,
    /// for the last, from the one before), so the literal stays well
    /// formed.
    fn removal(
        &mut self,
        literal: Node,
        property: Node,
        excess: &str,
    ) -> Result<Option<Help>, CompilerFailure> {
        let ast = self.ast;
        let root = crate::ast::get_source_file_of_node(ast, property);
        let properties = literal.properties(ast);
        let Some(index) = properties.iter().position(|each| each == property) else {
            return Ok(None);
        };
        let start = crate::scanner_util::get_token_pos_of_node(ast, property, root, false);
        let next = index.saturating_add(1);
        let (from, to) = if next < properties.len() {
            let following = properties.get(next);
            (
                start,
                crate::scanner_util::get_token_pos_of_node(ast, following, root, false),
            )
        } else if let Some(before) = index.checked_sub(1) {
            (properties.get(before).end(ast), property.end(ast))
        } else {
            // The only property: with its trailing comma (`{ a, }`).
            let end = property.end(ast);
            let text = crate::ast::source_file_text(ast, root);
            let after = crate::scanner_util::skip_trivia(&text, end);
            let comma = usize::try_from(after)
                .ok()
                .is_some_and(|at| text.as_bytes().get(at) == Some(&b','));
            (start, if comma { after.saturating_add(1) } else { end })
        };
        let span = self.files.span(root, from, to)?;
        Ok(Some(Help::Rewrite {
            span,
            replacement: String::new(),
            label: format!("remove `{}`", shown_name(excess)),
        }))
    }

    /// The type an excess property of the literal of type `source` is
    /// reported against, as the pin chooses it (`hasExcessProperties`):
    /// of a union, the member the literal's discriminants match, else its
    /// non-primitive members, of which those an excess property is
    /// checked against.
    fn excess_target(&mut self, source: TypeId, target: TypeId) -> TypeId {
        let target = self.checker.get_non_nullable_type(target);
        if !self.checker.ty(target).flags.intersects(TypeFlags::UNION) {
            return target;
        }
        let members = self.checker.ty(target).types().len();
        if !self.work.charge_each(members, RELATION) {
            return target;
        }
        let mut reduced = self.checker.find_matching_discriminant_type(
            source,
            target,
            &mut |checker, source, target| {
                if checker.is_type_assignable_to(source, target) {
                    Ternary::TRUE
                } else {
                    Ternary::FALSE
                }
            },
        );
        if reduced.is_nil() {
            reduced = self
                .checker
                .filter_primitives_if_contains_non_primitive(target);
        }
        self.checker.filter_type(reduced, &mut |checker, member| {
            checker.is_excess_property_check_target(member)
        })
    }

    /// The fields of `target` a literal may write, each with whether it
    /// is a method: its apparent type's properties (of a union, each
    /// member's, once), but the checker's own names.
    fn field_names(&mut self, target: TypeId) -> Vec<(String, bool)> {
        let parts = if self.checker.ty(target).flags.intersects(TypeFlags::UNION) {
            let members = self.checker.ty(target).types().to_vec();
            if members.len() > MEMBERS {
                return Vec::new();
            }
            members
        } else {
            vec![target]
        };
        let mut names: Vec<(String, bool)> = Vec::new();
        let mut seen = BTreeSet::new();
        for part in parts {
            let apparent = self.checker.get_apparent_type(part);
            if !self
                .checker
                .ty(apparent)
                .flags
                .intersects(TypeFlags::OBJECT | TypeFlags::INTERSECTION)
            {
                continue;
            }
            let properties: Vec<SymbolId> = self.checker.get_properties_of_type(apparent).to_vec();
            if !self.work.charge_each(properties.len(), FIELD) {
                return Vec::new();
            }
            for property in properties {
                let data = self.checker.sym(property);
                if data.name.is_internal() {
                    continue;
                }
                let method = data.flags.intersects(SymbolFlags::METHOD);
                let name = text_of(self.ast.names.text(&data.name));
                self.work.spend(count(name.len()));
                if seen.insert(name.clone()) {
                    names.push((name, method));
                }
            }
        }
        names
    }
}

/// Whether `node` is a declaration with an initializer whose value the
/// check relates to its declared type.
fn is_initialized_declaration(ast: &crate::ast::Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::VariableDeclaration | SyntaxKind::PropertyDeclaration | SyntaxKind::Parameter
    ) && !node.initializer(ast).is_nil()
}

/// A field-level difference being gathered.
#[derive(Default)]
struct Diff {
    missing: Vec<String>,
    /// The names of the fields `missing` lists.
    missing_names: BTreeSet<String>,
    extra: Vec<String>,
    mismatched: Vec<Mismatch>,
    /// The fields a spread may leave out, as shown and by key: missing,
    /// or optional where the target requires them.
    left_out: Vec<(String, Name)>,
}

impl Diff {
    /// Records the field `shown` (of key `key`) as one a spread may
    /// leave out.
    fn left_out(&mut self, shown: &str, key: &Name) {
        if self.left_out.len() < CANDIDATES {
            self.left_out.push((shown.to_string(), key.clone()));
        }
    }

    fn help(self) -> Help {
        Help::FieldDiff {
            missing: self.missing,
            extra: self.extra,
            mismatched: self.mismatched,
        }
    }

    fn is_empty(&self) -> bool {
        self.missing.is_empty() && self.extra.is_empty() && self.mismatched.is_empty()
    }
}
