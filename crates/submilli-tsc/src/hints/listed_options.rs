//! The repair of an `undefined` that `Object.values` or `Object.entries` lists
//! of a member that may be left out (row `optional-member-values`, O-1136;
//! PRF-471): TypeScript leaves it out of the call's type, so a program written
//! for that has an error where it uses a value, far from the object whose member
//! is the cause. The repair leaves the member out (`Object.values(o).filter((v)
//! => v !== undefined)`; of a pair, by a type predicate, as a test of a part of
//! it narrows nothing), or gives it a value.
//!
//! It is given at a value that may be `undefined`, and at one of a type that
//! would fit without the `undefined`, where the value comes from such a call: by
//! a name of no written type that nothing else is assigned to, a loop's variable,
//! a callback's parameter, a pattern, an element, a spread, `Object.fromEntries`,
//! the array methods that keep the elements, and a `map` to a part of them.

use std::ops::RangeInclusive;

use submilli_front_end::compiler_error::CompilerFailure;

use super::assign::Checked;
use super::repairs::scope::written_type;
use super::{Family, Hinter};
use crate::ast::skip_parentheses;
use crate::diagnostic::Help;
use crate::prelude::{Diagnostic, Node, SymbolFlags, SyntaxKind, TypeFlags, TypeId};
use crate::quoting::{code, quoted_or_undefined, shortened};

/// The code of a value of a type not assignable.
const ASSIGNED_CODE: i32 = 2322;

/// The code of an argument of the wrong type.
const ARGUMENT_CODE: i32 = 2345;

/// The code of a member that a type has not, as of a pattern's (`{ n }`) of an
/// object that may be `undefined`.
const MEMBER_CODE: i32 = 2339;

/// The most steps from an error's value to the call, and of the types of a value
/// within each other.
const STEPS: usize = 12;

/// The array methods that give an array of the same elements.
const KEEPS: [&str; 7] = [
    "filter",
    "slice",
    "sort",
    "reverse",
    "toSorted",
    "toReversed",
    "values",
];

/// The array methods that give their callback an element, by the positions of its
/// parameters that are one. (The first of `reduce` is what it has gathered.)
const GIVES: [(&str, RangeInclusive<usize>); 15] = [
    ("map", 0..=0),
    ("flatMap", 0..=0),
    ("filter", 0..=0),
    ("forEach", 0..=0),
    ("some", 0..=0),
    ("every", 0..=0),
    ("find", 0..=0),
    ("findIndex", 0..=0),
    ("findLast", 0..=0),
    ("findLastIndex", 0..=0),
    ("reduce", 1..=1),
    ("reduceRight", 1..=1),
    ("sort", 0..=1),
    ("toSorted", 0..=1),
    ("from", 0..=0),
];

/// The work of one relation of two types.
const RELATION: u64 = 512;

/// What a type is that may hold `undefined`, as a bound.
const MAY_HOLD_UNDEFINED: TypeFlags = TypeFlags::UNDEFINED
    .union(TypeFlags::VOID)
    .union(TypeFlags::ANY_OR_UNKNOWN)
    .union(TypeFlags::INSTANTIABLE);

/// The longest name of a member that an edit or a note writes again.
const WRITTEN_NAME: usize = 60;

/// A call that lists an object's values, and how the error's value comes from it.
struct Listing {
    call: Node,
    /// How many parts of what the call gives the value is in: none of the array,
    /// one of an element, two of a part of a pair.
    parts: usize,
    /// The callback of a `filter` between the two.
    filter: Option<Node>,
}

/// An optional member of the object that a call lists.
struct Member {
    name: String,
    /// Whether it is the object's only one, and the object is of no union.
    is_alone: bool,
}

