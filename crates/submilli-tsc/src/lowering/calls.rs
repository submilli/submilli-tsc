//! Calls into the global scope and of the script's generic functions
//! (INT-014, D-177).
//!
//! What a call names was resolved by the checker; the callee's signature
//! is the declaration's (`declared`), which holds what the back end needs
//! and the checker cannot carry. A call lowers to the dispatch kind the
//! back end reads (`docs/runtime-contract.md` §2.6):
//!
//! - a function of a package or of one of its namespaces (`parseInt`,
//!   `Math.floor`, an imported `v4`): `Call` of its mangled name;
//! - a method of an interface of the global scope (`s.toUpperCase()`,
//!   `console.log(…)`), or a value of an interface with a call signature
//!   (`String(x)`, `Member::CallSignature`): `MethodCall` with the
//!   declaring interface, or `GenericMethodCall` when a parameter or the result sits
//!   in the back end's erased slot, whose arguments are boxed at the
//!   call: `unknown`, a union or a type parameter for a method of an
//!   interface of no type parameter (upstream's `infer_method_call`), and
//!   what the declaration types by a type parameter for a method of a
//!   generic interface (`xs.indexOf(x)` of an array; upstream's
//!   `infer_generic_method_call`);
//! - `assert`, `JSON.parse`, `JSON.stringify`: `IntrinsicCall`;
//! - a generic function of the script: `GenericCall` with the call's type
//!   arguments, each argument's `is_generic` (its parameter's declared
//!   type sits in the erased slot, `Type::lowers_to_erased_slot`) and the
//!   `return_cast` of a result that does.
//!
//! The arguments are one per parameter: an omitted one is its parameter's
//! default, spliced, and the ones a rest parameter takes are packed into
//! an array; the call's `authored_arguments` keep the written ones (a call
//! of a function's value passes the written ones alone where it leaves some
//! out, `passed_arguments`). A call's type and a rest parameter's element type are the checker's, of
//! the signature the call resolved to (INT-005): TypeScript's reading of
//! the declaration, at the receiver's type arguments.

use std::collections::BTreeMap;
use std::rc::Rc;

use submilli_front_end::type_size::check;
use submilli_front_end::typed_ast::{GenericArgument, Intrinsic, TypedArrayElement, TypedExprKind};
use submilli_front_end::types::{EnumValue, LiteralF64, TupleType};
use submilli_front_end::{
    DefaultValue, ExprId, GenericParameters, Ident, MangledName, Member, MemberKey, MethodOverload,
    MethodSig, Param, PredicateSubject, Type, TypeKind, TypePredicate, TypeSymbol, ValueKind,
    ValueSymbol, mangle,
};

use super::alias_roots::RefusedArgument;
use super::callees::ByType;
use super::declared::{
    InterfaceMember, MemberKind, ParameterFacts, RestParameter, TypeDeclaration,
    generic_result_is_erased, needs_box, result_is_erased,
};
use super::script::{GenericSignature, Lowerer, Step, Stop};
use super::spreads::{Callee, GenericDefaults, Packing, Width};
use super::structures::SignaturePredicate;
use super::templates::Argument;
use super::types::TypeLimit;
use super::validate::MethodKey;
use super::variadic_uses::TypeArgumentSite;
use crate::prelude::{
    ElementFlags, Node, ObjectFlags, SignatureId, SymbolFlags, SyntaxKind, TupleElementInfo,
    TypeData, TypeFlags, TypeId, is_entity_name_expression,
};
use crate::quoting::shortened;
use crate::sources::literal_text;
use crate::this_construct::{SubclassArguments, ThisArguments};

