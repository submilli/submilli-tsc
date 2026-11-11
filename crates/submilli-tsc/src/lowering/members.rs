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
//! A read has the type its declaration gives it; one the checker typed
//! otherwise (a narrowing) is outside the subset, as a narrowed read of a
//! script's binding is (D-157).

use submilli_tsc_contract::typed_ast::{TypedChainPart, TypedExprKind};
use submilli_tsc_contract::{
    Dispatch, PropertySig, Type, TypeKind, TypeSymbol, ValueKind, ValueSymbol,
};

use super::declared::{InterfaceMember, MemberKind};
use super::script::{Lowerer, Step};
use crate::prelude::{Node, SymbolId, SyntaxKind, TypeFlags, is_entity_name_expression};
use crate::sources::text_of;

impl Lowerer<'_, '_> {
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
        let Some(value) = self.declared_value(node, symbol)? else {
            return Err(self.refuse_reference(node));
        };
        let (ValueKind::Let { ty, .. } | ValueKind::Const { ty, .. }) = &value.kind else {
            return Err(self.refuse_reference(node));
        };
        let ty = self.declared_read_type(node, symbol, ty)?;
        self.global_reference(value, node, ty)
    }

    /// The `GlobalRef` of the value `value` of the global scope, named by
    /// `name`, with its type `ty`.
    fn global_reference(
        &mut self,
        value: &ValueSymbol,
        name: Node,
        ty: Type,
    ) -> Step<(TypedExprKind, Type)> {
        let name = self.ident(name)?;
        // The declaration's name, which the script may not spell.
        self.charge_text(value.mangled_name.as_str(), name.span)?;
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
            return Err(self.refuse_kind(node));
        };
        if node.question_dot_token(ast).is_some() {
            return self.lower_constraint_chain(node, member);
        }
        if let Some(value) = self.declared_value(node, member)? {
            // A member of a namespace or of a package's namespace binding
            // is named: its left side has no value and no effect.
            let (true, ValueKind::Let { ty, .. } | ValueKind::Const { ty, .. }) =
                (is_entity_name_expression(ast, left), &value.kind)
            else {
                return Err(self.refuse_member(node, "the reference to"));
            };
            let ty = self.declared_read_type(node, member, ty)?;
            return self.global_reference(value, name, ty);
        }
        match self.interface_member(node, member)? {
            Some(InterfaceMember {
                owner,
                kind: MemberKind::Property(property),
            }) => self.lower_interface_property(node, member, owner, property),
            // A method is called, not read (INT-006 lowers a bound method).
            Some(InterfaceMember {
                kind: MemberKind::Method(..),
                ..
            }) => Err(self.refuse_member(node, "the method")),
            // An intrinsic (`JSON.parse`) is named by a call, not read.
            None if self.intrinsic(member).is_some() => {
                Err(self.refuse_member(node, "the reference to"))
            }
            // A member of the script's own types (INT-006).
            None => Err(self.refuse_kind(node)),
        }
    }

    /// The read `node` (`a.p`) of the property `property`, the member
    /// `member`, of the interface `owner` of the global scope, by the
    /// interface's dispatch (see the module documentation).
    fn lower_interface_property(
        &mut self,
        node: Node,
        member: SymbolId,
        owner: &TypeSymbol,
        property: &PropertySig,
    ) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        // A defence: a member's owner is an interface (`declared`).
        let Some(read) = PropertyRead::of(owner) else {
            return Err(self.refuse_kind(node));
        };
        let (receiver, _) = self.lower_receiver(node.expression(ast))?;
        let ty = self.declared_read_type(node, member, &property.ty)?;
        let name = self.ident(node.name(ast))?;
        let kind = match read {
            PropertyRead::Getter | PropertyRead::Constant => {
                // The interface's name, which the script may not spell.
                self.charge_text(owner.mangled_name.as_str(), name.span)?;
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
        };
        Ok((kind, ty))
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
    /// equals for the same reason. Any other `?.` is INT-006's.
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
        let property = match self.interface_member(node, member)? {
            Some(InterfaceMember {
                owner,
                kind: MemberKind::Property(property),
            }) => Some((owner, property)),
            _ => None,
        };
        let (Some(parameter), Some((owner, property))) = (parameter, property) else {
            return Err(self.refuse(node, "an optional chain"));
        };
        let read = PropertyRead::of(owner);
        if read == Some(PropertyRead::Constant) {
            return self.lower_interface_property(node, member, owner, property);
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
        let result_ty = self.declared_read_type(node, member, &property.ty)?;
        let name = self.ident(node.name(ast))?;
        let span = name.span;
        // Kept by the parts.
        self.charge_copy(&refined, span)?;
        self.charge_copy(&result_ty, span)?;
        let read = match read {
            Some(PropertyRead::Getter) => {
                // The interface's name, which the script may not spell.
                self.charge_text(owner.mangled_name.as_str(), span)?;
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

    /// The type of the read `node` of `symbol`, which the checker
    /// recorded, where the declaration of what it reads gives `declared`.
    /// A read the checker typed otherwise than the symbol is narrowed, and
    /// outside the subset (D-157). One it typed as the symbol, where the
    /// lowering of that type is not the declaration's, has a declared
    /// type the lowering does not express yet (INT-005): a type alias,
    /// which the checker resolves, or a form the rendered declaration
    /// does not keep (a refinement, a read-only view of a primitive,
    /// `-0`).
    fn declared_read_type(&mut self, node: Node, symbol: SymbolId, declared: &Type) -> Step<Type> {
        let ty = self.recorded_type(node)?;
        if ty == *declared {
            return Ok(ty);
        }
        let recorded = self
            .checker
            .typed_facts()
            .expression(node)
            .map(|facts| facts.ty);
        let declared_by_checker = self.checker.get_type_of_symbol(symbol);
        if recorded == Some(declared_by_checker) {
            let construct = self.declared_type_phrase(node, declared);
            return Err(self.refuse(node, &construct));
        }
        let text = self.source_text(node);
        // The checker's own text of the two types, which it shortens.
        let note = format!(
            "the type checker narrows `{text}` to `{}` here; it is declared `{}`",
            self.recorded_text(node),
            self.type_text(declared_by_checker)
        );
        Err(self.refuse_with_note(node, &format!("the narrowing of `{text}`"), note))
    }

    /// The STC0025 phrase of the read or call `node` whose declaration
    /// gives the type `declared`, which is not the lowering of the
    /// checker's: "the type alias `<name>`", or "the declared type of
    /// `<node>`".
    pub(super) fn declared_type_phrase(&self, node: Node, declared: &Type) -> String {
        alias_phrase(declared)
            .unwrap_or_else(|| format!("the declared type of `{}`", self.source_text(node)))
    }

    /// The source text of `node`, from its first token, shortened
    /// ([`shortened`]) for a message.
    fn source_text(&self, node: Node) -> String {
        let text = crate::frontend::diagnosticwriter::FileLike::Source(self.root).text(self.ast);
        usize::try_from(self.token_start(node))
            .ok()
            .zip(usize::try_from(node.end(self.ast)).ok())
            .and_then(|(start, end)| text.get(start..end))
            .map(|text| shortened(&text_of(text)))
            .unwrap_or_default()
    }
}

/// The STC0025 phrase of the declared type `declared` when it is named by
/// a type alias: "the type alias `<name>`".
fn alias_phrase(declared: &Type) -> Option<String> {
    match declared {
        Type::Alias { name, .. } | Type::AliasRef { name, .. } => {
            Some(format!("the type alias `{}`", shortened(name)))
        }
        _ => None,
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
enum PropertyRead {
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
    fn of(interface: &TypeSymbol) -> Option<Self> {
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
