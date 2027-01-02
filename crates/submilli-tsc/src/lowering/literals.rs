//! Object, array and tuple literals (INT-019, D-242).
//!
//! An object literal is the contract's `ObjectLiteral` of the type the
//! checker gave it (a fresh object type: TypeScript's type of the literal,
//! not of the place it flows into). Its `members` are the expressions it
//! evaluates, in source order; its `fields` say, for each field of its
//! type in canonical order, which member gives the field its value:
//!
//! - **Plain** (no spread, no computed key): each written property is a
//!   `Value` member, and its field's origin is that value (`Literal`); a
//!   later property of a name overwrites an earlier one, whose value still
//!   runs.
//! - **With a spread**: each written property is a source of its own, a
//!   one-field object literal of the value's type, so that every source is
//!   copied when it runs (upstream's codegen merges the sources in order);
//!   a spread's field has its origin in the spread (`Spread`, counted
//!   among the literal's spreads), and an optional field of a source keeps
//!   an earlier value of its name as its fallback, as JavaScript's
//!   `{ a: 1, ...{} }` keeps `a: 1`. A source's fields are those of its
//!   object type (with `null` or `undefined`, which copy nothing, each
//!   optional), or else TypeScript's spread type of the value alone, an
//!   object type (an interface's, a host-backed one's, `object`'s and
//!   `{}`'s of no field, a union's of one object type and values that copy
//!   nothing: INT-032, D-269). Every own field is copied at run time
//!   (`by_name: false`, no mask).
//! - **Built by name**: with a computed key, every property is a
//!   `Computed` member, its key evaluated before its value (a written name
//!   is its string), and a spread a `Spread` member; the object is built
//!   by name at run time, so there are no `fields` (upstream's form of
//!   such a literal). A literal of no object type, which only a spread
//!   makes (of a union of object types, a union; of a type parameter's
//!   value, a generic type), is built so as the type `{}` and viewed as
//!   the checker's type by a `Cast` with no check (INT-032, D-269).
//!
//! An array literal is an `ArrayLiteral` of its elements, a spread a
//! `Spread` element; of a tuple type it is a `TupleLiteral` of its
//! elements' types, or with a spread of a tuple an `ArrayLiteral` whose
//! element type is `unknown`, of the tuple type (upstream's form). A
//! method of an object literal is a property whose value is its closure,
//! a function with a receiver of its own (INT-039, `closures`,
//! `receivers`); an accessor of one is row `object-literal-accessors` and
//! a hole in an array literal row `array-holes` (PRF-001).

use std::collections::BTreeMap;

use submilli_front_end::compiler_error::{CompilerFailure, CompilerStage};
use submilli_front_end::compiler_limits::MAX_SPREAD_FALLBACK_CHAIN;
use submilli_front_end::typed_ast::{
    TypedArrayElement, TypedExprKind, TypedObjectFieldOrigin, TypedObjectFieldSource,
    TypedObjectMember,
};
use submilli_front_end::{ExprId, Ident, ObjectField, Span, Type};

use super::kept_memory::{LOOKUP_STEPS, SPREAD_COPIES, bytes_of, bytes_of_layout};
use super::script::{Lowerer, Step, Stop};
use super::statements::sibling;
use crate::prelude::{Node, SyntaxKind, TypeData, TypeId};

/// A member of an object literal as written: what it evaluates and the
/// name it writes.
enum Written {
    /// A property written out or in shorthand: its name and value.
    Property { name: Ident, value: Node },
    /// A property of a computed key.
    Computed { key: Node, value: Node },
    /// A spread of a value.
    Spread(Node),
}

/// A field of an object literal's type, as the members written so far
/// give it.
struct Origin {
    source: TypedObjectFieldSource,
    /// The span of the name that wrote it, or of the spread.
    span: Span,
}

impl Lowerer<'_, '_> {
    /// Whether `member` of an object literal is a `__proto__: v`, which sets
    /// the object's prototype in JavaScript (by a name, not computed).
    pub(super) fn is_prototype_property(&mut self, member: Node) -> bool {
        member.kind(self.ast) == SyntaxKind::PropertyAssignment
            && member.name(self.ast).kind(self.ast) != SyntaxKind::ComputedPropertyName
            && self.declared_member_name(member).as_deref() == Some("__proto__")
    }

    /// The stop of a literal's `__proto__: v`: the error of row
    /// `prototype-mutation` (O-85, `prototype_rules`) at its name is its,
    /// and it is refused where the rule left it to an error of the pin's.
    pub(super) fn refuse_prototype_property(&mut self, member: Node) -> Stop {
        match self.is_reported_at_node(member.name(self.ast)) {
            Ok(true) => Stop::Covered,
            Ok(false) => self.refuse(member, "a `__proto__` property"),
            Err(failure) => Stop::Failed(failure),
        }
    }