impl Hinter<'_, '_, '_, '_> {
    /// The repair of the error `diagnostic` at `node`, where its value holds an
    /// `undefined` that a call of `Object.values` or `Object.entries` lists of an
    /// optional member.
    pub(super) fn listed_option_repair(
        &mut self,
        diagnostic: &Diagnostic,
        node: Node,
    ) -> Result<Vec<Help>, CompilerFailure> {
        let is_nullish = Family::of(diagnostic.code) == Some(Family::Nullable);
        let is_member = diagnostic.code == MEMBER_CODE;
        if !is_nullish && !is_member && !matches!(diagnostic.code, ASSIGNED_CODE | ARGUMENT_CODE) {
            return Ok(Vec::new());
        }
        self.checker.begin_query();
        let listing = if is_member {
            self.listing_of_members_holder(node)
        } else if is_nullish {
            // (A `null` beside it stays, whatever is left out.)
            self.recorded_type(node)
                .is_some_and(|ty| {
                    self.checker.maybe_type_of_kind(ty, TypeFlags::UNDEFINED)
                        && !self.checker.maybe_type_of_kind(ty, TypeFlags::NULL)
                })
                .then(|| self.listing_of(node))
                .flatten()
        } else if let Some(call) = self.listing_given_its_type(node) {
            return self.repair_of_listing(&Listing {
                call,
                parts: 0,
                filter: None,
            });
        } else {
            // (An argument's spread is checked by the type of an element.)
            let Some(checked) = self
                .checked_against(node)
                .filter(|checked| self.fits_without_undefined(checked))
            else {
                return Ok(Vec::new());
            };
            self.listing_of(checked.value)
        };
        let Some(listing) = listing else {
            return Ok(Vec::new());
        };
        // (`Object.values(rows)[0]![1]` is of a row's own element.)
        let deepest = if self.lists_pairs(listing.call) { 2 } else { 1 };
        if listing.parts > deepest || (is_nullish || is_member) && listing.parts != deepest {
            return Ok(Vec::new());
        }
        self.repair_of_listing(&listing)
    }

    /// The call of `Object.values<T>(value)` whose argument is `value`, which its
    /// written type argument refuses for an optional member's `undefined` alone.
    fn listing_given_its_type(&mut self, value: Node) -> Option<Node> {
        let ast = self.ast;
        let call = value.parent(ast);
        if call.is_nil()
            || call.kind(ast) != SyntaxKind::CallExpression
            || call.arguments(ast).iter().next() != Some(value)
        {
            return None;
        }
        let written = call.type_arguments(ast).iter().next()?;
        let given = self.recorded_type(value)?;
        if !self.lists_values(call) || !self.work.charge(RELATION) {
            return None;
        }
        let listed = self.checker.get_type_from_type_node(written);
        self.checker
            .is_refused_for_its_options(given, listed)
            .then_some(call)
    }

    /// The call that the object of a pattern comes from, where `name` names a member
    /// in it (`{ n }`) that the object has but for the `undefined` it may be.
    fn listing_of_members_holder(&mut self, name: Node) -> Option<Listing> {
        let ast = self.ast;
        let element = name.parent(ast);
        if element.is_nil() || element.kind(ast) != SyntaxKind::BindingElement {
            return None;
        }
        let pattern = element.parent(ast);
        if pattern.kind(ast) != SyntaxKind::ObjectBindingPattern {
            return None;
        }
        let (from, parts) = self.source_of_declaration(pattern.parent(ast))?;
        let mut listing = self.listing_of(from)?;
        listing.parts = listing.parts.saturating_add(parts);
        let held = self.listed_value(listing.call)?;
        if !self.checker.maybe_type_of_kind(held, TypeFlags::UNDEFINED)
            || self.checker.maybe_type_of_kind(held, TypeFlags::NULL)
        {
            return None;
        }
        let there = self.checker.get_non_nullable_type(held);
        self.work.spend(RELATION);
        let member = self
            .checker
            .get_property_of_type_exported(there, name.text(ast));
        member.is_some().then_some(listing)
    }

    /// Whether the value of `checked` would be of the type expected but for an
    /// `undefined` that it, its elements or the parts of its pairs may be.
    fn fits_without_undefined(&mut self, checked: &Checked) -> bool {
        let (mut source, mut target) = (checked.source, checked.target);
        for _ in 0..STEPS {
            let flags = self.checker.ty(source).flags;
            if flags.intersects(TypeFlags::UNION)
                && self
                    .checker
                    .maybe_type_of_kind(source, TypeFlags::UNDEFINED)
            {
                let there = self
                    .checker
                    .remove_missing_or_undefined_type_exported(source);
                return self.fits(there, target);
            }
            target = self.checker.get_non_nullable_type(target);
            let Some(parts) = self.part_of(source).zip(self.part_of(target)) else {
                return false;
            };
            (source, target) = parts;
        }
        false
    }

