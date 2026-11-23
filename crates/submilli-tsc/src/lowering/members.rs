//! Reads of the global scope (INT-014, D-177): a value of a package or of
//! one of its namespaces (`console`, `NaN`, `Math.PI`) is a `GlobalRef` of
//! its mangled name, and a property of an interface of the global scope a
//! read by the interface's dispatch ([`PropertyRead`]):
//!
//! - `Dispatch::Direct` (`s.length`): an `InterfacePropertyAccess` with
//!   the interface that declares the property, which names the back end's
//!   getter;
//! - `Dispatch::Static` (`Number.MAX_SAFE_INTEGER`): the same node, with
//!   its receiver, whatever expression it is. (The back end at the pin
//!   reads the constant and does not evaluate the receiver: an upstream
//!   defect, row `static-property-receiver`.)
//! - `Dispatch::VTable` (an object of the interface's shape: a file's
//!   `Stat`): a `FieldAccess`, as the interface has no getter.
//!
//! A property read through a type parameter's bound reads the value as
//! its bound (`calls`, `lower_receiver`); with `?.` it is an
//! `OptionalChain` whose first part is the view through the bound
//! (`TypedChainPart::Constraint`), or, for a constant, the plain read,
//! which it equals (a bound holds no `null` or `undefined`).
//!
//! A read has the type the checker gives the member it reads (the
//! declaration's, at the receiver's type arguments). A read of a value
//! that the checker narrowed is the read behind a `Narrowed`, as a
//! narrowed read of a script's binding is (`narrowing`, INT-006), and so
//! is a narrowed property (INT-030).

use submilli_front_end::typed_ast::{TypedChainPart, TypedExprKind};
use submilli_front_end::{
    Dispatch, ExprId, Ident, MemberKey, Type, TypeKind, TypeSymbol, ValueKind, ValueSymbol, mangle,
};

use super::declared::{InterfaceMember, Kept, MemberKind, TypeDeclaration};
use super::script::{Lowerer, Step};
use submilli_front_end::narrowing::BindingId;
use submilli_front_end::types::{EnumValue, LiteralF64};

use crate::prelude::{
    Node, SignatureKind, SymbolFlags, SymbolId, SyntaxKind, TypeData, TypeFlags, TypeId,
    is_entity_name_expression,
};
use crate::sources::text_of;

/// Why a member read from a receiver is not one interface's own member
/// for every value of the receiver
/// ([`Lowerer::member_not_of_one_interface`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NotOneInterface {
    /// The receiver's type is a union whose members do not all have it
    /// from one interface.
    Union,
    /// More than one interface declares it (an intersection's member).
    Intersection,
    /// The receiver is no instance of the interface that declares it: an
    /// object type, a class or a tuple.
    ObjectType,
}