impl<'l> Lowerer<'l, '_> {
    /// The call `node` of the name `callee`, which resolved to `symbol`, a
    /// name the script does not declare.
    pub(super) fn lower_named_call(
        &mut self,
        node: Node,
        callee: Node,
        symbol: crate::prelude::SymbolId,
    ) -> Step<(TypedExprKind, Type)> {
        if let Some(intrinsic) = self.intrinsic(symbol) {
            return self.lower_intrinsic_call(node, intrinsic);
        }
        // A function a `case` clause declares, called outside it before its
        // clause is lowered (`switches`).
        self.check_clause_scope(callee, symbol, (callee, None))?;
        match self.declared_value(symbol) {
            Some(value) if matches!(value.kind, ValueKind::Function { .. }) => {
                self.lower_function_call(node, value)
            }
            // A value of the global scope that is called (`String(x)`).
            Some(_) => self.lower_value_call(node, callee),
            None if self.is_of_circular_import(callee, symbol) => Err(Stop::Covered),
            None if self.is_default_import(callee)
                || self.is_declared_by_a_rejected_form(symbol) =>
            {
                Err(self.refused_elsewhere())
            }
            None => {
                let name = literal_text(callee.text(self.ast));
                Err(self.refuse(callee, &format!("the reference to `{name}`")))
            }
        }
    }

    /// The call `node` of the member `callee` (`a.b(…)`).
    pub(super) fn lower_member_call(
        &mut self,
        node: Node,
        callee: Node,
    ) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        let left = callee.expression(ast);
        // A method of `import.meta` (CD-019): `import.meta` itself.
        if let Some(meta) = self.import_meta_receiver(left) {
            return Err(self.refuse_import_meta(meta));
        }
        // A private name (`o.#m()`), its declaring class's member
        // (`private_names`).
        if super::private_names::is_private_access(ast, callee) {
            return self.lower_private_call(node, callee);
        }
        // A method of a `this` narrowed to what is no subclass of its class
        // that the class does not declare, decided by the value's class
        // (`narrowed_this`, INT-065).
        if callee.kind(ast) == SyntaxKind::PropertyAccessExpression
            && callee.name(ast).kind(ast) == SyntaxKind::Identifier
        {
            let text = literal_text(callee.name(ast).text(ast));
            if let Some(groups) =
                self.narrowed_this_groups(callee, left, &text, super::narrowed_this::ThisUse::Call)?
            {
                return self.call_narrowed_this(node, callee, groups);
            }
        }
        // By a literal key too (`this["go"]()`), as by name; by a key of one
        // literal type that is no literal (`this[K]()`, I-434), run after
        // `this` is held (`held_key`; a keyed call's route holds it too,
        // `lower_keyed_member_call`).
        if callee.kind(ast) == SyntaxKind::ElementAccessExpression
            && let Some((name, key)) = self.member_key(callee)?
            && let Some(groups) = self.narrowed_this_groups(
                callee,
                left,
                &name.name,
                super::narrowed_this::ThisUse::Call,
            )?
        {
            let Some(key) = key else {
                return self.call_narrowed_this(node, callee, groups);
            };
            self.held_key(left, key);
            let call = self.call_narrowed_this(node, callee, groups);
            // A call that held no receiver would skip the key: a defence.
            let left_behind = self.drop_held_key();
            return match call {
                Ok(_) if left_behind => Err(self.refuse_kind(key)),
                call => call,
            };
        }
        let member = self.expression_facts(callee).and_then(|facts| facts.symbol);
        let Some(member) = member else {
            // A member of a value the checker reads as `never` is none.
            if self.is_never(left) {
                return Err(self.refuse_of_never(node, left, "a member"));
            }
            // A member no property declares, which the checker read
            // through the value's index signature (`r.k()` of a
            // `Record<string, () => number>`), is the field's function,
            // called as the dispatch calls it (`reading_without_property`,
            // INT-030), or refused by name there.
            return self.lower_call_by_value(node, callee, None);
        };
        // A member of a namespace or of a package's namespace binding is
        // named, not read: its left side has no value and no effect. A
        // member of a value of the script whose type takes their
        // declarations (`m.abs(1)` of a `m: Pick<typeof Math, "abs">`, a
        // `j: typeof JSON`) is the value's own field, called below (INT-052).
        // Named inside parentheses or after commas too (`(Math).floor(x)`,
        // `(g(), Math).floor(x)`): after the commas' operands (INT-054).
        // (A key of one literal type that is no literal runs after their
        // operands, where the member is named: `Math[k](-2)`, I-270,
        // `lower_keyed_member_call`.)
        let named = self.named_receiver(left);
        if let Some(intrinsic) = self.intrinsic(member) {
            if let Some(named) = named {
                let mut effects = named.effects;
                effects.extend(self.take_held_key(left));
                return self.after_receiver_effects(node, &effects, |lowerer| {
                    lowerer.lower_intrinsic_call(node, intrinsic)
                });
            }
            if !is_entity_name_expression(ast, left) {
                return Err(self.refuse_namespace_receiver(node, member));
            }
        }
        if let Some(value) = self.declared_value(member) {
            if let Some(named) = &named {
                return match value.kind {
                    ValueKind::Function { .. } => {
                        let mut effects = named.effects.clone();
                        effects.extend(self.take_held_key(left));
                        self.after_receiver_effects(node, &effects, |lowerer| {
                            lowerer.lower_function_call(node, value)
                        })
                    }
                    // A value called as the function it holds: its read
                    // (`lower_property_access`) has the operands.
                    _ => self.lower_value_call(node, callee),
                };
            }
            if !is_entity_name_expression(ast, left) {
                return Err(self.refuse_namespace_receiver(node, member));
            }
        }
        // A method of a class, of the script or of the global scope
        // (`classes`, INT-024); a property that holds a function is called
        // as the value it reads, below.
        if let Some(class_member) = self.class_member_at(callee, left, member)?
            && let Some(call) = self.lower_class_member_call(node, callee, class_member)
        {
            return call;
        }
        let found = match self.member_of_one_interface(left, member) {
            Ok(found) => found,
            // Decided by the value (`dispatch`).
            Err(why) => return self.lower_call_by_value(node, callee, Some(why)),
        };
        match found {
            // A method of an interface dispatched through a vtable (the
            // script's) that a primitive is a value of is decided by the
            // value (`dispatch`, D-234).
            Some(InterfaceMember { owner, .. })
                if matches!(
                    &owner.kind,
                    TypeKind::Interface {
                        dispatch: submilli_front_end::Dispatch::VTable,
                        ..
                    }
                ) && self.holds_primitive_values(left, callee) =>
            {
                self.lower_call_by_value(node, callee, None)
            }
            Some(InterfaceMember {
                owner,
                kind: MemberKind::Method(key, sig),
            }) => {
                // `BigInt.fromString`, which the prelude declares as a
                // method since SUB-2202 for front ends to read, is the back
                // end's intrinsic (upstream's `Intrinsic::BigIntFromString`):
                // no host function has its name: its intrinsic (INT-020).
                if key == MemberKey::Named("fromString")
                    && owner.mangled_name == mangle::prelude("BigIntConstructor")
                {
                    return self.lower_big_int_from_string(node, left);
                }
                let method = Method {
                    owner,
                    key,
                    sig,
                    overload: None,
                    at: self.member_name(callee),
                };
                self.lower_method_call(node, left, &method)
            }
            // A property that holds a function (`dispatch`), as any
            // member of the script's own types.
            _ => self.lower_call_by_value(node, callee, None),
        }
    }

    /// The node that names the member the callee `callee` reads: a
    /// property access's name, or an element access's literal key
    /// (`s["toUpperCase"]`, INT-042; [`Self::names_member_by_key`]).
    pub(super) fn member_name(&self, callee: Node) -> Node {
        let ast = self.ast;
        if callee.kind(ast) == SyntaxKind::ElementAccessExpression {
            super::expressions::skip_parentheses(ast, callee.argument_expression(ast))
        } else {
            callee.name(ast)
        }
    }

    /// Whether the callee `callee` is an element access whose key is a
    /// string literal that names a property the checker resolved
    /// (`s["toUpperCase"]()`): called as its property access is, the key
    /// having no effect (INT-042, D-248). A key of a number, or a string
    /// that is an array index, names an element, and one that is no literal
    /// is evaluated (D-260): each is called as its value is read.
    pub(super) fn names_member_by_key(&self, callee: Node) -> bool {
        let ast = self.ast;
        let key = super::expressions::skip_parentheses(ast, callee.argument_expression(ast));
        let literal = matches!(
            key.kind(ast),
            SyntaxKind::StringLiteral | SyntaxKind::NoSubstitutionTemplateLiteral
        );
        // A key that is an array index names an element (a tuple's `"0"`,
        // which the checker resolves to a property), as the element read
        // takes it.
        literal
            && crate::element_keys::array_index(&literal_text(key.text(ast))).is_none()
            && self
                .expression_facts(callee)
                .is_some_and(|facts| facts.symbol.is_some())
    }

    /// Whether the callee `callee` is an element access by a key of one
    /// literal type that is no literal (`xs[k]` of a `k: "push"`, `Math[k]`
    /// of a `const k = "abs"`) that names a method the checker resolved, or
    /// a member of a name of the global scope (a namespace's function, an
    /// intrinsic, a built-in's static method): called as its property
    /// access is, the key evaluated after the receiver, as JavaScript
    /// evaluates it before it reads the member (I-270). A key that names an
    /// element, a class's member (`classes`) and any other member (a
    /// field's function, called as its value is read) are not.
    pub(super) fn names_member_by_key_name(&mut self, callee: Node) -> bool {
        let ast = self.ast;
        let key = super::expressions::skip_parentheses(ast, callee.argument_expression(ast));
        if crate::element_keys::is_literal_key(ast, key) || !self.is_key_of_one_literal(key) {
            return false;
        }
        let Some(member) = self.expression_facts(callee).and_then(|facts| facts.symbol) else {
            return false;
        };
        let name = literal_text(self.ast.names.text(&self.checker.sym(member).name));
        if crate::element_keys::array_index(&name).is_some() {
            return false;
        }
        let left = callee.expression(ast);
        // (A union's property is the checker's synthetic one, of each
        // member's method declarations: `c[k]()` of an `A | B`, review
        // round 1.)
        let symbol = self.checker.sym(member);
        let methods_only = !symbol.declarations.is_empty()
            && symbol.declarations.iter().all(|declaration| {
                matches!(
                    declaration.kind(ast),
                    SyntaxKind::MethodDeclaration | SyntaxKind::MethodSignature
                )
            });
        let is_method =
            symbol.flags.intersects(crate::prelude::SymbolFlags::METHOD) || methods_only;
        // Only a method the member's route calls by its name on the held
        // receiver (an interface's, a class's, the dispatch's groups): any
        // other (an object type's, called as the value its read reads)
        // reads the element by its key, which runs the key itself (review
        // round 2: the held key ran a second time).
        (is_method
            && (self.names_interface_method(callee)
                || self.is_class_method(callee)
                || self.groups_call_methods(callee)
                || self.groups_call_class_methods(callee)))
            // (A member of a narrowed `this` its class does not have, which
            // its groups call, `narrowed_this`, I-434.)
            || self.is_narrowed_this_lacking(left, &name)
            // (A method some values have and a field others hold, which the
            // dispatch holds by its name, I-211; of classes too, I-375.)
            || self.groups_call_methods_and_fields(callee)
            || self.groups_call_class_methods_and_fields(callee)
            // (An array's method and a class's, INT-131.)
            || self.groups_call_methods_of_kinds(callee)
            || (self.named_receiver(left).is_some()
                && (self.intrinsic(member).is_some()
                    || self
                        .declared_value(member)
                        .is_some_and(|value| matches!(value.kind, ValueKind::Function { .. }))))
    }

    /// The call `node` of the member `callee` by a key of one literal type
    /// ([`Self::names_member_by_key_name`]): the member's call, the key run
    /// after the receiver (`held_key`; of a name of the global scope, after
    /// its effects). A call that lowered no receiver would skip the key: a
    /// defence refuses it.
    pub(super) fn lower_keyed_member_call(
        &mut self,
        node: Node,
        callee: Node,
    ) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        let key = callee.argument_expression(ast);
        self.held_key(callee.expression(ast), key);
        let call = self.lower_member_call(node, callee);
        let left_behind = self.drop_held_key();
        match call {
            Ok(_) if left_behind => Err(self.refuse_kind(key)),
            call => call,
        }
    }

    /// The call `node` of the member `callee` by a key that names an element
    /// ([`Self::calls_class_method_by_index`]), the key run after the
    /// receiver where it is no literal.
    pub(super) fn lower_member_call_by_index(
        &mut self,
        node: Node,
        callee: Node,
    ) -> Step<(TypedExprKind, Type)> {
        match self.member_key(callee)? {
            Some((_, Some(_))) => self.lower_keyed_member_call(node, callee),
            _ => self.lower_member_call(node, callee),
        }
    }

    /// Whether the checker recorded `never` for `node`.
    pub(super) fn is_never(&self, node: Node) -> bool {
        self.expression_facts(node)
            .is_some_and(|facts| self.checker.ty(facts.ty).flags.intersects(TypeFlags::NEVER))
    }

    /// The refusal of `node`, `what` ("a member", "a call") of `value`,
    /// which the checker reads as `never`: no member and no signature
    /// resolves there, so nothing says what to read or call. TypeScript
    /// reports no error for it. Where no value reaches the place the code
    /// never runs, and the repair is to remove it; where one does, the
    /// `never` is the type of an unfinished flow analysis of the pin's
    /// (row `loop-incomplete-narrowing`). The note names both, with the
    /// repairs that row names. Since PRF-026 such a read has the finished
    /// analysis's type in `submilli` mode (O-130), where a member or a call
    /// of a `never` is the checker's TS2339 or TS2349 (D-234).
    pub(super) fn refuse_of_never(&mut self, node: Node, value: Node, what: &str) -> Stop {
        let text = self.source_text(value);
        let note = format!(
            "the type checker reads `{text}` as `never` here, so to TypeScript no value reaches this place. If none does, this code never runs: remove it. If one does, TypeScript's flow analysis lost it (it can, for a variable that a loop assigns): copy the variable into a `const` inside the loop and use the `const`, and give the function a return type if it has none"
        );
        self.refuse_with_note(node, &format!("{what} of a value of type `never`"), note)
    }

    /// The call signature of the entry of the interface `ty` (an instance
    /// of a script's or the global scope's interface), where its call
    /// signature is declared by no call signature of an interface.
    fn inherited_call_member(&mut self, ty: TypeId) -> Option<InterfaceMember<'l>> {
        let owner = self.interface_entry_of(ty)?;
        let TypeKind::Interface { call, .. } = &owner.kind else {
            return None;
        };
        Some(InterfaceMember {
            owner,
            kind: MemberKind::Method(MemberKey::Call, call.as_ref()?),
        })
    }

    /// The entry of the interface `ty` is an instance of (a script's or
    /// the global scope's), if it is one.
    pub(super) fn interface_entry_of(&mut self, ty: TypeId) -> Option<&'l TypeSymbol> {
        let (flags, object_flags, symbol) = {
            let data = self.checker.ty(ty);
            (data.flags, data.object_flags, data.symbol)
        };
        if !flags.intersects(TypeFlags::OBJECT) || symbol.is_nil() {
            return None;
        }
        let is_interface = object_flags.intersects(ObjectFlags::INTERFACE)
            || (object_flags.intersects(ObjectFlags::REFERENCE)
                && self
                    .checker
                    .sym(symbol)
                    .flags
                    .intersects(SymbolFlags::INTERFACE));
        if !is_interface {
            return None;
        }
        match self.type_declaration(symbol) {
            TypeDeclaration::Declared(owner, _)
                if matches!(owner.kind, TypeKind::Interface { .. }) =>
            {
                Some(owner)
            }
            _ => None,
        }
    }

    /// The call `node` of the value `callee`, whose type is an interface
    /// of the global scope with a call signature (`String(x)`): a call
    /// through its call signature on the value. Any other callee is outside the
    /// subset.
    pub(super) fn lower_value_call(
        &mut self,
        node: Node,
        callee: Node,
    ) -> Step<(TypedExprKind, Type)> {
        self.lower_value_call_passing(node, callee, None)
    }

    /// [`Self::lower_value_call`], the call passing `receiver`'s value as
    /// `this` where it is given: the receiver an optional chain held for a
    /// call of the member it reads (`o.m?.()`, `chains`; CD-020 (b)). A
    /// value of an interface with a call signature is then called as that
    /// signature's function (`callees::lower_signature_view_call`), since
    /// the interface's `MethodCall` passes no `this`.
    pub(super) fn lower_value_call_passing(
        &mut self,
        node: Node,
        callee: Node,
        receiver: Option<&super::dispatch::Temporary>,
    ) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        // A value of a union of types is called by the signature of the
        // type it has at run time, where the checker's union signature
        // carries the first member's declaration (INT-042).
        let callee_ty = self.expression_facts(callee).map(|facts| facts.ty);
        let by_type = callee_ty.and_then(|ty| self.call_by_type(ty));
        // (So is a conditional callee of one generic type with a branch of
        // higher-order inference, each instantiated at the call's type
        // arguments, `callees::conditional_callee`.)
        if by_type == Some(ByType::Union) || self.has_higher_order_branch(callee) {
            return self.lower_call_by_type(node, callee, receiver);
        }
        let declaration = self
            .resolved_signature(node)
            .map(|signature| self.checker.sig(signature).declaration)
            .filter(|declaration| {
                declaration.is_some() && declaration.kind(ast) == SyntaxKind::CallSignature
            });
        let member = match declaration {
            // A call signature of an interface, or one an interface
            // inherits from an alias of an object type (its type
            // literal's): its entry's call signature.
            Some(declaration) => self
                .declared_member(declaration)
                .or_else(|| callee_ty.and_then(|ty| self.inherited_call_member(ty))),
            // A call signature an interface inherits from a base that is no
            // interface (an alias of a function type, CD-005): its entry's
            // call signature, the interface's own in the contract.
            None => callee_ty.and_then(|ty| self.inherited_call_member(ty)),
        };
        match member {
            // A call signature's member is the entry's `call` (`declared`).
            Some(InterfaceMember {
                owner,
                kind: MemberKind::Method(key, sig),
            }) => {
                if let Some(receiver) = receiver
                    && key == MemberKey::Call
                {
                    // A defence: a call the check resolved no signature of
                    // has no function type to view the value as, through
                    // which the call passes the receiver (I-350); the
                    // interface's `MethodCall` would drop it.
                    let Some(signature) = self.resolved_signature(node) else {
                        return Err(self.refuse_kind(node));
                    };
                    return self.lower_signature_view_call(node, callee, signature, receiver);
                }
                let method = Method {
                    owner,
                    key,
                    sig,
                    overload: None,
                    at: callee,
                };
                self.lower_method_call(node, callee, &method)
            }
            // A value of a type parameter whose bound is a function type,
            // called through its bound (INT-042); one whose bound is an
            // interface with a call signature is called through that,
            // above.
            _ if by_type == Some(ByType::Bound) => self.lower_call_by_type(node, callee, receiver),
            // A value the checker reads as `never` has no signature.
            _ if is_entity_name_expression(ast, callee) && self.is_never(callee) => {
                Err(self.refuse_of_never(node, callee, "a call"))
            }
            // Any other value (INT-021), a constant of a package's
            // function type among them, by its name or its namespace's
            // member (`kit.fnc(1)`, I-122, INT-042): called as the function
            // it holds.
            _ => self.lower_function_value_call(node, callee, receiver),
        }
    }

    /// The call `node` of the expression `callee`, no name and no member
    /// (an immediately called function, `f()()`, `fs[0]()`): a
    /// `CallClosure` of its value, where that is of a function type, at
    /// the type arguments the checker resolved the call at where it is a
    /// generic one (INT-038); the callee first, then the arguments, as
    /// JavaScript runs them, bound to its parameters (INT-037).
    /// (JavaScript passes an element's receiver as `this`, which no
    /// closure reads: O-60 rejects `this` outside a class, `receivers`.)
    pub(super) fn lower_function_value_call(
        &mut self,
        node: Node,
        callee: Node,
        receiver: Option<&super::dispatch::Temporary>,
    ) -> Step<(TypedExprKind, Type)> {
        if let Some(call) = self.overload_object_call(node, callee, receiver)? {
            return Ok(call);
        }
        let ast = self.ast;
        let ((value, value_ty), reached) =
            self.reach(|lowerer| lowerer.lower_expression(callee))?;
        // A callee the checker typed through its error recovery (a
        // placeholder, INT-026) has no value to call.
        covered_view(&value_ty)?;
        let ((value, value_ty), reached) = self.reach_view(reached, |lowerer| {
            lowerer.view_function_part(node, callee, (value, value_ty, reached))
        })?;
        let value_ty = self.read_type(callee, value_ty)?;
        let (value, value_ty) = self.at_passed_arguments(node, (value, value_ty), reached)?;
        let (generics, params, optional, has_rest) = match value_ty {
            Type::Function {
                generics,
                params,
                optional,
                has_rest,
                ..
            } => (generics, params, optional, has_rest),
            // (A call of a value of type `never` is the pin's error,
            // TS2349.)
            _ => {
                let construct =
                    format!("a call of a value of type `{}`", self.recorded_text(callee));
                return Err(self.refuse(node, &construct));
            }
        };
        // Type arguments to a function of none are the pin's error
        // (TS2558), which covers the call's refusal. (Those of a
        // higher-order call's generic result instantiated the call, which
        // is of its instance, `higher_order`.)
        if generics.is_empty()
            && !node.type_arguments(ast).is_empty()
            && !self.is_higher_order_callee(callee)
        {
            return Err(self.refuse_kind(node));
        }
        let receiver = self.receiver_read(node, receiver)?;
        let ValueCall {
            args,
            ty,
            type_args,
        } = self.bind_value_call(node, (&params, optional, has_rest), &generics)?;
        Ok((
            TypedExprKind::CallClosure {
                callee: value,
                receiver,
                args,
                type_args,
            },
            ty,
        ))
    }

    /// The arguments, the type and the type arguments of the call `node` of a
    /// value of a function type of the type parameters `generics`, whose
    /// parameters are `params`, the first optional one's index and whether it
    /// has a rest. (A type argument refused for itself is so whatever an error
    /// makes of an argument or of the call's type.)
    pub(super) fn bind_value_call(
        &mut self,
        node: Node,
        (params, optional, has_rest): (&[Type], usize, bool),
        generics: &GenericParameters,
    ) -> Step<ValueCall> {
        let bound =
            self.bind_by_function_type(node, params, optional, has_rest, &generics.names, None);
        let typed = bound.and_then(|args| Ok((args, self.recorded_type(node)?)));
        if matches!(typed, Err(Stop::Covered)) {
            self.value_call_type_arguments(node, generics)?;
        }
        let (args, ty) = typed?;
        let type_args = self.value_call_type_arguments(node, generics)?;
        Ok(ValueCall {
            args,
            ty,
            type_args,
        })
    }

    /// The read of the held `receiver` that the call `node` passes as
    /// `this`, a level below the call; `None` where none is given.
    pub(super) fn receiver_read(
        &mut self,
        node: Node,
        receiver: Option<&super::dispatch::Temporary>,
    ) -> Step<Option<ExprId>> {
        let Some(receiver) = receiver else {
            return Ok(None);
        };
        let span = self.span(node)?;
        self.enter(node)?;
        let read = self.read_temporary(span, receiver);
        self.leave();
        read.map(Some)
    }

    /// `new C(…)` (INT-030): a construction through the construct
    /// signature of the interface of the global scope that the value `C`
    /// is of (`ErrorConstructor`'s `new`): the signature's call on the
    /// value (`Member::ConstructSignature`), as a call signature's is
    /// ([`Self::lower_value_call`]), a generic signature's with what it
    /// boxes (`new Map<K, V>()`), with what such a call cannot be yet
    /// refused there (an overloaded signature). A class, of the global
    /// scope or of the script, is constructed by its constructor
    /// ([`Self::lower_class_new`]); a value of a union type is constructed
    /// through `Object`'s construct signature ([`Self::lower_union_new`],
    /// CD-015).
    pub(super) fn lower_new(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        // An instantiation expression (`new (Map<string, number>)()`, I-360)
        // is its expression, constructed at those type arguments: the `new`
        // resolves to the signature it instantiated. Down the source:
        // bounded by its size.
        let mut callee = node.expression(ast);
        while super::expressions::skip_parentheses(ast, callee).kind(ast)
            == SyntaxKind::ExpressionWithTypeArguments
        {
            callee = super::expressions::skip_parentheses(ast, callee).expression(ast);
        }
        if let Some(class) = self.constructed_class(callee) {
            return self.lower_class_new(node, class);
        }
        let callee_ty = self.expression_facts(callee).map(|facts| facts.ty);
        // A value of a union of types is constructed by whatever constructor
        // it holds (CD-015, INT-043).
        if callee_ty.and_then(|ty| self.call_by_type(ty)) == Some(ByType::Union) {
            return self.lower_union_new(node, callee);
        }
        let declaration = self
            .resolved_signature(node)
            .map(|signature| self.checker.sig(signature).declaration)
            .filter(|declaration| {
                declaration.is_some() && declaration.kind(ast) == SyntaxKind::ConstructSignature
            });
        // A class whose declaration was refused (the script's, `classes`) is
        // that error's, also where it inherits the constructor of a built-in
        // whose value is an interface's (`RegExp`, `host_statics`).
        let refused = self
            .expression_facts(super::expressions::skip_parentheses(ast, callee))
            .and_then(|facts| facts.symbol)
            .filter(|&symbol| self.is_refused(symbol));
        // `new this(…)` in a static member: the class it runs on
        // (`static_copies`, I-353), also where it inherits the constructor of
        // a built-in whose value is an interface's (`Error`).
        if refused.is_none()
            && let Some(class) = self.static_this_class(callee)
        {
            return self.lower_this_new(node, class);
        }
        let member = declaration
            .filter(|_| refused.is_none())
            .and_then(|declaration| self.declared_member(declaration));
        let Some(InterfaceMember {
            owner,
            kind: MemberKind::Method(key, sig),
        }) = member
        else {
            // A value the checker reads as `never` has no signature.
            if self.is_never(callee) {
                return Err(self.refuse_of_never(node, callee, "a `new`"));
            }
            if let Some(symbol) = refused {
                // (The class whose bodies are walked past its stop: a
                // rooted use, which the fixed program lowers, INT-110.)
                if self.is_past_class(symbol) {
                    return Err(self.refuse_rooted(node));
                }
                // (Applied to a type argument refused for itself: the fixed
                // program, the class fixed, refuses it there, I-539.)
                let (_, arguments) = self.constructed_name(node);
                match self.refused_type_argument(symbol, &arguments) {
                    Some(RefusedArgument::Own(argument)) => {
                        let ty = self.checker.get_type_from_type_node(argument);
                        return Err(self.refuse_type_for_itself(node, ty));
                    }
                    Some(RefusedArgument::Elsewhere) => return Err(self.refused_elsewhere()),
                    None => {}
                }
                // (A class refused through a refused alias, which the fixed
                // program lowers: a rooted use, its arguments searched past
                // it, I-539; one refused for a covered or rooted stop alone,
                // I-542.)
                // (One refused for a part of its own as well is that
                // refusal's: the fixed program stops at its name.)
                if self.rooted_search.is_rooted_type_declaration(symbol) {
                    return Err(self.refuse_rooted(node));
                }
                return Err(super::script::Stop::Refused);
            }
            let construct = format!(
                "a `new` of a value of type `{}`",
                self.recorded_text(callee)
            );
            return Err(self.refuse(node, &construct));
        };
        let method = Method {
            owner,
            key,
            sig,
            overload: None,
            at: callee,
        };
        self.lower_method_call(node, callee, &method)
    }

    /// The class that the name `callee` of a `new` names, of the global
    /// scope (`Error`) or of the script (`classes`, INT-024), when it names
    /// one: its entry.
    pub(super) fn constructed_class(&mut self, callee: Node) -> Option<&'l TypeSymbol> {
        let mut callee = super::expressions::skip_parentheses(self.ast, callee);
        // An instantiation expression of the class (`new (G<number>)(3)`,
        // I-360) constructs the class at those type arguments: the `new`
        // resolves to the signature it instantiated. Down the source:
        // bounded by its size.
        while callee.kind(self.ast) == SyntaxKind::ExpressionWithTypeArguments {
            callee = super::expressions::skip_parentheses(self.ast, callee.expression(self.ast));
        }
        if !is_entity_name_expression(self.ast, callee) {
            return None;
        }
        let symbol = self
            .expression_facts(callee)
            .and_then(|facts| facts.symbol)?;
        let symbol = if self
            .checker
            .sym(symbol)
            .flags
            .intersects(SymbolFlags::ALIAS)
        {
            self.checker.resolve_alias(symbol)
        } else {
            symbol
        };
        if !self
            .checker
            .sym(symbol)
            .flags
            .intersects(SymbolFlags::CLASS)
        {
            return None;
        }
        match self.type_declaration(symbol) {
            TypeDeclaration::Declared(entry, _) if matches!(entry.kind, TypeKind::Class { .. }) => {
                Some(entry)
            }
            _ => None,
        }
    }

    /// `new C(…)` of the class `class`, of the global scope or of the
    /// script: a call of its
    /// constructor (`<class>#constructor`, upstream's form, `Call`), of the
    /// checker's type of the instance, with the arguments bound to the
    /// constructor's parameters. A generic class's constructor is called
    /// with its type arguments: the `GenericCall` of the constructor.
    fn lower_class_new(
        &mut self,
        node: Node,
        class: &'l TypeSymbol,
    ) -> Step<(TypedExprKind, Type)> {
        let TypeKind::Class {
            generics,
            constructor,
            ..
        } = &class.kind
        else {
            // A defence: the caller passes a class.
            return Err(self.refuse_kind(node));
        };
        self.refuse_abstract_new(node, class)?;
        self.construct_class_of(node, class, (generics, constructor))
    }

    /// The call of the constructor `constructor` of the class `class`, of
    /// the type parameters `generics`, at the `new` `node`.
    fn construct_class_of(
        &mut self,
        node: Node,
        class: &'l TypeSymbol,
        (generics, constructor): (&'l submilli_front_end::GenericParameters, &'l [Param]),
    ) -> Step<(TypedExprKind, Type)> {
        let facts = self.parameter_facts(constructor);
        let mangled = mangle::extend(&class.mangled_name, "constructor");
        let callee = Callable {
            mangled,
            generics: &generics.names,
            params: constructor,
            // The instance: the checker's type of the `new`, which no
            // slot erases.
            ret: None,
            type_arguments: WrittenTypeArguments::Own,
            rest_slots: RestSlots::Resolved,
        };
        self.function_call(node, &callee, &facts)
    }

    /// The `new` `node` of `this` in a static member, which constructs the
    /// class `class` the member runs on (`static_copies`, I-353): its
    /// constructor called with the arguments TypeScript checked against
    /// the constructor of the class whose member it is (the checker types
    /// `this` as `typeof` that class), its instance of the checker's type
    /// of the `new`. TypeScript does not check a subclass's constructor's
    /// parameters against its base's on the static side: a constructor
    /// whose parameters do not take the base's arguments (one narrower, or
    /// more required) is rejected (row `static-this-construct`, O-160,
    /// D-450: `class_rules`, at the parameter, by the criterion of
    /// `this_construct`), the rule's error covering this refusal; one of
    /// fewer parameters than the call passes takes the
    /// ones it declares, every argument evaluated (held), as JavaScript
    /// evaluates and drops the rest. A generic class is constructed at the
    /// type arguments its base's decide (`subclass_type_arguments`,
    /// I-421).
    fn lower_this_new(&mut self, node: Node, class: &'l TypeSymbol) -> Step<(TypedExprKind, Type)> {
        let declaring = self
            .class_context
            .as_ref()
            .and_then(|context| self.library.script()?.of_declaration(context.declaration))
            .and_then(super::declarations::ScriptType::built);
        // (Its own abstract class is the pin's TS2511's, which covers its
        // refusal, as by its name.)
        if declaring.is_none_or(|own| own.mangled_name == class.mangled_name) {
            return self.lower_class_new(node, class);
        }
        let (TypeKind::Class { generics, .. }, Some(script_type)) = (
            &class.kind,
            self.library
                .script()
                .and_then(|script| script.of_entry(class)),
        ) else {
            return Err(self.refuse_kind(node));
        };
        // A generic class extending the member's: its type arguments, which
        // TypeScript does not decide (it checks the `new` against the
        // base's constructor), decided from the base's (I-421).
        let decided = match (generics.is_empty(), declaring) {
            (true, _) => None,
            (false, Some(declaring)) => {
                let base = self
                    .library
                    .script()
                    .and_then(|script| script.of_entry(declaring))
                    .map(|base| base.symbol);
                let constructed = self.expression_facts(node).map(|facts| facts.ty);
                let decision = match (base, constructed) {
                    (Some(base), Some(constructed)) => {
                        crate::this_construct::subclass_type_arguments(
                            self.checker,
                            None,
                            constructed,
                            script_type.symbol,
                            base,
                        )
                    }
                    _ => SubclassArguments::Undecided,
                };
                match decision {
                    SubclassArguments::Decided(decided) => Some(decided),
                    SubclassArguments::Undecided => {
                        let construct = format!(
                            "a `new` of `this` in a static member run on the generic class `{}`, whose type arguments its base's do not decide",
                            class.name
                        );
                        let note = format!(
                            "`this` is the class `{}` here, whose type arguments TypeScript does not decide for the `new` (it checks the `new` against the base's constructor); the lowering takes each from the base's where the class's `extends` names its type parameter alone and the constraints of the others decide them, and this one's names it inside another type, or its type parameters' constraints refer to each other: not built (I-428, from I-421, a rare form, owner EXT-001); construct the class by name",
                            class.name
                        );
                        return Err(self.refuse_with_note(node, &construct, note));
                    }
                    SubclassArguments::Unsound => {
                        // The rule of row `static-this-construct` (O-160,
                        // `class_rules`) rejects the class at its
                        // `extends`, and its error covers this refusal.
                        if let Some(at) =
                            crate::this_construct::unsound_at(self.ast, script_type.declaration)
                            && self.is_reported_at_node(at)?
                        {
                            return Err(self.refused_elsewhere());
                        }
                        let construct = format!(
                            "a `new` of `this` in a static member run on the generic class `{}`, of no instance of the type TypeScript checked it at",
                            class.name
                        );
                        let note = format!(
                            "`this` is the class `{}` here, and TypeScript checks the `new` against its base's constructor, but no instance of the class is of the type it gives the `new` (its `extends` and its type parameters' constraints decide other arguments): Submilli rejects a subclass a static member constructs as `this` where it does not take its base's (row `static-this-construct`, O-160); construct the class by name",
                            class.name
                        );
                        return Err(self.refuse_with_note(node, &construct, note));
                    }
                }
            }
            // A defence: `declaring` is the member's class (above).
            (false, None) => return Err(self.refuse_kind(node)),
        };
        let expected = self.resolved_signature(node);
        let takes = crate::this_construct::takes_base_arguments(
            self.checker,
            self.ast,
            None,
            node,
            expected,
            script_type.symbol,
            decided.as_deref(),
        );
        if let ThisArguments::Not(not) = takes {
            // The rule of row `static-this-construct` (O-160,
            // `class_rules`) rejects the constructor at its parameter, and
            // its error covers this refusal.
            if let Some(at) = crate::this_construct::rejected_at(self.checker, self.ast, not)
                && self.is_reported_at_node(at)?
            {
                return Err(self.refused_elsewhere());
            }
            let construct = format!(
                "a `new` of `this` in a static member run on the class `{}`, whose constructor does not take the arguments TypeScript checked against its base's",
                class.name
            );
            let note = format!(
                "`this` is the class `{}` here, and TypeScript does not check its constructor's parameters against its base's: Submilli rejects a subclass constructor whose parameters do not take its base's where a static member constructs `this` (row `static-this-construct`, O-160): give the constructor the base's parameters, or construct the class by name",
                class.name
            );
            return Err(self.refuse_with_note(node, &construct, note));
        }
        // The class's instance (of a generic class's, at its decided type
        // arguments), viewed at the checker's type of the `new` (the
        // base's), as a redeclared static's read is.
        let instance = match &decided {
            Some(decided) => {
                let declared = self.checker.get_declared_type_of_symbol(script_type.symbol);
                let reference = self.checker.create_type_reference(declared, decided);
                self.lower_type_at(reference, node)?
            }
            None => self.class_instance_type(script_type)?,
        };
        self.view_redeclared(node, |lowerer| {
            let ty = lowerer.recorded_type(node)?;
            let kind = match takes {
                ThisArguments::Fewer => {
                    lowerer.lower_class_new_dropping(node, class, &instance, decided.as_deref())?
                }
                _ => {
                    let TypeKind::Class { constructor, .. } = &class.kind else {
                        return Err(lowerer.refuse_kind(node));
                    };
                    let facts = lowerer.parameter_facts(constructor);
                    // (Its own constructor's rest parameter packs by its own
                    // declared type, not the base's the `new` resolved to.
                    // An abstract class extending a class that is none is
                    // constructed: TypeScript checks the `new` against the
                    // base's constructor, no TS2511; one that declares an
                    // abstract member is rejected, row
                    // `abstract-this-construct` (O-167, `class_rules`),
                    // whose members' bodies throw a `TypeError` meanwhile,
                    // as JavaScript's absent ones do when called.)
                    let (generics, type_arguments) = match &decided {
                        Some(decided) => (
                            &generics.names[..],
                            WrittenTypeArguments::Decided(Rc::from(decided.as_slice())),
                        ),
                        None => (&[][..], WrittenTypeArguments::Base),
                    };
                    let callee = Callable {
                        mangled: mangle::extend(&class.mangled_name, "constructor"),
                        generics,
                        params: constructor,
                        ret: None,
                        type_arguments,
                        rest_slots: RestSlots::Declared,
                    };
                    lowerer.function_call(node, &callee, &facts)?.0
                }
            };
            Ok(((kind, instance.clone()), ty))
        })
    }

    /// The `new` `node` of the class `class`, whose constructor declares
    /// fewer parameters than the call passes: `Sequence { const
    /// #argument_<n> = <argument>; … } new <class>(#argument_0, …)`, each
    /// argument held a level below the sequence (its value two), the
    /// constructor's call taking the ones it declares, at the span of its
    /// callee (`this`), and with no written arguments kept
    /// (`authored_arguments`): the copies of the member share the `new`'s
    /// span, and the back end evaluates a list there for a call that
    /// passes none.
    fn lower_class_new_dropping(
        &mut self,
        node: Node,
        class: &'l TypeSymbol,
        instance: &Type,
        decided: Option<&[TypeId]>,
    ) -> Step<TypedExprKind> {
        let TypeKind::Class {
            generics,
            constructor,
            ..
        } = &class.kind
        else {
            // A defence: the caller passes a class.
            return Err(self.refuse_kind(node));
        };
        // (A generic class's constructor takes its type arguments, the
        // decided ones, I-421.)
        let decided = match (generics.is_empty(), decided) {
            (true, _) => None,
            (false, Some(decided)) => Some(decided),
            // A defence: `lower_this_new` decides a generic class's.
            (false, None) => return Err(self.refuse_kind(node)),
        };
        let generic_defaults = if decided.is_some() {
            GenericDefaults::Spliced
        } else {
            GenericDefaults::Refused
        };
        let facts = self.parameter_facts(constructor);
        let mangled = mangle::extend(&class.mangled_name, "constructor");
        let span = self.span(node)?;
        let signature = self.resolved_signature(node);
        let arguments = self.call_arguments(node);
        self.enter(node)?;
        let built = (|| {
            let mut stmts = Vec::with_capacity(arguments.len());
            let held = self.hold_arguments(&arguments, &mut stmts)?;
            let Some(signature) = signature else {
                return Err(self.refuse_kind(node));
            };
            let callee_span = self.span(node.expression(self.ast))?;
            let mark = self.kept_mark();
            let args = self.bind_arguments(
                node,
                constructor,
                &facts,
                Some(&HeldArguments {
                    temps: &held,
                    signature,
                }),
                generic_defaults,
            )?;
            // (No written arguments kept: every one is held and evaluated
            // before the call, and a list of reads of the held ones under
            // the span the member's copies share would be read by another
            // copy's call.)
            self.drop_authored_arguments_since(mark, span);
            self.externals
                .functions
                .entry(mangled.clone())
                .or_default()
                .insert(facts.arity(constructor, generics.names.len(), false));
            let kind = match decided {
                Some(decided) => TypedExprKind::GenericCall {
                    mangled: mangled.clone(),
                    type_args: self.decided_type_arguments(node, Some(signature), decided)?,
                    args: args
                        .into_iter()
                        .zip(facts.erased.iter().copied())
                        .map(|(expr, is_generic)| GenericArgument { expr, is_generic })
                        .collect(),
                    return_cast: None,
                    type_predicate: None,
                },
                None => TypedExprKind::Call {
                    mangled: mangled.clone(),
                    args,
                    type_predicate: None,
                },
            };
            let call = self.push_expr(kind, callee_span, instance.clone())?;
            Ok((stmts, call))
        })();
        self.leave();
        let (stmts, result) = built?;
        Ok(TypedExprKind::Sequence { stmts, result })
    }

    /// Refuses the `new` `node` of `class`, an abstract class of the
    /// script (the pin's TS2511): its
    /// instance has no member its abstract ones name (JavaScript's class
    /// defines none), where the contract's class gives each a slot (row
    /// `suppression-directives`, O-10: the pin's error covers the
    /// refusal since PRF-002, D-427).
    fn refuse_abstract_new(&mut self, node: Node, class: &'l TypeSymbol) -> Step<()> {
        let ast = self.ast;
        let abstract_class = self
            .library
            .script()
            .and_then(|script| script.of_entry(class))
            .is_some_and(|script_type| {
                script_type
                    .declaration
                    .modifier_flags(ast)
                    .intersects(crate::prelude::ModifierFlags::ABSTRACT)
            });
        if abstract_class {
            let construct = format!("the abstract class `{}` constructed", class.name);
            return Err(self.refuse(node, &construct));
        }
        Ok(())
    }

    /// The call `node` of `callee`, a function of a package or the
    /// constructor of one of its classes: `Call` of its mangled name; of
    /// a generic one, `GenericCall` with the call's type arguments, each
    /// argument's `is_generic` and the `return_cast` of a result that
    /// sits in the erased slot, as a call of the script's generic
    /// function is ([`Self::lower_generic_call`]; upstream's
    /// `infer_generic_call`). The arguments first, then the type
    /// arguments, as there. A type guard's or an assertion's call carries
    /// its predicate. The call's type is the checker's, or, of a function
    /// whose declaration keeps its result otherwise, the declaration's
    /// (`value_type`).
    fn function_call(
        &mut self,
        node: Node,
        callee: &Callable<'l>,
        facts: &ParameterFacts,
    ) -> Step<(TypedExprKind, Type)> {
        if callee.generics.is_empty() && callee.type_arguments == WrittenTypeArguments::Own {
            self.refuse_type_arguments(node)?;
        }
        let generic_defaults = if !callee.generics.is_empty() {
            GenericDefaults::Spliced
        } else {
            GenericDefaults::Refused
        };
        // A callee of declared rest slots (`RestSlots`) packs its rest
        // parameter's arguments by them, as a call of the script's generic
        // function does (`lower_generic_call`; I-411); any other at the
        // signature the call resolved to.
        let mark = self.kept_mark();
        let args = if callee.rest_slots == RestSlots::Declared && facts.rest != RestParameter::None
        {
            let signature = self.resolved_signature(node);
            // (A generic class's constructor at its decided type arguments,
            // I-421: its declared slots at them, which name no type
            // parameter of the class outside it.)
            let decided = match &callee.type_arguments {
                WrittenTypeArguments::Decided(decided) => {
                    Some(self.params_at_decided(node, callee.generics, callee.params, decided)?)
                }
                _ => None,
            };
            let (params, generics) = match &decided {
                Some(params) => (params.as_slice(), &[][..]),
                None => (callee.params, callee.generics),
            };
            let packing = self.declared_packing(node, params, facts, generics)?;
            let declared = Callee {
                params,
                facts,
                packing,
                signature,
                generic_defaults,
            };
            let bound = self.bind_packing(node, &declared, None);
            self.forget_packed_argument_slots(node);
            bound?
        } else {
            self.bind_arguments(node, callee.params, facts, None, generic_defaults)?
        };
        self.forget_copied_list(node, mark, &args)?;
        let signature = self.resolved_signature(node);
        let type_args = match (callee.generics.len(), &callee.type_arguments) {
            (0, _) => Vec::new(),
            (_, WrittenTypeArguments::Decided(decided)) => {
                self.decided_type_arguments(node, signature, decided)?
            }
            (count, _) => self.call_type_arguments(node, signature, count)?,
        };
        self.check_host_generic(node, &callee.mangled, signature, &type_args)?;
        let ty = self.recorded_type(node)?;
        let ty = match callee.ret {
            Some(ret) => self.value_type(node, ret, ty)?,
            None => ty,
        };
        let type_predicate = self.call_predicate(node, signature)?;
        self.externals
            .functions
            .entry(callee.mangled.clone())
            .or_default()
            .insert(facts.arity(
                callee.params,
                callee.generics.len(),
                type_predicate.is_some(),
            ));
        if !callee.generics.is_empty() {
            // By position: the declared slot of each `[]` default that
            // names a type parameter.
            let slots: Vec<Option<Type>> = callee
                .params
                .iter()
                .map(|param| {
                    (param.default == Some(DefaultValue::EmptyArray)
                        && super::interfaces::names_type_parameter(&param.ty))
                    .then(|| param.ty.clone())
                })
                .collect();
            if slots.iter().any(Option::is_some) {
                self.externals
                    .generic_defaults
                    .entry(callee.mangled.clone())
                    .or_insert(slots);
            }
        }
        if callee.generics.is_empty() {
            let call = TypedExprKind::Call {
                mangled: callee.mangled.clone(),
                args,
                type_predicate,
            };
            return Ok((call, ty));
        }
        let args = args
            .into_iter()
            .zip(facts.erased.iter().copied())
            .map(|(expr, is_generic)| GenericArgument { expr, is_generic })
            .collect();
        // A result declared as a type parameter, as `unknown` or as a
        // union that is no primitive's own slot comes back in the erased
        // slot (upstream's `return_erases_to_object_slot`); one declared
        // as a refinement is kept as what it refines to, in that type's
        // slot (`value_type`), so a cast of it would read a slot it is not
        // in.
        let erased = callee.ret.is_some_and(result_is_erased);
        let return_cast = erased.then(|| ty.clone());
        let call = TypedExprKind::GenericCall {
            mangled: callee.mangled.clone(),
            type_args,
            args,
            return_cast,
            type_predicate,
        };
        Ok((call, ty))
    }

    /// The type arguments of the call `node`, which resolved to
    /// `signature`, one per type parameter of its callee (`count` of
    /// them), as the check resolved them, inferred or written, but for one
    /// of a dropped result (`dropped_results`): read where
    /// they are kept, each lowered in its turn, so a call refused at one
    /// has read no other; each with its runtime test, which the callee
    /// asks for.
    pub(super) fn call_type_arguments(
        &mut self,
        node: Node,
        signature: Option<SignatureId>,
        count: usize,
    ) -> Step<Vec<Type>> {
        if let Some(resolved) = signature
            && !self.instantiated_calls.contains(&node)
            && crate::generic_conversions::higher_order::infers_a_generic_result(
                self.checker,
                resolved,
            )
        {
            return Err(self.refuse(
                node,
                "a call whose generic result TypeScript infers from a generic argument",
            ));
        }
        let type_arguments = signature
            .and_then(|resolved| self.run_time_type_arguments(node, resolved))
            .filter(|resolved| resolved.len() == count);
        // A defence: a generic call resolves to an instantiated signature
        // of its callee, which has the callee's type parameters.
        let Some(type_arguments) = type_arguments else {
            return Err(self.refuse_kind(node));
        };
        if let Some(resolved) = signature {
            self.refuse_rest_element_arguments(
                node,
                resolved,
                &type_arguments,
                TypeArgumentSite::Call,
            )?;
        }
        let span = self.span(node)?;
        let mut type_args = Vec::with_capacity(count);
        for type_argument in type_arguments.iter() {
            if self.is_inferred_class_value(node, *type_argument) {
                return Err(self.refuse_type_uncovered(node, *type_argument));
            }
            let lowered = self.lower_type_at(*type_argument, node)?;
            self.type_argument_in_scope(node, *type_argument, &lowered)?;
            // Tested where the callee asks.
            self.record_runtime_type_test(&lowered, span)?;
            type_args.push(lowered);
        }
        Ok(type_args)
    }

    /// Whether `argument`, a type argument the call `node` infers beside an
    /// error, is a class's own value's (`typeof Map` of a `pr(Map, f(1))`): the
    /// fixed program infers it too, and refuses the call for it. (Any other of
    /// no lowering is refused at the argument it is inferred of.)
    fn is_inferred_class_value(&self, node: Node, argument: TypeId) -> bool {
        self.has_errors()
            && super::covering::infers_type_arguments(self.ast, self.checker, node)
            && super::built_types::is_class_value(self.checker, argument)
    }

    /// The parameters `params` of a callee of the type parameters
    /// `generics`, each of its declared type with the type arguments
    /// `decided` (the checker's, lowered at the call `node`) for them.
    fn params_at_decided(
        &mut self,
        node: Node,
        generics: &[String],
        params: &[Param],
        decided: &[TypeId],
    ) -> Step<Vec<Param>> {
        let mut lowered = Vec::with_capacity(decided.len());
        for argument in decided {
            lowered.push(self.lower_type_at(*argument, node)?);
        }
        let bindings: BTreeMap<&str, &Type> = generics
            .iter()
            .map(String::as_str)
            .zip(lowered.iter())
            .collect();
        let span = self.span(node)?;
        let mut substituted = Vec::with_capacity(params.len());
        for param in params {
            let ty = self
                .substituted(&param.ty, &bindings)
                .map_err(|limit| Stop::Failed(limit.into_failure(Some(span))))?;
            substituted.push(Param {
                ty,
                ..param.clone()
            });
        }
        Ok(substituted)
    }

    /// The type arguments `decided` (the checker's) of the call `node`,
    /// lowered each in its turn with its runtime test, as
    /// [`Self::call_type_arguments`] lowers the ones the check resolved.
    fn decided_type_arguments(
        &mut self,
        node: Node,
        signature: Option<SignatureId>,
        decided: &[TypeId],
    ) -> Step<Vec<Type>> {
        if let Some(signature) = signature {
            self.refuse_rest_element_arguments(node, signature, decided, TypeArgumentSite::Call)?;
        }
        let span = self.span(node)?;
        let mut type_args = Vec::with_capacity(decided.len());
        for type_argument in decided {
            let lowered = self.lower_type_at(*type_argument, node)?;
            self.type_argument_in_scope(node, *type_argument, &lowered)?;
            self.record_runtime_type_test(&lowered, span)?;
            type_args.push(lowered);
        }
        Ok(type_args)
    }

    /// The predicate of the call `node`, where `signature`, the signature
    /// the call reads its callee as, is a type guard's or an assertion's
    /// of a parameter or of `this` (CD-037): the checker's, so the asserted type is at the
    /// call's type arguments (upstream instantiates the declaration's),
    /// and a call has one exactly where TypeScript reads one (a
    /// declaration of a package whose predicate names no parameter is
    /// rendered, and read, as a plain function). The back end ignores it;
    /// the reads it narrows are the checker's (`narrowing`).
    fn call_predicate(
        &mut self,
        node: Node,
        signature: Option<SignatureId>,
    ) -> Step<Option<Box<TypePredicate>>> {
        let predicate = signature.map(|signature| self.signature_predicate(signature));
        let (kind, (subject, parameter_index), asserted) = match predicate {
            Some(SignaturePredicate::OfParameter {
                kind,
                parameter_index,
                asserted,
            }) => (
                kind,
                (PredicateSubject::Parameter, parameter_index),
                asserted,
            ),
            Some(SignaturePredicate::OfThis { kind, asserted }) => {
                (kind, (PredicateSubject::This, 0), asserted)
            }
            Some(SignaturePredicate::Absent | SignaturePredicate::Malformed) | None => {
                return Ok(None);
            }
        };
        let asserted_type = match asserted {
            Some(asserted) => self.lower_type_at(asserted, node)?,
            None => Type::Unknown,
        };
        Ok(Some(Box::new(TypePredicate {
            parameter_index,
            asserted_type,
            kind,
            subject,
        })))
    }

    /// The signature the checker resolved the call `node` to.
    pub(super) fn resolved_signature(&self, node: Node) -> Option<SignatureId> {
        self.expression_facts(node)
            .and_then(|facts| facts.signature)
    }

    /// A call of the function `value` of a package ([`Self::function_call`]),
    /// of the checker's type of the call, or of the declaration's where it
    /// keeps a value otherwise (`value_type`).
    fn lower_function_call(
        &mut self,
        node: Node,
        value: &'l ValueSymbol,
    ) -> Step<(TypedExprKind, Type)> {
        let ValueKind::Function {
            generics,
            params,
            ret,
            overloads,
            ..
        } = &value.kind
        else {
            // A defence: the callers pass a function.
            return Err(self.refuse_kind(node));
        };
        // Of an overloaded function (`human.ask`), the signature the call
        // resolved to, as upstream's `infer_overloaded_function_call` binds
        // the winning candidate (INT-091).
        let (generics, params, ret) = if overloads.is_empty() {
            (generics, params, ret)
        } else {
            match self.called_overload(node) {
                Some(0) => (generics, params, ret),
                Some(index) => match overloads.get(index.saturating_sub(1)) {
                    Some(overload) => (&overload.generics, &overload.params, &overload.ret),
                    None => return Err(self.refuse_kind(node)),
                },
                // A defence: the checker resolves a call of no error to
                // one of the declarations the global scope writes.
                None => return Err(self.refuse_kind(node)),
            }
        };
        let facts = self.parameter_facts(params);
        if let Some((dispatch, tool)) = self.library.virtual_function(&value.mangled_name) {
            if !generics.names.is_empty() {
                return Err(
                    self.refuse(node, "the call of a generic function of a virtual package")
                );
            }
            return self.virtual_call(node, (dispatch, tool), params, ret, &facts);
        }
        let callee = Callable {
            mangled: value.mangled_name.clone(),
            generics: &generics.names,
            params,
            ret: Some(ret),
            type_arguments: WrittenTypeArguments::Own,
            rest_slots: RestSlots::Resolved,
        };
        self.function_call(node, &callee, &facts)
    }

    /// The call `node` of the function `tool` of a virtual package
    /// (`@mcp/<server>`, `@tools`), of the parameters `params` and the
    /// declared result `ret`: the package's host dispatch, `VirtualCall`,
    /// as no Wasm function is the function's own (upstream's
    /// `static_call_expr`). Its arguments are bound as a package
    /// function's are. The host hands back what the tool returned, so a
    /// result declared as anything but `unknown` is the `Cast` that tests
    /// it is one (upstream's `checked_cast_around`), and a call whose
    /// result the back end cannot test is refused as such a cast is
    /// (`casts`).
    fn virtual_call(
        &mut self,
        node: Node,
        (dispatch, tool): (&submilli_front_end::VirtualDispatch, &str),
        params: &'l [Param],
        ret: &'l Type,
        facts: &ParameterFacts,
    ) -> Step<(TypedExprKind, Type)> {
        // (Type arguments of a function of none, the pin's TS2558 under a
        // directive, as a package function's call refuses them.)
        self.refuse_type_arguments(node)?;
        let args = self.bind_arguments(node, params, facts, None, GenericDefaults::Refused)?;
        self.externals
            .virtual_functions
            .entry((dispatch.package_name(), tool.to_string()))
            .or_default()
            .insert(facts.arity(params, 0, false));
        let call = TypedExprKind::VirtualCall {
            target: dispatch.clone(),
            tool: tool.to_string(),
            args,
        };
        if matches!(ret.peel(), Type::Unknown) {
            return Ok((call, Type::Unknown));
        }
        let ty = self.recorded_type(node)?;
        let ty = self.value_type(node, ret, ty)?;
        // (The program writes no cast: the check is of the declaration's
        // result, which the back end tests in part only, row `cast-targets`.)
        if self.untested_part(&ty).is_some() {
            return Err(self.refuse_untested_tool(
                node,
                (dispatch, tool),
                "the call of a function of a virtual package whose result the back end cannot test",
            ));
        }
        let span = self.span(node)?;
        let value = self.push_expr(call, span, Type::Unknown)?;
        let cast = TypedExprKind::Cast {
            value,
            target_ty: ty.clone(),
            check: Some(Box::new(ty.clone())),
        };
        Ok((cast, ty))
    }

    /// The STC0025 error at `node` of the use `construct` of the function
    /// `tool` of a virtual package, whose declared result no run-time test
    /// tells, with the repair, which is in the tool's declaration
    /// (upstream's error of the same call, P-0404).
    pub(super) fn refuse_untested_tool(
        &mut self,
        node: Node,
        (dispatch, tool): (&submilli_front_end::VirtualDispatch, &str),
        construct: &str,
    ) -> super::script::Stop {
        let name = literal_text(&format!("{}.{tool}", dispatch.package_name()));
        let note = format!(
            "the host hands back what `{name}` returned, and no test at run time shows that it is of the declared result: declare the tool's result as `unknown`, or as a type that a cast (`value as T`) tests"
        );
        self.refuse_with_note(node, construct, note)
    }

    /// The position of the declaration among a package function's (its
    /// own signature, then its overloads, in the order the global scope
    /// writes them, `ValueKind::function_signatures`) that the call `node`
    /// resolved to (the declaration an instance of a generic one is of).
    fn called_overload(&mut self, node: Node) -> Option<usize> {
        let signature = self.resolved_signature(node)?;
        let target = self.checker.sig(signature).target;
        let declared = if target.is_nil() { signature } else { target };
        let declaration = self.checker.sig(declared).declaration;
        if declaration.is_nil() || declaration.kind(self.ast) != SyntaxKind::FunctionDeclaration {
            return None;
        }
        self.declaration_position(declaration)
    }

    /// A call of the method `method` on the value `receiver`: `MethodCall`
    /// with the interface that declares the method. Where a parameter or
    /// the result sits in the back end's erased slot (`unknown`, a union),
    /// it is a `GenericMethodCall` whose flags box those arguments, as the
    /// back end's wrapper takes them (upstream's `infer_method_call`). A
    /// method with type parameters of its own (`xs.map(f)`, a generic
    /// construct signature, `new Map<K, V>()`) is called so too, boxing
    /// what its declaration types by a type parameter (upstream's
    /// `infer_generic_method_call`), and a type guard's or an assertion's
    /// call carries its predicate. An optional method is called as any:
    /// TypeScript accepts its call where it knows the method present
    /// (`o.m!()`, a narrowed `o.m()`; the pin's TS2722 otherwise), and the
    /// back end throws JavaScript's `TypeError` where it is absent.
    pub(super) fn lower_method_call(
        &mut self,
        node: Node,
        receiver: Node,
        method: &Method<'l>,
    ) -> Step<(TypedExprKind, Type)> {
        let signature = self.resolved_signature(node);
        let method = &self.called_method(node, method, signature)?;
        if matches!(method.key, MemberKey::Call | MemberKey::Construct)
            && let Some(filled) =
                crate::filled_length::filled_receiver(self.checker, self.ast, node)
        {
            return self.lower_filled_length(node, filled, method);
        }
        if method.generics().is_empty() {
            self.refuse_type_arguments(node)?;
        }
        // (Of a static a class inherits from a built-in's constructor, a use
        // of that class, `host_statics`.)
        if let MemberKey::Named(name) = method.key {
            self.note_host_static_use(node, receiver, (method.owner, name))?;
        }
        let (receiver, _) = self.lower_receiver(receiver)?;
        let facts = self.parameter_facts(method.params());
        let mark = self.kept_mark();
        let args = self.bind_arguments(
            node,
            method.params(),
            &facts,
            None,
            GenericDefaults::Refused,
        )?;
        // (A built-in's own static, which the back end calls by its name.)
        if matches!(method.key, MemberKey::Named(_))
            && super::members::PropertyRead::of(method.owner)
                == Some(super::members::PropertyRead::Constant)
        {
            self.forget_copied_list(node, mark, &args)?;
        }
        let type_args = self.method_type_arguments(node, method, signature)?;
        let ty = self.recorded_type(node)?;
        let typed = (type_args, ty.clone());
        let call = self.method_call(node, method, signature, receiver, args, &facts, typed)?;
        Ok((call, ty))
    }

    /// The `new Array(n)` (or `Array(n)`) `node` that the `.fill(v)` of the
    /// receiver `filled` fills at once (`filled_length`, INT-154), resolved
    /// to the length signature `length`: `Call` of the prelude's hidden
    /// `ArrayConstructor#withLength`, upstream's form (SUB-2806), which
    /// throws JavaScript's `RangeError` for an invalid length before the
    /// fill value runs. It gives `n` slots of `undefined` that the
    /// elements' type need not admit, so nothing else calls it. Its type is
    /// the receiver's, whose assertions and casts the walk steps through
    /// (`step_to_value`).
    fn lower_filled_length(
        &mut self,
        node: Node,
        filled: Node,
        length: &Method<'l>,
    ) -> Step<(TypedExprKind, Type)> {
        let params = length.params();
        let facts = self.parameter_facts(params);
        let args = self.bind_arguments(node, params, &facts, None, GenericDefaults::Refused)?;
        let ty = self.recorded_type(filled)?;
        let mangled = mangle::extend(&length.owner.mangled_name, "withLength");
        self.externals
            .functions
            .entry(mangled.clone())
            .or_default()
            .insert(facts.arity(params, 0, false));
        let call = TypedExprKind::Call {
            mangled,
            args,
            type_predicate: None,
        };
        Ok((call, ty))
    }

    /// The call `node` of the static method `sig` of a class, the function
    /// `mangled` (`classes`): `Call` of its mangled name, its class named
    /// with no value of its own. `below`: a copy's `this` reached it below
    /// the static the checker resolved the call to (`static_copies`), whose
    /// parameters are not the method's (a rest parameter over fixed ones,
    /// D-918), so the arguments are packed by its own declared slots, as a
    /// `new` of `this` constructing a subclass does (I-353).
    pub(super) fn lower_static_call(
        &mut self,
        node: Node,
        (owner, mangled): (&TypeSymbol, MangledName),
        sig: &'l submilli_front_end::MethodSig,
        below: bool,
    ) -> Step<(TypedExprKind, Type)> {
        let facts = self.parameter_facts(&sig.params);
        // (A static method of the script's class is a function of the
        // tree.)
        let rest_slots = if below
            || (!sig.generics.is_empty()
                && self
                    .library
                    .script()
                    .and_then(|script| script.of_entry(owner))
                    .is_some())
        {
            RestSlots::Declared
        } else {
            RestSlots::Resolved
        };
        let callee = Callable {
            mangled,
            generics: &sig.generics.names,
            params: &sig.params,
            ret: Some(&sig.ret),
            type_arguments: WrittenTypeArguments::Own,
            rest_slots,
        };
        self.function_call(node, &callee, &facts)
    }

    /// The method's own type arguments that the call `node` of `method`
    /// passes ([`Self::takes_type_arguments`]; none otherwise), of the
    /// signature the call reads the method as: lowered after the
    /// arguments and before the call's type, as a function's are.
    pub(super) fn method_type_arguments(
        &mut self,
        node: Node,
        method: &Method<'l>,
        signature: Option<SignatureId>,
    ) -> Step<Vec<Type>> {
        if !self.takes_type_arguments(method) {
            return Ok(Vec::new());
        }
        let mut type_args = self.call_type_arguments(node, signature, method.generics().len())?;
        // (A method of Submilli's own that takes them tests what it returns
        // by them: as a cast to each does, whose `check` they are.)
        if mangle::is_builtin(&method.owner.mangled_name) {
            let resolved =
                signature.and_then(|resolved| self.run_time_type_arguments(node, resolved));
            for (index, type_arg) in type_args.iter_mut().enumerate() {
                let written = resolved
                    .as_ref()
                    .and_then(|types| types.get(index))
                    .copied();
                let tested = match written {
                    Some(written) => self.tested_by_members(written, type_arg, node)?,
                    None => None,
                };
                let untested = self.untested_part(tested.as_ref().unwrap_or(type_arg));
                if let Some(untested) = untested {
                    return Err(
                        self.refuse_untested_type_argument(node, index, type_arg, &untested)
                    );
                }
                if let Some(tested) = tested {
                    let span = self.span(node)?;
                    self.record_runtime_type_test(&tested, span)?;
                    *type_arg = tested;
                }
            }
        }
        Ok(type_args)
    }

    /// The stop of the call `node`, whose value the runtime tests by the type
    /// argument `type_arg`, the `index`th (`r.json<T>()`), whose part
    /// `untested` the back end cannot test: the error of a cast to the type (rows `cast-erased`
    /// and `cast-targets`, O-40), at the argument as written, or at a call
    /// whose arguments TypeScript infers.
    fn refuse_untested_type_argument(
        &mut self,
        node: Node,
        index: usize,
        type_arg: &Type,
        untested: &super::casts::Untested,
    ) -> Stop {
        let ast = self.ast;
        let written = node.type_arguments(ast).iter().nth(index);
        let at = written.unwrap_or(node);
        let text =
            written.map_or_else(|| type_arg.to_string(), |written| self.source_text(written));
        let note_at = match self.span(at) {
            Ok(span) => span,
            Err(stop) => return stop,
        };
        let (help, note) = super::casts::untested_texts(untested);
        self.reject(
            at,
            untested.code(),
            format!("the result of this call cannot be checked at run time as `{text}`"),
            format!("the call checks its result as a cast to the type argument does: {help}"),
            (note_at, note),
        )
    }

    /// The method `method` as the call `node` of `signature`, the one the
    /// checker resolved the call to, names it: of a method of several
    /// signatures (`xs.filter(isString)`, `Array.from(s, f)`, a `new` of
    /// `Array`), at the one the call resolved to, whose parameters, type
    /// parameters and result the call has, as upstream's
    /// `infer_overloaded_method_call` binds the winning candidate (D-1020).
    pub(super) fn called_method(
        &mut self,
        node: Node,
        method: &Method<'l>,
        signature: Option<SignatureId>,
    ) -> Step<Method<'l>> {
        match self.method_at_signature(method, signature) {
            Some(called) => Ok(called),
            // A defence: the checker resolves a call of no error to a
            // signature the declaration of the method writes.
            None => Err(self.refuse_method(node, method, "overloaded")),
        }
    }

    /// `method` at the one of its signatures that `signature` is
    /// ([`Self::overload_position`]); `None` where it is none of them.
    pub(super) fn method_at_signature(
        &mut self,
        method: &Method<'l>,
        signature: Option<SignatureId>,
    ) -> Option<Method<'l>> {
        if method.sig.overloads.is_empty() {
            return Some(*method);
        }
        let overload = match self.overload_position(method.sig, signature?)? {
            0 => None,
            position => Some(method.sig.overloads.get(position.checked_sub(1)?)?),
        };
        Some(Method {
            overload,
            ..*method
        })
    }

    /// The position of `signature` among the signatures of the method
    /// `sig` (its own, then its overloads, in the order the global scope
    /// writes them, `MethodSig::signatures`), by its declaration. A
    /// union's signature (`getUnionSignatures`) is each of its members'
    /// that is one of the method's.
    pub(super) fn overload_position(
        &mut self,
        sig: &'l MethodSig,
        signature: SignatureId,
    ) -> Option<usize> {
        // (An instance of a generic signature keeps its declaration, and
        // an instance of a union's signature keeps the union's members
        // through its target.)
        let resolved = self.checker.sig(signature);
        let composite = match &resolved.composite {
            Some(composite) => Some(Rc::clone(composite)),
            None if resolved.target.is_nil() => None,
            None => self.checker.sig(resolved.target).composite.clone(),
        };
        let own = [signature];
        let candidates = match &composite {
            Some(composite) if composite.is_union => composite.signatures.as_slice(),
            _ => &own,
        };
        candidates.iter().find_map(|candidate| {
            let declaration = self.checker.sig(*candidate).declaration;
            if declaration.is_nil() {
                return None;
            }
            let symbol = self.checker.get_symbol_of_declaration(declaration);
            let declared = match self.class_member(symbol).map(|member| member.kind) {
                Some(
                    super::classes::ClassMemberKind::Method(_, declared)
                    | super::classes::ClassMemberKind::StaticMethod(_, declared),
                ) => declared,
                Some(_) => return None,
                None => match self.declared_member(declaration)?.kind {
                    MemberKind::Method(_, declared) => declared,
                    MemberKind::Property(_) => return None,
                },
            };
            if !std::ptr::eq(declared, sig) {
                return None;
            }
            self.declaration_position(declaration)
        })
    }

    /// The position of `declaration` among the declarations of its kind of
    /// its symbol.
    fn declaration_position(&mut self, declaration: Node) -> Option<usize> {
        let kind = declaration.kind(self.ast);
        let symbol = self.checker.get_symbol_of_declaration(declaration);
        self.checker
            .sym(symbol)
            .declarations
            .iter()
            .filter(|declared| declared.kind(self.ast) == kind)
            .position(|declared| *declared == declaration)
    }

    /// The refusal of the call `node` of `method`, which is `what`
    /// ("overloaded", "generic"): a method by its name, a signature as
    /// what it is.
    pub(super) fn refuse_method(&mut self, node: Node, method: &Method<'l>, what: &str) -> Stop {
        let owner = shortened(&method.owner.name);
        let construct = match method.key {
            MemberKey::Named(name) => {
                format!(
                    "a call of the {what} method `{}` of `{owner}`",
                    shortened(name)
                )
            }
            MemberKey::Call => format!("a call of the {what} call signature of `{owner}`"),
            MemberKey::Construct => {
                format!("a `new` of the {what} construct signature of `{owner}`")
            }
        };
        self.refuse(node, &construct)
    }

    /// The call of `method` on `receiver` with the bound arguments `args`
    /// (for the parameters `facts` describes), with the type arguments it
    /// passes ([`Self::method_type_arguments`]) and of the type `ty`:
    /// `MethodCall`, or `GenericMethodCall` where an argument or the
    /// result sits in the erased slot or the call passes the method's own
    /// type arguments (see [`Self::lower_method_call`]). `signature` is
    /// the signature the call reads the method as: the one the call
    /// `node` resolved to, or, in a dispatch, the method's among the
    /// values of its group.
    pub(super) fn method_call(
        &mut self,
        node: Node,
        method: &Method<'l>,
        signature: Option<SignatureId>,
        receiver: ExprId,
        args: Vec<ExprId>,
        facts: &ParameterFacts,
        (type_args, ty): (Vec<Type>, Type),
    ) -> Step<TypedExprKind> {
        let (owner, sig) = (method.owner, method.sig);
        let (params, ret) = (method.params(), method.ret());
        let member = match method.key {
            // The member's name, at the span of the node that names it.
            MemberKey::Named(name) => Member::Named(Ident {
                name: name.to_string(),
                span: self.span(method.at)?,
            }),
            // A signature has no name in the source: the callee's span.
            MemberKey::Call => Member::CallSignature(self.span(method.at)?),
            MemberKey::Construct => Member::ConstructSignature(self.span(method.at)?),
        };
        let iface = owner.mangled_name.clone();
        // A private method (`o.#m()`) names its declaring class
        // (`private_names`).
        let private_name = sig.private_name.then(|| iface.clone());
        let type_predicate = self.call_predicate(node, signature)?;
        self.externals
            .methods
            .entry((iface.clone(), MethodKey::from(method.key)))
            .or_default()
            .insert(facts.arity(params, type_args.len(), type_predicate.is_some()));
        // A method of a generic interface, or one with type parameters of
        // its own, boxes what its declaration types by a type parameter
        // (upstream's `infer_generic_method_call`); any other what sits in
        // the erased slot (`infer_method_call`).
        let of_generic = !method.generics().is_empty()
            || matches!(&owner.kind, TypeKind::Interface { generics, .. } | TypeKind::Class { generics, .. } if !generics.is_empty());
        let (boxed, boxes, boxed_result) = if of_generic {
            (&facts.erased, facts.erases, result_is_erased(ret))
        } else {
            (&facts.boxed, facts.boxes, needs_box(ret))
        };
        if !boxed_result && !boxes && type_args.is_empty() {
            return Ok(TypedExprKind::MethodCall {
                private_name,
                receiver,
                iface,
                member,
                args,
                type_predicate,
            });
        }
        let args = args
            .into_iter()
            .zip(boxed.iter().copied())
            .map(|(expr, is_generic)| GenericArgument { expr, is_generic })
            .collect();
        // The result comes back in the erased slot and is cast to the
        // declared type, which is the call's (`declared_call_type`).
        let return_cast = if boxed_result { Some(ty) } else { None };
        Ok(TypedExprKind::GenericMethodCall {
            private_name,
            receiver,
            iface,
            member,
            type_args,
            args,
            return_cast,
            type_predicate,
        })
    }

    /// Whether a call of `method` passes the method's own type arguments
    /// (upstream's `infer_generic_method_call`): a generic method of a
    /// program's or a caller's interface takes them by position, and one
    /// of an interface of Submilli itself (the prelude, a `submilli:`
    /// package) only where its package lists it as generic at run time
    /// (`runtime_generics`: `Response#json<T>`).
    fn takes_type_arguments(&self, method: &Method<'l>) -> bool {
        if method.generics().is_empty() {
            return false;
        }
        let iface = &method.owner.mangled_name;
        if !mangle::is_builtin(iface) {
            return true;
        }
        self.library.is_runtime_generic(&method.key.symbol(iface))
    }

    /// `BigInt.fromString(s)` (INT-020): the back end's intrinsic
    /// (`Intrinsic::BigIntFromString`), after the receiver `left`, which
    /// JavaScript evaluates first (`EffectThen`), unless it is the global
    /// scope's `BigInt` itself, whose read has no effect.
    fn lower_big_int_from_string(&mut self, node: Node, left: Node) -> Step<(TypedExprKind, Type)> {
        let receiver = super::expressions::skip_parentheses(self.ast, left);
        let effect = if receiver.kind(self.ast) == SyntaxKind::Identifier
            && self.unbound_symbol(receiver).is_some()
        {
            None
        } else {
            Some(self.lower_expression(receiver)?.0)
        };
        let Some(effect) = effect else {
            return self.lower_intrinsic_call(node, Intrinsic::BigIntFromString);
        };
        let span = self.span(node)?;
        self.enter(node)?;
        let call = self
            .lower_intrinsic_call(node, Intrinsic::BigIntFromString)
            .and_then(|(kind, ty)| Ok((self.push_expr(kind, span, ty.clone())?, ty)));
        self.leave();
        let (result, ty) = call?;
        Ok((TypedExprKind::EffectThen { effect, result }, ty))
    }

    /// `assert(…)`, `JSON.parse(…)` or `JSON.stringify(…)`.
    fn lower_intrinsic_call(
        &mut self,
        node: Node,
        intrinsic: Intrinsic,
    ) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        self.refuse_type_arguments(node)?;
        let args = match intrinsic {
            // The message a call leaves out is the parameter's default.
            // An intrinsic's parameters are the contract's, one or two.
            Intrinsic::Assert | Intrinsic::JsonParse | Intrinsic::BigIntFromString => {
                let params = intrinsic.params();
                let facts = ParameterFacts::of(&params);
                self.bind_arguments(node, &params, &facts, None, GenericDefaults::Refused)?
            }
            Intrinsic::JsonStringify => {
                // The written arguments, as the back end reads them
                // (upstream's `infer_json_stringify_call`): the value,
                // the replacer (`null` or `undefined`, as the internal
                // file declares it) and the indent. Every value:
                // JavaScript gives `undefined` for a function and for
                // `undefined`, at the type `string` TypeScript gives the
                // call (row `json-stringify-undefined`).
                let arguments = self.call_arguments(node);
                if arguments.iter().any(|argument| {
                    argument
                        .written()
                        .is_some_and(|written| written.kind(ast) == SyntaxKind::SpreadElement)
                }) {
                    let args = self.stringify_spread_arguments(node)?;
                    let ty = self.recorded_type(node)?;
                    return Ok((
                        TypedExprKind::IntrinsicCall {
                            kind: intrinsic,
                            args,
                        },
                        ty,
                    ));
                }
                // A defence: the pin rejects a call of another arity
                // (TS2554).
                if arguments.is_empty() || arguments.len() > 3 {
                    return Err(self.refuse_arity(node));
                }
                let mut args = Vec::with_capacity(arguments.len());
                for argument in arguments {
                    args.push(self.lower_argument(argument)?.0);
                }
                args
            }
            // A defence: the internal file declares no other intrinsic.
            _ => return Err(self.refuse_kind(node)),
        };
        let ty = self.recorded_type(node)?;
        Ok((
            TypedExprKind::IntrinsicCall {
                kind: intrinsic,
                args,
            },
            ty,
        ))
    }

    /// A call of the script's generic function `mangled`, of the signature
    /// `signature`: `GenericCall` with the type arguments the checker
    /// inferred or the call wrote.
    pub(super) fn lower_generic_call(
        &mut self,
        node: Node,
        mangled: MangledName,
        signature: &Rc<GenericSignature>,
    ) -> Step<(TypedExprKind, Type)> {
        // The arguments first, bound to the parameters (INT-037): one that
        // reads a declaration refused elsewhere is that error's, and the
        // type argument inferred from it no second one. A rest parameter's
        // array is of its declared elements (upstream's `pack_rest_tail` of
        // a generic call), boxed as its own slot is.
        // A rest parameter of a union or an intersection packs the declared
        // member or part the arguments are of at the instance
        // (`bind_by_function_type`, I-250, D-479).
        let names = self.own_type_parameter_names(self.resolved_signature(node));
        let mark = self.kept_mark();
        let bound = self.bind_by_function_type(
            node,
            &signature.params,
            signature.optional,
            signature.has_rest,
            &names,
            None,
        )?;
        self.forget_copied_list(node, mark, &bound)?;
        let args = bound
            .into_iter()
            .zip(&signature.params)
            .map(|(expr, param)| GenericArgument {
                expr,
                is_generic: param.lowers_to_erased_slot(),
            })
            .collect();
        let resolved = self.resolved_signature(node);
        let type_args = self.call_type_arguments(node, resolved, signature.type_parameters)?;
        let ty = self.recorded_type(node)?;
        // A result declared as a type parameter, as `unknown`, as a union
        // or as a refinement of one of them comes back in the erased slot.
        let erased = generic_result_is_erased(&signature.ret);
        let return_cast = if erased { Some(ty.clone()) } else { None };
        let type_predicate = self.own_call_predicate(node)?;
        Ok((
            TypedExprKind::GenericCall {
                mangled,
                type_args,
                args,
                return_cast,
                type_predicate,
            },
            ty,
        ))
    }

    /// The predicate of the call `node` by the signature it resolved to
    /// ([`Self::call_predicate`]): a call of a function of the script.
    pub(super) fn own_call_predicate(&mut self, node: Node) -> Step<Option<Box<TypePredicate>>> {
        let signature = self.resolved_signature(node);
        self.call_predicate(node, signature)
    }

    /// The receiver of a member, `node`, lowered. A value whose type is a
    /// type parameter is viewed through the parameter's bound: a `Cast` to
    /// the refinement of the parameter by the bound, with no check, as the
    /// bound is proven. Gives the receiver and its type. A key that waits
    /// to run after the receiver (`held_key`) runs so, the receiver held
    /// while it does.
    pub(super) fn lower_receiver(&mut self, node: Node) -> Step<(ExprId, Type)> {
        let receiver = super::expressions::skip_parentheses(self.ast, node);
        let Some(key) = self.take_held_key(receiver) else {
            return self.lower_receiver_value(receiver);
        };
        // A view of the value (a part's of its intersection, `view_as_part`,
        // a class's, `view_as_class`, or a type parameter's through its
        // bound) is of the held receiver, a level above the hold.
        if let Some((class, checked)) = self.take_class_view(receiver) {
            self.enter(receiver)?;
            let viewed = self
                .lower_held_receiver(receiver, key)
                .and_then(|(held, _)| self.class_view(receiver, held, (class, checked)));
            self.leave();
            return viewed;
        }
        let part = self.take_part_view(receiver);
        // (A generic indexed access is viewed through its constraint so,
        // I-370.)
        let parameter = self
            .expression_facts(receiver)
            .map(|facts| facts.ty)
            .filter(|ty| {
                self.checker
                    .ty(*ty)
                    .flags
                    .intersects(TypeFlags::TYPE_PARAMETER)
                    || self.is_bounded_indexed_access(*ty)
                    || self.is_bounded_conditional(*ty)
            });
        // (So is a utility type over a type parameter, I-429.)
        let utility = self.receiver_view_of(receiver);
        if part.is_none() && parameter.is_none() {
            let Some(view) = utility else {
                return self.lower_held_receiver(receiver, key);
            };
            self.enter(receiver)?;
            let viewed = self
                .lower_held_receiver(receiver, key)
                .and_then(|(held, ty)| self.utility_cast(receiver, held, ty, view));
            self.leave();
            return viewed;
        }
        self.enter(receiver)?;
        let viewed = self
            .lower_held_receiver(receiver, key)
            .and_then(|(held, ty)| {
                let refined = match (part, parameter) {
                    (Some(part), _) => {
                        let around = self.recorded_checker_type(receiver);
                        self.part_view_type(receiver, ty, part, around)?
                    }
                    (None, Some(parameter)) => self.refined_by_bound(receiver, parameter, ty)?,
                    // A defence: one view is taken above.
                    (None, None) => return Err(self.refuse_kind(receiver)),
                };
                let span = self.span(receiver)?;
                let cast = self.push_expr(
                    TypedExprKind::Cast {
                        value: held,
                        target_ty: refined.clone(),
                        check: None,
                    },
                    span,
                    refined.clone(),
                )?;
                Ok((cast, refined))
            });
        self.leave();
        viewed
    }

    /// The value `receiver` held while the key `key` runs
    /// (`hold_for_key`), with no view.
    fn lower_held_receiver(&mut self, receiver: Node, key: Node) -> Step<(ExprId, Type)> {
        let ((value, ty), reached) = self.reach(|lowerer| lowerer.lower_expression(receiver))?;
        covered_view(&ty)?;
        let held = self.hold_for_key(receiver, value, ty.clone(), reached, key)?;
        Ok((held, ty))
    }

    /// The receiver `receiver` of a member, lowered (see
    /// [`Self::lower_receiver`]).
    fn lower_receiver_value(&mut self, receiver: Node) -> Step<(ExprId, Type)> {
        // A value viewed as a class's instance (`view_as_class`), a level
        // of the tree above it.
        if let Some((class, checked)) = self.take_class_view(receiver) {
            self.enter(receiver)?;
            let viewed = self
                .lower_expression(receiver)
                .and_then(|(value, _)| self.class_view(receiver, value, (class, checked)));
            self.leave();
            return viewed;
        }
        // A value viewed as a part of its intersection (`view_as_part`):
        // the view is a level of the tree above the value.
        if let Some(part) = self.take_part_view(receiver) {
            self.enter(receiver)?;
            let viewed = self.lower_part_view(receiver, part);
            self.leave();
            return viewed;
        }
        let recorded = self.expression_facts(receiver).map(|facts| facts.ty);
        let generic = recorded.filter(|ty| {
            self.checker
                .ty(*ty)
                .flags
                .intersects(TypeFlags::TYPE_PARAMETER)
        });
        // A generic intersection is viewed through its constraint, as a type
        // parameter's value through its bound: one whose values are a
        // primitive's (`x.length` of a `T & { e?: number }`, `T extends
        // string`, I-173), and a type parameter's value made non-nullable
        // (`t!.indexOf(3)` of a `t: T`, `T extends number[] | undefined`,
        // whose `t!` is `T & {}`, the prelude's `NonNullable<T>`; `t!.k`,
        // `t!.m()` of `T extends M | undefined`: I-258).
        // A generic indexed access (`p[k].x` of a `P[K]`, `K extends "a" |
        // "b"`; a copy of one, `{ ...p[k] }`, is of its type) is viewed
        // through its constraint, as TypeScript reads its members through
        // its apparent type (I-370).
        let generic = generic.or_else(|| {
            recorded.filter(|ty| {
                self.is_primitive_generic_intersection(receiver)
                    || self.is_non_nullable_generic(*ty)
                    || self.is_bounded_indexed_access(*ty)
                    || self.is_bounded_conditional(*ty)
                    || self.is_generic_union_of_arrays(*ty)
            })
        });
        if let Some(parameter) = generic {
            // The view is a level of the tree above the value.
            self.enter(receiver)?;
            let viewed = self.lower_bound_view(receiver, parameter);
            self.leave();
            return viewed;
        }
        // A utility type over a type parameter (`o.w` of an `o: Omit<T,
        // "v">`, I-429) is viewed as the utility at the parameter's base
        // constraint, as a type parameter's value through its bound.
        if let Some(view) = self.receiver_view_of(receiver) {
            self.enter(receiver)?;
            let viewed = self.lower_utility_view(receiver, view);
            self.leave();
            return viewed;
        }
        self.lower_expression(receiver)
    }

    /// Whether `ty` is a union of arrays (or of byte arrays), one of them a
    /// type parameter's value bounded by one (`U | [number, string]` of a `U
    /// extends string[]`): the method they share is called on the union with
    /// each parameter as its bound, as a parameter's own value is viewed
    /// (I-583). One look a member.
    pub(super) fn is_generic_union_of_arrays(&mut self, ty: TypeId) -> bool {
        let crate::prelude::TypeData::Union(union) = &self.checker.ty(ty).data else {
            return false;
        };
        let members = union.union_or_intersection.types.to_vec();
        self.checker.is_generic_object_type(ty)
            && !self.generic_only_through_tuples(ty)
            && members
                .into_iter()
                .all(|member| !matches!(self.kind_test(member), super::dispatch::Test::Tag))
    }

    /// The value `receiver`, of a utility type over a type parameter,
    /// lowered and viewed as `view`, the utility at the parameter's base
    /// constraint (`utility_view`): a `Cast` with no check to the
    /// refinement of its lowered type by the view's.
    fn lower_utility_view(&mut self, receiver: Node, view: TypeId) -> Step<(ExprId, Type)> {
        let (value, value_ty) = self.lower_expression(receiver)?;
        covered_view(&value_ty)?;
        self.utility_cast(receiver, value, value_ty, view)
    }

    /// The refinement of `value_ty`, the lowered type of the value
    /// `receiver` of a utility type over a type parameter, by `view`, the
    /// utility at the parameter's base constraint (`utility_view`).
    pub(super) fn utility_refinement(
        &mut self,
        receiver: Node,
        value_ty: Type,
        view: TypeId,
    ) -> Step<Type> {
        let lowered = self.lower_type_at(view, receiver)?;
        let refined = Type::Refined {
            original: Box::new(value_ty),
            ty: Box::new(lowered),
        };
        // The refinement is a level above the view: every type of the tree
        // is within the contract's limits.
        if let Err(exceeded) = check(&refined) {
            let span = self.span(receiver)?;
            return Err(Stop::Failed(
                TypeLimit::from(exceeded).into_failure(Some(span)),
            ));
        }
        Ok(refined)
    }

    /// The value `value` of the receiver `receiver`, of the lowered type
    /// `value_ty`, viewed as `view` ([`Self::lower_utility_view`]).
    fn utility_cast(
        &mut self,
        receiver: Node,
        value: ExprId,
        value_ty: Type,
        view: TypeId,
    ) -> Step<(ExprId, Type)> {
        let refined = self.utility_refinement(receiver, value_ty, view)?;
        let span = self.span(receiver)?;
        let cast = self.push_expr(
            TypedExprKind::Cast {
                value,
                target_ty: refined.clone(),
                check: None,
            },
            span,
            refined.clone(),
        )?;
        Ok((cast, refined))
    }

    /// The value `receiver` viewed as `part`, a part of its intersection:
    /// a `Cast` with no check to the refinement of the value's type by the
    /// part, as the value is one of the part.
    fn lower_part_view(&mut self, receiver: Node, part: TypeId) -> Step<(ExprId, Type)> {
        let (value, value_ty) = self.lower_expression(receiver)?;
        covered_view(&value_ty)?;
        let around = self.recorded_checker_type(receiver);
        let refined = self.part_view_type(receiver, value_ty, part, around)?;
        // (The tree has a class's `this`, narrowed to its class and a part
        // more, as the class's instance: that part is no view of it.)
        if let Type::Refined { original, ty } = &refined
            && original == ty
        {
            let own = (**original).clone();
            return Ok((value, own));
        }
        let span = self.span(receiver)?;
        let cast = self.push_expr(
            TypedExprKind::Cast {
                value,
                target_ty: refined.clone(),
                check: None,
            },
            span,
            refined.clone(),
        )?;
        Ok((cast, refined))
    }

    /// The value `value` of the receiver `receiver` viewed as the instance
    /// of the class `class` (the class's declared type), which every value
    /// of the receiver is: a `Cast` with no check, an upcast the checker
    /// proved (`classes`' `view_class_receiver`); checked where `checked`
    /// says, of a value written as no class's instance, an intersection's
    /// object type (`private_names`).
    fn class_view(
        &mut self,
        receiver: Node,
        value: ExprId,
        (class, checked): (TypeId, bool),
    ) -> Step<(ExprId, Type)> {
        let ty = self.lower_type_at(class, receiver)?;
        // A value the tree types as that instance already (a union of the
        // class and its `this`, `B | this`, is the class's instance) is
        // read as it is: no cast to its own type. So is one it types as an
        // instance of one class that extends it (a `this` narrowed to `(this
        // & X) | (this & Y)`, the class's own instance, whose base declares
        // the member, I-605).
        if let Ok(expression) = self.typed_ast.try_expr(value)
            && (expression.ty == ty || (!checked && matches!(expression.ty, Type::ClassRef { .. })))
        {
            return Ok((value, expression.ty.clone()));
        }
        let span = self.span(receiver)?;
        let cast = self.push_expr(
            TypedExprKind::Cast {
                value,
                target_ty: ty.clone(),
                check: checked.then(|| Box::new(ty.clone())),
            },
            span,
            ty.clone(),
        )?;
        if checked {
            self.externals.casts.insert(cast);
        }
        Ok((cast, ty))
    }

    /// The checker's type of the value `receiver`, as the check recorded it.
    pub(super) fn recorded_checker_type(&self, receiver: Node) -> Option<TypeId> {
        self.expression_facts(receiver).map(|facts| facts.ty)
    }

    /// The value `receiver`, of the checker's type `parameter` (a type
    /// parameter's, a generic value's, or a union that holds one),
    /// lowered and viewed through `parameter`'s base constraint: a `Cast`
    /// with no check to the refinement of its lowered type.
    pub(super) fn lower_bound_view(
        &mut self,
        receiver: Node,
        parameter: TypeId,
    ) -> Step<(ExprId, Type)> {
        let bound = self.viewed_bound(parameter);
        self.lower_view_through(receiver, bound)
    }

    /// The bound a value of the type parameter `parameter` is viewed
    /// through. A bound that is itself a type parameter (`U extends T`)
    /// has its bound's members: the first bound that is none, which the
    /// checker resolves. One that is a generic mapped type (`{ [P in K |
    /// "id"]: string }`) is read through its own view, as a value of it is.
    pub(super) fn viewed_bound(&mut self, parameter: TypeId) -> TypeId {
        let bound = self.checker.get_base_constraint_of_type(parameter);
        if bound.is_nil()
            || !self
                .checker
                .ty(bound)
                .object_flags
                .intersects(ObjectFlags::MAPPED)
        {
            return bound;
        }
        self.utility_view(bound).unwrap_or(bound)
    }

    /// [`Self::lower_bound_view`] through the checker's type `bound`: the
    /// base constraint of the value's type, or the generic function type an
    /// instantiation expression instantiates through (`generic_values`'
    /// `generic_function_bounded`).
    pub(super) fn lower_view_through(
        &mut self,
        receiver: Node,
        bound: TypeId,
    ) -> Step<(ExprId, Type)> {
        let (value, value_ty) = self.lower_expression(receiver)?;
        covered_view(&value_ty)?;
        // A value read at its bound already (an element by a key of a type
        // parameter of one name on values read through their interfaces,
        // `keyed`, I-442) is no generic value to view.
        if !super::validate::is_generic_value(&value_ty)
            && !bound.is_nil()
            && self.lower_type_at(bound, receiver)? == value_ty
        {
            return Ok((value, value_ty));
        }
        let refined = self.refined_by(receiver, bound, value_ty)?;
        let span = self.span(receiver)?;
        let cast = self.push_expr(
            TypedExprKind::Cast {
                value,
                target_ty: refined.clone(),
                check: None,
            },
            span,
            refined.clone(),
        )?;
        Ok((cast, refined))
    }

    /// The refinement of `value_ty`, the lowered type parameter
    /// `parameter` of the value `receiver`, by the parameter's bound, which
    /// the value's members are read from.
    pub(super) fn refined_by_bound(
        &mut self,
        receiver: Node,
        parameter: TypeId,
        value_ty: Type,
    ) -> Step<Type> {
        let bound = self.viewed_bound(parameter);
        self.refined_by(receiver, bound, value_ty)
    }

    /// [`Self::refined_by_bound`] by the checker's type `bound`.
    pub(super) fn refined_by(
        &mut self,
        receiver: Node,
        bound: TypeId,
        value_ty: Type,
    ) -> Step<Type> {
        // A defence: the pin finds no member on a type parameter of no
        // bound (TS2339).
        if bound.is_nil()
            || self
                .checker
                .ty(bound)
                .flags
                .intersects(TypeFlags::TYPE_PARAMETER)
        {
            return Err(self.refuse_kind(receiver));
        }
        let lowered = self.lower_type_at(bound, receiver)?;
        let refined = Type::Refined {
            original: Box::new(value_ty),
            ty: Box::new(lowered),
        };
        // The refinement is a level above its bound: every type of the
        // tree is within the contract's limits.
        if let Err(exceeded) = check(&refined) {
            let span = self.span(receiver)?;
            return Err(Stop::Failed(
                TypeLimit::from(exceeded).into_failure(Some(span)),
            ));
        }
        Ok(refined)
    }

    /// Whether the checker's type `ty` is a generic indexed access (`I[K]`,
    /// `this[K]`, `P[K]` of a key of a type parameter, an erased slot of
    /// the tree) whose base constraint is no type parameter: TypeScript
    /// reads such a value through that constraint (`getBaseConstraintOfType`;
    /// `getApparentType` for a member or a signature, the constraint for an
    /// operator), so the lowering views it through it as a type parameter's
    /// value through its bound (I-363, I-364, I-370). (The checker defers
    /// only a generic access: any other is resolved when it is made.) Only
    /// one the tree holds as its own type (an alias's label aside, `U<K>` of
    /// a `type U<K> = { [P in K]: … }[K]`, I-509), the erased slot: a class's
    /// statics by such a key (`(typeof C)[K]`, of the class's value, which
    /// no type of the tree is) are read at the constraint already
    /// (`class_keys`).
    pub(super) fn is_bounded_indexed_access(&mut self, ty: TypeId) -> bool {
        if !self
            .checker
            .ty(ty)
            .flags
            .intersects(TypeFlags::INDEXED_ACCESS)
        {
            return false;
        }
        let bound = self.checker.get_base_constraint_of_type(ty);
        !bound.is_nil()
            && !self
                .checker
                .ty(bound)
                .flags
                .intersects(TypeFlags::TYPE_PARAMETER)
            && matches!(
                self.lower_type(ty),
                Ok(Some(lowered)) if matches!(super::elements::unlabeled(&lowered), Type::IndexedAccess { .. })
            )
    }

    /// Whether the checker's type `ty` is a deferred conditional type (`T
    /// extends string ? never : T`, `Extract<T, object>`) of an object's base
    /// constraint, through which TypeScript reads its members as it does an
    /// indexed access's ([`Self::is_bounded_indexed_access`], I-598), and the
    /// tree writes it as one the validator knows (`Parameters<F>`, a rest
    /// parameter's, is read as it is).
    pub(super) fn is_bounded_conditional(&mut self, ty: TypeId) -> bool {
        let conditional = TypeFlags::CONDITIONAL;
        if !self.checker.ty(ty).flags.intersects(conditional) {
            return false;
        }
        let bound = self.checker.get_base_constraint_of_type(ty);
        !bound.is_nil()
            && self.checker.ty(bound).flags.intersects(TypeFlags::OBJECT)
            && matches!(self.lower_type(ty), Ok(Some(lowered)) if super::validate::is_conditional_value(&lowered))
    }

    /// A defence: the pin rejects type arguments to a callee of no type
    /// parameter (TS2558).
    pub(super) fn refuse_type_arguments(&mut self, node: Node) -> Step<()> {
        if node.type_arguments(self.ast).is_empty() {
            Ok(())
        } else {
            Err(self.refuse_kind(node))
        }
    }

    /// The arguments of the call `node` for the declared parameters
    /// `params`, one per parameter (upstream's `bind_param_call_args`):
    /// the written ones in order, then each omitted parameter's default,
    /// and the ones past the fixed parameters packed into the rest
    /// parameter's array. The written arguments are recorded as the call's
    /// `authored_arguments` when the call has a rest parameter or leaves
    /// an argument out.
    pub(super) fn bind_arguments(
        &mut self,
        node: Node,
        params: &[Param],
        facts: &ParameterFacts,
        held: Option<&HeldArguments<'_>>,
        generic_defaults: GenericDefaults,
    ) -> Step<Vec<ExprId>> {
        let fixed = facts.fixed;
        // The signature the call resolved to, whose types are the
        // checker's: a generic interface's method has them by the
        // receiver's type arguments (`push` of a `string[]`).
        let signature = match held {
            Some(held) => Some(held.signature),
            None => self.resolved_signature(node),
        };
        let packing = match facts.rest {
            RestParameter::None => Packing::None,
            RestParameter::Packed | RestParameter::Tuple => {
                self.rest_packing(node, signature, fixed)?
            }
            RestParameter::Generic => self.generic_rest_packing(node, signature, fixed)?,
            RestParameter::Unpacked => {
                let construct = format!(
                    "a call that packs its arguments into `{}`",
                    self.parameter_text(node, fixed)
                );
                return Err(self.refuse(node, &construct));
            }
        };
        let callee = Callee {
            params,
            facts,
            packing,
            signature,
            generic_defaults,
        };
        let bound = self.bind_packing(node, &callee, held.map(|held| held.temps));
        self.forget_packed_argument_slots(node);
        bound
    }

    /// [`Self::bind_arguments`] of a call whose rest parameter, if it has
    /// one, takes the arguments past the fixed ones as `packing` says;
    /// `held` the temporaries of its written arguments, where they are
    /// held. A call with a spread argument is bound by its positions at
    /// run time (`spreads`). A tagged template's arguments are its template
    /// object and its substitutions (`templates`), none of them a spread.
    ///
    /// A call of a callee with a rest parameter is noted in the tree's
    /// `rest_packed_calls`, as upstream's `pack_rest_tail` notes every call
    /// it packs: its rest slot holds the packed array, which the back end
    /// passes to a closure of a rest parameter as that parameter's array
    /// (a method of an interface found by its name on the object, the
    /// prelude's `console.log` since SUB-2582, D-704).
    fn bind_packing(
        &mut self,
        node: Node,
        callee: &Callee<'_>,
        held: Option<&[super::dispatch::Temporary]>,
    ) -> Step<Vec<ExprId>> {
        let bound = match self.facts_at_instance(node, callee) {
            Some(facts) => {
                let callee = Callee {
                    params: callee.params,
                    facts: &facts,
                    packing: callee.packing.clone(),
                    signature: callee.signature,
                    generic_defaults: callee.generic_defaults,
                };
                self.bind_packing_of(node, &callee, held)?
            }
            None => self.bind_packing_of(node, callee, held)?,
        };
        if callee.packing.has_rest() {
            let span = self.span(node)?;
            self.keep_rest_packed_call(span);
        }
        Ok(bound)
    }

    /// The facts of the callee's parameters at the instance the call `node`
    /// is of, where a call of it may leave out arguments that its declared
    /// parameters ask for: those of a type parameter the instance gives
    /// `void` (`new Box<void>().put(2)` of a `put(a: number, b: T)`,
    /// TypeScript's `getMinArgumentCount` of the instantiated signature).
    /// `None` where the declared facts say it all.
    fn facts_at_instance(&mut self, node: Node, callee: &Callee<'_>) -> Option<ParameterFacts> {
        let ast = self.ast;
        let facts = callee.facts;
        let arguments = self.call_arguments(node);
        let spread = arguments.iter().any(|argument| {
            argument
                .written()
                .is_some_and(|written| written.kind(ast) == SyntaxKind::SpreadElement)
        });
        if !spread && arguments.len() >= facts.required {
            return None;
        }
        let signature = callee.signature?;
        let mut required = facts.required;
        let mut undefined_when_omitted = facts.undefined_when_omitted.clone();
        while let Some(last) = required.checked_sub(1)
            && last < facts.fixed
            && let Some(omitted) = undefined_when_omitted.get_mut(last)
        {
            let is_omittable = callee.params.get(last).is_some_and(Param::is_omittable);
            if !*omitted && !is_omittable {
                let ty = self
                    .checker
                    .get_type_at_position_exported(signature, i32::try_from(last).ok()?);
                if !self.checker.maybe_type_of_kind(ty, TypeFlags::VOID) {
                    break;
                }
                *omitted = true;
            }
            required = last;
        }
        (required < facts.required).then(|| ParameterFacts {
            required,
            undefined_when_omitted,
            ..facts.clone()
        })
    }

    /// Whether a call of `callee` with `count` written arguments leaves out an
    /// element of its rest parameter's tuple that the declaration does not
    /// write as `void` (`emit()` of an `emit(...a: [value: T])` at `void`):
    /// the callee's body reads the element at the type parameter, as one that
    /// is there, and the packed tuple holds none (D-1846, I-3328).
    fn leaves_out_a_parameters_void(&mut self, callee: &Callee<'_>, count: usize) -> bool {
        let (Packing::Tuple(tuple) | Packing::Viewed { tuple, .. }) = &callee.packing else {
            return false;
        };
        let required = callee.facts.fixed.saturating_add(tuple.required_len());
        let Some(signature) = callee.signature else {
            return false;
        };
        let target = self.checker.sig(signature).target;
        let declared = if target.is_nil() { signature } else { target };
        (count.max(callee.facts.fixed)..required).any(|position| {
            let Ok(position) = i32::try_from(position) else {
                return true;
            };
            let ty = self
                .checker
                .get_type_at_position_exported(declared, position);
            !self.checker.maybe_type_of_kind(ty, TypeFlags::VOID)
        })
    }

    /// [`Self::bind_packing`]'s arguments.
    fn bind_packing_of(
        &mut self,
        node: Node,
        callee: &Callee<'_>,
        held: Option<&[super::dispatch::Temporary]>,
    ) -> Step<Vec<ExprId>> {
        let ast = self.ast;
        let arguments = self.call_arguments(node);
        let (params, facts, packing) = (callee.params, callee.facts, &callee.packing);
        let fixed = facts.fixed;
        // A defence: TypeScript passes a rest parameter of a type
        // parameter's type the call does not instantiate only the spread of
        // a value of that type (TS2345): one spread, past the fixed
        // arguments, of an operand of the rest parameter's own type
        // (INT-050's review, round 10: anything else is the pin's error).
        if let Packing::Generic(rest) = packing
            && !self.spreads_the_rest_alone(node, callee.signature, fixed)
        {
            let construct = format!("a call that packs its arguments into `{rest}`");
            // (Where the leading arguments, read as the pin reads them, do
            // not fit the fixed parameters, the pin's error, which covers
            // the refusal: no directive hides it, row
            // `suppression-directives`.)
            if !self.leading_arguments_fit(node, callee.signature, fixed) {
                let note = "TypeScript rejects these arguments, which the fixed parameters do not take, with an error that covers this refusal (no suppression directive hides it, row `suppression-directives`): pass arguments the parameters take".to_string();
                return Err(self.refuse_with_note(node, &construct, note));
            }
            return Err(self.refuse(node, &construct));
        }
        if let Some(first) = arguments.iter().position(|argument| {
            argument
                .written()
                .is_some_and(|written| written.kind(ast) == SyntaxKind::SpreadElement)
        }) {
            return self.bind_spread(node, callee, held, first);
        }
        // A defence: the pin rejects a call of another arity (TS2554,
        // TS2555). A dispatched call (held arguments) passes what the
        // union's signature takes, which may be more than a group's method
        // does: the extra arguments are evaluated (held) and, as
        // JavaScript does, not passed.
        let written = arguments.len();
        let count = match (held, &packing) {
            (Some(_), Packing::None) => written.min(fixed),
            _ => written,
        };
        let too_few = count < super::spreads::fewest_arguments(facts, packing);
        let too_many = match packing {
            Packing::None => count > fixed,
            _ => super::spreads::most_arguments(facts, packing, held.is_some())
                .is_some_and(|most| count > most),
        };
        if too_few || too_many {
            // A member's call through a cast passes the arguments the cast's
            // signature takes (I-395): bound as JavaScript binds them.
            // (A dispatched call's from its held arguments.)
            if self.is_cast_call(node) {
                return self.bind_cast_call_arguments(node, callee, held);
            }
            return Err(self.refuse_arity(node));
        }
        if self.leaves_out_a_parameters_void(callee, count) {
            let construct = "a call that leaves out an element of its rest parameter that is `void` only at the call's type arguments";
            return Err(self.refuse(node, construct));
        }
        let mut args = Vec::with_capacity(count);
        let packed_levels = super::spreads::packed_levels(packing);
        for (index, argument) in arguments.iter().enumerate().take(count) {
            // An argument of the rest parameter is below its array (and
            // the array below its view).
            let levels = if index >= fixed { packed_levels } else { 0 };
            let lowered = self.below(argument.node(), levels, |lowerer| match held {
                // A held argument is read from its temporary.
                Some(held) => lowerer.read_held(argument.node(), held.get(index)),
                None => lowerer.lower_argument(*argument).map(|(id, _)| id),
            });
            args.push(lowered?);
        }
        if packing.has_rest() || args.len() < params.len() {
            let authored = args.iter().copied().map(TypedArrayElement::Value).collect();
            self.keep_authored_arguments(node, held.is_some(), authored)?;
        }
        let omitted = params
            .iter()
            .zip(&facts.undefined_when_omitted)
            .take(fixed)
            .skip(args.len());
        for (param, undefined_when_omitted) in omitted {
            let (kind, ty) = self.default_argument(
                node,
                param,
                *undefined_when_omitted,
                callee.generic_defaults,
            )?;
            args.push(self.push_spliced(node, kind, ty)?);
        }
        let rest: Vec<ExprId> = args.iter().skip(fixed).copied().collect();
        match packing.clone() {
            Packing::None | Packing::Generic(_) => {}
            Packing::Array(element) => {
                // The array keeps its element type beside its own.
                args.truncate(fixed);
                let elements = rest.into_iter().map(TypedArrayElement::Value).collect();
                let array = self.push_spliced(
                    node,
                    TypedExprKind::ArrayLiteral {
                        elements,
                        element_ty: element.clone(),
                    },
                    Type::Array(Box::new(element)),
                )?;
                args.push(array);
            }
            // A defence no program reaches: written arguments make a tuple
            // (`create_tuple_type` of required elements), never `never` nor
            // a union of tuples, which only a spread's operand makes, so
            // `member_packing` views them as a tuple, and a call with a
            // spread is bound by `bind_spread` above.
            Packing::ViewedArray { .. } => return Err(self.refuse_kind(node)),
            // The tuple of the written ones, each of its position's type
            // (a `[number]` of a `[number, string?]`, which holds it); a
            // dispatched call's past the tuple's, which a group's callee
            // takes as JavaScript passes them, each of its own type.
            // A viewed one's, of the arguments' own types, viewed as the
            // rest parameter's union (I-250, D-479).
            Packing::Tuple(tuple) | Packing::Viewed { tuple, .. } => {
                args.truncate(fixed);
                let slots = super::spreads::written_slots(&tuple, rest.len());
                let viewed = matches!(packing, Packing::Viewed { .. });
                let mut elements = Vec::with_capacity(rest.len());
                for (index, value) in rest.iter().enumerate() {
                    // A generic function value among a viewed tuple's
                    // arguments, the checker's type of which is its generic
                    // type, is its instance where it flows (I-412, D-485):
                    // of the instance's type in the tuple. An argument of
                    // no declared position (past the tuple's, or of a
                    // variadic element's, INT-091) is of its own type.
                    let slot = match slots.get(index) {
                        Some(Some(slot))
                            if !(viewed && super::literals::holds_generic_function(slot)) =>
                        {
                            slot.clone()
                        }
                        _ => self.expression_type(*value)?,
                    };
                    elements.push(slot);
                }
                let written = TupleType {
                    elements,
                    optional: 0,
                    variadic: None,
                };
                let tuple = self.push_spliced(
                    node,
                    TypedExprKind::TupleLiteral {
                        elements: rest,
                        element_types: written.elements.clone(),
                    },
                    Type::Tuple(written),
                )?;
                args.push(self.view_packed(node, tuple, packing)?);
            }
        }
        Ok(args)
    }

    /// The arguments of the call `node` of a function of the type of the
    /// parameters `params`, the last `optional` of its fixed ones
    /// omittable and the last a rest parameter where `has_rest` says (the
    /// script's function, a closure, a function value): bound as a call of
    /// such a declaration is ([`Self::bind_arguments`]; upstream's
    /// `bind_param_call_args` of a closure's type).
    /// The rest parameter's elements are of the type's own element type;
    /// `held` the temporaries of the written arguments, where they are
    /// held (a dispatched call, INT-030); `generics` the names the
    /// parameters give the callee's own type parameters, in order (none of
    /// a plain function).
    pub(super) fn bind_by_function_type(
        &mut self,
        node: Node,
        params: &[Type],
        optional: usize,
        has_rest: bool,
        generics: &[String],
        held: Option<&[super::dispatch::Temporary]>,
    ) -> Step<Vec<ExprId>> {
        let declared = function_type_parameters(params, optional, has_rest);
        let facts = ParameterFacts::of(&declared);
        let packing = self.declared_packing(node, &declared, &facts, generics)?;
        // (Of a field's function viewed as a cast's signature, a call that
        // passes arguments past the member's parameters, `CastCallView::
        // fields_at`: the cast's, whose function type `params` are, by which
        // a spread's arguments are bound, I-446. The checker's record of
        // the call reads the member's while the call is lowered as its.)
        let signature = self
            .cast_calls
            .get(&node)
            .and_then(|view| view.fields_at)
            .or_else(|| self.resolved_signature(node));
        let callee = Callee {
            params: &declared,
            facts: &facts,
            packing,
            signature,
            generic_defaults: GenericDefaults::Refused,
        };
        let bound = self.bind_packing(node, &callee, held);
        self.forget_packed_argument_slots(node);
        bound
    }

    /// What the rest parameter of the declared parameters `declared` (of
    /// the facts `facts`) takes of the call `node`, by its declared type:
    /// an array of its declared elements or a tuple of its declared slots
    /// (upstream's `pack_rest_tail` of a generic call, whose array the
    /// validator holds to the declared slots); of a union or an
    /// intersection, the declared member or part the arguments are of at
    /// the instance (`declared_member_packing`, D-479) where the type
    /// names a type parameter or the call instantiates a generic
    /// signature, the instance's member otherwise; of a type parameter's
    /// type, what the call instantiates it with. `generics` the names the
    /// parameters give the callee's own type parameters, in order.
    fn declared_packing(
        &mut self,
        node: Node,
        declared: &[Param],
        facts: &ParameterFacts,
        generics: &[String],
    ) -> Step<Packing> {
        Ok(match facts.rest {
            RestParameter::None => Packing::None,
            RestParameter::Packed | RestParameter::Tuple => match declared.last() {
                Some(rest) => match rest_packing_of(&rest.ty) {
                    Some(packing) => packing,
                    // A union's or an intersection's (I-250, D-456); of a
                    // generic function (or value), whose call's array is of
                    // the declared elements, the declared member or part
                    // the arguments are of at the instance (D-479).
                    None => {
                        let rest = rest.ty.clone();
                        let signature = self.resolved_signature(node);
                        let packing =
                            if names_type_variable(&rest) || self.instantiates_generic(signature) {
                                self.declared_member_packing(
                                    node,
                                    signature,
                                    facts.fixed,
                                    &rest,
                                    generics,
                                )?
                            } else {
                                self.member_packing(node, signature, facts.fixed, &rest)?
                            };
                        match packing {
                            Some(packing) => packing,
                            None => {
                                return Err(self.refuse_member_rest(
                                    node,
                                    signature,
                                    &rest,
                                    facts.fixed,
                                ));
                            }
                        }
                    }
                },
                // A defence: the facts classify the rest parameter by its
                // type.
                None => return Err(self.refuse_kind(node)),
            },
            // A rest parameter of a type parameter's type (`(...xs: T) =>
            // number`) takes what the call instantiates it with.
            RestParameter::Generic => {
                let signature = self.resolved_signature(node);
                self.generic_rest_packing(node, signature, facts.fixed)?
            }
            RestParameter::Unpacked => {
                let rest = declared
                    .last()
                    .map(|rest| rest.ty.to_string())
                    .unwrap_or_default();
                let construct = format!("a call that packs its arguments into `{rest}`");
                return Err(self.refuse(node, &construct));
            }
        })
    }

    /// The stop of the call `node`, of an arity the pin rejects: its error
    /// is at the call's excess arguments or its callee (TS2554, TS2555),
    /// and covers the call whatever else is in it (I-160); where no error
    /// covers it, a defence, the call is refused.
    pub(super) fn refuse_arity(&mut self, node: Node) -> Stop {
        match self.span(node) {
            Ok(span) if self.covering().is_within(span) => Stop::Covered,
            Ok(_) => self.refuse_kind(node),
            Err(stop) => stop,
        }
    }

    /// The read of the temporary `temp` that holds the written argument
    /// `argument`, a level below the call as the argument is; a defence: a
    /// held call holds each of its arguments.
    pub(super) fn read_held(
        &mut self,
        argument: Node,
        temp: Option<&super::dispatch::Temporary>,
    ) -> Step<ExprId> {
        let Some(temp) = temp else {
            return Err(self.refuse_kind(argument));
        };
        let span = self.span(argument)?;
        self.enter(argument)?;
        let read = self.read_temporary(span, temp);
        self.leave();
        read
    }

    /// What the rest parameter, the parameter `index`, of `signature`,
    /// the signature the call `node` resolved to (or reads its held
    /// arguments as), takes: the checker's type of it, an array's elements
    /// or a tuple; of an intrinsic, which has none, the refusal of the
    /// call.
    pub(super) fn rest_packing(
        &mut self,
        node: Node,
        signature: Option<SignatureId>,
        index: usize,
    ) -> Step<Packing> {
        let rest = self.rest_parameter_type(node, signature, index)?;
        if let Some(packing) = self.rest_element_packing(node, signature, rest)? {
            return Ok(packing);
        }
        let rest = self.lower_type_at(rest, node)?;
        if let Some(packing) = rest_packing_of(&rest) {
            return Ok(packing);
        }
        match self.member_packing(node, signature, index, &rest)? {
            Some(packing) => Ok(packing),
            None => Err(self.refuse_member_rest(node, signature, &rest, index)),
        }
    }

    /// Whether `signature`, the one a call resolved to, instantiates a
    /// signature of type parameters of its own (a generic function value's
    /// call, whose arguments the validator holds to the declared slots).
    fn instantiates_generic(&self, signature: Option<SignatureId>) -> bool {
        signature.is_some_and(|signature| {
            let target = self.checker.sig(signature).target;
            !target.is_nil() && !self.checker.sig(target).type_parameters.is_empty()
        })
    }

    /// The refusal of the call `node` of a rest parameter of the union or
    /// the intersection `rest`, the parameter `fixed`, whose packing no
    /// member gives ([`Self::member_packing`],
    /// [`Self::declared_member_packing`]): arguments not of the union (the
    /// pin's TS2345, which covers the refusal: no suppression directive
    /// hides it since PRF-002, D-479);
    /// a tagged template's object, of the pin's `TemplateStringsArray`,
    /// where the arguments are of the union with it and not with the
    /// contract's `readonly string[]` (a member of an element of an object
    /// type holding `raw`): the contract has no type of an array that holds
    /// a property (CD-016), owner EXT-001 (D-341, D-485); or, as a defence,
    /// a member the lowering has no packing for, or arguments the checker
    /// has no tuple of. An error the checker reported in the call covers
    /// it (INT-026). The tuples are the checker's at `signature`, the
    /// signature the call resolved to.
    fn refuse_member_rest(
        &mut self,
        node: Node,
        signature: Option<SignatureId>,
        rest: &Type,
        fixed: usize,
    ) -> Stop {
        if let Ok(span) = self.span(node)
            && self.covering().is_within(span)
        {
            return Stop::Covered;
        }
        if !is_member_rest(rest) {
            return self.refuse_kind(node);
        }
        let parameter = signature
            .and_then(|signature| self.checker.sig(signature).parameters.get(fixed).copied());
        // (A tagged template's object as the pin types it,
        // `TemplateStringsArray`, which the checker related.)
        let template = node.kind(self.ast) == SyntaxKind::TaggedTemplateExpression;
        let object = if template {
            TemplateObject::Pin
        } else {
            TemplateObject::Contract
        };
        // (No tuple: a spread before the rest's position of a value of no
        // tuple, or whose rest begins before it, the pin's TS2556.)
        let hidden_error = match (parameter, self.arguments_tuple_of(node, fixed, object)) {
            (Some(parameter), Some(arguments)) => {
                self.checker.begin_query();
                let rest_type = self.checker.get_type_of_symbol(parameter);
                let rest_type = self.rest_base(rest_type);
                !self.checker.is_type_assignable_to(arguments, rest_type)
            }
            (Some(_), None) => true,
            (None, _) => false,
        };
        let note = if hidden_error {
            "TypeScript rejects these arguments, which no member of the rest parameter's type holds, with an error that covers this refusal (no suppression directive hides it, row `suppression-directives`): pass arguments of one member"
        } else if template {
            "the tag gets the template object, an array with a property `raw`, which TypeScript types `TemplateStringsArray`; the runtime's typed AST types it `readonly string[]` and has no type of an array that holds a property (CD-016), so no member of the rest parameter's type holds it (EXT-001 proposes one): declare the member's element `readonly string[]`"
        } else {
            // (A defence: every other argument the checker has a tuple of
            // is of a member or viewed as the union, `member_packing`, and
            // a call has the parameter it resolved to.)
            let construct = format!("a call that packs its arguments into `{rest}`");
            return self.refuse(node, &construct);
        };
        let ast = self.ast;
        let spread = self
            .call_arguments(node)
            .iter()
            .skip(fixed)
            .any(|argument| {
                argument
                    .written()
                    .is_some_and(|written| written.kind(ast) == SyntaxKind::SpreadElement)
            });
        let construct = if spread {
            format!("a spread into a rest parameter of the type `{rest}`")
        } else {
            format!("a call that packs its arguments into `{rest}`")
        };
        self.refuse_with_note(node, &construct, note.to_string())
    }

    /// What a rest parameter of the union or the intersection `rest` (the
    /// lowered type of the parameter `index` of `signature`, the signature
    /// the call `node` resolved to) takes at the call (I-250, D-456,
    /// D-479): of an intersection, its one part of an array's or a tuple's
    /// type; of a union, the first member the arguments past `index` are a
    /// value of, by TypeScript's relation: the checker's tuple of their
    /// types ([`Self::arguments_tuple`], `getSpreadArgumentType`'s, which
    /// `checkApplicableSignature` relates to the rest's type) assignable to
    /// it. The call packs that member, whose value the parameter holds as
    /// its type; each written argument flows into that member's element
    /// (`note_packed_argument_slots`). Where the tuple is of no one member
    /// but of the union (a discriminated union's, `f(k, 1)` of a `k: "a" |
    /// "b"` at `["a", number] | ["b", number]`), the arguments' own tuple
    /// viewed as the union ([`Packing::Viewed`]), or, of no one tuple (a
    /// spread of a value of a union of tuples, `u(...v)`, or of `never`,
    /// which is of no member, I-409, D-485), their array
    /// ([`Packing::ViewedArray`]); after a spread before the rest's
    /// position, the tail of the arguments' array is viewed (`spreads`'
    /// `collect_spread`). `None` where none does: a member the lowering has
    /// no packing for, arguments the checker has no tuple of, or arguments
    /// not of the union (the pin's error, which covers it), refused by
    /// the caller.
    fn member_packing(
        &mut self,
        node: Node,
        signature: Option<SignatureId>,
        index: usize,
        rest: &Type,
    ) -> Step<Option<Packing>> {
        if let Some(packing) = intersection_packing_of(rest) {
            return Ok(Some(packing));
        }
        if !matches!(rest.peel(), Type::Union(_)) || !is_member_rest(rest) {
            return Ok(None);
        }
        let Some(RestFit {
            arguments,
            rest_type,
            never,
            fitting,
        }) = self.rest_fit(node, signature, index)
        else {
            return Ok(None);
        };
        if let Some(first) = fitting.first().copied() {
            let lowered = self.lower_type_at(first, node)?;
            self.note_packed_argument_slots(node, index, &fitting);
            return Ok(rest_packing_of(&lowered).or_else(|| intersection_packing_of(&lowered)));
        }
        if !self.checker.is_type_assignable_to(arguments, rest_type) {
            return Ok(None);
        }
        let view = rest.clone();
        // Arguments of no one tuple (a spread of a value of a union of
        // tuples, whose copy the call packs, or of `never`): their array,
        // viewed (I-409, D-485). (After a spread before the rest's
        // position, the tail of the arguments' array, `spreads`.)
        if never || !self.checker.is_tuple_type(arguments) {
            return Ok(Some(Packing::ViewedArray { view }));
        }
        let Type::Tuple(tuple) = self.lower_type_at(arguments, node)? else {
            return Ok(None);
        };
        Ok(Some(Packing::Viewed { tuple, view }))
    }

    /// The members of the union of the rest parameter `index` of
    /// `signature` (the one the call `node` resolved to) that the call's
    /// arguments past `index` are a value of, by TypeScript's relation (the
    /// checker's tuple of their types, [`Self::arguments_tuple`],
    /// assignable to each), with that tuple, the rest's type and whether
    /// the tuple is `never` (a spread of `never` passes no arguments the
    /// call could count, and the call never runs: of no member, I-409).
    /// `None` where the parameter is no union's or the checker has no tuple
    /// of the arguments.
    fn rest_fit(
        &mut self,
        node: Node,
        signature: Option<SignatureId>,
        index: usize,
    ) -> Option<RestFit> {
        let parameter = signature
            .and_then(|signature| self.checker.sig(signature).parameters.get(index).copied())?;
        let arguments = self.arguments_tuple(node, index)?;
        self.checker.begin_query();
        let rest_type = self.checker.get_type_of_symbol(parameter);
        let rest_type = self.rest_base(rest_type);
        let members = match &self.checker.ty(rest_type).data {
            crate::prelude::TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
            _ => return None,
        };
        let never = is_never_type(self.checker, arguments);
        let fitting = if never {
            Vec::new()
        } else {
            members
                .into_iter()
                .filter(|member| self.checker.is_type_assignable_to(arguments, *member))
                .collect()
        };
        Some(RestFit {
            arguments,
            rest_type,
            never,
            fitting,
        })
    }

    /// Notes, for each argument the call `node` writes at a position past
    /// its first `index` parameters, the element there of the members of
    /// the rest's union the arguments' tuple is of (`fitting`, the
    /// checker's, in the union's order), where every one of them has the
    /// same element there: a generic function value among them is
    /// converted at it (`generic_values`, I-412, D-485), as TypeScript's
    /// relation of the tuple to any of them instantiates it. Where they
    /// differ, the union's order is no fact of the program, and the value
    /// is converted at its own slot, the union of the elements (review
    /// round 1). The positions are the pin's (`getEffectiveCallArguments`):
    /// a spread of a tuple of no rest element its elements; past a spread
    /// of another value none is known.
    fn note_packed_argument_slots(&mut self, node: Node, index: usize, fitting: &[TypeId]) {
        let ast = self.ast;
        let mut element_lists = Vec::with_capacity(fitting.len());
        for member in fitting {
            if !self.checker.is_tuple_type(*member) {
                return;
            }
            self.checker.begin_query();
            element_lists.push(self.checker.get_element_types(*member));
        }
        let arguments = self.call_arguments(node);
        let mut position = 0usize;
        for argument in &arguments {
            let written = argument.written();
            if let Some(spread) =
                written.filter(|written| written.kind(ast) == SyntaxKind::SpreadElement)
            {
                let Some(width) = self.closed_spread_width(spread.expression(ast)) else {
                    return;
                };
                position = position.saturating_add(width);
                continue;
            }
            // (Only a generic function value is converted at it.)
            let generic = written.is_some_and(|written| {
                let written = super::expressions::skip_parentheses(ast, written);
                self.expression_facts(written).is_some_and(|facts| {
                    crate::generic_conversions::is_generic_function_type(self.checker, facts.ty)
                })
            });
            if let (Some(written), Some(offset), true) =
                (written, position.checked_sub(index), generic)
            {
                let mut elements = element_lists
                    .iter()
                    .map(|elements| elements.get(offset).copied());
                if let Some(Some(first)) = elements.next()
                    && elements.all(|element| element == Some(first))
                {
                    let written = super::expressions::skip_parentheses(ast, written);
                    self.packed_argument_slots.insert(written, first);
                }
            }
            position = position.saturating_add(1);
        }
    }

    /// Notes the slots of the call `node`'s generic function values at its
    /// rest parameter of a union of tuples before a dispatch holds its
    /// arguments (I-418): a held argument is converted where it is held,
    /// before any group's binding would note its slot
    /// ([`Self::member_packing`]). By the signature the call resolved to
    /// (of a union's values, the union's, whose rest parameter TypeScript
    /// relates the arguments' tuple to): the members of its rest's union
    /// the arguments' tuple is of, as `member_packing` notes them. Nothing
    /// where the call has no such rest parameter.
    pub(super) fn note_held_packed_slots(&mut self, node: Node) {
        let Some(signature) = self.resolved_signature(node) else {
            return;
        };
        if !self
            .checker
            .has_effective_rest_parameter_exported(signature)
        {
            return;
        }
        // (The rest parameter is the signature's last, past its fixed
        // ones: `parameters` counts a tuple's rest as one.)
        let Some(index) = self.checker.sig(signature).parameters.len().checked_sub(1) else {
            return;
        };
        if let Some(RestFit { fitting, .. }) = self.rest_fit(node, Some(signature), index)
            && !fitting.is_empty()
        {
            self.note_packed_argument_slots(node, index, &fitting);
        }
    }

    /// Forgets the slots noted for the written arguments of the call
    /// `node` ([`Self::note_packed_argument_slots`]) once the call is
    /// bound: an argument converted before its call noted them (a held
    /// one) or noted again after (a spread's call reads its packing twice)
    /// leaves none to a later lowering of the node (INT-083's rust review,
    /// round 3).
    fn forget_packed_argument_slots(&mut self, node: Node) {
        if self.packed_argument_slots.is_empty() {
            return;
        }
        let ast = self.ast;
        for argument in self.call_arguments(node) {
            if let Some(written) = argument.written() {
                let written = super::expressions::skip_parentheses(ast, written);
                self.packed_argument_slots.remove(&written);
            }
        }
    }

    /// What a rest parameter of the union or the intersection `rest`, the
    /// parameter `index` of a generic function (or a generic function
    /// value) as declared, whose own type parameters it names `generics`,
    /// takes at the call `node`, which resolved to the instance `signature`
    /// (I-250, D-479): the generic call's array is of the declared
    /// elements, which name the type parameters, so of an intersection its
    /// one part of an array's or a tuple's type as declared, and of a union
    /// a declared member that is, with the call's type arguments (the
    /// checker's, lowered) for `generics`, the instance of the first member
    /// of the checker's declared union, instantiated by the call's mapper,
    /// that the arguments' tuple ([`Self::arguments_tuple`]) is assignable
    /// to (or of a later one). The packed value is of that instance, which
    /// is the declared member's at the call's type arguments; each written
    /// argument flows into that instance's element
    /// (`note_packed_argument_slots`). Arguments of no one member (a
    /// discriminated union's, a spread of a union's value or of `never`),
    /// or of a member whose instance no declared member gives, are viewed
    /// as the declared union ([`Self::declared_view_packing`], I-408,
    /// I-409, D-485). `None` where none is (arguments not of the union,
    /// the pin's error), or, as a defence, type
    /// arguments of another count than `generics`.
    fn declared_member_packing(
        &mut self,
        node: Node,
        signature: Option<SignatureId>,
        index: usize,
        rest: &Type,
        generics: &[String],
    ) -> Step<Option<Packing>> {
        if let Some(packing) = intersection_packing_of(rest) {
            return Ok(Some(packing));
        }
        let Type::Union(declared_members) = rest.peel() else {
            return Ok(None);
        };
        if !is_member_rest(rest) {
            return Ok(None);
        }
        let Some(signature) = signature else {
            return Ok(None);
        };
        let (target, mapper) = {
            let instance = self.checker.sig(signature);
            (instance.target, instance.mapper)
        };
        // The call's type arguments for the callee's type parameters; a
        // call in a generic function's own scope instantiates nothing (its
        // signature is the declaration's), and its type parameters stand
        // for themselves.
        let declaration = if target.is_nil() { signature } else { target };
        let mut type_arguments = Vec::new();
        if let Some(resolved) = self.checker.resolved_type_arguments(signature) {
            for argument in resolved.iter() {
                match self.lower_type(*argument) {
                    Ok(Some(lowered)) => type_arguments.push(lowered),
                    _ => return Ok(None),
                }
            }
            if type_arguments.len() != generics.len() {
                return Ok(None);
            }
        }
        let bindings: BTreeMap<&str, &Type> = generics
            .iter()
            .map(String::as_str)
            .zip(type_arguments.iter())
            .collect();
        let Some(parameter) = self.checker.sig(declaration).parameters.get(index).copied() else {
            return Ok(None);
        };
        let Some(arguments) = self.arguments_tuple(node, index) else {
            return Ok(None);
        };
        self.checker.begin_query();
        let declared = self.checker.get_type_of_symbol(parameter);
        let declared = self.rest_base(declared);
        let members = match &self.checker.ty(declared).data {
            crate::prelude::TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
            _ => return Ok(None),
        };
        // Each declared member at the call's type arguments.
        let mut instances = Vec::with_capacity(declared_members.len());
        for candidate in declared_members {
            match self.substituted(candidate, &bindings) {
                Ok(instance) => instances.push((candidate, instance)),
                Err(exceeded) => {
                    let span = self.span(node)?;
                    return Err(Stop::Failed(exceeded.into_failure(Some(span))));
                }
            }
        }
        // The members whose instance the arguments are of (none for a
        // spread of `never`, `member_packing`).
        let mut fitting = Vec::new();
        let mut fitting_members = Vec::new();
        let type_parameters = self.checker.sig(declaration).type_parameters.to_vec();
        if !is_never_type(self.checker, arguments) {
            for member in members {
                let instance = if mapper.is_nil() {
                    member
                } else {
                    self.checker.instantiate_type(member, mapper)
                };
                if self.checker.is_type_assignable_to(arguments, instance) {
                    fitting.push(instance);
                    fitting_members.push(member);
                }
            }
        }
        for (checked, member) in fitting.iter().copied().zip(fitting_members) {
            let Ok(Some(instance)) = self.lower_type(checked) else {
                continue;
            };
            let found = instances
                .iter()
                .find(|(_, candidate)| *candidate == instance)
                .map(|(declared, _)| (*declared).clone());
            // (A generic member whose instance the checker evaluates, `T["a"]`
            // at a `{ a: number[] }`, `T & {}` at a tuple: the declared
            // member itself, by the names the callee's type gives its type
            // parameters. One of no array, `T & { a?: 1 }` at the `unknown`
            // of an error, is none.)
            let is_rest = rest_packing_of(&instance).is_some()
                || intersection_packing_of(&instance).is_some()
                || is_generic_rest(&instance)
                || matches!(instance, Type::Error | Type::Unknown);
            let found = match found {
                None if is_rest && type_parameters.len() == generics.len() => {
                    let declared =
                        self.with_named_type_parameters(&type_parameters, generics, |lowerer| {
                            Ok::<_, Stop>(lowerer.lower_type(member).ok().flatten())
                        })?;
                    // (Or a member of the union as it is, `{ [K in T]: 1 }[]`.)
                    declared.filter(|member| {
                        is_generic_rest(member) || declared_members.contains(member)
                    })
                }
                found => found,
            };
            if let Some(declared) = &found {
                self.note_packed_argument_slots(node, index, &fitting);
                // (A type parameter's member, `...rest: A | [number]`, is
                // packed as its instance, as a generic rest is.)
                return Ok(rest_packing_of(declared)
                    .or_else(|| intersection_packing_of(declared))
                    .or_else(|| {
                        is_generic_rest(declared).then(|| {
                            rest_packing_of(&instance)
                                .or_else(|| intersection_packing_of(&instance))
                                .unwrap_or_else(|| Packing::Generic(instance.clone()))
                        })
                    }));
            }
        }
        self.declared_view_packing(node, (declaration, index), arguments, rest, generics)
    }

    /// What a generic function's call (the parameter `index` of
    /// `declaration`, as declared, of the union `rest`, whose own type
    /// parameters it names `generics`) packs arguments of no one member of
    /// its union at the instance but of the union as (I-408, D-485), viewed
    /// as the declared union, which TypeScript's assignability of the
    /// arguments' tuple `arguments` to the union at the instance proves:
    /// of a discriminated union's (`g(k, 1)` of a `k: "a" | "b"` at `["a",
    /// T] | ["b", T]`), the tuple of the declared slots, each argument of
    /// its declared position's type (`getTypeAtPosition` of the
    /// declaration: `"a" | "b"`, `T`), which the call's array holds as a
    /// generic call's does ([`Packing::Viewed`]); of no one tuple (a
    /// spread of a union's value, of `never`), the array of the arguments
    /// ([`Packing::ViewedArray`], I-409). `None` where the arguments are
    /// not of the union at the instance (the pin's error under a
    /// directive), are of a tuple of other than required elements (a
    /// spread of an array), or a slot names a type parameter not the
    /// callee's own.
    fn declared_view_packing(
        &mut self,
        node: Node,
        (declaration, index): (SignatureId, usize),
        arguments: TypeId,
        rest: &Type,
        generics: &[String],
    ) -> Step<Option<Packing>> {
        let Some(signature) = self.resolved_signature(node) else {
            return Ok(None);
        };
        let mapper = self.checker.sig(signature).mapper;
        let Some(parameter) = self.checker.sig(declaration).parameters.get(index).copied() else {
            return Ok(None);
        };
        self.checker.begin_query();
        let declared = self.checker.get_type_of_symbol(parameter);
        let declared = self.rest_base(declared);
        let instance = if mapper.is_nil() {
            declared
        } else {
            self.checker.instantiate_type(declared, mapper)
        };
        // (A defence: the view is of the declared union itself.)
        if !matches!(rest.peel(), Type::Union(_))
            || !self.checker.is_type_assignable_to(arguments, instance)
        {
            return Ok(None);
        }
        // The declared slots, written by the names the callee's type
        // gives its own type parameters (a generic value's are renamed,
        // D-479 (3)).
        let type_parameters: Vec<TypeId> = self
            .checker
            .sig(declaration)
            .type_parameters
            .iter()
            .copied()
            .collect();
        if type_parameters.len() != generics.len() {
            return Ok(None);
        }
        let positions = match self.tuple_type_flags(arguments) {
            Some((_, flags)) if !is_never_type(self.checker, arguments) => {
                if flags.iter().any(|flags| *flags != ElementFlags::REQUIRED) {
                    return Ok(None);
                }
                Some(flags.len())
            }
            _ => None,
        };
        let Some(positions) = positions else {
            return Ok(Some(Packing::ViewedArray { view: rest.clone() }));
        };
        // Of a union with a variadic member (`["a", ...U] | ["b", number]`),
        // whose positions the checker reads as deferred indexed accesses,
        // each slot the union of the members' types at its position (the
        // validator's `declared_slot_parts`, INT-091).
        let elements: Vec<Type> = if super::validate::packing_slots(rest)
            .iter()
            .any(|slot| matches!(slot, Type::Tuple(tuple) if tuple.is_variadic()))
        {
            (0..positions)
                .map(|position| {
                    Type::union(
                        super::validate::declared_slot_parts(rest, position)
                            .0
                            .into_iter()
                            .collect(),
                    )
                })
                .collect()
        } else {
            let slots = self.with_named_type_parameters(&type_parameters, generics, |lowerer| {
                let mut slots = Vec::with_capacity(positions);
                for offset in 0..positions {
                    let Ok(position) = i32::try_from(index.saturating_add(offset)) else {
                        return Ok(None);
                    };
                    lowerer.checker.begin_query();
                    let slot = lowerer.checker.get_type_at_position(declaration, position);
                    slots.push(lowerer.lower_type_at(slot, node)?);
                }
                Ok::<_, Stop>(Some(slots))
            })?;
            let Some(elements) = slots.filter(|slots| slots.len() == positions) else {
                return Ok(None);
            };
            elements
        };
        // A slot of a generic function type, which a generic function
        // value among the arguments may be converted from (I-412): the
        // generic call's array holds the slot's type, no instance's.
        if elements.iter().any(super::literals::holds_generic_function) {
            let construct = format!("a call that packs its arguments into `{rest}`");
            let note = "a slot of the rest parameter's union holds a generic function type, and the arguments, of no one member, are viewed as the tuple of the declared slots, which holds no converted instance: not built until generic values run with their type arguments (row `generic-value-conversions`, owner INT-047); pass arguments of one member".to_string();
            return Err(self.refuse_with_note(node, &construct, note));
        }
        Ok(Some(Packing::Viewed {
            tuple: submilli_front_end::types::TupleType {
                variadic: None,
                elements,
                optional: 0,
            },
            view: rest.clone(),
        }))
    }

    /// The names the lowering gives the own type parameters of the
    /// declaration `signature` instantiates (or of `signature`, of none),
    /// in order: a script function's, as its declaration's slots name
    /// them. Empty where one has no such name.
    fn own_type_parameter_names(&mut self, signature: Option<SignatureId>) -> Vec<String> {
        let Some(signature) = signature else {
            return Vec::new();
        };
        let target = self.checker.sig(signature).target;
        let declaration = if target.is_nil() { signature } else { target };
        let type_parameters = self.checker.sig(declaration).type_parameters.clone();
        let mut names = Vec::with_capacity(type_parameters.len());
        for type_parameter in type_parameters {
            match self.lower_type(type_parameter) {
                Ok(Some(Type::TypeVar(name))) => names.push(name),
                _ => return Vec::new(),
            }
        }
        names
    }

    /// The checker's tuple of the types of the arguments of the call
    /// `node` past the first `index` (the pin's `getSpreadArgumentType` of
    /// the arguments a rest parameter takes): a written argument its type,
    /// a tagged template's object `readonly string[]` (the contract's type
    /// of it, where the pin's is `TemplateStringsArray`, which the packed
    /// tuple holds as the contract's, CD-016), and the spread
    /// of an array's or a tuple's value a variadic element of its type,
    /// of another iterable's a rest element of the type it iterates.
    /// The arguments are counted as the pin counts them
    /// (`getEffectiveCallArguments`): a spread before the `index`th
    /// position its tuple's elements up to a rest one, an optional one an
    /// argument (the run time's positions may differ, TypeScript's own
    /// unsoundness, row `optional-spread-generic-rest`, whose rule rejects
    /// it, `spread_rules`; D-481, D-485); a spread across the position its
    /// elements past it, a rest one's too (I-409, D-485). `None` where the
    /// checker has none the lowering reads: a spread before the position
    /// whose rest begins before it, or of a value of no tuple (the pin's
    /// TS2556), and, as a defence, an argument the check records no type
    /// of or a spread of no iterable (the pin's TS2488).
    fn arguments_tuple(&mut self, node: Node, index: usize) -> Option<TypeId> {
        self.arguments_tuple_of(node, index, TemplateObject::Contract)
    }

    /// [`Self::arguments_tuple`], a tagged template's object of the type
    /// `template` says.
    fn arguments_tuple_of(
        &mut self,
        node: Node,
        index: usize,
        template: TemplateObject,
    ) -> Option<TypeId> {
        let ast = self.ast;
        let arguments = self.call_arguments(node);
        let mut position = 0usize;
        let mut first = 0usize;
        // A spread across the position: its operand and how many of its
        // elements are before the position.
        let mut across = None;
        for argument in &arguments {
            if position >= index {
                break;
            }
            let width = match argument.written() {
                Some(written) if written.kind(ast) == SyntaxKind::SpreadElement => {
                    let operand = written.expression(ast);
                    let Width { leading, open } = self.spread_width(operand);
                    let end = position.saturating_add(leading);
                    // (One whose elements, a rest one's too, reach past the
                    // position, or whose rest begins at it; of a spread of
                    // a value of no tuple, or a rest before the position,
                    // the pin's error, TS2556.)
                    if end > index || (open && end == index) {
                        across = Some((operand, index.saturating_sub(position)));
                    } else if open {
                        return None;
                    }
                    leading
                }
                _ => 1,
            };
            position = position.saturating_add(width);
            first = first.saturating_add(1);
        }
        // (Fewer arguments than the fixed parameters, each a written one or
        // a spread of a tuple of no rest element, leave optional ones out:
        // the rest is the empty tuple, as the pin's.)
        if position < index {
            self.checker.begin_query();
            return Some(self.checker.create_tuple_type_ex(&[], &[], false));
        }
        let mut types = Vec::with_capacity(arguments.len().saturating_sub(first));
        let mut infos = Vec::with_capacity(types.capacity());
        // (The elements of a spread across the position past it, each a
        // required one, I-409, D-485.)
        if let Some((operand, before)) = across {
            for (ty, flags) in self
                .spread_tuple_elements(operand)?
                .into_iter()
                .skip(before)
            {
                types.push(ty);
                infos.push(TupleElementInfo {
                    flags,
                    labeled_declaration: Node::NIL,
                });
            }
        }
        for argument in arguments.iter().skip(first) {
            // A spread of a tuple is its elements, as the pin's
            // `getEffectiveCallArguments` makes them: a required or an
            // optional one an argument of its type (an optional one's
            // holding `undefined`), a rest one a rest element, a variadic
            // one a variadic element.
            if let Some(written) = argument.written()
                && written.kind(ast) == SyntaxKind::SpreadElement
                && let Some(elements) = self.spread_tuple_elements(written.expression(ast))
            {
                for (ty, flags) in elements {
                    types.push(ty);
                    infos.push(TupleElementInfo {
                        flags,
                        labeled_declaration: Node::NIL,
                    });
                }
                continue;
            }
            let (ty, flags) = match *argument {
                // (`readonly string[]`, the contract's template object's
                // type, `templates`, which the packed member must hold.)
                Argument::TemplateObject(_) => match template {
                    TemplateObject::Contract => {
                        let string = self.checker.string_type;
                        (
                            self.checker.create_array_type_ex(string, true),
                            ElementFlags::REQUIRED,
                        )
                    }
                    TemplateObject::Pin => (
                        self.checker.get_global_template_strings_array_type(),
                        ElementFlags::REQUIRED,
                    ),
                },
                // (A spread of another iterable, a rest element of the
                // type TypeScript iterates it by, as the pin writes it.)
                Argument::Written(written) if written.kind(ast) == SyntaxKind::SpreadElement => {
                    let operand =
                        super::expressions::skip_parentheses(ast, written.expression(ast));
                    let ty = self.expression_facts(operand)?.ty;
                    // (A spread of `never` makes the tuple `never`, as the
                    // pin normalizes a variadic `never`.)
                    if self.checker.is_array_like_type(ty) {
                        (ty, ElementFlags::VARIADIC)
                    } else {
                        self.checker.begin_query();
                        let undefined = self.checker.undefined_type;
                        let iterated = self.checker.get_iterated_type_or_element_type(
                            crate::prelude::IterationUse::SPREAD,
                            ty,
                            undefined,
                            Node::NIL,
                            false,
                        );
                        if iterated.is_nil() {
                            return None;
                        }
                        (iterated, ElementFlags::REST)
                    }
                }
                Argument::Written(written) => {
                    (self.expression_facts(written)?.ty, ElementFlags::REQUIRED)
                }
            };
            types.push(ty);
            infos.push(TupleElementInfo {
                flags,
                labeled_declaration: Node::NIL,
            });
        }
        self.checker.begin_query();
        Some(self.checker.create_tuple_type_ex(&types, &infos, false))
    }

    /// Whether the call `node` passes past its `fixed` arguments, as
    /// TypeScript reads them (`getEffectiveCallArguments`), one argument,
    /// the spread of a value of the type the checker gives the rest
    /// parameter, the parameter `fixed` of `signature`, or of a type the
    /// checker finds assignable to it (a `U extends T` at a `T`, I-250):
    /// the arguments before it fill the fixed parameters exactly, each
    /// written one one and each spread of a tuple its elements (an optional
    /// one an argument, as the pin reads it: the positions after it are the
    /// run time's, as JavaScript's, row `optional-spread-generic-rest`),
    /// and fit them ([`Self::leading_arguments_fit`]). The one spread is a
    /// written one (`f(...pair, ...xs)`) or the variadic element of a
    /// tuple's (`f(...args)` of an `args: [string, ...A]` at `(s: string,
    /// ...rest: A)`, I-587); a spread of an empty tuple is no argument
    /// (`f(...e, ...xs, ...e)`; I-250, D-479).
    fn spreads_the_rest_alone(
        &mut self,
        node: Node,
        signature: Option<SignatureId>,
        fixed: usize,
    ) -> bool {
        let ast = self.ast;
        let mut position = 0usize;
        let mut rest_spread = None;
        for argument in node.arguments(ast).iter() {
            if argument.kind(ast) != SyntaxKind::SpreadElement {
                if position >= fixed {
                    return false;
                }
                position = position.saturating_add(1);
                continue;
            }
            let Some(elements) = self.spread_tuple_elements(argument.expression(ast)) else {
                // (Of no tuple: the value itself.)
                let operand = super::expressions::skip_parentheses(ast, argument.expression(ast));
                let Some(facts) = self.expression_facts(operand) else {
                    return false;
                };
                if position != fixed || rest_spread.replace(facts.ty).is_some() {
                    return false;
                }
                continue;
            };
            for (element, flags) in elements {
                let variadic = flags.intersects(ElementFlags::VARIADIC);
                if position < fixed && flags == ElementFlags::REQUIRED {
                    position = position.saturating_add(1);
                } else if position != fixed || !variadic || rest_spread.replace(element).is_some() {
                    return false;
                }
            }
        }
        let Some(spread) = rest_spread else {
            return false;
        };
        if !self.leading_arguments_fit(node, signature, fixed) {
            return false;
        }
        let Some(parameter) = signature
            .and_then(|signature| self.checker.sig(signature).parameters.get(fixed).copied())
        else {
            return false;
        };
        let rest = self.checker.get_type_of_symbol(parameter);
        if spread == rest {
            return true;
        }
        self.checker.begin_query();
        self.checker.is_type_assignable_to(spread, rest)
    }

    /// Whether the arguments of the call `node` at the positions of the
    /// first `fixed` parameters of `signature`, read as the pin reads them
    /// (a spread of a tuple its elements, an optional one's type with
    /// `undefined`, `spreads`' `spread_tuple_elements`), are each
    /// assignable to the parameter's type there (`getTypeAtPosition`);
    /// true where a position is not so known (a spread of another value).
    fn leading_arguments_fit(
        &mut self,
        node: Node,
        signature: Option<SignatureId>,
        fixed: usize,
    ) -> bool {
        let Some(signature) = signature else {
            return true;
        };
        let ast = self.ast;
        let arguments: Vec<Node> = node.arguments(ast).iter().collect();
        let mut types = Vec::with_capacity(fixed);
        for argument in &arguments {
            if types.len() >= fixed {
                break;
            }
            if argument.kind(ast) == SyntaxKind::SpreadElement {
                let Some(elements) = self.spread_tuple_elements(argument.expression(ast)) else {
                    return true;
                };
                for (ty, flags) in elements {
                    // (An element past the fixed ones is the rest's.)
                    if types.len() >= fixed {
                        break;
                    }
                    if flags != ElementFlags::REQUIRED {
                        return true;
                    }
                    types.push(ty);
                }
            } else {
                let Some(facts) = self.expression_facts(*argument) else {
                    return true;
                };
                types.push(facts.ty);
            }
        }
        for (position, ty) in types.into_iter().enumerate().take(fixed) {
            let Ok(position) = i32::try_from(position) else {
                return true;
            };
            self.checker.begin_query();
            let parameter = self.checker.get_type_at_position(signature, position);
            if !self.checker.is_type_assignable_to(ty, parameter) {
                return false;
            }
        }
        true
    }

    /// What the rest parameter of a type parameter's type, the parameter
    /// `index` of `signature`, takes at the call `node`: what the type
    /// the call instantiates it with holds ([`Self::rest_packing`]), an
    /// array's elements or a tuple; where the call does not instantiate
    /// it (in its scope), the value of that type ([`Packing::Generic`]).
    fn generic_rest_packing(
        &mut self,
        node: Node,
        signature: Option<SignatureId>,
        index: usize,
    ) -> Step<Packing> {
        let declared = self.rest_parameter_type(node, signature, index)?;
        let rest = self.lower_type_at(declared, node)?;
        // A defence: a generic function packed into a rest parameter whose
        // bound holds a function type is called through the bound with no
        // type arguments (INT-050's review, round 10; the rule's
        // `through_bounds` reads a type argument that is a generic function
        // type, not one that holds one).
        // (Fail-safe: any part that may hold one, a named type's too,
        // `generic_values`' `value_may_hold_generic`, review round 12. Not of a
        // call in `T`'s scope, which passes the copy of a value of `T`
        // itself, whose own call's check guards what it holds, round 13.)
        if !is_generic_rest(&rest)
            && self.value_may_hold_generic(&rest, declared)
            && self.declared_rest_bound_holds_a_function(signature, index)?
        {
            let construct = format!(
                "a value of the type `{rest}`, which may hold a generic function, packed into a rest parameter whose bound holds a function type"
            );
            return Err(self.refuse(node, &construct));
        }
        if let Some(packing) = rest_packing_of(&rest) {
            return Ok(packing);
        }
        if is_generic_rest(&rest) {
            return Ok(Packing::Generic(rest));
        }
        // An instance of a union or an intersection (I-250, D-456).
        match self.member_packing(node, signature, index, &rest)? {
            Some(packing) => Ok(packing),
            None if is_member_rest(&rest) => {
                Err(self.refuse_member_rest(node, signature, &rest, index))
            }
            None => {
                let construct = format!("a call that packs its arguments into `{rest}`");
                Err(self.refuse(node, &construct))
            }
        }
    }

    /// Whether the bound of the type parameter that the rest parameter, the
    /// parameter `index` of `signature`'s declaration, is of may hold a
    /// function (its lowering is no plain data; one past the limits or of
    /// no lowering counts as holding one).
    fn declared_rest_bound_holds_a_function(
        &mut self,
        signature: Option<SignatureId>,
        index: usize,
    ) -> Step<bool> {
        let Some(signature) = signature else {
            return Ok(true);
        };
        let target = self.checker.sig(signature).target;
        let declared = if target.is_nil() { signature } else { target };
        let Some(parameter) = self.checker.sig(declared).parameters.get(index).copied() else {
            return Ok(true);
        };
        let rest = self.checker.get_type_of_symbol(parameter);
        let bound = self.checker.get_base_constraint_of_type(rest);
        if bound.is_nil() {
            return Ok(false);
        }
        // (Fail-safe: anything but plain data may hold a function, a named
        // type's member too, `generic_values::is_plain_data`.)
        Ok(match self.lower_type(bound) {
            Ok(Some(lowered)) => !super::generic_values::is_plain_data(&lowered),
            Ok(None) | Err(_) => true,
        })
    }

    /// The checker's type of the parameter `index` of `signature`, the
    /// signature the call `node` resolved to (or reads its held arguments
    /// as); a defence: a call's signature has the parameters its
    /// declaration renders.
    fn rest_parameter_type(
        &mut self,
        node: Node,
        signature: Option<SignatureId>,
        index: usize,
    ) -> Step<TypeId> {
        let parameter = signature
            .and_then(|signature| self.checker.sig(signature).parameters.get(index).copied());
        let Some(parameter) = parameter else {
            return Err(self.refuse_kind(node));
        };
        let declared = self.checker.get_type_of_symbol(parameter);
        Ok(self.rest_base(declared))
    }

    /// The value an omitted argument of `param` has (upstream's
    /// `synthesize_default_arg`): its default, a literal of the literal's
    /// own type, or `undefined` for a parameter of no default that is
    /// optional or accepts `void` (`undefined_when_omitted`,
    /// `ParameterFacts`); an empty array or object, the member of an enum
    /// or the value of a constant of the global scope (INT-037), each
    /// spliced at each call, as JavaScript evaluates a default.
    pub(super) fn default_argument(
        &mut self,
        node: Node,
        param: &Param,
        undefined_when_omitted: bool,
        generic_defaults: GenericDefaults,
    ) -> Step<(TypedExprKind, Type)> {
        Ok(match &param.default {
            Some(DefaultValue::Number(number))
            | Some(DefaultValue::OmittedNumber {
                omitted: number, ..
            }) => (TypedExprKind::Number(*number), Type::Number),
            Some(DefaultValue::String(text)) | Some(DefaultValue::OmittedString(text)) => {
                (TypedExprKind::String(text.clone()), Type::String)
            }
            Some(DefaultValue::Boolean(value)) => (TypedExprKind::Boolean(*value), Type::Boolean),
            Some(DefaultValue::Null) => (TypedExprKind::Null, Type::Null),
            Some(DefaultValue::Undefined) => (TypedExprKind::Undefined, Type::Undefined),
            None if undefined_when_omitted => (TypedExprKind::Undefined, Type::Undefined),
            Some(
                default @ (DefaultValue::EmptyArray
                | DefaultValue::EmptyObject
                | DefaultValue::GlobalConst(_)
                | DefaultValue::EnumVariant { .. }),
            ) => match self.declared_default(node, param, default, generic_defaults)? {
                Some(spliced) => spliced,
                None => {
                    let construct = format!(
                        "a call that leaves out the argument `{}`",
                        shortened(&param.name)
                    );
                    return Err(self.refuse(node, &construct));
                }
            },
            // A defence: the pin rejects a call that leaves out a required
            // argument (TS2554), checked above.
            None => return Err(self.refuse_kind(node)),
        })
    }

    /// The value of the default `default` of `param` that is no literal:
    /// `[]` of the parameter's array type, `{}` (the empty object type,
    /// which the parameter's object type takes, as a written `{}` is), the
    /// member of an enum, at the parameter's enum type, or the constant of
    /// the global scope that the default names, at its declared type.
    /// `None` where the declaration's default does not fit its parameter
    /// (upstream checks it where it builds the declaration). Of a generic
    /// function's parameter whose type names its type parameters (`xs:
    /// T[] = []`), the value is of that declared slot, as upstream's
    /// `fill_omitted_defaults` writes it and as a generic call packs its
    /// rest arguments into the declared elements: the back end holds it as
    /// the callee's slot holds it (INT-050).
    fn declared_default(
        &mut self,
        node: Node,
        param: &Param,
        default: &DefaultValue,
        generic_defaults: GenericDefaults,
    ) -> Step<Option<(TypedExprKind, Type)>> {
        // (Only `[]` is spliced at a slot that names type parameters, as
        // the generic call's rest arguments are packed; another default
        // there stays refused.)
        let spliced =
            generic_defaults == GenericDefaults::Spliced && *default == DefaultValue::EmptyArray;
        if !spliced && super::interfaces::names_type_parameter(&param.ty) {
            return Ok(None);
        }
        Ok(match default {
            DefaultValue::EmptyArray => match &param.ty {
                Type::Array(element) => Some((
                    TypedExprKind::ArrayLiteral {
                        elements: Vec::new(),
                        element_ty: (**element).clone(),
                    },
                    param.ty.clone(),
                )),
                _ => None,
            },
            // (Of an object type, which `{}` is a value of where its fields
            // are optional; upstream checks the declaration so.)
            DefaultValue::EmptyObject => {
                matches!(param.ty.peel(), Type::Object { .. }).then(|| {
                    (
                        TypedExprKind::ObjectLiteral {
                            members: Vec::new(),
                            fields: Vec::new(),
                        },
                        Type::empty_object(),
                    )
                })
            }
            DefaultValue::EnumVariant {
                enum_mangled,
                variant,
                value,
            } => {
                let of_enum = matches!(param.ty.peel(),
                    Type::NumberEnum { mangled, .. } | Type::StringEnum { mangled, .. }
                        if mangled == enum_mangled);
                let declared = self
                    .library
                    .type_by_mangled(enum_mangled)
                    .and_then(|(entry, _)| self.library.enum_value(entry, variant));
                let expected = match value {
                    submilli_front_end::EnumVariantValue::Number(number) => {
                        EnumValue::Number(LiteralF64(*number))
                    }
                    submilli_front_end::EnumVariantValue::String(text) => {
                        EnumValue::String(text.clone())
                    }
                };
                if !of_enum || declared.as_ref() != Some(&expected) {
                    return Ok(None);
                }
                self.externals
                    .enum_members
                    .insert((enum_mangled.clone(), variant.clone()), expected);
                let variant = Ident {
                    name: variant.clone(),
                    span: self.span(node)?,
                };
                let kind = match value {
                    submilli_front_end::EnumVariantValue::Number(number) => {
                        TypedExprKind::NumberEnumMember {
                            enum_mangled: enum_mangled.clone(),
                            variant,
                            value: *number,
                        }
                    }
                    submilli_front_end::EnumVariantValue::String(text) => {
                        TypedExprKind::StringEnumMember {
                            enum_mangled: enum_mangled.clone(),
                            variant,
                            value: text.clone(),
                        }
                    }
                };
                Some((kind, param.ty.clone()))
            }
            DefaultValue::GlobalConst(mangled) => {
                let declared =
                    self.library
                        .value_by_mangled(mangled)
                        .and_then(|value| match &value.kind {
                            // A constant of the parameter's own type.
                            ValueKind::Const { ty, .. }
                                if ty.without_aliases() == param.ty.without_aliases() =>
                            {
                                Some((value, ty))
                            }
                            _ => None,
                        });
                let Some((value, ty)) = declared else {
                    return Ok(None);
                };
                self.externals.values.insert(value.mangled_name.clone());
                let name = Ident {
                    name: value.name.clone(),
                    span: self.span(node)?,
                };
                Some((
                    TypedExprKind::GlobalRef {
                        mangled: value.mangled_name.clone(),
                        name,
                    },
                    ty.clone(),
                ))
            }
            // Literals are spliced by `default_argument`.
            _ => None,
        })
    }

    /// The checker's text of the type of the parameter `index` of the
    /// signature the call `node` resolved to, which it shortens, for a
    /// refusal's phrase.
    fn parameter_text(&mut self, node: Node, index: usize) -> String {
        let parameter = self
            .resolved_signature(node)
            .and_then(|signature| self.checker.sig(signature).parameters.get(index).copied());
        match parameter {
            Some(parameter) => {
                let ty = self.checker.get_type_of_symbol(parameter);
                self.type_text(ty)
            }
            // A defence: a call's signature has the parameters its
            // declaration renders.
            None => "?".to_string(),
        }
    }

    /// A node the lowering makes for the call `node` (a default argument,
    /// the rest parameter's array): a level of the tree below the call,
    /// with the call's span.
    pub(super) fn push_spliced(
        &mut self,
        node: Node,
        kind: TypedExprKind,
        ty: Type,
    ) -> Step<ExprId> {
        self.enter(node)?;
        let pushed = self
            .span(node)
            .and_then(|span| self.push_expr(kind, span, ty));
        self.leave();
        pushed
    }
}