    /// The type of an array's elements, of the second part of a pair, or of what
    /// an index signature gives.
    fn part_of(&mut self, ty: TypeId) -> Option<TypeId> {
        self.work.spend(1);
        if !self.checker.ty(ty).flags.intersects(TypeFlags::OBJECT) {
            return None;
        }
        if self.checker.is_tuple_type(ty) {
            return self.checker.get_type_arguments(ty).get(1).copied();
        }
        if self.checker.is_array_type(ty) {
            return self.checker.get_type_arguments(ty).first().copied();
        }
        let string = self.checker.string_type;
        let info = self.checker.get_index_info_of_type(ty, string);
        info.is_some()
            .then(|| self.checker.index_info(info).value_type)
    }

    /// The method of `call`, `"values"` or `"entries"`, where it is one of
    /// `Object`'s two.
    fn listing_method(&mut self, call: Node) -> Option<&'static str> {
        let facts = self.checker.typed_facts().expression(call).copied();
        let signature = facts?.signature?;
        self.checker.listing_of_an_objects_values(signature)
    }

    /// Whether `call` is one of `Object.values` or `Object.entries`.
    fn lists_values(&mut self, call: Node) -> bool {
        self.listing_method(call).is_some()
    }

    /// Whether the call `listing` gives pairs of a name and a value.
    fn lists_pairs(&mut self, listing: Node) -> bool {
        self.listing_method(listing) == Some("entries")
    }

    /// The type of a member's value in what the call `listing` gives.
    fn listed_value(&mut self, listing: Node) -> Option<TypeId> {
        let array = self.recorded_type(listing)?;
        let element = self.part_of(array)?;
        if self.lists_pairs(listing) {
            self.part_of(element)
        } else {
            Some(element)
        }
    }

    /// The call that `value` comes from. Bounded by [`STEPS`].
    fn listing_of(&mut self, value: Node) -> Option<Listing> {
        let ast = self.ast;
        let (mut at, mut parts, mut filter) = (value, 0_usize, None);
        for _ in 0..STEPS {
            self.work.spend(1);
            at = skip_parentheses(ast, at);
            match at.kind(ast) {
                SyntaxKind::NonNullExpression => at = at.expression(ast),
                SyntaxKind::Identifier => {
                    let (from, deeper) = self.source_of_name(at)?;
                    at = from;
                    parts = parts.saturating_add(deeper);
                }
                SyntaxKind::ElementAccessExpression | SyntaxKind::SpreadElement => {
                    at = at.expression(ast);
                    parts = parts.saturating_add(1);
                }
                // (`[...Object.values(o)]`.)
                SyntaxKind::ArrayLiteralExpression => {
                    let mut elements = at.elements(ast).iter();
                    let only = elements.next().filter(|_| elements.next().is_none())?;
                    if only.kind(ast) != SyntaxKind::SpreadElement {
                        return None;
                    }
                    at = only.expression(ast);
                }
                SyntaxKind::CallExpression => {
                    if self.lists_values(at) {
                        return Some(Listing {
                            call: at,
                            parts,
                            filter,
                        });
                    }
                    let callee = skip_parentheses(ast, at.expression(ast));
                    if callee.kind(ast) != SyntaxKind::PropertyAccessExpression {
                        return None;
                    }
                    let method = callee.name(ast).text(ast);
                    let first = at.arguments(ast).iter().next();
                    if KEEPS.contains(&method) && self.is_of_an_array(callee) {
                        if method == "filter" {
                            filter = first;
                        }
                        at = callee.expression(ast);
                    } else if method == "map" && self.is_of_an_array(callee) {
                        // (`.map((e) => e[1])`: an element is the body's value, and
                        // so is what the whole array has of the call.)
                        at = body_of_arrow(ast, first?)?;
                        parts = parts.saturating_sub(1);
                    } else if method == "fromEntries" && self.is_the_preludes(at) {
                        // (A read of the object by a key is the part of a pair.)
                        at = first?;
                        parts = parts.saturating_add(1);
                    } else {
                        return None;
                    }
                }
                _ => return None,
            }
        }
        None
    }

    /// Whether the method read `callee` is of an array.
    fn is_of_an_array(&mut self, callee: Node) -> bool {
        self.recorded_type(callee.expression(self.ast))
            .is_some_and(|receiver| {
                let receiver = self.checker.get_non_nullable_type(receiver);
                self.checker.is_array_type(receiver)
            })
    }

    /// Whether `call` is of a function of the prelude's.
    fn is_the_preludes(&mut self, call: Node) -> bool {
        let facts = self.checker.typed_facts().expression(call).copied();
        facts
            .and_then(|facts| facts.signature)
            .is_some_and(|signature| {
                let declaration = self.checker.sig(signature).declaration;
                self.checker.is_prelude_declaration(declaration)
            })
    }

    /// What the variable or the parameter that `name` names is given, where
    /// nothing states its type, and how many parts of that it is in.
    fn source_of_name(&mut self, name: Node) -> Option<(Node, usize)> {
        let ast = self.ast;
        let symbol = self.checker.get_resolved_symbol(name);
        if symbol.is_nil() {
            return None;
        }
        // (What another assignment gives it is not of the call.)
        if !self.checker.is_constant_variable(symbol)
            && !(self.checker.is_parameter_or_mutable_local_variable(symbol)
                && !self.checker.is_symbol_assigned(symbol))
        {
            return None;
        }
        self.source_of_declaration(self.checker.sym(symbol).value_declaration)
    }

    /// The same of what `declaration`, a variable's, a parameter's or a pattern's
    /// element, declares.
    fn source_of_declaration(&mut self, mut declaration: Node) -> Option<(Node, usize)> {
        let ast = self.ast;
        let mut parts = 0_usize;
        // (`[k, v]`, `[[k, v]]`.)
        while declaration.is_some() && declaration.kind(ast) == SyntaxKind::BindingElement {
            self.work.spend(1);
            let pattern = declaration.parent(ast);
            if pattern.kind(ast) != SyntaxKind::ArrayBindingPattern
                || declaration.initializer(ast).is_some()
                || parts >= STEPS
            {
                return None;
            }
            // (A rest is the array of the others.)
            if declaration.dot_dot_dot_token(ast).is_nil() {
                parts = parts.saturating_add(1);
            }
            declaration = pattern.parent(ast);
        }
        if declaration.is_nil() {
            return None;
        }
        let from = match declaration.kind(ast) {
            SyntaxKind::VariableDeclaration if declaration.type_(ast).is_nil() => {
                let statement = declaration.parent(ast).parent(ast);
                if statement.is_some() && statement.kind(ast) == SyntaxKind::ForOfStatement {
                    parts = parts.saturating_add(1);
                    statement.expression(ast)
                } else {
                    declaration.initializer(ast)
                }
            }
            SyntaxKind::Parameter if declaration.type_(ast).is_nil() => {
                parts = parts.saturating_add(1);
                self.array_of_callback(declaration)?
            }
            _ => return None,
        };
        from.is_some().then_some((from, parts))
    }

    /// The array whose elements a method gives to `parameter`, one of a function
    /// written as its argument.
    fn array_of_callback(&mut self, parameter: Node) -> Option<Node> {
        let ast = self.ast;
        let function = parameter.parent(ast);
        let call = function.parent(ast);
        if call.is_nil() || call.kind(ast) != SyntaxKind::CallExpression {
            return None;
        }
        let callee = skip_parentheses(ast, call.expression(ast));
        if callee.kind(ast) != SyntaxKind::PropertyAccessExpression {
            return None;
        }
        let method = callee.name(ast).text(ast);
        let (_, elements) = GIVES.into_iter().find(|(name, _)| *name == method)?;
        let mut parameters = function.parameters(ast).iter();
        let position = parameters.position(|other| other == parameter)?;
        if !elements.contains(&position) {
            return None;
        }
        // (`Array.from(Object.values(o), (v) => …)`.)
        if method == "from" {
            return self
                .is_the_preludes(call)
                .then(|| call.arguments(ast).iter().next())?
                .filter(|&given| given != function);
        }
        self.is_of_an_array(callee).then(|| callee.expression(ast))
    }

    /// An optional member of the object that the call `listing` is given.
    fn option_of(&mut self, listing: Node) -> Option<Member> {
        let given = listing.arguments(self.ast).iter().next()?;
        let given = self.recorded_type(given)?;
        let given = self.checker.get_base_constraint_or_type(given);
        let parts = self.checker.ty(given).distributed();
        let is_union = parts.len() > 1;
        let mut found: Option<String> = None;
        for part in parts {
            let members = self.checker.get_properties_of_type(part);
            if !self.work.charge_each(members.len(), 1) {
                return None;
            }
            for member in members {
                let flags = self.checker.sym(member).flags;
                if !flags.intersects(SymbolFlags::OPTIONAL) {
                    continue;
                }
                if let Some(name) = found {
                    return Some(Member {
                        name,
                        is_alone: false,
                    });
                }
                let name = self.checker.symbol_to_string(member);
                self.work.spend(super::count(name.len()));
                found = Some(name);
            }
        }
        found.map(|name| Member {
            name,
            is_alone: !is_union,
        })
    }

    /// The repair of `listing`: the edit that leaves the optional members out,
    /// where its text is short enough to write, and else in words; and the other
    /// one, a value for the member.
    fn repair_of_listing(&mut self, listing: &Listing) -> Result<Vec<Help>, CompilerFailure> {
        let ast = self.ast;
        let call = listing.call;
        let Some(option) = self.option_of(call) else {
            return Ok(Vec::new());
        };
        // (A name is as long as its author made it, and each error tells it.)
        let member = code(shortened(&option.name));
        let name = if self.lists_pairs(call) {
            "Object.entries"
        } else {
            "Object.values"
        };
        let why = format!(
            "`{name}` lists the `undefined` that a member that may be left out, such as {member}, may hold (row `optional-member-values`)"
        );
        let mut helps = vec![match self.edit_of_listing(listing)? {
            Some((node, replacement)) => match self.span_of(node)? {
                Some(span) => Help::Rewrite {
                    span,
                    replacement,
                    label: format!("{why}; leave it out"),
                },
                None => return Ok(Vec::new()),
            },
            None if self.lists_pairs(call) => Help::Note {
                text: format!(
                    "{why}; leave such a pair out before its value is used, in a loop by `if (value === undefined) {{ continue; }}`"
                ),
            },
            None => Help::Note {
                text: format!(
                    "{why}; leave it out by `.filter((v) => v !== undefined)` after the call"
                ),
            },
        }];
        let root = crate::ast::get_source_file_of_node(ast, call);
        let given = call.arguments(ast).iter().next();
        let object = given
            .filter(|&given| crate::ast::is_entity_name_expression(ast, given))
            .and_then(|given| self.short_source(root, given));
        let option = &option;
        helps.push(Help::Note {
            text: match object {
                Some(object) if option.is_alone && is_plain_name(&option.name) => format!(
                    "or give it a value first: {} (replace `fallback` with the value)",
                    code(format!(
                        "{name}({{ ...{object}, {option}: {object}.{option} ?? fallback }})",
                        option = option.name
                    ))
                ),
                _ if option.is_alone => {
                    format!("or give {member} a value where the object is made")
                }
                _ => format!(
                    "or give {member}, and each other member that may be left out, a value where the object is made"
                ),
            },
        });
        Ok(helps)
    }

    /// The expression that the repair of `listing` writes again, and its text.
    fn edit_of_listing(
        &mut self,
        listing: &Listing,
    ) -> Result<Option<(Node, String)>, CompilerFailure> {
        let ast = self.ast;
        let call = listing.call;
        let root = crate::ast::get_source_file_of_node(ast, call);
        let (Some(callee), Some(given)) = (
            self.short_source(root, call.expression(ast)),
            call.arguments(ast)
                .iter()
                .next()
                .and_then(|given| self.short_source(root, given)),
        ) else {
            return Ok(None);
        };
        // (A written type argument takes the `undefined` too, and the filter leaves
        // the type as it was written.)
        let written = match call.type_arguments(ast).iter().next() {
            Some(written) => {
                if self.short_source(root, written).is_none() {
                    return Ok(None);
                }
                format!("<{}>", quoted_or_undefined(ast, root, written))
            }
            None => String::new(),
        };
        let listed = format!("{callee}{written}({given})");
        if !self.lists_pairs(call) {
            return Ok(Some((
                call,
                format!("{listed}.filter((v) => v !== undefined)"),
            )));
        }
        let Some(value) = self.listed_value(call) else {
            return Ok(None);
        };
        let value = self
            .checker
            .remove_missing_or_undefined_type_exported(value);
        // (A `T` of no bound may be `undefined` itself: a predicate by it is an error
        // of row `guard-false-branch`.)
        let bound = self.checker.get_base_constraint_or_type(value);
        if self.checker.maybe_type_of_kind(bound, MAY_HOLD_UNDEFINED) {
            return Ok(None);
        }
        let Some(value) = written_type(self.checker, &mut self.work, value, call) else {
            return Ok(None);
        };
        let predicate = format!("(e): e is [string, {value}] => e[1] !== undefined");
        // (`.filter(([, v]) => v !== undefined)` leaves it out, and its result
        // keeps the type.)
        if let Some(filter) = listing.filter
            && is_test_of_the_value(ast, filter)
        {
            return Ok(Some((filter, predicate)));
        }
        Ok(Some((call, format!("{listed}.filter({predicate})"))))
    }
}

