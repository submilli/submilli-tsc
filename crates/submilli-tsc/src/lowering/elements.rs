//! Reads and writes of fields and elements (INT-019, D-242).
//!
//! - A property of a value of an object type (the script's object types,
//!   written in place or named by an alias, and an index signature's key
//!   read as a name, `r.k`) is a `FieldAccess`, written by an
//!   `AssignField`. (A member of an interface is `members`'.)
//! - An element (`xs[i]`) is an `IndexAccess` of an array, a tuple, a
//!   string, a regex match array or a value of an object type (by its
//!   key's property name: an index signature's key, or a property a key
//!   that is no literal names), written by an
//!   `AssignIndex` whose element type is the checker's type of the target
//!   (TypeScript's write type of the element). An element whose key is a
//!   literal that names a property of an object type (`o["k"]`) is that
//!   property's `FieldAccess` or `AssignField`.
//!
//! A read has the type the checker recorded; a read the flow walk
//! narrowed (its record's type is not the member's or element's it asked
//! the walk with, D-243) is the `Narrowed` around the plain read
//! (`narrowing`, INT-030). A field of a type a primitive is a value of,
//! and a member of a union or of an intersection, is decided by the value
//! (`dispatch`). A compound assignment of a field or an element is
//! INT-020's; an optional chain INT-023's.

use submilli_front_end::typed_ast::{Intrinsic, TypedExprKind, TypedStmtKind};
use submilli_front_end::{ExprId, Ident, Type};

use super::declared::{InterfaceMember, MemberKind};
use super::dispatch::FieldRead;
use super::members::NotOneInterface;
use super::script::{Lowerer, Step};
use crate::prelude::{Node, SymbolId, SyntaxKind};

/// What an element access reads or writes ([`Lowerer::element_target`]).
enum Target {
    /// A property of the receiver's own type, by a literal key.
    Field(Ident),
    /// An element, at this index or key.
    Element(ExprId),
}

/// What an assignment to a field or an element writes.
pub(super) enum Written {
    Field {
        receiver: ExprId,
        name: Ident,
    },
    Index {
        receiver: ExprId,
        index: ExprId,
        elem_ty: Type,
    },
}

impl Written {
    /// The statement that writes `value` there.
    pub(super) fn statement(self, value: ExprId) -> TypedStmtKind {
        match self {
            Written::Field { receiver, name } => TypedStmtKind::AssignField {
                receiver,
                name,
                value,
            },
            Written::Index {
                receiver,
                index,
                elem_ty,
            } => TypedStmtKind::AssignIndex {
                receiver,
                index,
                value,
                elem_ty,
            },
        }
    }
}

impl Lowerer<'_, '_> {
    /// The read `node` (`a.b`) of a property of a value of an object type,
    /// one the receiver declares or one its index signature reads by name,
    /// or of a key that an interface's index signature reads by name; where
    /// the flow walk narrowed it, the `Narrowed` around it (`narrowing`).
    pub(super) fn lower_field_read(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        self.lower_narrowable_access(node, |lowerer, ty| lowerer.field_read(node, ty))
    }

