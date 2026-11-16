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
//! A read has the type the checker recorded. A read the flow walk
//! narrowed (its record's type is not the member's or element's it asked
//! the walk with, D-243) is INT-030's, as is a member of a union or of an
//! intersection. A compound assignment of a field or an element is
//! INT-020's; an optional chain INT-023's.

use submilli_front_end::typed_ast::{Intrinsic, TypedExprKind, TypedStmtKind};
use submilli_front_end::{ExprId, Ident, Type};

use super::declared::{InterfaceMember, MemberKind};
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
    /// or of a key that an interface's index signature reads by name.
    pub(super) fn lower_field_read(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        self.refuse_narrowed_access(node)?;
        let (receiver, receiver_ty) = self.lower_receiver(node.expression(ast))?;
        let by_name = match receiver_ty.peel() {
            Type::Object { .. } => true,
            Type::InterfaceRef { .. } => self.is_script_interface(&receiver_ty),
            _ => false,
        };
        if !by_name {
            return Err(self.refuse_kind(node));
        }
        let name = self.ident(node.name(ast))?;
        self.note_interface_field(&receiver_ty, &name);
        let ty = self.recorded_type(node)?;
        Ok((TypedExprKind::FieldAccess { receiver, name }, ty))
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
        self.refuse_narrowed_access(node)?;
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
        let ty = self.recorded_type(node)?;
        self.interface_property_read(node, owner, ty)
    }

    /// The element access `node` (`a[i]`).
    pub(super) fn lower_element_access(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        if node.question_dot_token(ast).is_some() {
            return Err(self.refuse_syntax(node, "an optional chain"));
        }
        self.refuse_narrowed_access(node)?;
        // A member of an enum named by a literal key (`E["a-b"]`), which
        // has no effect.
        let member = self
            .checker
            .typed_facts()
            .expression(node)
            .and_then(|facts| facts.symbol)
            .filter(|member| {
                is_literal_key(ast, node.argument_expression(ast))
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
        let (receiver, receiver_ty) = self.lower_receiver(node.expression(ast))?;
        let ty = self.recorded_type(node)?;
        match self.element_target(node, &receiver_ty)? {
            Some(Target::Field(name)) => Ok((TypedExprKind::FieldAccess { receiver, name }, ty)),
            Some(Target::Element(index)) => {
                Ok((TypedExprKind::IndexAccess { receiver, index }, ty))
            }
            None => Err(self.refuse_kind(node)),
        }
    }

    /// What the element access `node` of a value of `receiver_ty` reads or
    /// writes, decided by what the checker resolved its key to:
    ///
    /// - a property the receiver's own type declares (of an object type,
    ///   or of an interface the script declares), by a literal key: that
    ///   property's field (the key has no effect);
    /// - such a property of an object type by a key that is no literal
    ///   (`o[k]`, `k` of a literal type), or a key the checker read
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
    /// INT-030's with the members.
    fn element_target(&mut self, node: Node, receiver_ty: &Type) -> Step<Option<Target>> {
        let ast = self.ast;
        let key = node.argument_expression(ast);
        let member = self
            .checker
            .typed_facts()
            .expression(node)
            .and_then(|facts| facts.symbol);
        let literal = is_literal_key(ast, key);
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
                // A property of the script's interface by a key that is no
                // literal waits with the interfaces' members (INT-030).
                if !matches!(receiver_ty.peel(), Type::Object { .. }) {
                    return Ok(None);
                }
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
        // template `${number}`, which names a property by its text) is
        // read by name in JavaScript, which an array's element is not:
        // INT-030's.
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
                }) if owner.mangled_name.as_str().starts_with(
                    submilli_front_end::mangle::package_symbol(self.package_name(), "").as_str()
                )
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
        match node.kind(ast) {
            SyntaxKind::PropertyAccessExpression => {
                let (receiver, receiver_ty) = self.lower_receiver(node.expression(ast))?;
                // A property the checker resolved, or a key an index
                // signature reads by name; any other is the pin's error
                // (TS2339 at the name), which covers it.
                let member = self
                    .checker
                    .typed_facts()
                    .expression(node)
                    .and_then(|facts| facts.symbol);
                let name = self.ident(node.name(ast))?;
                // A property of the receiver's own type (not one every
                // value has, `o.toString`: INT-030's), as an element access
                // writes one.
                let writable = match member {
                    Some(member) => self.is_own_field(&receiver_ty, member, &name.name),
                    None => self.has_index_signature(node.expression(ast)),
                };
                if !self.is_field_receiver(&receiver_ty) || !writable {
                    return Err(self.refuse_written(node));
                }
                self.note_interface_field(&receiver_ty, &name);
                Ok(Written::Field { receiver, name })
            }
            SyntaxKind::ElementAccessExpression => {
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
                    None => Err(self.refuse_written(node)),
                }
            }
            _ => Err(self.refuse_syntax_kind(node)),
        }
    }

    /// Whether a field is written by name on a value of `ty`: an object
    /// type, or an interface the script declares (whose values are its
    /// objects, read by a vtable's field).
    fn is_field_receiver(&self, ty: &Type) -> bool {
        match ty.peel() {
            Type::Object { .. } => true,
            Type::InterfaceRef { .. } => self.is_script_interface(ty),
            _ => false,
        }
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

    /// Refuses the read `node` of a property or an element that the flow
    /// walk narrowed: the checker's type of the read is not the type of
    /// the member or element it asked the walk with, or, for an element
    /// whose key names a property, the walk narrowed that property's read
    /// inside the indexed access (INT-030 lowers the narrowing of such a
    /// path; D-243).
    fn refuse_narrowed_access(&mut self, node: Node) -> Step<()> {
        let Some(facts) = self.checker.typed_facts().expression(node).copied() else {
            return Err(self.refuse_kind(node));
        };
        let text = self.source_text(node);
        if facts.narrowed_inside {
            let note = format!(
                "the type checker narrows `{text}` to `{}` here",
                self.recorded_text(node)
            );
            return Err(self.refuse_with_note(node, &format!("the narrowing of `{text}`"), note));
        }
        let Some(declared) = facts.declared.filter(|declared| *declared != facts.ty) else {
            return Ok(());
        };
        let note = format!(
            "the type checker narrows `{text}` to `{}` here; it is declared `{}`",
            self.recorded_text(node),
            self.type_text(declared)
        );
        Err(self.refuse_with_note(node, &format!("the narrowing of `{text}`"), note))
    }
}

/// Whether the key `key` of an element access is a literal, which has no
/// effect: a string, a number or a template of no substitution.
fn is_literal_key(ast: &crate::ast::Ast, key: Node) -> bool {
    matches!(
        key.kind(ast),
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
        Type::Array(_) | Type::Tuple(_) => Some(Indexing::ByElement),
        Type::Object { .. } => Some(Indexing::ByName),
        Type::InterfaceRef { .. } => Some(Indexing::ByName),
        _ if ty.is_string_shaped() => Some(Indexing::ByElement),
        _ => None,
    }
}