/// What a rest parameter of the type `ty` takes: the elements of an
/// array (a readonly one, or one through an alias, which upstream's
/// `rest_element` does not peel: the alias names the array), or the
/// tuple of a tuple's type.
pub(super) fn rest_packing_of(ty: &Type) -> Option<Packing> {
    match ty.peel() {
        Type::Array(element) => Some(Packing::Array((**element).clone())),
        Type::Tuple(tuple) => Some(Packing::Tuple(tuple.clone())),
        _ => None,
    }
}

/// What a rest parameter of the intersection `ty` takes where one of its
/// parts is an array's or a tuple's ([`rest_packing_of`]) and none other is
/// one or a generic value (`number[] & { tag?: 1 }`): that part's packing,
/// whose value the parameter holds as the intersection (I-250, D-456).
fn intersection_packing_of(ty: &Type) -> Option<Packing> {
    let Type::Intersection(parts) = ty.peel() else {
        return None;
    };
    let mut packed = parts.iter().filter_map(rest_packing_of);
    let (Some(packing), None) = (packed.next(), packed.next()) else {
        return None;
    };
    parts
        .iter()
        .all(|part| rest_packing_of(part).is_some() || !super::validate::is_generic_value(part))
        .then_some(packing)
}

/// The type a tagged template's object is of in the checker's tuple of a
/// call's arguments (`Lowerer::arguments_tuple_of`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum TemplateObject {
    /// The contract's, `readonly string[]` (CD-016), which the packed
    /// tuple holds.
    Contract,
    /// The pin's, `TemplateStringsArray`, which the checker relates.
    Pin,
}