    /// The object literal `node`.
    pub(super) fn lower_object_literal(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        self.refuse_written_this_parameter(node)?;
        // A copy a rule rejects (`copy_rules`) may be of a type no tree
        // holds, whose refusal has the rule's error as its root.
        if self.has_errors() && self.spreads_rejected(node)? {
            let ty = self.expression_facts(node).map(|facts| facts.ty);
            let is_held = ty.is_some_and(
                |ty| matches!(self.lower_type(ty), Ok(Some(held)) if !holds_class_instance(&held)),
            );
            if !is_held {
                return Err(self.refused_elsewhere());
            }
        }
        let ty = self.recorded_type(node)?;
        let written = self.written_members(node)?;
        if written
            .iter()
            .any(|member| matches!(member, Written::Computed { .. }))
        {
            return self.lower_object_by_name(node, written, ty);
        }
        // A spread of a union of object types makes a union, of a type
        // parameter's value or of a generic mapped type's a generic type
        // (TypeScript's `isGenericObjectType`; an intersection with one is
        // the parameter's refinement or the contract's intersection, I-613,
        // or, too large to write out, the object part alone): its fields are
        // found at run time. One the tree types as an object type is the
        // literal of computed keys its properties make, or, of spreads
        // alone, which make no such literal, the generic literal viewed as
        // that type (I-464).
        let Type::Object { fields, .. } = &ty else {
            return self.lower_object_by_name(node, written, ty);
        };
        if self.is_generic_literal(node) {
            let only_spreads = written
                .iter()
                .all(|member| matches!(member, Written::Spread(_)));
            if only_spreads {
                return self.lower_generic_object(node, written, ty);
            }
            return self.lower_object_by_name(node, written, ty);
        }
        // A spread of a union of object types that makes one object type all
        // the same (what each member copies over the earlier fields is of one
        // type, I-1351) has no fields of its own to name: by name too.
        if self.spreads_a_union(&written) {
            return self.lower_object_by_name(node, written, ty);
        }
        let fields = fields.clone();
        let has_spread = written
            .iter()
            .any(|member| matches!(member, Written::Spread(_)));
        // Every member is lowered, so that every refusal is reported: the
        // spreads' sources first, whose fields say how deep in the tree
        // each written value is (`value_levels`), then the values.
        let mut refused = false;
        let mut sources = Vec::with_capacity(written.len());
        for member in &written {
            sources.push(match member {
                Written::Spread(spread) => {
                    let source = sibling(self.lower_spread_source(*spread))?;
                    refused |= source.is_none();
                    source
                }
                Written::Property { .. } | Written::Computed { .. } => None,
            });
        }
        let levels = value_levels(&written, &sources, has_spread);
        let last_whole = self.last_whole_writes(&written, &sources);
        let mut members = Vec::with_capacity(written.len());
        let mut origins: BTreeMap<String, Origin> = BTreeMap::new();
        let mut spreads = 0usize;
        for (at, ((member, source), levels)) in
            written.into_iter().zip(sources).zip(levels).enumerate()
        {
            match member {
                Written::Property { name, value } => {
                    let lowered = if has_spread {
                        sibling(self.singleton_source(&name, value, levels))?.map(
                            |(source, value)| {
                                (
                                    TypedObjectMember::Spread {
                                        source,
                                        by_name: false,
                                    },
                                    value,
                                )
                            },
                        )
                    } else {
                        sibling(self.lower_below(value, levels))?
                            .map(|(value, _)| (TypedObjectMember::Value(value), value))
                    };
                    let Some((member, value_id)) = lowered else {
                        refused = true;
                        continue;
                    };
                    members.push(member);
                    origins.insert(
                        name.name,
                        Origin {
                            source: TypedObjectFieldSource::Literal(value_id),
                            span: name.span,
                        },
                    );
                }
                Written::Spread(spread) => {
                    let Some(source) = source else {
                        continue;
                    };
                    let span = self.span(spread)?;
                    let layout = bytes_of_layout(&source.layout);
                    for (name, field) in source.fields.iter() {
                        // (One that a later member writes whatever it holds is
                        // no field of the literal.)
                        if last_whole.get(name).is_some_and(|last| *last > at) {
                            continue;
                        }
                        // (Each field holds the whole layout it is read of.)
                        self.charge_bytes(layout);
                        self.check_budget()?;
                        let earlier = origins.remove(name);
                        let source_field = TypedObjectFieldSource::Spread {
                            source_index: spreads,
                            field_name: name.clone(),
                            source_ty: source.layout.clone(),
                            fallback: None,
                        };
                        let origin = self.spread_origin(spread, source_field, field, earlier)?;
                        origins.insert(
                            name.clone(),
                            Origin {
                                source: origin,
                                span,
                            },
                        );
                    }
                    spreads = spreads.saturating_add(1);
                    members.push(TypedObjectMember::Spread {
                        source: source.value,
                        by_name: false,
                    });
                }
                // A defence: a computed member makes the computed form.
                Written::Computed { key, .. } => return Err(self.refuse_kind(key)),
            }
        }
        // A field's chain of spreads is as many levels below the literal
        // (the contract's measure, `tree_height::check_typed`), whatever
        // ends it.
        for origin in origins.values() {
            self.below(node, chain_links(&origin.source), |_| Ok(()))?;
        }
        if refused {
            return Err(Stop::Refused);
        }
        let mut field_origins = Vec::with_capacity(fields.len());
        let mut converted = BTreeMap::new();
        for (name, field) in fields {
            // A defence: every field of a literal's type is written by a
            // property or a spread of it.
            let Some(origin) = origins.remove(&name) else {
                return Err(self.refuse_kind(node));
            };
            let field_ty = self.converted_field_type(&origin.source, field.ty)?;
            converted.insert(name.clone(), field_ty.clone());
            field_origins.push(TypedObjectFieldOrigin {
                name: Ident {
                    name,
                    span: origin.span,
                },
                source: origin.source,
                optional: field.optional,
                ty: field_ty,
            });
        }
        let ty = match ty {
            Type::Object {
                mut fields,
                index,
                more_indexes,
            } => {
                for (name, field) in &mut fields {
                    if let Some(field_ty) = converted.remove(name) {
                        field.ty = field_ty;
                    }
                }
                Type::Object {
                    fields,
                    index,
                    more_indexes,
                }
            }
            other => other,
        };
        Ok((
            TypedExprKind::ObjectLiteral {
                members,
                fields: field_origins,
            },
            ty,
        ))
    }

    /// The type of a literal's field of the checker's type `declared`,
    /// written by `source`: where `declared` holds a generic function type,
    /// the type of the property's value, which converts a generic value
    /// where it flows (`InstantiateFunction` at its contextual type,
    /// INT-038), so the literal is of the type its converted properties
    /// make (I-233); `declared` otherwise, and for a field a spread writes.
    /// TypeScript types the property by its value's type, generic, and
    /// relates the literal to the contextual type, whose member the
    /// converted value is.
    fn converted_field_type(
        &mut self,
        source: &TypedObjectFieldSource,
        declared: Type,
    ) -> Step<Type> {
        let TypedObjectFieldSource::Literal(value) = source else {
            return Ok(declared);
        };
        if !holds_generic_function(&declared) {
            return Ok(declared);
        }
        self.expression_type(*value)
    }