/// What an arrow function of no block gives.
fn body_of_arrow(ast: &crate::ast::Ast, callback: Node) -> Option<Node> {
    let callback = skip_parentheses(ast, callback);
    let body = (callback.kind(ast) == SyntaxKind::ArrowFunction).then(|| callback.body(ast))?;
    (body.kind(ast) != SyntaxKind::Block).then(|| skip_parentheses(ast, body))
}

/// Whether `callback` is an arrow function of `v !== undefined` alone, where `v` is
/// the value of the pair it is given: `([, v]) => …`, `(e) => e[1] !== undefined`.
fn is_test_of_the_value(ast: &crate::ast::Ast, callback: Node) -> bool {
    let Some(test) = body_of_arrow(ast, callback) else {
        return false;
    };
    if test.kind(ast) != SyntaxKind::BinaryExpression
        || !matches!(
            test.operator_token(ast).kind(ast),
            SyntaxKind::ExclamationEqualsEqualsToken | SyntaxKind::ExclamationEqualsToken
        )
    {
        return false;
    }
    let other = skip_parentheses(ast, test.right(ast));
    if other.kind(ast) != SyntaxKind::Identifier || other.text(ast) != "undefined" {
        return false;
    }
    let pair = skip_parentheses(ast, callback)
        .parameters(ast)
        .iter()
        .next();
    let Some(pair) = pair.map(|parameter| parameter.name(ast)) else {
        return false;
    };
    let is_name = |node: Node, name: Node| {
        node.kind(ast) == SyntaxKind::Identifier
            && name.kind(ast) == SyntaxKind::Identifier
            && node.text(ast) == name.text(ast)
    };
    let tested = skip_parentheses(ast, test.left(ast));
    if pair.kind(ast) == SyntaxKind::ArrayBindingPattern {
        return pair.elements(ast).iter().nth(1).is_some_and(|value| {
            value.kind(ast) == SyntaxKind::BindingElement
                && value.dot_dot_dot_token(ast).is_nil()
                && value.initializer(ast).is_nil()
                && is_name(tested, value.name(ast))
        });
    }
    tested.kind(ast) == SyntaxKind::ElementAccessExpression
        && is_name(tested.expression(ast), pair)
        && {
            let index = skip_parentheses(ast, tested.argument_expression(ast));
            index.kind(ast) == SyntaxKind::NumericLiteral && index.text(ast) == "1"
        }
}

/// Whether `name` is read by a `.` before it, and short enough to write again.
fn is_plain_name(name: &str) -> bool {
    name.len() <= WRITTEN_NAME
        && !name.starts_with(|c: char| c.is_ascii_digit())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
}