/// Whether the checker's type `ty` is `never` (the arguments' tuple of a
/// spread of `never`, which the pin normalizes to it).
fn is_never_type(checker: &crate::prelude::Checker<'_>, ty: TypeId) -> bool {
    checker.ty(ty).flags.intersects(TypeFlags::NEVER)
}

/// Whether `ty` names a type variable anywhere in it (a work list over
/// its parts, `type_size::for_each_child`).
pub(super) fn names_type_variable(ty: &Type) -> bool {
    let mut pending = vec![ty];
    while let Some(next) = pending.pop() {
        if matches!(next, Type::TypeVar(_)) {
            return true;
        }
        submilli_front_end::type_size::for_each_child(next, |child| pending.push(child));
    }
    false
}

/// Whether a rest parameter of the type `ty` is one a call packs for by a
/// part or a member (I-250, D-456): an intersection with one part of an
/// array's or a tuple's type ([`intersection_packing_of`]), or a union each
/// of whose members is an array's, a tuple's, such an intersection or a
/// generic rest's ([`is_generic_rest`], `A | [number]`).
pub(super) fn is_member_rest(ty: &Type) -> bool {
    match ty.peel() {
        Type::Intersection(_) => intersection_packing_of(ty).is_some(),
        Type::Union(members) => members.iter().all(|member| {
            rest_packing_of(member).is_some()
                || intersection_packing_of(member).is_some()
                || is_generic_rest(member)
        }),
        _ => false,
    }
}