    /// The plain read `node` of a field, of the type `ty` (`None`: the
    /// checker's type of the read).
    fn field_read(&mut self, node: Node, ty: Option<Type>) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        // A field of a type that a primitive is a value of is decided by
        // the value (`dispatch`, D-234).
        let name = self.ident(node.name(ast))?;
        match self.field_read_groups(node.expression(ast), &name.name) {
            FieldRead::ByValue(groups) => {
                return self.read_by_groups(node, node.expression(ast), name, groups, ty);
            }
            FieldRead::Unread => return Err(self.refuse_unread_field(node)),
            FieldRead::Plain => {}
        }
        let (receiver, receiver_ty) = self.lower_receiver(node.expression(ast))?;
        if !self.reads_by_name(&receiver_ty) {
            return Err(self.refuse_unnamed_field(node, &receiver_ty));
        }
        self.note_interface_field(&receiver_ty, &name);
        // An intersection's field that its script interface part declares
        // is the validator's by name (`fields`), as the interface's own.
        if matches!(unlabeled(&receiver_ty), Type::Intersection(_)) {
            self.externals.fields.insert(name.name.clone());
        }
        let ty = self.access_type(node, ty)?;
        Ok((TypedExprKind::FieldAccess { receiver, name }, ty))
    }

    /// The type of the read `node`: `ty`, or the checker's.
    pub(super) fn access_type(&mut self, node: Node, ty: Option<Type>) -> Step<Type> {
        match ty {
            Some(ty) => Ok(ty),
            None => self.recorded_type(node),
        }
    }

    /// Whether a member that no interface declares, read from `receiver`,
    /// is the `length` a tuple type declares (TypeScript's tuple declares it with the
    /// literal type of its arity, over its base `Array`'s): the one member
    /// of a tuple no interface declares that a property access names (its
    /// elements' are numeric names, which only an element access writes).
    pub(super) fn is_tuple_length(&mut self, receiver: Node) -> bool {
        let Some(receiver_ty) = self
            .checker
            .typed_facts()
            .expression(receiver)
            .map(|facts| facts.ty)
        else {
            return false;
        };
        self.checker.is_tuple_type_exported(receiver_ty)
    }

    /// The read `node` (`t.length`) of a tuple's `length`: `Array`'s
    /// property of the value (a tuple is an array at run time), of the
    /// checker's type of the read (the tuple's arity, a literal).
    pub(super) fn lower_tuple_length(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        let array = self.checker.global_array_type;
        let length = self.checker.get_property_of_type_exported(array, "length");
        // A defence: the global scope's `Array` has its `length`.
        if length.is_nil() {
            return Err(self.refuse_kind(node));
        }
        let Some(InterfaceMember {
            owner,
            kind: MemberKind::Property(_),
        }) = self.interface_member(length)
        else {
            return Err(self.refuse_kind(node));
        };
        self.lower_narrowable_access(node, |lowerer, ty| {
            let ty = lowerer.access_type(node, ty)?;
            lowerer.interface_property_read(node, owner, ty)
        })
    }

    /// The element access `node` (`a[i]`); where the flow walk narrowed
    /// it, the `Narrowed` around it (`narrowing`).
    pub(super) fn lower_element_access(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        if node.question_dot_token(self.ast).is_some() {
            return Err(self.refuse_syntax(node, "an optional chain"));
        }
        self.lower_narrowable_access(node, |lowerer, ty| lowerer.element_read(node, ty))
    }

    /// The plain read `node` of an element, of the type `ty` (`None`: the
    /// checker's type of the read).
    fn element_read(&mut self, node: Node, ty: Option<Type>) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        // A member of an enum named by a literal key (`E["a-b"]`), which
        // has no effect.
        let member = self
            .checker
            .typed_facts()
            .expression(node)
            .and_then(|facts| facts.symbol)
            .filter(|member| {
                self.names_property(node.argument_expression(ast))
                    && self
                        .checker
                        .sym(*member)
                        .flags
                        .intersects(crate::prelude::SymbolFlags::ENUM_MEMBER)
            });
        if let Some(member) = member {
            let key = node.argument_expression(ast);
            let name = crate::sources::text_of(self.ast.names.text(&self.checker.sym(member).name));
            let variant = Ident {
                name,
                span: self.span(key)?,
            };
            return self.lower_enum_member(node, member, variant);
        }
        // A property named by a literal key that is not the receiver's own
        // for every value (`s["length"]`, a member of a union, a field of
        // a type a primitive is a value of) is read as its property access
        // is (`dispatch`); the key has no effect.
        let property = self
            .checker
            .typed_facts()
            .expression(node)
            .and_then(|facts| facts.symbol);
        if let Some(property) = property
            && let Some(name) = self.literal_key_property(node)?
        {
            match self.field_read_groups(node.expression(ast), &name.name) {
                FieldRead::ByValue(groups) => {
                    return self.read_by_groups(node, node.expression(ast), name, groups, ty);
                }
                FieldRead::Unread if array_index(&name.name).is_some() => {
                    return Err(self.refuse_element_of_receiver(node));
                }
                FieldRead::Unread => return Err(self.refuse_unread_field(node)),
                FieldRead::Plain => {}
            }
            // A member that is not one interface's own for every value of
            // a union is decided by the value, as its property access is
            // (`lower_read_by_value`), or refused by the same name; an
            // element (`t[0]` of a union of tuples) as an element.
            if let Some(why) = self.member_not_of_one_interface(node.expression(ast), property) {
                let left = node.expression(ast);
                let Some(groups) = self.member_groups_read(left, &name.name) else {
                    if array_index(&name.name).is_some() {
                        return Err(self.refuse_element_of_receiver(node));
                    }
                    return Err(self.refuse_member_not_of_one_interface(node, why));
                };
                return self.read_by_groups(node, left, name, groups, ty);
            }
        }
        // A literal key a union's values read through an index signature
        // (no property declares it: `x["v"]` of a `Record<string, number>
        // | { [k: string]: string }`) is read as its property access is.
        if property.is_none()
            && let Some(name) = self.literal_key_text(node)?
            && let FieldRead::ByValue(groups) =
                self.field_read_groups(node.expression(ast), &name.name)
        {
            return self.read_by_groups(node, node.expression(ast), name, groups, ty);
        }
        let (receiver, receiver_ty) = self.lower_receiver(node.expression(ast))?;
        let ty = self.access_type(node, ty)?;
        match self.element_target(node, &receiver_ty)? {
            Some(Target::Field(name)) => Ok((TypedExprKind::FieldAccess { receiver, name }, ty)),
            Some(Target::Element(index)) => {
                Ok((TypedExprKind::IndexAccess { receiver, index }, ty))
            }
            // A property a literal key names of a value that holds it by
            // name (an intersection's object part, `x["extra"]` of a
            // `string[] & { extra: number }`), as its property access.
            None if self.reads_by_name(&receiver_ty) => {
                let Some(name) = self
                    .literal_key_property(node)?
                    .filter(|name| self.holds_field(&receiver_ty, &name.name))
                else {
                    return Err(self.refuse_element_of(node, &receiver_ty));
                };
                self.externals.fields.insert(name.name.clone());
                Ok((TypedExprKind::FieldAccess { receiver, name }, ty))
            }
            None => Err(self.refuse_element_of(node, &receiver_ty)),
        }
    }

    /// The refusal of the read `node` of a field that a primitive the
    /// receiver may hold reads in no way the lowering knows
    /// (`FieldRead::Unread`): a branded primitive's brand (`b.__brand`,
    /// which no value has at run time; row `intersections`), or, as the
    /// union form, the member of an object type (INT-021, a method read as
    /// a value).
    pub(super) fn refuse_unread_field(&mut self, node: Node) -> super::script::Stop {
        let receiver = super::expressions::skip_parentheses(self.ast, node.expression(self.ast));
        let branded = self
            .checker
            .typed_facts()
            .expression(receiver)
            .is_some_and(|facts| match &self.checker.ty(facts.ty).data {
                crate::prelude::TypeData::Intersection(intersection) => intersection
                    .union_or_intersection
                    .types
                    .iter()
                    .any(|member| {
                        self.checker
                            .ty(*member)
                            .flags
                            .intersects(crate::prelude::TypeFlags::PRIMITIVE)
                    }),
                _ => false,
            });
        if branded {
            let construct = format!(
                "the member `{}` of a branded primitive's brand",
                self.source_text(node)
            );
            return self.refuse(node, &construct);
        }
        let intersection = self
            .checker
            .typed_facts()
            .expression(receiver)
            .is_some_and(|facts| {
                matches!(
                    self.checker.ty(facts.ty).data,
                    crate::prelude::TypeData::Intersection(_)
                )
            });
        let why = if intersection {
            NotOneInterface::Intersection
        } else {
            NotOneInterface::ObjectType
        };
        self.refuse_member_not_of_one_interface(node, why)
    }

    /// [`Self::refuse_element_of`] by the checker's type of the receiver,
    /// before it is lowered: an element of a union's or an intersection's
    /// value by its number (`x[0]` of a `string | [string]`), INT-031's.
    fn refuse_element_of_receiver(&mut self, node: Node) -> super::script::Stop {
        let receiver = super::expressions::skip_parentheses(self.ast, node.expression(self.ast));
        let of = self
            .checker
            .typed_facts()
            .expression(receiver)
            .and_then(|facts| match &self.checker.ty(facts.ty).data {
                crate::prelude::TypeData::Union(_) => Some("a union of types"),
                crate::prelude::TypeData::Intersection(_) => Some("an intersection of types"),
                _ => None,
            });
        let Some(of) = of else {
            return self.refuse_kind(node);
        };
        let construct = format!("the element `{}` of {of}", self.source_text(node));
        self.refuse(node, &construct)
    }

    /// The refusal of the element access `node` of a value of
    /// `receiver_ty` that `element_target` reads no element of: of a union
    /// or an intersection by a key that is no literal (`x[k]`, `x[i]`),
    /// INT-031's (D-247), named so.
    fn refuse_element_of(&mut self, node: Node, receiver_ty: &Type) -> super::script::Stop {
        let of = match unlabeled(receiver_ty) {
            Type::Union(_) => "a union of types",
            Type::Intersection(_) => "an intersection of types",
            _ => {
                return self
                    .refuse_by_name_key(node)
                    .unwrap_or_else(|| self.refuse_kind(node));
            }
        };
        let construct = format!("the element `{}` of {of}", self.source_text(node));
        self.refuse(node, &construct)
    }

    /// The property name a string literal key of the element access
    /// `node` is, at the key's span (a number's is an element's, read as
    /// one).
    fn literal_key_text(&mut self, node: Node) -> Step<Option<Ident>> {
        let key =
            super::expressions::skip_parentheses(self.ast, node.argument_expression(self.ast));
        if !matches!(
            key.kind(self.ast),
            SyntaxKind::StringLiteral | SyntaxKind::NoSubstitutionTemplateLiteral
        ) {
            return Ok(None);
        }
        let name = crate::sources::literal_text(key.text(self.ast));
        if crate::prelude::is_numeric_literal_name(&name) {
            return Ok(None);
        }
        Ok(Some(Ident {
            name,
            span: self.span(key)?,
        }))
    }

    /// Whether the key `key` names one property and its read has no
    /// effect: a literal, through parentheses. An entity name of one
    /// literal type (a constant, an enum's member: `m[K]`, `m[E.S]`) names
    /// one property too, but its read is an effect (a `const` read before
    /// its initialization throws `ReferenceError`), run after the receiver
    /// and before the member: it is read where the key is evaluated (an
    /// element by name, an element at an index), and refused elsewhere
    /// ([`Self::refuse_by_name_key`]).
    fn names_property(&self, key: Node) -> bool {
        is_literal_key(self.ast, key)
    }

    /// The refusal of the element access `node` whose key is an entity
    /// name of one literal type (`m[K]` of a `Map`, `K = "size"`), where
    /// the member is read or written by name and the key would not be
    /// evaluated (INT-031, which holds the receiver while the key runs);
    /// `None` for another key. (An array's, a string's or a `Uint8Array`'s
    /// member by such a key is refused before, as its element index.)
    fn refuse_by_name_key(&mut self, node: Node) -> Option<super::script::Stop> {
        let ast = self.ast;
        let key = super::expressions::skip_parentheses(ast, node.argument_expression(ast));
        let named = crate::prelude::is_entity_name_expression(ast, key)
            && self
                .checker
                .typed_facts()
                .expression(key)
                .is_some_and(|facts| {
                    self.checker.ty(facts.ty).flags.intersects(
                        crate::prelude::TypeFlags::STRING_LITERAL
                            | crate::prelude::TypeFlags::NUMBER_LITERAL,
                    )
                });
        if !named {
            return None;
        }
        let construct = format!(
            "the member `{}` by a key that is a name",
            self.source_text(node)
        );
        Some(self.refuse(node, &construct))
    }

    /// The property that the literal key of the element access `node`
    /// names, as the checker resolved it, at the key's span.
    fn literal_key_property(&mut self, node: Node) -> Step<Option<Ident>> {
        let ast = self.ast;
        let key = node.argument_expression(ast);
        let property = self
            .checker
            .typed_facts()
            .expression(node)
            .and_then(|facts| facts.symbol)
            .filter(|_| self.names_property(key));
        let Some(property) = property else {
            return Ok(None);
        };
        Ok(Some(Ident {
            name: crate::sources::text_of(self.ast.names.text(&self.checker.sym(property).name)),
            span: self.span(key)?,
        }))
    }

    /// What the element access `node` of a value of `receiver_ty` reads or
    /// writes, decided by what the checker resolved its key to:
    ///
    /// - a property the receiver's own type declares (of an object type,
    ///   or of an interface the script declares), by a literal key: that
    ///   property's field (the key has no effect);
    /// - such a property by a key that is no literal (`o[k]`, `k` of a
    ///   literal type), or a key the checker read
    ///   through an index signature (it resolved no property) of an object
    ///   type or the script's interface: the element by the key's property
    ///   name ([`Self::lower_property_key`]), the key evaluated;
    /// - of an array, a tuple, a string or a regex match array, the element
    ///   at an index: a number, a tuple's element at a literal index, or a
    ///   string that is a number's canonical name (`xs["1"]`), which names
    ///   the same element and is its number;
    ///
    /// and `None` for anything else: a member that is no property of the
    /// receiver's own type (`s["length"]`, `t["length"]`, `o["toString"]`,
    /// an interface of the global scope, whose values may be the host's),
    /// which a literal key reads as its property access (`element_read`)
    /// and writes by name (`lower_written_member`).
    fn element_target(&mut self, node: Node, receiver_ty: &Type) -> Step<Option<Target>> {
        let ast = self.ast;
        let key = node.argument_expression(ast);
        let member = self
            .checker
            .typed_facts()
            .expression(node)
            .and_then(|facts| facts.symbol);
        let literal = self.names_property(key);
        let Some(indexing) = indexing(receiver_ty) else {
            return Ok(None);
        };
        if matches!(receiver_ty.peel(), Type::InterfaceRef { .. })
            && !receiver_ty.is_regexp_match_array()
            && !self.is_script_interface(receiver_ty)
        {
            return Ok(None);
        }
        match (indexing, member) {
            (Indexing::ByName, Some(member)) => {
                let name =
                    crate::sources::text_of(self.ast.names.text(&self.checker.sym(member).name));
                if !self.is_own_field(receiver_ty, member, &name) {
                    return Ok(None);
                }
                if literal {
                    let name = Ident {
                        name,
                        span: self.span(key)?,
                    };
                    self.note_interface_field(receiver_ty, &name);
                    return Ok(Some(Target::Field(name)));
                }
                // By a key that is no literal, the element by name, the key
                // evaluated: of an object type, or of the script's
                // interface, whose values are its objects (INT-030).
                Ok(Some(Target::Element(self.lower_property_key(key)?)))
            }
            (Indexing::ByName, None) => Ok(Some(Target::Element(self.lower_property_key(key)?))),
            // An element at its index: a tuple's is a property of the tuple
            // type of a numeric name, any other member (`length`) is named
            // by a string that names no number, and is refused there.
            (Indexing::ByElement, _) => self.lower_element_index(key),
        }
    }

    /// The index `key` of an element of an array, a tuple, a string or a
    /// match array: a number as it is, a string literal that is a number's
    /// canonical name (TypeScript's `isNumericLiteralName`) as that number,
    /// which is the element it names, and a key of such a literal type
    /// evaluated, then that number; `None` for another string literal (a
    /// member, `"length"`), and a refusal of any other key.
    fn lower_element_index(&mut self, key: Node) -> Step<Option<Target>> {
        let ast = self.ast;
        let written = super::expressions::skip_parentheses(ast, key);
        if matches!(
            written.kind(ast),
            SyntaxKind::StringLiteral | SyntaxKind::NoSubstitutionTemplateLiteral
        ) {
            let text = crate::sources::literal_text(written.text(ast));
            if !crate::prelude::is_numeric_literal_name(&text) {
                return Ok(None);
            }
            let value = submilli_tsc_core::jsnum::from_string(&text).0;
            let span = self.span(written)?;
            let index = self.push_expr(
                TypedExprKind::Number(value),
                span,
                Type::NumberLiteral(submilli_front_end::types::LiteralF64(value)),
            )?;
            return Ok(Some(Target::Element(index)));
        }
        let key_ty = self.recorded_type(written)?;
        // A key of one string literal type that names a number (`const k =
        // "1"`) reads that element: the key evaluated, then the number
        // (`EffectThen`, a level of the tree above the key).
        if let Type::StringLiteral(text) = key_ty.peel()
            && crate::prelude::is_numeric_literal_name(text)
        {
            let value = submilli_tsc_core::jsnum::from_string(text).0;
            let span = self.span(key)?;
            let ty = Type::NumberLiteral(submilli_front_end::types::LiteralF64(value));
            self.enter(key)?;
            let index = self.lower_expression(key).and_then(|(effect, _)| {
                let result = self.push_expr(TypedExprKind::Number(value), span, ty.clone())?;
                self.push_expr(TypedExprKind::EffectThen { effect, result }, span, ty)
            });
            self.leave();
            return Ok(Some(Target::Element(index?)));
        }
        // Any other key that is no number (a union of such strings, a
        // template `${number}`, a name of one string literal type that
        // names no number, `xs[K]` with `K = "length"`, which names a
        // property by its text) is read by name in JavaScript, which an
        // array's element is not: INT-031's (D-247).
        if !is_number_key(&key_ty) {
            let text = self.recorded_text(written);
            return Err(self.refuse(key, &format!("an element index of type `{text}`")));
        }
        Ok(Some(Target::Element(self.lower_expression(key)?.0)))
    }

    /// Whether the property `member`, named `name`, that the checker
    /// resolved an access of a value of `ty` to is one the receiver's own
    /// type declares: a field of its object type, or a property of an
    /// interface the script declares (or a base of one it declares). A
    /// member every value has (`Object`'s `toString`) is none.
    fn is_own_field(&mut self, ty: &Type, member: SymbolId, name: &str) -> bool {
        match ty.peel() {
            Type::Object { fields, .. } => fields.contains_key(name),
            Type::InterfaceRef { .. } => matches!(
                self.interface_member(member),
                Some(InterfaceMember {
                    owner,
                    kind: MemberKind::Property(_),
                }) if self.is_script_owner(owner)
            ),
            _ => false,
        }
    }

    /// The key `key` as the name of the property it reads or writes: a
    /// string as it is, a number (or an enum's) by JavaScript's ToString,
    /// which is its ToPropertyKey (`IntrinsicCall(ToString)`, a level of
    /// the tree above the key).
    pub(super) fn lower_property_key(&mut self, key: Node) -> Step<ExprId> {
        let written = super::expressions::skip_parentheses(self.ast, key);
        if is_string_key(&self.recorded_type(written)?) {
            return Ok(self.lower_expression(key)?.0);
        }
        let span = self.span(key)?;
        self.enter(key)?;
        let converted = self.lower_expression(key).and_then(|(id, _)| {
            self.push_expr(
                TypedExprKind::IntrinsicCall {
                    kind: Intrinsic::ToString,
                    args: vec![id],
                },
                span,
                Type::String,
            )
        });
        self.leave();
        converted
    }

    /// The target `node` of an assignment `=` that is a property or an
    /// element: what the assignment writes.
    pub(super) fn lower_written_member(&mut self, node: Node) -> Step<Written> {
        let ast = self.ast;
        let member = self
            .checker
            .typed_facts()
            .expression(node)
            .and_then(|facts| facts.symbol);
        match node.kind(ast) {
            SyntaxKind::PropertyAccessExpression => {
                let (receiver, receiver_ty) = self.lower_receiver(node.expression(ast))?;
                let name = self.ident(node.name(ast))?;
                // A property the checker resolved (and lets the program
                // write), or a key an index signature reads by name; any
                // other is the pin's error (TS2339 at the name), which
                // covers it.
                let written = match member {
                    Some(member) => self.is_written_by_name(member),
                    None => self.has_index_signature(node.expression(ast)),
                };
                if !written {
                    return Err(self.refuse_written(node));
                }
                // A property the receiver's type does not hold by name (a
                // writable property of an interface of the global scope,
                // a member every value has) is the validator's to admit
                // by name; an own field is checked as a field.
                if !self.declares_field(&receiver_ty, &name.name) {
                    self.externals
                        .written
                        .insert((receiver_ty.clone(), name.name.clone()));
                }
                self.note_interface_field(&receiver_ty, &name);
                Ok(Written::Field { receiver, name })
            }
            SyntaxKind::ElementAccessExpression => {
                let key = node.argument_expression(ast);
                let (receiver, receiver_ty) = self.lower_receiver(node.expression(ast))?;
                match self.element_target(node, &receiver_ty)? {
                    Some(Target::Field(name)) => Ok(Written::Field { receiver, name }),
                    Some(Target::Element(index)) => {
                        let elem_ty = self.recorded_type(node)?;
                        Ok(Written::Index {
                            receiver,
                            index,
                            elem_ty,
                        })
                    }
                    // A property named by a literal key that is not the
                    // receiver's own (`xs["length"]`, `o["toString"]`) is
                    // written as its property access is.
                    None => match member {
                        Some(member)
                            if self.names_property(key) && self.is_written_by_name(member) =>
                        {
                            let Some(name) = self.literal_key_property(node)? else {
                                return Err(self.refuse_written(node));
                            };
                            if !self.declares_field(&receiver_ty, &name.name) {
                                self.externals
                                    .written
                                    .insert((receiver_ty.clone(), name.name.clone()));
                            }
                            Ok(Written::Field { receiver, name })
                        }
                        // A key an index signature reads by name (no
                        // property declares it: `x["v"] = 1` of a
                        // `Record<string, number> | { [k: string]: number
                        // }`), written as its property access is.
                        None if self.has_index_signature(node.expression(ast)) => {
                            let Some(name) = self.literal_key_text(node)? else {
                                return Err(self.refuse_written(node));
                            };
                            if !self.declares_field(&receiver_ty, &name.name) {
                                self.externals
                                    .written
                                    .insert((receiver_ty.clone(), name.name.clone()));
                            }
                            Ok(Written::Field { receiver, name })
                        }
                        _ => Err(self
                            .refuse_by_name_key(node)
                            .unwrap_or_else(|| self.refuse_written(node))),
                    },
                }
            }
            _ => Err(self.refuse_syntax_kind(node)),
        }
    }

    /// Whether the property `member` that a write resolved to is written
    /// by name (`AssignField`), as JavaScript writes any value's property:
    /// on an object, an interface's value (whose writable property the
    /// back end writes through its setter, `xs.length`), an array, a
    /// tuple, and on a primitive too (which throws a `TypeError` in strict
    /// mode, as JavaScript's). The checker has decided that the property
    /// is the receiver's and writable. A method of an interface the script
    /// declares, in any declaration of the property (a union's too), is
    /// INT-021's, which writes it with its closures (D-246).
    fn is_written_by_name(&mut self, member: SymbolId) -> bool {
        let declarations = self.checker.sym(member).declarations.clone();
        !declarations.iter().any(|declaration| {
            declaration.kind(self.ast) == SyntaxKind::MethodSignature
                && declaration.parent(self.ast).kind(self.ast) == SyntaxKind::InterfaceDeclaration
                && self.is_script_declaration(*declaration)
        })
    }

    /// Whether the interface entry `owner` is one the script declares (its
    /// mangled name is of the script's package).
    fn is_script_owner(&self, owner: &submilli_front_end::TypeSymbol) -> bool {
        owner.mangled_name.as_str().starts_with(
            submilli_front_end::mangle::package_symbol(self.package_name(), "").as_str(),
        )
    }

    /// Whether a value of `ty` holds its properties by name, each read as
    /// a field (`FieldAccess`): a value of an object type or of the
    /// script's interface, or of an intersection of no primitive with such
    /// a part (`string[] & { extra: number }`, whose `extra` is the
    /// object's). The one test of the plain read and of a dispatch's group
    /// (`dispatch`).
    pub(super) fn reads_by_name(&self, ty: &Type) -> bool {
        let own = |part: &Type| match part.peel() {
            Type::Object { .. } => true,
            Type::InterfaceRef { .. } => self.is_script_interface(part),
            _ => false,
        };
        match unlabeled(ty) {
            // `peel` reads an intersection that holds a primitive as the
            // primitive (a branded primitive).
            Type::Intersection(parts) => {
                matches!(ty.peel(), Type::Intersection(_)) && parts.iter().any(own)
            }
            _ => own(ty),
        }
    }

    /// Whether a value of `ty`, whose property `name` no interface
    /// declares, holds it as its own field: an object type that declares
    /// it or reads it through an index signature, or an intersection of no
    /// primitive with such a part (`extra` of `string[] & { extra: number
    /// }`). A member every value has (`toString`) is no field of the
    /// script's interface's value or of an object type that does not
    /// declare it.
    pub(super) fn holds_field(&self, ty: &Type, name: &str) -> bool {
        let declares = |part: &Type| object_declares(part, name);
        match unlabeled(ty) {
            Type::Intersection(parts) => {
                matches!(ty.peel(), Type::Intersection(_)) && parts.iter().any(declares)
            }
            _ => declares(ty),
        }
    }

    /// Whether a value of `ty` holds the property `name` as its own field:
    /// an object type that declares it or reads it through an index
    /// signature, or the script's interface.
    fn declares_field(&self, ty: &Type, name: &str) -> bool {
        match ty.peel() {
            Type::InterfaceRef { .. } => self.is_script_interface(ty),
            _ => object_declares(ty, name),
        }
    }

    /// The refusal of the read `node` of a property of a value of
    /// `receiver_ty` that holds no properties by name: named for its
    /// owner where one has it.
    fn refuse_unnamed_field(&mut self, node: Node, receiver_ty: &Type) -> super::script::Stop {
        let of = match (unlabeled(receiver_ty), receiver_ty.peel()) {
            // No value has the brand at run time (row `intersections`,
            // O-50).
            (Type::Intersection(_), peeled) if !matches!(peeled, Type::Intersection(_)) => {
                "a branded primitive's brand"
            }
            // `Function`'s members (INT-021, row `absent-globals`).
            (_, Type::Function { .. }) => "a function",
            // A class's instance of the global scope (INT-024).
            (_, Type::ClassRef { .. }) => "an instance of a class",
            _ => return self.refuse_kind(node),
        };
        let construct = format!("the member `{}` of {of}", self.source_text(node));
        self.refuse(node, &construct)
    }

    /// Whether `ty` is an interface the script declares, whose values are
    /// the script's objects.
    fn is_script_interface(&self, ty: &Type) -> bool {
        matches!(ty.peel(), Type::InterfaceRef { package, .. } if package.0 == self.package_name())
    }

    /// The STC0025 error of the write of `node`, a member or an element
    /// the lowering writes no value of.
    fn refuse_written(&mut self, node: Node) -> super::script::Stop {
        let text = self.source_text(node);
        self.refuse(node, &format!("the write of `{text}`"))
    }

    /// Whether the checker's type of the value `receiver` has an index
    /// signature (its apparent type's, as TypeScript reads a key through
    /// it).
    fn has_index_signature(&mut self, receiver: Node) -> bool {
        let receiver = super::expressions::skip_parentheses(self.ast, receiver);
        let Some(ty) = self
            .checker
            .typed_facts()
            .expression(receiver)
            .map(|facts| facts.ty)
        else {
            return false;
        };
        let apparent = self.checker.get_apparent_type_exported(ty);
        !self.checker.get_index_infos_of_type(apparent).is_empty()
    }

    /// Notes, for the validator, the field `name` of a receiver of `ty`
    /// that is an interface of the script: read and written as a field of
    /// its objects, as a read of its property is (`members`).
    fn note_interface_field(&mut self, ty: &Type, name: &Ident) {
        if matches!(ty.peel(), Type::InterfaceRef { .. }) {
            self.externals.fields.insert(name.name.clone());
        }
    }
}