impl<'l> Lowerer<'l, '_> {
    /// A read of the name `node`, which resolved to `symbol`, a name the
    /// script does not declare: a `let` or `const` of the global scope. A
    /// function, a namespace and an intrinsic are named by a call or a
    /// member, not read as a value.
    pub(super) fn lower_global_reference(
        &mut self,
        node: Node,
        symbol: SymbolId,
    ) -> Step<(TypedExprKind, Type)> {
        // An intrinsic is the internal file's, which no declaration
        // stands behind.
        let Some(value) = self.declared_value(symbol) else {
            // An intrinsic read as a value (`assert`, INT-052).
            if let Some(intrinsic) = self.intrinsic(symbol) {
                let name = self.ident(node)?;
                return self.lower_intrinsic_value(node, name, intrinsic);
            }
            return Err(self.refuse_reference(node));
        };
        match &value.kind {
            ValueKind::Let { ty: declared, .. } | ValueKind::Const { ty: declared, .. } => {
                let name = self.ident(node)?;
                self.lower_value_read(node, name, symbol, value, declared)
            }
            // A function read as a value (`function_values`, INT-052).
            ValueKind::Function { .. } => {
                let name = self.ident(node)?;
                self.lower_function_value(node, name, value)
            }
        }
    }

    /// The read `node` of the `let` or `const` `value` of the global
    /// scope, declared of the type `declared`, which resolved to `symbol`
    /// and is named by `name`: a `GlobalRef` at the value's type, or,
    /// where the checker narrowed the read, the `Narrowed` around it
    /// (`narrowing`).
    pub(super) fn lower_value_read(
        &mut self,
        node: Node,
        name: submilli_front_end::Ident,
        symbol: SymbolId,
        value: &'l ValueSymbol,
        declared: &'l Type,
    ) -> Step<(TypedExprKind, Type)> {
        let recorded = self
            .checker
            .typed_facts()
            .expression(node)
            .map(|facts| facts.ty);
        let checked = self.checker.get_type_of_symbol(symbol);
        let narrowed = recorded.filter(|recorded| *recorded != checked);
        let ty = match narrowed {
            None => self.recorded_type(node)?,
            Some(_) => self.lower_type_at(checked, node)?,
        };
        let ty = self.value_type(node, declared, ty)?;
        let (read, ty) = self.global_reference(value, name, ty)?;
        let root = BindingId::Global(value.mangled_name.clone());
        self.narrowed_read(node, read, ty, narrowed, root)
    }

    /// The `GlobalRef` of the value `value` of the global scope, named by
    /// `name`, with its type `ty`.
    pub(super) fn global_reference(
        &mut self,
        value: &ValueSymbol,
        name: submilli_front_end::Ident,
        ty: Type,
    ) -> Step<(TypedExprKind, Type)> {
        self.externals.values.insert(value.mangled_name.clone());
        Ok((
            TypedExprKind::GlobalRef {
                mangled: value.mangled_name.clone(),
                name,
            },
            ty,
        ))
    }

    /// The STC0025 error of a name the lowering reads no value of.
    fn refuse_reference(&mut self, node: Node) -> super::script::Stop {
        let name = text_of(node.text(self.ast));
        self.refuse(node, &format!("the reference to `{name}`"))
    }

    /// The member of an interface that the member `member` of the value
    /// `left` is, where it is one interface's own for every value of the
    /// receiver (none: a member of the script's own object types); `Err`
    /// where the value decides it (`dispatch`, INT-030): a member that is
    /// not one interface's own for every value, but one the receiver's
    /// interface inherits from a base that is no interface.
    pub(super) fn member_of_one_interface(
        &mut self,
        left: Node,
        member: SymbolId,
    ) -> Result<Option<InterfaceMember<'l>>, NotOneInterface> {
        match self.member_not_of_one_interface(left, member) {
            None => Ok(self
                .interface_member(member)
                .or_else(|| self.receiver_entry_member(left, member))),
            Some(why) => match self.receiver_entry_member(left, member) {
                Some(found) => Ok(Some(found)),
                None => Err(why),
            },
        }
    }

    /// Whether the member read `node` (`a.b`) names a method of one
    /// interface for every value of its receiver: what a call of it calls
    /// (a read of it is the method read as a value, `function_values`). (A
    /// member of a namespace or of a package's binding is a value or a
    /// function, which no interface declares: the lookup finds none.)
    pub(super) fn names_interface_method(&mut self, node: Node) -> bool {
        let member = self
            .checker
            .typed_facts()
            .expression(node)
            .and_then(|facts| facts.symbol);
        let Some(member) = member else {
            return false;
        };
        matches!(
            self.member_of_one_interface(node.expression(self.ast), member),
            Ok(Some(InterfaceMember {
                kind: MemberKind::Method(..),
                ..
            }))
        )
    }

    /// A read of the member `node` (`a.b`), not called.
    pub(super) fn lower_property_access(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        let name = node.name(ast);
        let left = node.expression(ast);
        let member = self
            .checker
            .typed_facts()
            .expression(node)
            .and_then(|facts| facts.symbol);
        // A read through an index signature has no member. (The name's kind
        // is a defence: a private name is a class's, which the lowering
        // refuses at its declaration.)
        let Some(member) = member.filter(|_| name.kind(ast) == SyntaxKind::Identifier) else {
            // A member of a value the checker reads as `never` is none.
            if self.is_never(left) {
                return Err(self.refuse_of_never(node, left, "a member"));
            }
            if name.kind(ast) != SyntaxKind::Identifier {
                return Err(self.refuse_kind(node));
            }
            // A key an index signature reads by name (INT-019).
            return self.lower_field_read(node);
        };
        if node.question_dot_token(ast).is_some() {
            return self.lower_constraint_chain(node, member);
        }
        if self
            .checker
            .sym(member)
            .flags
            .intersects(SymbolFlags::ENUM_MEMBER)
        {
            let variant = self.ident(name)?;
            return self.lower_enum_member(node, member, variant);
        }
        // A member of a namespace or of a package's namespace binding is
        // named: its left side has no value, and no effect but that of the
        // operands of commas before the name (`(g(), Math).PI`, INT-054).
        // (A member of a value of the script whose type takes the
        // namespace's declarations, `m.abs` of a `m: Pick<typeof Math,
        // "abs">`, is the value's own field, read below.)
        let named = self.named_receiver(left);
        if let Some(value) = self.declared_value(member) {
            if let Some(named) = &named {
                let name = self.ident(name)?;
                return self.after_receiver_effects(node, &named.effects, |lowerer| {
                    match &value.kind {
                        ValueKind::Let { ty: declared, .. }
                        | ValueKind::Const { ty: declared, .. } => {
                            lowerer.lower_value_read(node, name, member, value, declared)
                        }
                        // A namespace's function read as a value (INT-052).
                        ValueKind::Function { .. } => {
                            lowerer.lower_function_value(node, name, value)
                        }
                    }
                });
            }
            if !is_entity_name_expression(ast, left) {
                return Err(self.refuse_member(node, "the reference to"));
            }
        }
        let found = match self.member_of_one_interface(left, member) {
            Ok(found) => found,
            // Decided by the value (`dispatch`).
            Err(why) => {
                return self.lower_narrowable_access(node, |lowerer, ty| {
                    lowerer.lower_read_by_value(node, why, ty)
                });
            }
        };
        match found {
            Some(InterfaceMember {
                owner,
                kind: MemberKind::Property(_),
            }) => self.lower_interface_property(node, owner),
            // A method of an interface dispatched through a vtable (the
            // script's, a caller's) read as a value: the function its object
            // holds, read by name as a property of one is (INT-052).
            Some(InterfaceMember {
                owner,
                kind: MemberKind::Method(MemberKey::Named(_), _),
            }) if PropertyRead::of(owner) == Some(PropertyRead::Field)
                && !mangle::is_builtin(&owner.mangled_name) =>
            {
                self.lower_interface_property(node, owner)
            }
            // Any other method read as a value (`function_values`, INT-052).
            Some(InterfaceMember {
                owner,
                kind: MemberKind::Method(MemberKey::Named(_), _),
            }) => {
                let ident = self.ident(name)?;
                self.lower_method_read(node, left, owner, ident)
            }
            // A defence: the member a name reads is a named one.
            Some(InterfaceMember {
                kind: MemberKind::Method(..),
                ..
            }) => Err(self.refuse_kind(node)),
            // An intrinsic read as a value (`JSON.parse`, INT-052), off the
            // intrinsics' object by its name; off a value of the script of
            // its type (`j.parse` of a `j: typeof JSON`), the value's own
            // field, below.
            None if let Some(intrinsic) = self.intrinsic(member)
                && let Some(named) = &named =>
            {
                let name = self.ident(name)?;
                self.after_receiver_effects(node, &named.effects, |lowerer| {
                    lowerer.lower_intrinsic_value(node, name, intrinsic)
                })
            }
            None if self.intrinsic(member).is_some() && !is_entity_name_expression(ast, left) => {
                Err(self.refuse_member(node, "the reference to"))
            }
            // A tuple's `length` is `Array`'s (INT-019).
            None if self.is_tuple_length(left) => self.lower_tuple_length(node),
            // A member of the script's own object types (INT-019).
            None => self.lower_field_read(node),
        }
    }

    /// The read `node` (`E.A`) of the member `member` of an enum, of the
    /// script or of the global scope: its value (`NumberEnumMember`,
    /// `StringEnumMember`), of the member's type. The enum is named: its
    /// left side has no value and no effect.
    /// (Read by an element access, `E["a-b"]`, its `variant` is the key's
    /// name, INT-019.)
    pub(super) fn lower_enum_member(
        &mut self,
        node: Node,
        member: SymbolId,
        variant: submilli_front_end::Ident,
    ) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        let enum_symbol = self.checker.sym(member).parent;
        // The enum is named (`E.A`, `(E).A`); a member read from a value
        // that holds the enum's object (`id(E).A`) evaluates it, which the
        // contract cannot (an enum has no value, row `enum-forms`).
        let left = super::expressions::skip_parentheses(ast, node.expression(ast));
        if enum_symbol.is_nil() || !self.names_symbol(left, enum_symbol) {
            return Err(self.refuse_kind(node));
        }
        let (entry, package) = match self.type_declaration(enum_symbol) {
            TypeDeclaration::Declared(entry, package) => (entry, package),
            // Its declaration's error is the root.
            TypeDeclaration::Script => return Err(self.refused_elsewhere()),
            TypeDeclaration::View(_) | TypeDeclaration::Unrendered => {
                return Err(self.refuse_kind(node));
            }
        };
        // A read of the enum of a `case` clause outside the clause, which may
        // run before its declaration (I-127, `switches`).
        self.check_clause_scope(node, enum_symbol, (left, Some(&variant.name)))?;
        // A function's read of a script's enum that a statement before the
        // enum's declaration runs (TypeScript's enum is a `var` until
        // then): its value alone does not say what the program does there.
        let current = self.current_function;
        let early = self.library.script().and_then(|script| {
            let script_type = script.of_entry(entry)?;
            script.statement_reading_early(script_type, current)
        });
        if let Some(statement) = early {
            let function = current
                .map(|function| crate::sources::text_of(function.name(ast).text(ast)))
                .unwrap_or_default();
            let construct = format!(
                "the enum member `{}.{}` read in `{function}` before the enum is declared",
                entry.name, variant.name
            );
            let note = format!(
                "`{}` runs `{function}` before `{}` is declared, where TypeScript's enum is still `undefined`; declare `{}` before that statement, or make it a `const enum`",
                shortened(&self.source_text(statement)),
                entry.name,
                entry.name
            );
            return Err(self.refuse_with_note(node, &construct, note));
        }
        // A closure's read of an enum of the script declared after it
        // (`closures`).
        self.read_enum_ahead(node, enum_symbol, &variant.name)?;
        // A defence: the checker resolved the member of this enum.
        let Some(value) = self.library.enum_value(entry, &variant.name) else {
            return Err(self.refuse_kind(node));
        };
        let ty = self.recorded_type(node)?;
        // A member of the global scope's enum is one the tree names
        // outside itself; the script's enums are declarations of the
        // tree, which the validator reads.
        if package != self.package_name() {
            self.externals.enum_members.insert(
                (entry.mangled_name.clone(), variant.name.clone()),
                value.clone(),
            );
        }
        let enum_mangled = entry.mangled_name.clone();
        let kind = match value {
            EnumValue::Number(number) => TypedExprKind::NumberEnumMember {
                enum_mangled,
                variant,
                value: number.0,
            },
            EnumValue::String(text) => TypedExprKind::StringEnumMember {
                enum_mangled,
                variant,
                value: text,
            },
        };
        Ok((kind, ty))
    }

    /// Whether the name or the qualified name `node` names `symbol`, through
    /// an import (not a value that holds what `symbol` declares, as a
    /// parameter of type `typeof E` does).
    fn names_symbol(&mut self, node: Node, symbol: SymbolId) -> bool {
        if !is_entity_name_expression(self.ast, node) {
            return false;
        }
        let named = self.checker.get_symbol_at_location(node, true);
        if named.is_nil() {
            return false;
        }
        let named = if self.checker.sym(named).flags.intersects(SymbolFlags::ALIAS) {
            self.checker.resolve_alias(named)
        } else {
            named
        };
        named == symbol
    }

    /// The read `node` (`a.p`) of a property of the interface `owner` of
    /// the global scope, by the interface's dispatch (see the module
    /// documentation); where the flow walk narrowed it, the `Narrowed`
    /// around it (`narrowing`).
    fn lower_interface_property(
        &mut self,
        node: Node,
        owner: &'l TypeSymbol,
    ) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        // A field of an interface dispatched through a vtable (the
        // script's) that a primitive is a value of is decided by the value
        // (`dispatch`, D-234).
        if PropertyRead::of(owner) == Some(PropertyRead::Field) {
            let name = self.ident(node.name(ast))?;
            match self.field_read_groups(node.expression(ast), &name.name) {
                super::dispatch::FieldRead::ByValue(groups) => {
                    return self.lower_narrowable_access(node, move |lowerer, ty| {
                        lowerer.read_by_groups(node, node.expression(ast), name, groups, ty)
                    });
                }
                super::dispatch::FieldRead::Unread => {
                    return Err(self.refuse_unread_field(node));
                }
                super::dispatch::FieldRead::Plain => {}
            }
        }
        self.lower_narrowable_access(node, |lowerer, ty| {
            let ty = lowerer.access_type(node, ty)?;
            lowerer.interface_property_read(node, owner, ty)
        })
    }

    /// The read `node` (`a.p`) of a property of the interface `owner` of
    /// the global scope, by the interface's dispatch, of the type `ty`.
    pub(super) fn interface_property_read(
        &mut self,
        node: Node,
        owner: &TypeSymbol,
        ty: Type,
    ) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        // A defence: a member's owner is an interface (`declared`).
        if PropertyRead::of(owner).is_none() {
            return Err(self.refuse_kind(node));
        }
        let (receiver, _) = self.lower_receiver(node.expression(ast))?;
        let name = self.ident(node.name(ast))?;
        let Some(kind) = self.interface_property_of(receiver, owner, name) else {
            return Err(self.refuse_kind(node));
        };
        Ok((kind, ty))
    }

    /// The read of the property `name` of the lowered value `receiver`
    /// that the interface `owner` of the global scope declares, as the
    /// interface is read (`PropertyRead`: a getter, a constant or a
    /// field); `None` where `owner` is no interface.
    pub(super) fn interface_property_of(
        &mut self,
        receiver: ExprId,
        owner: &TypeSymbol,
        name: Ident,
    ) -> Option<TypedExprKind> {
        let read = PropertyRead::of(owner)?;
        Some(match read {
            PropertyRead::Getter | PropertyRead::Constant => {
                let key = (owner.mangled_name.clone(), name.name.clone());
                if read == PropertyRead::Constant {
                    self.externals.constants.insert(key);
                } else {
                    self.externals.properties.insert(key);
                }
                TypedExprKind::InterfacePropertyAccess {
                    receiver,
                    iface: owner.mangled_name.clone(),
                    name,
                }
            }
            PropertyRead::Field => {
                self.externals.fields.insert(name.name.clone());
                TypedExprKind::FieldAccess { receiver, name }
            }
        })
    }

    /// The member `member` of the entry of the interface the value
    /// `receiver` is an instance of (no union), where the entry holds a
    /// member of its name: a member the interface inherits from a base
    /// that is no interface (an alias of an object type, `Pick<A, "x">`,
    /// an intersection), whose declaration is no interface's but which
    /// the entry holds, as it holds every member TypeScript resolves
    /// (CD-005).
    pub(super) fn receiver_entry_member(
        &mut self,
        receiver: Node,
        member: SymbolId,
    ) -> Option<InterfaceMember<'l>> {
        let receiver_ty = self
            .checker
            .typed_facts()
            .expression(receiver)
            .map(|facts| facts.ty)?;
        let apparent = self.checker.get_apparent_type_exported(receiver_ty);
        let owner = self.interface_entry_of(apparent)?;
        let name = text_of(self.ast.names.text(&self.checker.sym(member).name));
        let TypeKind::Interface {
            methods,
            properties,
            ..
        } = &owner.kind
        else {
            return None;
        };
        let kind = match (properties.get(&name), methods.get_key_value(&name)) {
            (Some(property), _) => MemberKind::Property(property),
            (None, Some((name, sig))) => MemberKind::Method(MemberKey::Named(name), sig),
            (None, None) => return None,
        };
        Some(InterfaceMember { owner, kind })
    }

    /// Whether the member `member` read from the value `receiver` is one
    /// interface's own member for every value TypeScript lets the
    /// receiver hold (`None`), or why not: each type the receiver may be
    /// (each member of a union of its apparent type) is an instance of
    /// the interface of the global scope that declares the member there
    /// (or the member is `Object`'s, which every value has), by
    /// TypeScript's base types ([`Self::is_instance_of`]: a tuple is an
    /// `Array`). A member of an object type that only names an
    /// interface's members (`Pick<String, "length">`, an intersection with
    /// an interface) or of a class is the object's own, and a member that
    /// more than one interface declares (an intersection's) is none's
    /// alone: what
    /// TypeScript reads there is decided by the value, and `dispatch` lowers
    /// it. A member that no interface declares is the caller's to refuse.
    pub(super) fn member_not_of_one_interface(
        &mut self,
        receiver: Node,
        member: SymbolId,
    ) -> Option<NotOneInterface> {
        // A defence: the check records the type of every receiver.
        let Some(receiver_ty) = self
            .checker
            .typed_facts()
            .expression(receiver)
            .map(|facts| facts.ty)
        else {
            return Some(NotOneInterface::ObjectType);
        };
        let apparent = self.checker.get_apparent_type_exported(receiver_ty);
        let TypeData::Union(union) = &self.checker.ty(apparent).data else {
            if self.is_member_of_several_interfaces(member) {
                return Some(NotOneInterface::Intersection);
            }
            let found = self.interface_member(member)?;
            if self.is_instance_of(apparent, found.owner) {
                return None;
            }
            // A member of an intersection (`b.length` of a branded string,
            // `string & { brand: "id" }`; `x.length` of a `string[] & {
            // extra: number }`, its array part's) is the intersection's, not
            // an object type's.
            let intersection = matches!(
                &self.checker.ty(receiver_ty).data,
                TypeData::Intersection(_)
            );
            return Some(if intersection {
                NotOneInterface::Intersection
            } else {
                NotOneInterface::ObjectType
            });
        };
        let constituents: Vec<TypeId> = union.union_or_intersection.types.to_vec();
        let name = text_of(self.ast.names.text(&self.checker.sym(member).name));
        let mut owner: Option<&'l TypeSymbol> = None;
        for constituent in constituents {
            let apparent = self.checker.get_apparent_type_exported(constituent);
            let property = self.checker.get_property_of_type_exported(apparent, &name);
            // A defence: a member that a type of the union lacks
            // (`undefined`'s) passes the check only under an optional
            // chain, which is refused before this (and a nil symbol must
            // not reach the checker's symbol table).
            if property.is_nil() {
                return Some(NotOneInterface::Union);
            }
            let Some(found) = self.interface_member(property) else {
                return Some(NotOneInterface::Union);
            };
            if !self.is_instance_of(apparent, found.owner) {
                return Some(NotOneInterface::Union);
            }
            match owner {
                None => owner = Some(found.owner),
                Some(first) if first.mangled_name == found.owner.mangled_name => {}
                Some(_) => return Some(NotOneInterface::Union),
            }
        }
        None
    }

    /// Whether `apparent`, the checker's apparent type of a receiver (no
    /// union), is an instance of the interface `owner` of the global
    /// scope, whose member it reads: the interface itself, the read-only
    /// view of the prelude's collection `owner` is, or a type whose base
    /// types (TypeScript's: an interface's `extends`, a tuple's `Array`)
    /// lead to one of them; any value has the members of the prelude's
    /// `Object`. The base types are finite, and each is looked at once.
    pub(super) fn is_instance_of(&mut self, apparent: TypeId, owner: &TypeSymbol) -> bool {
        if owner.mangled_name == submilli_front_end::mangle::prelude("Object") {
            return true;
        }
        // A type that is called or constructed has the members of the
        // prelude's `Function` (TypeScript's `getPropertyOfType` reads them
        // from the global `Function` type for a type with a call or a
        // construct signature; INT-053).
        if owner.mangled_name == submilli_front_end::mangle::prelude("Function")
            && self.is_callable_type(apparent)
        {
            return true;
        }
        let mut pending = vec![apparent];
        let mut seen: rustc_hash::FxHashSet<TypeId> = rustc_hash::FxHashSet::default();
        while let Some(t) = pending.pop() {
            // A reference is an instance of its target.
            let t = match &self.checker.ty(t).data {
                TypeData::TypeReference(reference) => reference.object.target,
                _ => t,
            };
            if !seen.insert(t) {
                continue;
            }
            if self.declares(t, owner) {
                return true;
            }
            pending.extend(self.checker.get_base_types(t));
        }
        false
    }

    /// Whether the checker's type `t` has a call or a construct signature.
    fn is_callable_type(&mut self, t: TypeId) -> bool {
        !self
            .checker
            .get_signatures_of_type(t, SignatureKind::CALL)
            .is_empty()
            || !self
                .checker
                .get_signatures_of_type(t, SignatureKind::CONSTRUCT)
                .is_empty()
    }

    /// Whether `t` is declared as the interface `owner`, or as the
    /// read-only view of the prelude's collection `owner` is.
    fn declares(&mut self, t: TypeId, owner: &TypeSymbol) -> bool {
        let symbol = self.checker.ty(t).symbol;
        if symbol.is_nil() {
            return false;
        }
        let viewed = |lowerer: &Self, collection: &str| {
            lowerer
                .library
                .prelude_type(collection)
                .is_some_and(|viewed| viewed.mangled_name == owner.mangled_name)
        };
        match self.type_declaration(symbol) {
            // The prelude's alias of a read-only view (`ReadonlyMap`),
            // which the internal file declares as an interface, is its
            // collection's.
            TypeDeclaration::Declared(entry, package) => {
                entry.mangled_name == owner.mangled_name
                    || (package == submilli_front_end::mangle::PRELUDE_PACKAGE
                        && crate::global_scope::viewed_collection(&entry.name)
                            .is_some_and(|collection| viewed(self, collection)))
            }
            TypeDeclaration::View(collection) => viewed(self, collection),
            TypeDeclaration::Script | TypeDeclaration::Unrendered => false,
        }
    }

    /// The refusal of `node`, a member that is not one interface's own
    /// for every value of the receiver (or a call of one, see
    /// [`Self::member_not_of_one_interface`]) that `dispatch` finds no
    /// reading of.
    pub(super) fn refuse_member_not_of_one_interface(
        &mut self,
        node: Node,
        why: NotOneInterface,
    ) -> super::script::Stop {
        let of = match why {
            NotOneInterface::Union => "a union of types",
            // A member of a branded primitive's other part that the
            // primitive value does not have, which no group reads (a
            // required brand's read, row `brand-member`, D-271; a call of
            // one is a call of `undefined`, INT-042, I-184, and its read
            // where its type holds `undefined` is that, INT-033, I-170).
            NotOneInterface::Intersection if self.is_branded_receiver(node) => {
                "a branded primitive's brand"
            }
            NotOneInterface::Intersection => "an intersection of types",
            NotOneInterface::ObjectType => "an object type",
        };
        let construct = format!("the member `{}` of {of}", self.source_text(node));
        self.refuse(node, &construct)
    }

    /// Whether the member or element access `node` reads, from a receiver
    /// of an intersection that holds a primitive (a branded primitive), a
    /// member the primitive does not have: one of the brand's (`x.a` of a
    /// `string & I`), not the primitive's own (`x.concat`).
    fn is_branded_receiver(&mut self, node: Node) -> bool {
        // (A part's view refused at a receiver, `part_view_type`, is no
        // access.)
        if !matches!(
            node.kind(self.ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        ) {
            return false;
        }
        let receiver = super::expressions::skip_parentheses(self.ast, node.expression(self.ast));
        let Some(receiver_ty) = self
            .checker
            .typed_facts()
            .expression(receiver)
            .map(|facts| facts.ty)
        else {
            return false;
        };
        let TypeData::Intersection(intersection) = &self.checker.ty(receiver_ty).data else {
            return false;
        };
        let primitives: Vec<TypeId> = intersection
            .union_or_intersection
            .types
            .iter()
            .copied()
            .filter(|part| {
                self.checker
                    .ty(*part)
                    .flags
                    .intersects(TypeFlags::PRIMITIVE)
            })
            .collect();
        if primitives.is_empty() {
            return false;
        }
        let Some(member) = self
            .checker
            .typed_facts()
            .expression(node)
            .and_then(|facts| facts.symbol)
        else {
            return true;
        };
        let name = text_of(self.ast.names.text(&self.checker.sym(member).name));
        primitives.into_iter().all(|primitive| {
            let apparent = self.checker.get_apparent_type_exported(primitive);
            self.checker
                .get_property_of_type_exported(apparent, &name)
                .is_nil()
        })
    }

    /// The STC0025 error of the member `node`: "`what` `a.b`".
    fn refuse_member(&mut self, node: Node, what: &str) -> super::script::Stop {
        let construct = format!("{what} `{}`", self.source_text(node));
        self.refuse(node, &construct)
    }

    /// `x?.p`, where `x` has the type of a type parameter and `p` is a
    /// property of an interface of the global scope that the parameter's
    /// bound has: an optional chain of the value, the view through the
    /// bound (`Constraint`), and the property read (of the interface's
    /// getter, or of the field of an interface dispatched through a
    /// vtable), which never short-circuits, as the bound holds no `null`
    /// or `undefined` (a bound that does is a union, outside the subset).
    /// A property of an interface of static dispatch is a constant, which
    /// no part of a chain reads (the contract's `InterfaceProperty` part
    /// names a getter): it is the plain read `x.p`, which the chain
    /// equals for the same reason. Any other `?.` is INT-023's.
    fn lower_constraint_chain(
        &mut self,
        node: Node,
        member: SymbolId,
    ) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        let left = super::expressions::skip_parentheses(ast, node.expression(ast));
        let parameter = self
            .checker
            .typed_facts()
            .expression(left)
            .map(|facts| facts.ty)
            .filter(|ty| {
                self.checker
                    .ty(*ty)
                    .flags
                    .intersects(TypeFlags::TYPE_PARAMETER)
            });
        // Only a chain through a bound is lowered.
        if parameter.is_none() {
            return Err(self.refuse(node, "an optional chain"));
        }
        // A member of a bound that is a union or an object type is decided
        // by the value, as any receiver's: inside a chain, INT-023's.
        if self.member_not_of_one_interface(left, member).is_some() {
            return Err(self.refuse(node, "an optional chain"));
        }
        let property = match self.interface_member(member) {
            Some(InterfaceMember {
                owner,
                kind: MemberKind::Property(_),
            }) => Some(owner),
            _ => None,
        };
        let (Some(parameter), Some(owner)) = (parameter, property) else {
            return Err(self.refuse(node, "an optional chain"));
        };
        let read = PropertyRead::of(owner);
        if read == Some(PropertyRead::Constant) {
            return self.lower_interface_property(node, owner);
        }
        let (base, base_ty) = self.lower_expression(left)?;
        // The contract counts each part of a chain as a level of the
        // tree below the one before it (`tree_height`'s `chain_parts`):
        // the chain's two parts are two levels below it, the deeper below
        // the base's, so the height the lowering bounds is the height the
        // contract defines.
        self.enter(node)?;
        let deeper = self.enter(node);
        if deeper.is_ok() {
            self.leave();
        }
        self.leave();
        deeper?;
        let refined = self.refined_by_bound(left, parameter, base_ty)?;
        let result_ty = self.declared_read_type(node, member)?;
        let name = self.ident(node.name(ast))?;
        let span = name.span;
        let read = match read {
            Some(PropertyRead::Getter) => {
                self.externals
                    .properties
                    .insert((owner.mangled_name.clone(), name.name.clone()));
                TypedChainPart::InterfaceProperty {
                    iface: owner.mangled_name.clone(),
                    name,
                    optional: false,
                    result_ty: result_ty.clone(),
                    span,
                }
            }
            Some(PropertyRead::Field) => {
                self.externals.fields.insert(name.name.clone());
                TypedChainPart::Field {
                    name,
                    optional: false,
                    result_ty: result_ty.clone(),
                    span,
                }
            }
            // A defence: a constant is the plain read above, and a
            // member's owner is an interface (`declared`).
            Some(PropertyRead::Constant) | None => return Err(self.refuse_kind(node)),
        };
        let parts = vec![
            TypedChainPart::Constraint {
                result_ty: refined,
                span,
            },
            read,
        ];
        Ok((TypedExprKind::OptionalChain { base, parts }, result_ty))
    }

    /// The type of the read `node` of the property `symbol` in an optional
    /// chain, which the checker recorded. A read the checker typed
    /// otherwise than the symbol is narrowed: the narrowing of an optional
    /// chain comes with the chains (INT-023).
    fn declared_read_type(&mut self, node: Node, symbol: SymbolId) -> Step<Type> {
        let recorded = self
            .checker
            .typed_facts()
            .expression(node)
            .map(|facts| facts.ty);
        let declared = self.checker.get_type_of_symbol(symbol);
        if recorded == Some(declared) {
            return self.recorded_type(node);
        }
        let text = self.source_text(node);
        // The checker's own text of the two types, which it shortens.
        let note = format!(
            "the type checker narrows `{text}` to `{}` here; it is declared `{}`",
            self.recorded_text(node),
            self.type_text(declared)
        );
        Err(self.refuse_with_note(node, &format!("the narrowing of `{text}`"), note))
    }

    /// The type of the value at `node` that a declaration types as
    /// `declared` and the checker as `recorded`: the checker's, but, where
    /// the declaration holds a refinement or a reference to an alias
    /// ([`Library::kept`](super::declared::Library)), the declaration's,
    /// with each refinement as the type it refines to. That is what the
    /// back end keeps the value as (a refinement of `unknown` to `number`
    /// is a number, a reference to an alias a reference), and a value of
    /// it is one of the type TypeScript reads the declaration as (the
    /// refinement's original, the alias's type). A form that is no type
    /// of the scope is refused as the type itself is where a declaration
    /// names it outside a refinement.
    pub(super) fn value_type(
        &mut self,
        node: Node,
        declared: &'l Type,
        recorded: Type,
    ) -> Step<Type> {
        match self.library.kept(declared) {
            Kept::AsChecked => Ok(recorded),
            Kept::AsDeclared(refined) => Ok(kept_form(refined)),
            Kept::Unsupplied(names) => Err(self.refuse_unsupplied_type(node, &names)),
            Kept::Error => Err(self.refuse(node, "the type `any`")),
            Kept::Unwritten => Err(self.refuse(
                node,
                "a value that its declaration keeps as a type no value has",
            )),
        }
    }

    /// The source text of `node`, from its first token, shortened
    /// ([`shortened`]) for a message.
    pub(super) fn source_text(&self, node: Node) -> String {
        let text = crate::frontend::diagnosticwriter::FileLike::Source(self.root).text(self.ast);
        usize::try_from(self.token_start(node))
            .ok()
            .zip(usize::try_from(node.end(self.ast)).ok())
            .and_then(|(start, end)| text.get(start..end))
            .map(|text| shortened(&text_of(text)))
            .unwrap_or_default()
    }
}