impl Lowerer<'_, '_> {
    /// The type the slot of a rest parameter of the checker's type `ty`
    /// holds: of an interface over an array or a tuple (`interface L<T>
    /// extends Array<T> {}`, `...x: L<string>`), that base, whose value is
    /// what JavaScript packs, each read of the parameter viewed as the
    /// interface (I-1974); of a union, of each member; any other type, itself.
    pub(super) fn rest_base(&mut self, ty: TypeId) -> TypeId {
        if let TypeData::Union(union) = &self.checker.ty(ty).data {
            let members = union.union_or_intersection.types.to_vec();
            let bases: Vec<TypeId> = members
                .iter()
                .map(|member| self.array_base(*member))
                .collect();
            return if bases == members {
                ty
            } else {
                self.checker.get_union_type(&bases)
            };
        }
        self.array_base(ty)
    }

    /// The array's or the tuple's type that the interface `ty` extends,
    /// itself or through another, at `ty`'s type arguments; `ty` where it is
    /// no such interface. (An interface's bases are acyclic, or the pin's
    /// TS2310, which `seen` bounds.)
    pub(super) fn array_base(&mut self, ty: TypeId) -> TypeId {
        let mut seen = rustc_hash::FxHashSet::default();
        let mut pending = vec![ty];
        while let Some(next) = pending.pop() {
            if self.checker.is_array_or_tuple_type(next) {
                return next;
            }
            let target = match &self.checker.ty(next).data {
                TypeData::TypeReference(reference) => reference.object.target,
                _ => next,
            };
            let target = self.checker.ty(target);
            let TypeData::Interface(interface) = &target.data else {
                continue;
            };
            if target.object_flags.intersects(ObjectFlags::CLASS) || !seen.insert(target.id) {
                continue;
            }
            let (target, parameters) = (target.id, interface.type_parameters().to_vec());
            let bases = self.checker.get_base_types(target);
            // (Only a reference has type arguments.)
            let arguments = if parameters.is_empty() {
                Vec::new()
            } else {
                self.checker.get_type_arguments(next).to_vec()
            };
            if arguments.len() < parameters.len() || parameters.is_empty() {
                pending.extend(bases);
                continue;
            }
            let arguments = arguments.get(..parameters.len()).unwrap_or_default();
            self.checker.begin_query();
            let mapper = self.checker.new_type_mapper(&parameters, arguments);
            for base in bases {
                pending.push(self.checker.instantiate_type(base, mapper));
            }
        }
        ty
    }