    /// The type of an array literal of the checker's type `ty` and the
    /// elements `elements`, where `ty` holds a generic function type: of
    /// its elements' values' types, which convert a generic value where it
    /// flows (`InstantiateFunction` at its contextual type, INT-038), as an
    /// object literal's fields are ([`Self::converted_field_type`],
    /// INT-049): an array's element its own members that hold none (as
    /// the checker widened them) and the types of the values whose own
    /// type holds one (an array with a spread keeps its own), a tuple's
    /// each element that holds one its value's. `ty` otherwise. TypeScript types the literal by its
    /// elements' own types, generic, and relates it to the contextual
    /// type, whose element the converted value is.
    fn converted_array_type(
        &mut self,
        ty: Type,
        (elements, written): (&[TypedArrayElement], crate::prelude::NodeSlice<'_>),
        has_spread: bool,
    ) -> Step<Type> {
        if has_spread || !holds_generic_function(&ty) {
            return Ok(ty);
        }
        let readonly = matches!(ty, Type::Readonly(_));
        let converted = match ty.peel() {
            Type::Array(element_ty) => {
                // The checker's element type (its widened members kept),
                // with each member that holds a generic function type in
                // the place of the converted values of the elements whose
                // own type holds one.
                let mut types: Vec<Type> = match element_ty.peel() {
                    Type::Union(members) => members.clone(),
                    other => vec![other.clone()],
                };
                types.retain(|member| !holds_generic_function(member));
                for (element, node) in elements.iter().zip(written.iter()) {
                    if holds_generic_function(&self.recorded_type(node)?) {
                        types.push(self.expression_type(element.expr_id())?);
                    }
                }
                if types.is_empty() {
                    return Ok(ty);
                }
                Type::Array(Box::new(Type::union(types)))
            }
            Type::Tuple(tuple) => {
                let mut tuple = tuple.clone();
                for (slot, element) in tuple.elements.iter_mut().zip(elements) {
                    if holds_generic_function(slot) {
                        *slot = self.expression_type(element.expr_id())?;
                    }
                }
                Type::Tuple(tuple)
            }
            _ => return Ok(ty),
        };
        Ok(if readonly {
            Type::Readonly(Box::new(converted))
        } else {
            converted
        })
    }

    /// The type of the array literal `node` of no spread that holds its
    /// elements `elements` as they are: `ty`, the checker's type of it
    /// (converted where it holds a generic function type,
    /// [`Self::converted_array_type`]); or, where that one holds a
    /// generic function type of an element as a plain one (TypeScript's
    /// union of the elements reduces a generic function to a plain one it
    /// is a subtype of, `[g, h]` of a generic `g`, I-247), the contextual
    /// type the elements were each taken at and the literal flows to
    /// (`slot_type`), where it holds them (`(typeof g | typeof h)[]`). A
    /// defence: an element is lowered at its contextual type, so one of
    /// them holds it.
    fn array_literal_type(
        &mut self,
        node: Node,
        ty: Type,
        elements: &[TypedArrayElement],
    ) -> Step<Type> {
        // Only an element whose type holds a generic function type can be
        // held otherwise than the checker's type says (each element's type
        // walked once); a spread's are its source's elements.
        let mut held = Vec::with_capacity(elements.len());
        let mut spread = false;
        for element in elements {
            let element_ty = self.expression_type(element.expr_id())?;
            let element_ty = match element {
                TypedArrayElement::Value(_) => element_ty,
                TypedArrayElement::Spread(_) => {
                    spread = true;
                    match element_ty.peel() {
                        Type::Array(inner) => (**inner).clone(),
                        Type::Tuple(tuple) => Type::union(tuple.elements.clone()),
                        _ => element_ty,
                    }
                }
            };
            held.push(holds_generic_function(&element_ty).then_some(element_ty));
        }
        let literal = self.expression_facts(node).map(|facts| facts.ty);
        let holds = |slot: &Type| holds_elements(slot, &held, spread);
        if held.iter().all(Option::is_none) || holds(&ty) {
            return Ok(ty);
        }
        // (Only where the literal flows to a declared slot no reference
        // reads otherwise, `flows_to_declared_slot`: an object literal's
        // property keeps the checker's field type, a closure of an inferred
        // return type its reduced result; INT-050's review, rounds 5, 6.)
        let contextual = crate::generic_conversions::slot_type(self.checker, self.ast, node)
            .filter(|_| self.flows_to_declared_slot(node, true));
        if let Some(contextual) = contextual {
            // (One TypeScript does not relate to the slot is its error's,
            // TS2322 at the slot's name, whose fix gives the elements one that
            // holds them or the slot another value: I-758.)
            if self.has_errors()
                && let Some(literal) = literal
                && !self.checker.is_type_assignable_to(literal, contextual)
            {
                return Err(Stop::Covered);
            }
            // Of a union, its one array or tuple member that holds them and
            // that the checker relates the literal to (`(typeof g | typeof
            // h)[] | number`, `… | number[]`: `isTypeAssignableTo` of the
            // literal's type).
            let members = match &self.checker.ty(contextual).data {
                crate::prelude::TypeData::Union(union) => {
                    union.union_or_intersection.types.to_vec()
                }
                _ => vec![contextual],
            };
            let mut fitting = Vec::new();
            for member in members {
                if let Some(literal) = literal
                    && !self.checker.is_type_assignable_to(literal, member)
                {
                    continue;
                }
                if let Ok(Some(lowered)) = self.lower_type(member)
                    && holds(&lowered)
                {
                    fitting.push(lowered);
                }
            }
            // (The literal's own type, the array or the tuple: one of a
            // readonly or an alias's slot is held there as it is.)
            if let [fits] = fitting.as_slice() {
                return Ok(fits.peel().clone());
            }
        }
        let construct = format!("an array literal of type `{ty}`");
        Err(self.refuse(node, &construct))
    }

    /// The members of the object literal `node`, as written; a member of
    /// a kind no literal of the lowering holds is refused for its syntax.
    fn written_members(&mut self, node: Node) -> Step<Vec<Written>> {
        let ast = self.ast;
        let properties = node.properties(ast);
        let mut written = Vec::with_capacity(properties.len());
        for member in properties.iter() {
            written.push(match member.kind(ast) {
                SyntaxKind::PropertyAssignment => {
                    let name = member.name(ast);
                    if self.is_prototype_property(member) {
                        return Err(self.refuse_prototype_property(member));
                    }
                    if name.kind(ast) == SyntaxKind::ComputedPropertyName {
                        Written::Computed {
                            key: name.expression(ast),
                            value: member.initializer(ast),
                        }
                    } else {
                        Written::Property {
                            name: self.property_name(member, name)?,
                            value: member.initializer(ast),
                        }
                    }
                }
                SyntaxKind::ShorthandPropertyAssignment
                    if member.object_assignment_initializer(ast).is_nil() =>
                {
                    let name = member.name(ast);
                    Written::Property {
                        name: self.property_name(member, name)?,
                        value: name,
                    }
                }
                // A pattern's default outside a pattern (`{ a = 1 }`):
                // the pin's TS1312 at it covers it.
                SyntaxKind::ShorthandPropertyAssignment => {
                    return Err(self.refuse(member, "a shorthand property with a default"));
                }
                SyntaxKind::SpreadAssignment => Written::Spread(member.expression(ast)),
                // A method marked optional or definitely assigned is the
                // pin's error at its mark (TS1162, TS1255), which covers it:
                // the checker types an optional one's value as possibly
                // `undefined`, which no closure is. (The pin's error covers
                // the refusal: no suppression directive hides it, row
                // `suppression-directives`.)
                SyntaxKind::MethodDeclaration if member.postfix_token(ast).is_some() => {
                    return Err(
                        self.refuse(member, "a method of an object literal marked `?` or `!`")
                    );
                }
                // A method is a property whose value is its closure, with a
                // receiver of its own (`closures`, `receivers`, INT-039).
                SyntaxKind::MethodDeclaration => {
                    let name = member.name(ast);
                    if name.kind(ast) == SyntaxKind::ComputedPropertyName {
                        Written::Computed {
                            key: name.expression(ast),
                            value: member,
                        }
                    } else {
                        Written::Property {
                            name: self.property_name(member, name)?,
                            value: member,
                        }
                    }
                }
                kind => return Err(self.refuse_syntax(member, &super::kind_phrase(kind))),
            });
        }
        Ok(written)
    }

    /// O-60's refusal of a `this` parameter of a method of the object
    /// literal `node`, or of a function expression or an arrow function (an
    /// arrow's is the pin's TS2730 too, which covers it) a property of it
    /// holds,
    /// at the parameter, with its repair (`receivers`), before the
    /// literal's type, which holds the parameter's function type and has
    /// no lowering, would be refused without it.
    fn refuse_written_this_parameter(&mut self, node: Node) -> Step<()> {
        let ast = self.ast;
        for member in node.properties(ast).iter() {
            let function = match member.kind(ast) {
                SyntaxKind::MethodDeclaration => member,
                SyntaxKind::PropertyAssignment => {
                    super::expressions::skip_parentheses(ast, member.initializer(ast))
                }
                _ => continue,
            };
            if !matches!(
                function.kind(ast),
                SyntaxKind::MethodDeclaration
                    | SyntaxKind::FunctionExpression
                    | SyntaxKind::ArrowFunction
            ) {
                continue;
            }
            let parameter = crate::ast::get_this_parameter(ast, function);
            if parameter.is_some() {
                return Err(self.refuse_this_parameter(parameter));
            }
        }
        Ok(())
    }

    /// The name the property `member` of an object literal writes, as the
    /// checker names its symbol (an identifier, a string, a number in its
    /// canonical text), at its written name `name`.
    fn property_name(&mut self, member: Node, name: Node) -> Step<Ident> {
        let span = self.span(name)?;
        let Some(text) = self.declared_member_name(member) else {
            return Err(self.refuse_kind(member));
        };
        Ok(Ident { name: text, span })
    }

    /// The source of its own that the property `name: value` is in an
    /// object literal with a spread: a one-field object literal of the
    /// value's type, at the value's span (no written literal has its one
    /// value's span), a level of the tree above the value. Gives the
    /// source and the value.
    fn singleton_source(
        &mut self,
        name: &Ident,
        value: Node,
        levels: u32,
    ) -> Step<(ExprId, ExprId)> {
        self.enter(value)?;
        let source =
            self.lower_below(value, levels.saturating_sub(1))
                .and_then(|(value_id, value_ty)| {
                    self.push_singleton(name, value_id, value_ty)
                        .map(|source| (source, value_id))
                });
        self.leave();
        source
    }

    /// The expression `node`, `levels` levels of the tree below where the
    /// walk is (the levels of an object literal's field origins, which no
    /// node of the tree stands for).
    fn lower_below(&mut self, node: Node, levels: u32) -> Step<(ExprId, Type)> {
        self.below(node, levels, |lowerer| lowerer.lower_expression(node))
    }

    /// Runs `step` `levels` levels of the tree below where the walk is,
    /// each entered at `node`.
    pub(super) fn below<T>(
        &mut self,
        node: Node,
        levels: u32,
        step: impl FnOnce(&mut Self) -> Step<T>,
    ) -> Step<T> {
        let mut entered = 0u32;
        let mut result = None;
        while entered < levels {
            if let Err(stop) = self.enter(node) {
                result = Some(Err(stop));
                break;
            }
            entered = entered.saturating_add(1);
        }
        let result = match result {
            Some(failed) => failed,
            None => step(self),
        };
        for _ in 0..entered {
            self.leave();
        }
        result
    }

    fn push_singleton(&mut self, name: &Ident, value_id: ExprId, value_ty: Type) -> Step<ExprId> {
        // At the span of the value's node (in parentheses or not), which
        // the validator tells such a source by.
        let span = self.expression(value_id)?.span;
        let layout = Type::Object {
            fields: BTreeMap::from([(name.name.clone(), ObjectField::required(value_ty.clone()))]),
            index: None,
            more_indexes: Vec::new(),
        };
        self.push_expr(
            TypedExprKind::ObjectLiteral {
                members: vec![TypedObjectMember::Value(value_id)],
                fields: vec![TypedObjectFieldOrigin {
                    name: name.clone(),
                    source: TypedObjectFieldSource::Literal(value_id),
                    optional: false,
                    ty: value_ty,
                }],
            },
            span,
            layout,
        )
    }

    /// The last of the members `written` of an object literal that writes each
    /// name whatever an earlier one wrote, where a spread comes before it: a
    /// property, or a spread of a source that never lacks the field. So a literal
    /// of many spreads of many fields makes an origin for its own fields alone.
    fn last_whole_writes(
        &self,
        written: &[Written],
        sources: &[Option<SpreadSource>],
    ) -> BTreeMap<String, usize> {
        let mut last = BTreeMap::new();
        for (at, (member, source)) in written.iter().zip(sources).enumerate() {
            match (member, source) {
                (Written::Property { name, .. }, _) => {
                    last.insert(name.name.clone(), at);
                }
                (Written::Spread(_), Some(source)) => {
                    self.checker
                        .spend(source.fields.len().saturating_mul(LOOKUP_STEPS));
                    for (name, _) in source.fields.iter().filter(|(_, field)| !field.optional) {
                        last.insert(name.clone(), at);
                    }
                }
                (Written::Spread(_) | Written::Computed { .. }, _) => {}
            }
        }
        last
    }

    /// The origin of a field that a spread of `spread` writes from its
    /// source's `field`, over the `earlier` origin of its name: the
    /// spread's, which keeps the earlier one as its fallback where the
    /// source may lack the field. The chain of fallbacks has the
    /// contract's bound (`MAX_SPREAD_FALLBACK_CHAIN`).
    fn spread_origin(
        &mut self,
        spread: Node,
        mut origin: TypedObjectFieldSource,
        field: &ObjectField,
        earlier: Option<Origin>,
    ) -> Step<TypedObjectFieldSource> {
        let Some(earlier) = earlier.filter(|_| field.optional) else {
            return Ok(origin);
        };
        if overriding_spreads(&earlier.source) >= MAX_SPREAD_FALLBACK_CHAIN {
            let span = self.span(spread)?;
            return Err(Stop::Failed(CompilerFailure::Limit {
                stage: CompilerStage::Infer,
                span: Some(span),
                message: format!(
                    "an object literal overrides one field with more than {MAX_SPREAD_FALLBACK_CHAIN} optional spreads"
                ),
                help: vec!["merge the spread sources into intermediate objects".into()],
            }));
        }
        if let TypedObjectFieldSource::Spread { fallback, .. } = &mut origin {
            *fallback = Some(Box::new(earlier.source));
        }
        Ok(origin)
    }

    /// The source of the spread `...node` of an object literal of an object
    /// type: its value, and the fields it copies with their layout. Of an
    /// object type, or of one with `null` and `undefined`, which copy
    /// nothing (so each of its fields may be absent), that type's fields;
    /// of any other, its spread type's ([`Self::spread_contribution`]).
    fn lower_spread_source(&mut self, node: Node) -> Step<SpreadSource> {
        let (value, ty) = self.lower_expression(node)?;
        let (fields, nullable) = match ty.peel() {
            Type::Object { fields, .. } => (fields.clone(), false),
            Type::Union(members) => {
                let mut objects = members
                    .iter()
                    .map(Type::peel)
                    .filter(|member| !matches!(member, Type::Null | Type::Undefined));
                match (objects.next(), objects.next()) {
                    (Some(Type::Object { fields, .. }), None) => (fields.clone(), true),
                    _ => (self.spread_contribution(node)?, false),
                }
            }
            _ => (self.spread_contribution(node)?, false),
        };
        // (Copied from the value's type, and into the layout, and then into the
        // literal's.)
        self.charge_bytes(bytes_of(&ty).saturating_mul(SPREAD_COPIES));
        self.check_budget()?;
        let fields: BTreeMap<String, ObjectField> = fields
            .into_iter()
            .map(|(name, field)| {
                let field = ObjectField {
                    optional: field.optional || nullable,
                    ..field
                };
                (name, field)
            })
            .collect();
        let layout = Type::Object {
            fields: fields.clone(),
            index: None,
            more_indexes: Vec::new(),
        };
        Ok(SpreadSource {
            value,
            fields,
            layout,
        })
    }

    /// Whether the checker's type of the object literal `node` is generic
    /// (`isGenericObjectType`: a spread of a value of a type parameter or
    /// of a generic mapped type, `Partial<T>`, made it so).
    fn is_generic_literal(&mut self, node: Node) -> bool {
        match self.expression_facts(node).map(|facts| facts.ty) {
            Some(ty) => self.checker.is_generic_object_type(ty),
            // A defence: `recorded_type` has read the record.
            None => false,
        }
    }

    /// The fields a spread of the value `node` copies into a literal of an
    /// object type, as TypeScript types them: the spread type of the value
    /// alone, `getSpreadType({}, t)` of its type `t` (`checkObjectLiteral`
    /// spreads `getReducedType(t)`; `getSpreadType` merges a union of one
    /// object type and values that copy nothing into its partial type, and
    /// keeps each property `isSpreadableProperty` admits). Its index
    /// signatures are left out, as of an object type's source. A source
    /// whose spread type is no object type (a union of object types, a
    /// type parameter's value) makes a literal of no object type, which is
    /// built by name ([`Self::lower_object_by_name`]); here it is refused
    /// as a defence.
    fn spread_contribution(&mut self, node: Node) -> Step<BTreeMap<String, ObjectField>> {
        let Some(spread) = self.spread_type(node) else {
            return Err(self.refuse_kind(node));
        };
        match self.lower_type_at(spread, node)? {
            Type::Object { fields, .. } => Ok(fields),
            _ => Err(self.refuse_spread(node)),
        }
    }

    /// The type of a literal of the spread of the value `node` alone
    /// (`getSpreadType`: an anonymous object type, lowered as itself, a
    /// generic one a refinement, a union a union); `None` of a value the check
    /// recorded no type of.
    fn spread_type(&mut self, node: Node) -> Option<TypeId> {
        let written = super::expressions::skip_parentheses(self.ast, node);
        let recorded = self.expression_facts(written)?.ty;
        self.checker.begin_query();
        let reduced = self.checker.get_reduced_type(recorded);
        let empty = self.checker.empty_object_type;
        let spread = self.checker.get_spread_type(
            empty,
            reduced,
            crate::prelude::SymbolId::NIL,
            crate::prelude::ObjectFlags::NONE,
            false,
        );
        Some(spread)
    }

    /// Whether a member of `written` spreads a value of a union whose spread
    /// alone is of no one object type.
    fn spreads_a_union(&mut self, written: &[Written]) -> bool {
        for member in written {
            let Written::Spread(spread) = member else {
                continue;
            };
            let value = super::expressions::skip_parentheses(self.ast, *spread);
            let is_union = self.expression_facts(value).is_some_and(|facts| {
                let flags = self.checker.ty(facts.ty).flags;
                flags.intersects(crate::prelude::TypeFlags::UNION)
            });
            // (Asked with no refusal: the value's own is the error of one of
            // a type the lowering does not express.)
            if is_union
                && let Some(alone) = self.spread_type(*spread)
                && matches!(self.lower_type(alone), Ok(Some(Type::Union(_))))
            {
                return true;
            }
        }
        false
    }

    fn refuse_spread(&mut self, node: Node) -> Stop {
        let text = self.recorded_text(node);
        self.refuse(node, &format!("the spread of a value of type `{text}`"))
    }

    /// An object literal built by name (see the module documentation), of
    /// the type `ty` the checker gave it: one with a computed key, or one
    /// of no object type, which only a spread makes (of a union of object
    /// types, a union; of a type parameter's value, a generic type). The
    /// contract's literal is of an object type, so such a literal is the
    /// literal built by name of the type `{}` (which names no field: they
    /// are found at run time), viewed as `ty` by a cast with no check, a
    /// level above it: the type TypeScript proved the object has.
    fn lower_object_by_name(
        &mut self,
        node: Node,
        written: Vec<Written>,
        ty: Type,
    ) -> Step<(TypedExprKind, Type)> {
        if matches!(ty, Type::Object { .. }) {
            let names = self.written_names(&written);
            let members = self.members_by_name(written)?;
            let ty = self.converted_by_name(ty, &names, &members)?;
            return Ok((
                TypedExprKind::ObjectLiteral {
                    members,
                    fields: Vec::new(),
                },
                ty,
            ));
        }
        // A spread of `this` (the checker's `this`, a class's own type
        // parameter, which a copy is typed as): the copy is a plain object
        // of the instance's own fields, no instance of the class, which no
        // view makes it (row `this-spread`: its rule rejects it, O-158,
        // `copy_rules`, and its error covers this refusal). So is a spread of
        // a class's instance beside one of a type parameter's value (`{ ...t,
        // ...new C() }`), which TypeScript types `T & C` though no method is
        // lost (row `instance-beside-generic-spread`, `Proposed`, I-1377).
        if holds_class_instance(&ty) {
            let text = self.recorded_text(node);
            let construct = format!("an object literal of type `{text}`");
            let note = "TypeScript types the copy as an instance of the class, which a plain object is not (row `instance-beside-generic-spread`, owner PRF-357): copy the class's fields by name (`{ ...value, x: instance.x }`)";
            return Err(self.refuse_with_note(node, &construct, note.to_string()));
        }
        self.lower_generic_object(node, written, ty)
    }

    /// A literal of the generic type `ty` built by name: the literal of the
    /// type `{}`, which names no field (they are found at run time), viewed
    /// as `ty` by a cast with no check, a level above it. A `ty` that is an
    /// object type (an intersection with a generic mapped type too large to
    /// write out, `structures`' `is_mapped_intersection`) is listed for the
    /// validator (`Externals::generic_objects`).
    fn lower_generic_object(
        &mut self,
        node: Node,
        written: Vec<Written>,
        ty: Type,
    ) -> Step<(TypedExprKind, Type)> {
        // A defence: TypeScript gives a literal of no object type, or a
        // generic one, by a spread alone.
        if !written
            .iter()
            .any(|member| matches!(member, Written::Spread(_)))
        {
            let text = self.recorded_text(node);
            return Err(self.refuse(node, &format!("an object literal of type `{text}`")));
        }
        let span = self.span(node)?;
        self.enter(node)?;
        let built = self.members_by_name(written).and_then(|members| {
            self.push_expr(
                TypedExprKind::ObjectLiteral {
                    members,
                    fields: Vec::new(),
                },
                span,
                empty_object(),
            )
        });
        self.leave();
        let built = built?;
        if matches!(ty, Type::Object { .. }) {
            self.externals.generic_objects.insert(built);
        }
        Ok((
            TypedExprKind::Cast {
                value: built,
                target_ty: ty.clone(),
                check: None,
            },
            ty,
        ))
    }

    /// Whether a rule after the check reports a spread of the object literal
    /// `literal` (`copy_rules`, at the spread).
    fn spreads_rejected(&self, literal: Node) -> Step<bool> {
        let ast = self.ast;
        for member in literal.properties(ast) {
            if member.kind(ast) == SyntaxKind::SpreadAssignment
                && self.is_reported_at_node(member)?
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The name each of `written`, the members of a literal built by name,
    /// writes where it is known before the run: a property's, a computed
    /// key's of one string or number literal type (the checker's name of
    /// it, `getPropertyNameFromType`); `None` for a spread and any other
    /// key.
    fn written_names(&mut self, written: &[Written]) -> Vec<Option<String>> {
        written
            .iter()
            .map(|member| match member {
                Written::Property { name, .. } => Some(name.name.clone()),
                Written::Computed { key, .. } => {
                    let key = super::expressions::skip_parentheses(self.ast, *key);
                    let ty = self.expression_facts(key)?.ty;
                    let literal = crate::prelude::TypeFlags::STRING_LITERAL
                        | crate::prelude::TypeFlags::NUMBER_LITERAL;
                    self.checker.ty(ty).flags.intersects(literal).then(|| {
                        crate::sources::literal_text(
                            &self.checker.get_property_name_from_type_exported(ty),
                        )
                    })
                }
                Written::Spread(_) => None,
            })
            .collect()
    }

    /// The type of a literal built by name of the checker's object type
    /// `ty`, with the members `members` that write the names `names`: each
    /// field that holds a generic function type, of the type of the last
    /// member's value that writes its name, which converts a generic value
    /// where it flows (`InstantiateFunction` at its contextual type, the
    /// member its key names), as a property's of a literal built by its
    /// fields ([`Self::converted_field_type`], I-263); `ty` otherwise.
    fn converted_by_name(
        &mut self,
        ty: Type,
        names: &[Option<String>],
        members: &[TypedObjectMember],
    ) -> Step<Type> {
        let Type::Object {
            mut fields,
            index,
            more_indexes,
        } = ty
        else {
            return Ok(ty);
        };
        let generic: std::collections::BTreeSet<String> = fields
            .iter()
            .filter(|(_, field)| holds_generic_function(&field.ty))
            .map(|(name, _)| name.clone())
            .collect();
        for (name, member) in names.iter().zip(members) {
            let (Some(name), TypedObjectMember::Computed { value, .. }) = (name, member) else {
                continue;
            };
            if !generic.contains(name) {
                continue;
            }
            if let Some(field) = fields.get_mut(name) {
                field.ty = self.expression_type(*value)?;
            }
        }
        Ok(Type::Object {
            fields,
            index,
            more_indexes,
        })
    }

    /// The members of an object literal built by name: a property is a
    /// `Computed` member (a written name its string), a spread copies its
    /// value by name at run time, whatever its type.
    fn members_by_name(&mut self, written: Vec<Written>) -> Step<Vec<TypedObjectMember>> {
        let mut members = Vec::with_capacity(written.len());
        let mut refused = false;
        for member in written {
            let lowered = match member {
                Written::Property { name, value } => {
                    let key = self.push_expr(
                        TypedExprKind::String(name.name.clone()),
                        name.span,
                        Type::StringLiteral(name.name),
                    );
                    match (key, sibling(self.lower_expression(value))?) {
                        (Ok(key), Some((value, _))) => {
                            Some(TypedObjectMember::Computed { key, value })
                        }
                        (Err(stop), _) => return Err(stop),
                        (Ok(_), None) => None,
                    }
                }
                Written::Computed { key, value } => {
                    let key = sibling(self.lower_computed_key(key))?;
                    let value = sibling(self.lower_expression(value))?;
                    match (key, value) {
                        (Some(key), Some((value, _))) => {
                            Some(TypedObjectMember::Computed { key, value })
                        }
                        _ => None,
                    }
                }
                Written::Spread(spread) => {
                    sibling(self.lower_expression(spread))?.map(|(source, _)| {
                        TypedObjectMember::Spread {
                            source,
                            by_name: false,
                        }
                    })
                }
            };
            match lowered {
                Some(member) => members.push(member),
                None => refused = true,
            }
        }
        if refused {
            return Err(Stop::Refused);
        }
        Ok(members)
    }

    /// The computed key `key` of an object literal's property, which names
    /// the property by its string ([`Self::lower_property_key`]): a value
    /// of a string or a number type, as TypeScript allows (TS2464; a key
    /// of `symbol` or `any` is refused with its type, rows `symbols` and
    /// `any`), or of a type parameter of such a bound.
    fn lower_computed_key(&mut self, key: Node) -> Step<ExprId> {
        self.lower_property_key(key)
    }

    /// The array literal `node`: of an array type, an `ArrayLiteral`; of a
    /// tuple type, a `TupleLiteral`, or with a spread an `ArrayLiteral` of
    /// elements of the type `unknown` (see the module documentation).
    pub(super) fn lower_array_literal(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        // (A literal in a constant context, `[1, 2] as const`, is of a
        // read-only type, `checkArrayLiteral`, which only forbids its writes:
        // the literal holds its elements as one of the mutable form does,
        // I-607.)
        let ty = self.recorded_type(node)?;
        let written = node.elements(ast);
        // A copy of a union of tuples' value is viewed as the union (I-420,
        // below): the literal is a level below its view, its elements two.
        let viewed = written
            .iter()
            .any(|element| element.kind(ast) == SyntaxKind::SpreadElement)
            && matches!(ty.peel(), Type::Union(members) if members.iter().all(is_array_like));
        let elements = self.below(node, u32::from(viewed), |lowerer| {
            lowerer.lower_array_elements(written)
        })?;
        let has_spread = elements
            .iter()
            .any(|element| matches!(element, TypedArrayElement::Spread(_)));
        let ty = self.converted_array_type(ty, (&elements, written), has_spread)?;
        let ty = self.array_literal_type(node, ty, &elements)?;
        let kind = match ty.peel() {
            Type::Array(element_ty) => TypedExprKind::ArrayLiteral {
                elements,
                element_ty: (**element_ty).clone(),
            },
            Type::Tuple(_) if has_spread => TypedExprKind::ArrayLiteral {
                elements,
                element_ty: Type::Unknown,
            },
            Type::Tuple(tuple) => TypedExprKind::TupleLiteral {
                elements: elements
                    .into_iter()
                    .map(|element| element.expr_id())
                    .collect(),
                element_types: tuple.elements.clone(),
            },
            // A copy of a union of tuples' value (`[...v]` of a `v: [number]
            // | [string, string]`, which TypeScript types as the union of
            // each member's copy, I-420): the array of its elements, of
            // `unknown` ones, viewed as the union with no check, as a
            // packed rest argument of no one member is (D-485), which
            // TypeScript's type of the literal proves.
            Type::Union(members) if has_spread && members.iter().all(is_array_like) => {
                let span = self.span(node)?;
                let array_ty = Type::Array(Box::new(Type::Unknown));
                let array = self.push_expr(
                    TypedExprKind::ArrayLiteral {
                        elements,
                        element_ty: Type::Unknown,
                    },
                    span,
                    array_ty,
                )?;
                self.externals.packed_views.insert(array);
                TypedExprKind::Cast {
                    value: array,
                    target_ty: ty.clone(),
                    check: None,
                }
            }
            _ => {
                let text = self.recorded_text(node);
                return Err(self.refuse(node, &format!("an array literal of type `{text}`")));
            }
        };
        Ok((kind, ty))
    }
}

impl Lowerer<'_, '_> {
    /// The elements `written` of an array literal, each at the current
    /// level (a spread's source, a value); a hole is refused for its syntax.
    fn lower_array_elements(
        &mut self,
        written: crate::ast::NodeSlice<'_>,
    ) -> Step<Vec<TypedArrayElement>> {
        let ast = self.ast;
        let mut elements = Vec::with_capacity(written.len());
        let mut refused = false;
        for element in written.iter() {
            let lowered = match element.kind(ast) {
                SyntaxKind::SpreadElement => {
                    sibling(self.lower_array_spread(element))?.map(TypedArrayElement::Spread)
                }
                SyntaxKind::OmittedExpression => {
                    return Err(self.refuse_syntax(element, "a hole in an array literal"));
                }
                _ => sibling(self.lower_expression(element))?
                    .map(|(id, _)| TypedArrayElement::Value(id)),
            };
            match lowered {
                Some(element) => elements.push(element),
                None => refused = true,
            }
        }
        if refused {
            return Err(Stop::Refused);
        }
        Ok(elements)
    }
}

/// Whether `ty` is an array's or a tuple's type, read-only or not.
fn is_array_like(ty: &Type) -> bool {
    matches!(ty.peel(), Type::Array(_) | Type::Tuple(_))
}

impl Lowerer<'_, '_> {
    /// The source of the spread `node` (`...x`) in an array literal: an
    /// array or a tuple as it is, and any other iterable (a string, a
    /// `Set`, an iterator) collected into an array first, by the prelude's
    /// `Array.from(x, undefined)` (upstream's form: codegen copies the
    /// elements of an array), whose elements are of the type TypeScript
    /// iterates the source by (`getIteratedTypeOrElementType` of a
    /// spread, asked of the checker).
    pub(super) fn lower_array_spread(&mut self, node: Node) -> Step<ExprId> {
        let source = node.expression(self.ast);
        let written = super::expressions::skip_parentheses(self.ast, source);
        let ty = self.recorded_type(written)?;
        if matches!(ty.peel(), Type::Array(_) | Type::Tuple(_)) {
            return Ok(self.lower_expression(source)?.0);
        }
        // The collection is a level of the tree above the source.
        self.enter(node)?;
        let collected = self.collected_spread(node, source);
        self.leave();
        collected
    }

    fn collected_spread(&mut self, node: Node, source: Node) -> Step<ExprId> {
        let written = super::expressions::skip_parentheses(self.ast, source);
        let Some(recorded) = self.expression_facts(written).map(|facts| facts.ty) else {
            return Err(self.refuse_kind(source));
        };
        let (value, _) = self.lower_expression(source)?;
        let span = self.span(node)?;
        match self.collected(
            source,
            value,
            recorded,
            crate::prelude::IterationUse::SPREAD,
            span,
        )? {
            Some((collected, _)) => Ok(collected),
            // A defence: the pin rejects a spread of a value it cannot
            // iterate (TS2488, TS2802).
            None => Err(self.refuse_spread(source)),
        }
    }

    /// The lowered value `value` of the checker's type `recorded`, which
    /// TypeScript iterates for `use_` (a spread, an array pattern), at
    /// `at`, collected into an array at the current level (`span`), its
    /// parts a level below: the prelude's `Array.from(value, undefined)`
    /// (see [`Self::lower_array_spread`]), of elements of the type
    /// TypeScript iterates the value by, with that type. `None` where
    /// TypeScript iterates no type of the value or the prelude has no
    /// `Array.from`.
    pub(super) fn collected(
        &mut self,
        at: Node,
        value: ExprId,
        recorded: crate::prelude::TypeId,
        use_: crate::prelude::IterationUse,
        span: Span,
    ) -> Step<Option<(ExprId, crate::prelude::TypeId)>> {
        self.checker.begin_query();
        let undefined = self.checker.undefined_type;
        let iterated = self.checker.get_iterated_type_or_element_type(
            use_,
            recorded,
            undefined,
            Node::NIL,
            false,
        );
        // A spread of `never` iterates no type TypeScript knows, though
        // TypeScript's own unsoundness may put any value there (row
        // `optional-spread-generic-rest`, O-23's bivariance): collected as
        // JavaScript iterates whatever it holds, of `unknown` elements
        // (I-409, D-487). (A pattern's, which the pin rejects, TS2488, keeps
        // its refusal: INT-083's rust review, round 6.)
        let never = use_ == crate::prelude::IterationUse::SPREAD
            && self
                .checker
                .ty(recorded)
                .flags
                .intersects(crate::prelude::TypeFlags::NEVER);
        let (iterated, element) = if iterated.is_nil() && never {
            (self.checker.unknown_type, Type::Unknown)
        } else if iterated.is_nil() {
            return Ok(None);
        } else {
            (iterated, self.lower_type_at(iterated, at)?)
        };
        let (Some(constructor), Some(array)) = (
            self.library.prelude_type("ArrayConstructor"),
            self.library.prelude_value("Array"),
        ) else {
            return Ok(None);
        };
        let submilli_front_end::ValueKind::Const { ty: array_ty, .. } = &array.kind else {
            return Ok(None);
        };
        let iface = constructor.mangled_name.clone();
        let receiver = self.push_expr(
            TypedExprKind::GlobalRef {
                mangled: array.mangled_name.clone(),
                name: Ident {
                    name: "Array".into(),
                    span,
                },
            },
            span,
            array_ty.clone(),
        )?;
        let mapper = self.push_expr(TypedExprKind::Undefined, span, Type::Undefined)?;
        self.externals.values.insert(array.mangled_name.clone());
        self.externals
            .methods
            .entry((
                iface.clone(),
                super::validate::MethodKey::Named("from".into()),
            ))
            .or_default()
            .insert(super::validate::Arity {
                params: 2,
                packs_rest: false,
                type_arguments: 0,
                predicate: false,
                defaults_to_array: false,
            });
        let collected = self.push_expr(
            TypedExprKind::MethodCall {
                private_name: None,
                receiver,
                iface,
                member: submilli_front_end::Member::Named(Ident {
                    name: "from".into(),
                    span,
                }),
                args: vec![value, mapper],
                type_predicate: None,
            },
            span,
            Type::Array(Box::new(element)),
        )?;
        Ok(Some((collected, iterated)))
    }
}

/// The source of a spread in an object literal: its value, the fields it
/// copies, and their layout (the source's `Type::Object` without index
/// signatures, which upstream's codegen reads the fields from by name).
struct SpreadSource {
    value: ExprId,
    fields: BTreeMap<String, ObjectField>,
    layout: Type,
}

/// The object type `{}`, which names no field.
fn empty_object() -> Type {
    Type::Object {
        fields: BTreeMap::new(),
        index: None,
        more_indexes: Vec::new(),
    }
}

/// How many optional spreads in `origin`'s chain of fallbacks override an
/// earlier value.
fn overriding_spreads(origin: &TypedObjectFieldSource) -> u32 {
    let mut overrides = 0u32;
    let mut next = origin;
    while let TypedObjectFieldSource::Spread {
        fallback: Some(fallback),
        ..
    } = next
    {
        overrides = overrides.saturating_add(1);
        next = fallback;
    }
    overrides
}

/// How many links a field origin's chain has: its spreads, and the value
/// that ends it if one does. The contract measures the value that many
/// levels below the literal (`tree_height::check_typed`).
fn chain_links(origin: &TypedObjectFieldSource) -> u32 {
    let mut links = 0u32;
    let mut next = Some(origin);
    while let Some(source) = next {
        links = links.saturating_add(1);
        next = match source {
            TypedObjectFieldSource::Spread { fallback, .. } => fallback.as_deref(),
            TypedObjectFieldSource::Literal(_) | TypedObjectFieldSource::Absent(_) => None,
        };
    }
    links
}

/// For each member of an object literal, how many levels of the tree its
/// value is below the member's own place, by the contract's measure: a
/// written value is a member (no level) and, where it gives the field its
/// value, the end of the field's chain of origins, as many levels below as
/// the chain has links (its own, and an optional field of each later
/// spread that keeps it as a fallback). In a literal with a spread, the
/// value is a level below its own source too, whose own field is a level
/// more. Found from the spreads' fields, as the origins are.
fn value_levels(
    written: &[Written],
    sources: &[Option<SpreadSource>],
    has_spread: bool,
) -> Vec<u32> {
    // Each field's last writer (a written member's index, or none for a
    // spread) and its chain's links so far.
    let mut chains: BTreeMap<&str, (Option<usize>, u32)> = BTreeMap::new();
    for (index, (member, source)) in written.iter().zip(sources).enumerate() {
        match (member, source) {
            (Written::Property { name, .. }, _) => {
                chains.insert(name.name.as_str(), (Some(index), 1));
            }
            (Written::Spread(_), Some(source)) => {
                for (name, field) in &source.fields {
                    let chain = match chains.get(name.as_str()) {
                        Some((writer, links)) if field.optional => {
                            (*writer, links.saturating_add(1))
                        }
                        _ => (None, 1),
                    };
                    chains.insert(name.as_str(), chain);
                }
            }
            (Written::Spread(_), None) | (Written::Computed { .. }, _) => {}
        }
    }
    let mut levels = vec![0u32; written.len()];
    for (writer, links) in chains.into_values() {
        if let Some(level) = writer.and_then(|index| levels.get_mut(index)) {
            *level = links;
        }
    }
    if has_spread {
        for (level, member) in levels.iter_mut().zip(written) {
            if matches!(member, Written::Property { .. }) {
                *level = (*level).max(2);
            }
        }
    }
    levels
}

/// Whether `ty` holds a function type of its own type parameters. Iterative.
pub(super) fn holds_generic_function(ty: &Type) -> bool {
    submilli_front_end::type_size::any_node(ty, &Type::is_generic_function)
}

/// Whether an array literal of the type `ty` holds elements of the types
/// `held` as they are (`held_generics`): an array's each at its element
/// type, a tuple's each at its position's (as many as it has, and no
/// `spread` among them); an element
/// of no type in `held` holds no generic function type. A type that is no
/// array or tuple holds none.
fn holds_elements(ty: &Type, held: &[Option<Type>], spread: bool) -> bool {
    use super::held_generics::{HeldGenerics, held_generics};
    let fits = |value: &Option<Type>, slot: &Type| {
        value
            .as_ref()
            .is_none_or(|value| held_generics(value, slot) == HeldGenerics::Converted)
    };
    match ty.peel() {
        Type::Array(element) => held.iter().all(|value| fits(value, element)),
        // (With a spread, the elements' positions are the run's.)
        Type::Tuple(tuple) => {
            !spread
                && held.len() == tuple.elements.len()
                && held
                    .iter()
                    .zip(&tuple.elements)
                    .all(|(value, slot)| fits(value, slot))
        }
        _ => false,
    }
}

/// Whether `ty` is a class's instance, or an intersection or a union that
/// holds one, under labels, `readonly` and refinements: a refinement's
/// original too (a generic intersection's, `{ x: number } & this`, is the
/// class's `this` refined by the object type).
fn holds_class_instance(ty: &Type) -> bool {
    match ty {
        Type::ClassRef { .. } => true,
        Type::Alias { ty, .. } | Type::Readonly(ty) => holds_class_instance(ty),
        Type::Refined { original, ty } => {
            holds_class_instance(original) || holds_class_instance(ty)
        }
        Type::Intersection(parts) | Type::Union(parts) => parts.iter().any(holds_class_instance),
        _ => false,
    }
}