/// Whether the key `key` of an element access is a literal, which has no
/// effect: a string, a number or a template of no substitution.
fn is_literal_key(ast: &crate::ast::Ast, key: Node) -> bool {
    matches!(
        super::expressions::skip_parentheses(ast, key).kind(ast),
        SyntaxKind::StringLiteral
            | SyntaxKind::NumericLiteral
            | SyntaxKind::NoSubstitutionTemplateLiteral
    )
}

/// Whether a key of `ty` is a number: an element's index.
fn is_number_key(ty: &Type) -> bool {
    let number = |ty: &Type| {
        matches!(
            ty.peel(),
            Type::Number
                | Type::NumberLiteral(_)
                | Type::NumberEnum { .. }
                | Type::Never
                // The placeholder of what an error covers (INT-026).
                | Type::Error
        )
    };
    match ty.peel() {
        Type::Union(members) => members.iter().all(number),
        other => number(other),
    }
}

/// Whether a key of `ty` is a string: a property's name as it is.
fn is_string_key(ty: &Type) -> bool {
    let string = |ty: &Type| {
        matches!(
            ty.peel(),
            Type::String
                | Type::StringLiteral(_)
                | Type::TemplateLiteral { .. }
                | Type::StringEnum { .. }
        )
    };
    match ty.peel() {
        Type::Union(members) => members.iter().all(string),
        other => string(other),
    }
}