    /// Whether a rest parameter of the checker's type `t`, lowered to
    /// `lowered`, is one a call packs its arguments for: an array's or a
    /// tuple's ([`rest_packing_of`]), or a generic one ([`is_generic_rest`])
    /// only where TypeScript takes it as a rest parameter's
    /// type (`checkParameter`: its reduced type assignable to `readonly
    /// any[]`, TS2370; `...a: T` of a `T extends string` is the pin's
    /// error).
    pub(super) fn is_rest_slot_of(&mut self, t: TypeId, lowered: &Type) -> bool {
        // (A union or an intersection of them too, packed by its member or
        // part, I-250, D-456.)
        if rest_packing_of(lowered).is_some() || is_member_rest(lowered) {
            return true;
        }
        if !is_generic_rest(lowered) {
            return false;
        }
        let reduced = self.checker.get_reduced_type(t);
        let any_readonly_array = self.checker.any_readonly_array_type;
        self.checker
            .is_type_assignable_to(reduced, any_readonly_array)
    }
}

/// Whether a rest parameter of the type `ty` is of a type built from a
/// type parameter that is no array or tuple (`...xs: T`, `...xs: T & {
/// tag?: 1 }`; `validate::is_generic_value`; a generic mapped or
/// conditional type, `Readonly<T>`), which a call instantiates with an
/// array or a tuple (INT-050).
pub(super) fn is_generic_rest(ty: &Type) -> bool {
    rest_packing_of(ty).is_none()
        && (super::validate::is_generic_value(ty)
            // Any other type of the erased slot but an intersection (a
            // generic one is a generic value): a generic mapped or
            // conditional type, a utility over a type parameter
            // (`Readonly<T>`, `Parameters<F>`), which a call instantiates
            // with an array or a tuple too (I-250, D-456).
            || (ty.lowers_to_erased_slot() && !matches!(ty.peel(), Type::Intersection(_))))
}