/// The most characters of a name or of source text a message quotes.
const MAX_QUOTED_CHARACTERS: usize = 80;

/// `text` as a message quotes it: whole, or its first
/// `MAX_QUOTED_CHARACTERS` characters and `…`. A declaration's name and a
/// member's text are as long as their author made them, and a message
/// repeats them at every refused use.
pub(super) fn shortened(text: &str) -> String {
    match text.char_indices().nth(MAX_QUOTED_CHARACTERS) {
        Some((end, _)) => {
            let mut short: String = text.get(..end).unwrap_or(text).to_string();
            short.push('…');
            short
        }
        None => text.to_string(),
    }
}

/// How the back end reads a property of an interface of the global scope
/// (upstream's `emit_interface_property` and `infer_field_access`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PropertyRead {
    /// Through a getter it names by the interface (`Dispatch::Direct`).
    Getter,
    /// As a constant it names by the interface, without evaluating the
    /// receiver (`Dispatch::Static`).
    Constant,
    /// As a field of the receiver, an object of the interface's shape
    /// (`Dispatch::VTable`).
    Field,
}

impl PropertyRead {
    /// The read of a property of `interface`; `None` for a type that is
    /// no interface.
    pub(super) fn of(interface: &TypeSymbol) -> Option<Self> {
        match &interface.kind {
            TypeKind::Interface { dispatch, .. } => Some(match dispatch {
                Dispatch::Direct => Self::Getter,
                Dispatch::Static => Self::Constant,
                Dispatch::VTable => Self::Field,
            }),
            TypeKind::NumberEnum { .. }
            | TypeKind::StringEnum { .. }
            | TypeKind::Alias { .. }
            | TypeKind::Class { .. } => None,
        }
    }
}

/// `ty` with each refinement in it as the type it refines to. The
/// recursion is as deep as the type, which has passed the type limits.
fn kept_form(ty: &Type) -> Type {
    match ty {
        Type::Refined { ty, .. } => kept_form(ty),
        other => submilli_front_end::type_size::map_children_infallible(other, kept_form),
    }
}