/// How an element of a value is read and written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Indexing {
    /// By its index: an array, a tuple, a string, a regex match array.
    ByElement,
    /// By the name its key converts to: a value of an object type (read by
    /// name at run time, an index signature's key or a property a key that
    /// is no literal names), or of the script's interface whose index
    /// signature the checker read the element through.
    ByName,
}

/// How a value of `ty` is read and written by an element, if it is.
pub(super) fn indexing(ty: &Type) -> Option<Indexing> {
    if ty.is_regexp_match_array() {
        return Some(Indexing::ByElement);
    }
    match ty.peel() {
        Type::Array(_) | Type::Tuple(_) | Type::Uint8Array => Some(Indexing::ByElement),
        Type::Object { .. } => Some(Indexing::ByName),
        Type::InterfaceRef { .. } => Some(Indexing::ByName),
        _ if ty.is_string_shaped() => Some(Indexing::ByElement),
        _ => None,
    }
}

/// Whether `ty` is an object type that declares the property `name` or
/// reads it through an index signature.
fn object_declares(ty: &Type, name: &str) -> bool {
    match ty.peel() {
        Type::Object {
            fields,
            index,
            more_indexes,
        } => fields.contains_key(name) || index.is_some() || !more_indexes.is_empty(),
        _ => false,
    }
}

/// `ty` without the labels of its aliases and its read-only view: an
/// intersection as it is (`Type::peel` reads a branded primitive as its
/// primitive).
fn unlabeled(ty: &Type) -> &Type {
    let mut ty = ty;
    while let Type::Alias { ty: inner, .. } | Type::Readonly(inner) = ty {
        ty = inner;
    }
    ty
}

/// The array index the property name `name` is, as JavaScript reads an
/// element by it: the canonical name of an integer from 0 below 2^32 - 1
/// (`"0"`, `"12"`; not `"1.5"`, `"01"`, `"NaN"` or `"Infinity"`).
pub(super) fn array_index(name: &str) -> Option<f64> {
    let index: u32 = name.parse().ok()?;
    (index < u32::MAX && index.to_string() == name).then_some(f64::from(index))
}