/// The parameters of a function type, as a declaration of them (none
/// named): of `params`, the last `optional` of the fixed ones optional and
/// the last one a rest parameter where `has_rest` says.
pub(super) fn function_type_parameters(
    params: &[Type],
    optional: usize,
    has_rest: bool,
) -> Vec<Param> {
    let fixed = params.len().saturating_sub(usize::from(has_rest));
    let first_optional = fixed.saturating_sub(optional);
    params
        .iter()
        .enumerate()
        .map(|(index, ty)| Param {
            name: String::new(),
            ty: ty.clone(),
            // (A rest parameter's flag is read by nothing: the facts pack
            // it.)
            optional: index >= first_optional,
            rest: index >= fixed,
            default: None,
        })
        .collect()
}

/// A function of a package, or the constructor of one of its classes, as
/// a call names it.
struct Callable<'d> {
    mangled: MangledName,
    /// The names of its type parameters, as its parameters' types name
    /// them: a generic class's are its constructor's.
    generics: &'d [String],
    params: &'d [Param],
    /// The declared result of a function; none for a constructor, whose
    /// result is the instance.
    ret: Option<&'d Type>,
    /// Whose the call's written type arguments are.
    type_arguments: WrittenTypeArguments,
    /// By which types its rest parameter packs a call's arguments.
    rest_slots: RestSlots,
}

/// By which types a callee's rest parameter packs a call's arguments
/// (`Callable`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum RestSlots {
    /// Its declared slots: a generic static method of the script's class,
    /// a function of the tree whose call's array the validator holds to
    /// them (`generic_arguments`, I-411); a subclass's constructor a `new`
    /// of `this` calls, whose parameters are not those of the signature
    /// the `new` resolved to (I-353).
    Declared,
    /// The signature the call resolved to: a package's function, whose
    /// arguments are held as any external call's, a class's constructor,
    /// any other.
    Resolved,
}

/// Whose a call's written type arguments are (`Callable`).
#[derive(Clone, PartialEq, Eq)]
enum WrittenTypeArguments {
    /// The callee's own: refused where it has no type parameters (the
    /// pin's TS2558, which covers the refusal).
    Own,
    /// A base's, which TypeScript checked the call against: a `new` of
    /// `this` constructing a class of no type parameters that extends it
    /// (I-353), which JavaScript's `new` passes none of.
    Base,
    /// A base's, which TypeScript checked a `new` of `this` against, run on
    /// a generic class that extends it: the class's type arguments decided
    /// from the base's (`subclass_type_arguments`, I-421), the checker's.
    Decided(Rc<[TypeId]>),
}

/// A method of an interface of the global scope as a call names it.
#[derive(Clone, Copy)]
pub(super) struct Method<'d> {
    pub(super) owner: &'d TypeSymbol,
    pub(super) key: MemberKey<'d>,
    pub(super) sig: &'d MethodSig,
    /// The signature the call names where it is not the method's first
    /// ([`Lowerer::called_method`]).
    pub(super) overload: Option<&'d MethodOverload>,
    /// The node of the member's span: the name's, or the callee's for the
    /// call signature.
    pub(super) at: Node,
}

impl<'d> Method<'d> {
    /// The position of the signature the call names among the method's
    /// (`MethodSig::signatures`).
    pub(super) fn position(&self) -> usize {
        // (By the entry itself: two may be written the same.)
        self.overload
            .and_then(|named| {
                let mut overloads = self.sig.overloads.iter();
                overloads.position(|overload| std::ptr::eq(overload, named))
            })
            .map_or(0, |position| position.saturating_add(1))
    }

    /// The type parameters of the signature the call names.
    pub(super) fn generics(&self) -> &'d GenericParameters {
        self.overload
            .map_or(&self.sig.generics, |overload| &overload.generics)
    }

    /// The parameters of the signature the call names.
    pub(super) fn params(&self) -> &'d [Param] {
        self.overload
            .map_or(&self.sig.params, |overload| &overload.params)
    }

    /// The declared result of the signature the call names.
    pub(super) fn ret(&self) -> &'d Type {
        self.overload
            .map_or(&self.sig.ret, |overload| &overload.ret)
    }
}

/// What a call of a value of a function type gives it, bound
/// ([`Lowerer::bind_value_call`]).
pub(super) struct ValueCall {
    /// The arguments, by the function type's parameters.
    pub(super) args: Vec<ExprId>,
    /// The checker's type of the call.
    pub(super) ty: Type,
    /// The type arguments of a generic function type.
    pub(super) type_args: Vec<Type>,
}

/// The arguments of a call held in temporaries (`dispatch`, INT-030): the
/// temporary of each written argument, in order, with its type, and the
/// signature of the method the call reads them as, whose rest parameter
/// gives the packed elements' type.
pub(super) struct HeldArguments<'h> {
    pub(super) temps: &'h [super::dispatch::Temporary],
    pub(super) signature: SignatureId,
}

/// A view of a value the checker typed through its error recovery (a
/// placeholder, INT-026: a call that matched no signature) has no value to
/// view: the error covers the read (`Stop::Covered`), as a dispatch's held
/// receiver's does.
pub(super) fn covered_view(value_ty: &Type) -> Step<()> {
    if *value_ty == Type::Error {
        return Err(Stop::Covered);
    }
    Ok(())
}

/// What [`Lowerer::rest_fit`] finds of a call's arguments at its rest
/// parameter of a union.
struct RestFit {
    /// The checker's tuple of the arguments' types past the fixed ones.
    arguments: TypeId,
    /// The rest parameter's type, the union.
    rest_type: TypeId,
    /// Whether the tuple is `never` (I-409).
    never: bool,
    /// The union's members the tuple is assignable to, in its order (none
    /// where it is `never`).
    fitting: Vec<TypeId>,
}
