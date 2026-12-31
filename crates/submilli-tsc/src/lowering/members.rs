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
//! its bound (`calls`, `lower_receiver`); with `?.` it is a step of an
//! optional chain (`chains`).
//!
//! A read has the type the checker gives the member it reads (the
//! declaration's, at the receiver's type arguments). A read of a value
//! that the checker narrowed is the read behind a `Narrowed`, as a
//! narrowed read of a script's binding is (`narrowing`, INT-006), and so
//! is a narrowed property (INT-030).

use submilli_front_end::typed_ast::TypedExprKind;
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
use crate::quoting::{as_literal, quoted_range, shortened};
use crate::sources::{literal_text, text_of};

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
            // A package's class, the receiver of a static of a built-in's
            // constructor (`host_statics`).
            if let Some(receiver) = self.host_static_receiver(node) {
                return self.lower_host_constructor(node, receiver);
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
        let recorded = self.expression_facts(node).map(|facts| facts.ty);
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
    /// `name`, with its type `ty`. A package's `let` is one its own
    /// functions can rebind, which the engine's rules read under the name
    /// the package exports it by (`rebindable_globals`, INT-008; upstream's
    /// `bind_named_import`).
    pub(super) fn global_reference(
        &mut self,
        value: &ValueSymbol,
        name: submilli_front_end::Ident,
        ty: Type,
    ) -> Step<(TypedExprKind, Type)> {
        self.externals.values.insert(value.mangled_name.clone());
        if matches!(value.kind, submilli_front_end::ValueKind::Let { .. }) {
            self.typed_ast
                .rebindable_globals
                .entry(value.mangled_name.clone())
                .or_insert_with(|| value.name.clone());
        }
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
        if self.is_default_import(node) {
            return self.refused_elsewhere();
        }
        // A namespace's object read as a value (`Temporal.Now`; CD-018,
        // rejected for now, D-411).
        if let Some(symbol) = self.expression_facts(node).and_then(|facts| facts.symbol) {
            if self.is_of_circular_import(node, symbol) {
                return super::script::Stop::Covered;
            }
            if self.is_declared_by_a_rejected_form(symbol) {
                return self.refused_elsewhere();
            }
            if self.is_namespace_object(symbol) {
                return self.refuse_namespace_object(node);
            }
            // An enum a package exports, read through its import as the
            // receiver of a reverse mapping the rule reported: that
            // error's (row `enum-forms`, PRF-013).
            match self.is_reported_enum_receiver(node, symbol) {
                Ok(true) => return super::script::Stop::Covered,
                Ok(false) => {}
                Err(failure) => return super::script::Stop::Failed(failure),
            }
        }
        let name = literal_text(node.text(self.ast));
        self.refuse(node, &format!("the reference to `{name}`"))
    }

    /// The STC0025 error of the namespace's object `node` (`Math`,
    /// `Temporal.Now`, `JSON`, a package's namespace import) read as a
    /// value, with the repair (CD-018, rejected for now, D-411: owner
    /// EXT-001).
    pub(super) fn refuse_namespace_object(&mut self, node: Node) -> super::script::Stop {
        if self.is_default_receiver(node) {
            return self.refused_elsewhere();
        }
        // (A defence: a namespace's object refused here is a name, a member
        // or a key the checker resolves, so it is always named.)
        let name = self
            .namespace_path(node)
            .unwrap_or_else(|| "<namespace>".to_string());
        // A member written (`Math.floor = f`): refused at the member, where
        // row `builtin-namespace-write`'s error is (O-151,
        // `namespace_rules`), which covers it.
        if let Some(member) = self.written_member_of(node) {
            let construct = format!("a write of a member of the namespace `{name}`");
            let hidden = format!(
                "a write TypeScript rejects (a `const` member, one `{name}` does not declare, an import's member) is refused here, where TypeScript's error, which no suppression directive hides (row `suppression-directives`, O-10), covers the refusal"
            );
            let symbol = self.expression_facts(node).and_then(|facts| facts.symbol);
            let note = if symbol.is_some_and(|symbol| self.is_builtin_namespace(symbol)) {
                format!(
                    "Submilli's built-in namespaces are read-only (the operator's O-151, row `builtin-namespace-write`): write an object or a function of the program's own instead of `{name}`'s member; {hidden}"
                )
            } else {
                hidden
            };
            return self.refuse_with_note(member, &construct, note);
        }
        let construct = format!("the namespace `{name}` read as a value");
        let note = format!(
            "a namespace's object has no form in the runtime's typed AST yet (the operator's decision on CD-018, owner EXT-001): name its members where they are used (`{name}.<member>`), or pass a function or an object of the program's own"
        );
        self.refuse_with_note(node, &construct, note)
    }

    /// The STC0025 error of the call `node` of the member `member` of a
    /// namespace (or of a package's binding) reached through a value that
    /// is no name (`(c ? Math : Math).floor(1.5)`, `Temporal["Now"]
    /// .instant()`): the namespace's object read as a value (CD-018,
    /// rejected for now, D-411: owner EXT-001), with the repair.
    pub(super) fn refuse_namespace_receiver(
        &mut self,
        node: Node,
        member: crate::prelude::SymbolId,
    ) -> super::script::Stop {
        let note = match self.namespace_symbol_path(self.checker.sym(member).parent) {
            Some(namespace) => format!(
                "a namespace's object has no form in the runtime's typed AST yet (the operator's decision on CD-018, owner EXT-001): name the member through `{namespace}` where it is called"
            ),
            // The intrinsics' object (`JSON`), no namespace of the checker's.
            None => "a namespace's object has no form in the runtime's typed AST yet (the operator's decision on CD-018, owner EXT-001): name the member through the namespace's own name where it is called".to_string(),
        };
        self.refuse_with_note(node, "a call of a callee that is not a name", note)
    }

    /// The member access whose receiver is `node` (through parentheses,
    /// the right operands of commas, `!`, `satisfies` and casts to its own
    /// type, which name what it names) where it is written (TypeScript's
    /// assignment target).
    fn written_member_of(&self, node: Node) -> Option<Node> {
        let ast = self.ast;
        let mut at = node;
        // Up the source: bounded by its size.
        loop {
            let parent = at.parent(ast);
            // A wrapper that names what `at` names (`call_like::named_step`).
            if crate::call_like::named_step(self.checker, ast, parent)
                .is_some_and(|step| step.named() == at)
            {
                at = parent;
                continue;
            }
            match parent.kind(ast) {
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
                    if parent.expression(ast) == at =>
                {
                    // (A `delete` of the member is refused by its own route,
                    // `deletes`, before its receiver is lowered.)
                    if crate::ast::is_assignment_target(ast, parent) {
                        return Some(parent);
                    }
                    // A nested namespace read by a key (`Temporal["Now"]`),
                    // whose member may be written.
                    let nested = self
                        .expression_facts(parent)
                        .and_then(|facts| facts.symbol)
                        .is_some_and(|symbol| {
                            self.checker
                                .sym(symbol)
                                .flags
                                .intersects(SymbolFlags::VALUE_MODULE)
                        });
                    if !nested {
                        return None;
                    }
                    at = parent;
                }
                _ => return None,
            }
        }
    }

    /// The names of the namespace `node` names, dotted (`Temporal.Now`):
    /// an identifier's, and a member's after its receiver's, through the
    /// parentheses, the commas' right operands, `satisfies` and the
    /// identity casts [`Self::named_receiver`] reads through, never the
    /// text of another expression. Bounded by the source's size.
    fn namespace_path(&self, node: Node) -> Option<String> {
        let ast = self.ast;
        let mut names = Vec::new();
        let mut at = node;
        loop {
            match at.kind(ast) {
                SyntaxKind::Identifier => {
                    names.push(literal_text(at.text(ast)));
                    names.reverse();
                    return Some(names.join("."));
                }
                SyntaxKind::PropertyAccessExpression => {
                    names.push(literal_text(at.name(ast).text(ast)));
                    at = at.expression(ast);
                }
                // A nested namespace by a literal key (`Temporal["Now"]`).
                SyntaxKind::ElementAccessExpression => {
                    let key =
                        super::expressions::skip_parentheses(ast, at.argument_expression(ast));
                    if !matches!(
                        key.kind(ast),
                        SyntaxKind::StringLiteral | SyntaxKind::NoSubstitutionTemplateLiteral
                    ) {
                        break;
                    }
                    names.push(crate::sources::literal_text(key.text(ast)));
                    at = at.expression(ast);
                }
                // What names what its operand names (`call_like::named_step`).
                _ => match crate::call_like::named_step(self.checker, ast, at) {
                    Some(step) => at = step.named(),
                    None => break,
                },
            }
        }
        // A path through another expression (`(c ? Temporal : Temporal)
        // ["Now"]`): the namespaces the checker resolved `node` to, by their
        // names.
        let symbol = self.expression_facts(node).and_then(|facts| facts.symbol)?;
        self.namespace_symbol_path(symbol)
    }

    /// The names of the namespace `symbol` and those around it, dotted
    /// (`Temporal.Now`); `None` where `symbol` is no namespace. Bounded by
    /// the declarations' nesting.
    fn namespace_symbol_path(&self, symbol: crate::prelude::SymbolId) -> Option<String> {
        let ast = self.ast;
        let mut names = Vec::new();
        let mut at = symbol;
        // A namespace a `namespace` declaration names by an identifier; a
        // module's own symbol (a package's file, `"submilli:uuid"`, whose
        // declaration is the file) is no name a program writes. (Defences:
        // a namespace symbol has its declarations, and a string-named
        // `declare module "x"` the rendered files declare none of is never
        // reached.)
        let is_namespace = |at: crate::prelude::SymbolId| {
            let entry = self.checker.sym(at);
            entry.flags.intersects(SymbolFlags::VALUE_MODULE)
                && !entry.declarations.is_empty()
                && entry.declarations.iter().all(|declaration| {
                    declaration.kind(ast) == SyntaxKind::ModuleDeclaration
                        && declaration.name(ast).kind(ast) == SyntaxKind::Identifier
                })
        };
        while !at.is_nil() && is_namespace(at) {
            names.push(literal_text(
                self.ast.names.text(&self.checker.sym(at).name),
            ));
            at = self.checker.sym(at).parent;
        }
        if names.is_empty() {
            return None;
        }
        names.reverse();
        Some(names.join("."))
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
        // (A static that a class inherits from a built-in's constructor, whose
        // value is the receiver, `host_statics`.)
        if let Some(inherited) = self.inherited_host_static(left, member) {
            return Ok(Some(inherited));
        }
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
        let member = self.expression_facts(node).and_then(|facts| facts.symbol);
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
        // A member of `import.meta` (CD-019): `import.meta` itself.
        if let Some(meta) = self.import_meta_receiver(left) {
            return Err(self.refuse_import_meta(meta));
        }
        self.refuse_circular_receiver(left)?;
        // A private name (`o.#x`), its declaring class's member
        // (`private_names`).
        if name.kind(ast) == SyntaxKind::PrivateIdentifier {
            return self.lower_private_read(node);
        }
        // A member of an own module's namespace import is the name it
        // names (`m.base`, INT-007).
        if self.is_own_namespace_member(node) {
            return self.lower_reference(node);
        }
        // A class or an enum through it read as a value (`const K = m.C`,
        // `const e = m.E`): the refusal of its name's read (rows
        // `class-values`, `enum-forms`; `lower_reference`).
        if self.is_own_namespace_name(node) {
            let named = self
                .expression_facts(node)
                .and_then(|facts| facts.symbol)
                .map(|member| self.checker.sym(member).flags);
            if named.is_some_and(|flags| flags.intersects(SymbolFlags::CLASS)) {
                // (The receiver of a static of a built-in's constructor,
                // `m.Day.from(s)`, `host_statics`.)
                if let Some(receiver) = self.host_static_receiver(node) {
                    return self.lower_host_constructor(node, receiver);
                }
                return Err(self.refuse_class_value(node));
            }
            if named.is_some_and(|flags| flags.intersects(SymbolFlags::ENUM)) {
                let name = self.source_text(node);
                return Err(self.refuse_enum_value(node, &name));
            }
        }
        // A member of a `this` narrowed to what is no subclass of its class
        // that the class does not declare, decided by the value's class
        // (`narrowed_this`, INT-065).
        if name.kind(ast) == SyntaxKind::Identifier {
            let text = crate::sources::literal_text(name.text(ast));
            if let Some(groups) =
                self.narrowed_this_groups(node, left, &text, super::narrowed_this::ThisUse::Read)?
            {
                let name = self.ident(name)?;
                return self.read_narrowed_this(node, left, name, groups);
            }
        }
        let member = self.expression_facts(node).and_then(|facts| facts.symbol);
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
        // A nested namespace's object read as a value (`Temporal.Now`;
        // CD-018, rejected for now, D-411).
        if named.is_some() && self.is_namespace_object(member) {
            return Err(self.refuse_namespace_object(node));
        }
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
        // A package's class through its namespace import, the receiver of a
        // static of a built-in's constructor (`days.Day.from(s)`,
        // `host_statics`).
        if self
            .checker
            .sym(member)
            .flags
            .intersects(SymbolFlags::CLASS)
            && let Some(receiver) = self.host_static_receiver(node)
        {
            return self.lower_host_constructor(node, receiver);
        }
        // A member of a class, of the script or of the global scope
        // (`classes`, INT-024).
        if let Some(class_member) = self.class_member_at(node, left, member)? {
            return self.lower_class_member_read(node, class_member);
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
            // A method of an interface whose objects hold it (the script's,
            // a caller's, `Console`) read as a value: the function its
            // object holds, read by name as a property of one is (INT-052).
            Some(InterfaceMember {
                owner,
                kind: MemberKind::Method(MemberKey::Named(_), _),
            }) if holds_methods_by_name(owner) => self.lower_interface_property(node, owner),
            // Any other method read as a value (`function_values`, INT-052).
            Some(InterfaceMember {
                owner,
                kind: MemberKind::Method(MemberKey::Named(_), _),
            }) => {
                let ident = self.ident(name)?;
                self.lower_method_read(node, left, owner, ident, None)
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
        // run before its declaration (I-127, `switches`): of a case block of
        // the shared form, tested (`guarded`).
        self.check_clause_scope(node, enum_symbol, (left, Some(&variant.name)))?;
        // The member of a later declaration of a merged enum (INT-072):
        // set when that declaration runs, read before it as `undefined`.
        let declaration = self.checker.sym(member).value_declaration;
        let later = self.library.script().and_then(|script| {
            let script_type = script.of_entry(entry)?;
            let part = script_type.later_part_of(declaration, ast)?;
            Some((part, script_type.name().to_string()))
        });
        let later_part = later.as_ref().map(|(part, _)| *part);
        if let Some((part, name)) = &later
            && !self.declared_enum_parts.contains(part)
        {
            return Err(self.refuse_member_before_part(node, name, &variant.name, *part));
        }
        if let Some(test) = self.guard_at(node, enum_symbol) {
            let read = self.enum_member_value(node, (entry, package), variant)?;
            return self.guarded_value(node, &test, |_| Ok(read));
        }
        // A function's read of a script's enum that a statement before the
        // enum's declaration runs (TypeScript's enum is a `var` until
        // then): its value alone does not say what the program does there.
        let current = self.current_function;
        let early = self.library.script().and_then(|script| {
            let script_type = script.of_entry(entry)?;
            let part = later_part.unwrap_or(script_type.declaration);
            script.statement_reading_early(script_type, part, current)
        });
        if let Some(statement) = early
            && later.is_some()
        {
            // (A merged enum of the top level, whose key is its name.)
            let function = current
                .map(|function| function_label(ast, function))
                .unwrap_or_default();
            let construct = format!(
                "the enum member `{}.{}` read in `{function}` before its declaration",
                entry.name, variant.name
            );
            let note = format!(
                "`{}` runs `{function}` before the declaration of `{}` that declares `{}` runs, where the member is still `undefined`; declare that member in the first declaration of `{}`, or run `{function}` after it",
                shortened(&self.source_text(statement)),
                entry.name,
                variant.name,
                entry.name
            );
            return Err(self.refuse_with_note(node, &construct, note));
        }
        if let Some(statement) = early {
            let function = current
                .map(|function| function_label(ast, function))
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
        self.enum_member_value(node, (entry, package), variant)
    }

    /// The refusal of the read `node` of the member `member` of the merged
    /// enum `name`, which its later declaration `part` declares, where the
    /// read is lowered before that declaration: it may run before it (a
    /// read in the frame that declares the enum, a closure created before
    /// it, a function its block creates where it starts), where JavaScript
    /// reads `undefined`, which the member's value does not say; the
    /// contract has no variable of the enum to say it (EXT-001, as for an
    /// enum read before its one declaration).
    fn refuse_member_before_part(
        &mut self,
        node: Node,
        name: &str,
        member: &str,
        part: Node,
    ) -> super::script::Stop {
        let construct = format!(
            "the enum member `{name}.{member}` read before the declaration of `{name}` that declares it"
        );
        let note = format!(
            "the declarations of `{name}` merge, and `{member}` is set when the declaration that declares it runs (`{}`), so this read may run before then, where JavaScript reads `undefined`; declare `{member}` in the first declaration of `{name}`, or read it after its declaration",
            shortened(&self.source_text(part))
        );
        self.refuse_with_note(node, &construct, note)
    }

    /// The value of the member `variant` of the enum `entry` of the
    /// package `package`, read at `node`.
    fn enum_member_value(
        &mut self,
        node: Node,
        (entry, package): (&'l TypeSymbol, &str),
        variant: submilli_front_end::Ident,
    ) -> Step<(TypedExprKind, Type)> {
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
        let named = self.symbol_at(node);
        if named.is_nil() {
            return false;
        }
        let named = self.resolved_alias(named);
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
        let ty = declared_where_generic(owner, &name.name, ty);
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
                TypedExprKind::FieldAccess {
                    private_name: None,
                    receiver,
                    name,
                }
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
        let receiver_ty = self.expression_facts(receiver).map(|facts| facts.ty)?;
        let apparent = self.checker.get_apparent_type_exported(receiver_ty);
        let owner = self.interface_entry_of(apparent)?;
        let name = literal_text(self.ast.names.text(&self.checker.sym(member).name));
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
        let Some(receiver_ty) = self.expression_facts(receiver).map(|facts| facts.ty) else {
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
        let name = literal_text(self.ast.names.text(&self.checker.sym(member).name));
        let mut owner: Option<&'l TypeSymbol> = None;
        for constituent in constituents {
            let apparent = self.checker.get_apparent_type_exported(constituent);
            let property = self
                .checker
                .get_property_of_type_exported(apparent, &crate::sources::port_text(&name));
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
        // A member of what an object literal's method reads through
        // `super` (`super.toString().length`): that `super`'s refusal.
        if let Some(stop) = self.refuse_object_literal_super_root(node) {
            return stop;
        }
        // A member of a utility type (or a generic mapped type of the script)
        // over a type parameter no view reaches (I-498, I-2937).
        if matches!(
            node.kind(self.ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        ) && let Some(stop) = self.refuse_unviewed_utility_part(node, node.expression(self.ast))
        {
            return stop;
        }
        // A member of an `any`, beside the error where the `any` comes into
        // the program (row `any-ban`), which is its root: of an `unknown`
        // in its place TypeScript reads no member.
        if why == NotOneInterface::ObjectType && self.is_of_any(node) {
            return super::script::Stop::Covered;
        }
        let of = match why {
            NotOneInterface::Union => "a union of types",
            // A member of a branded primitive's other part that the
            // primitive value does not have, which no group reads: of an
            // array's part (`x.map` of the `string & any[]` that
            // `Array.isArray` narrows a string to), which keeps
            // TypeScript's type (row `brand-member`; a call of one is a
            // call of `undefined`, INT-042, I-184, and its read where its
            // type holds `undefined` is that, INT-033, I-170).
            NotOneInterface::Intersection if self.is_branded_receiver(node) => {
                "a branded primitive's brand"
            }
            NotOneInterface::Intersection => "an intersection of types",
            NotOneInterface::ObjectType => "an object type",
        };
        let construct = format!("the member `{}` of {of}", self.source_text(node));
        self.refuse(node, &construct)
    }

    /// Whether the member access `node` reads an `any`, in a program that
    /// the check before the lowering reported an error of.
    fn is_of_any(&mut self, node: Node) -> bool {
        matches!(
            node.kind(self.ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        ) && self.covering().has_errors()
            && self
                .expression_facts(node.expression(self.ast))
                .is_some_and(|facts| {
                    self.checker
                        .ty(facts.ty)
                        .flags
                        .intersects(crate::prelude::TypeFlags::ANY)
                })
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
        let Some(receiver_ty) = self.expression_facts(receiver).map(|facts| facts.ty) else {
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
        let Some(member) = self.expression_facts(node).and_then(|facts| facts.symbol) else {
            return true;
        };
        let name = literal_text(self.ast.names.text(&self.checker.sym(member).name));
        primitives.into_iter().all(|primitive| {
            let apparent = self.checker.get_apparent_type_exported(primitive);
            self.checker
                .get_property_of_type_exported(apparent, &crate::sources::port_text(&name))
                .is_nil()
        })
    }

    /// The STC0025 error of the member `node`: "`what` `a.b`".
    fn refuse_member(&mut self, node: Node, what: &str) -> super::script::Stop {
        let construct = format!("{what} `{}`", self.source_text(node));
        self.refuse(node, &construct)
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
        // (An alias the lowering made for a type met inside itself, in the type
        // of a member of the script's own class.)
        if self.names_synthesized_alias(declared) {
            return Ok(recorded);
        }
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
    /// ([`shortened`]) for a refusal's message, in the literal encoding as
    /// the names beside it are ([`as_literal`], I-737).
    pub(super) fn source_text(&self, node: Node) -> String {
        as_literal(quoted_range(
            self.ast,
            self.root_of(node),
            self.token_start(node),
            node.end(self.ast),
        ))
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

/// Whether every object of the interface `owner` holds its methods as
/// fields, so a method read as a value is the function the object holds,
/// read by name (INT-052): an interface dispatched through a vtable of
/// the script or a caller, and the prelude's `Console`, whose built-in
/// object holds `log` as a closure since SUB-2582 (D-705). (The
/// prelude's other vtable interfaces, `Iterator`'s, `Object`'s, have
/// built-in objects whose methods are the host's.)
pub(super) fn holds_methods_by_name(owner: &TypeSymbol) -> bool {
    PropertyRead::of(owner) == Some(PropertyRead::Field)
        && (!mangle::is_builtin(&owner.mangled_name)
            || owner.mangled_name == mangle::prelude(CONSOLE))
}

/// The prelude's interface of `console` ([`holds_methods_by_name`]).
const CONSOLE: &str = "Console";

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

/// The name a refusal gives the function or class member `function` a
/// read is in: its own, or `constructor` for a class's constructor, which
/// has none (INT-072).
fn function_label(ast: &crate::ast::Ast, function: Node) -> String {
    let name = function.name(ast);
    if name.is_nil() {
        return "constructor".to_string();
    }
    crate::sources::literal_text(name.text(ast))
}

/// The type of a read of the property `name` of the interface `owner` of
/// the global scope, which the checker typed `ty`: where `ty` is generic
/// (a member of a mapped type over a type parameter, `T["length"]` of a
/// `Partial<T>` or a `Readonly<T> & any[]` the lowering reads through a
/// view, I-500, I-503), the property's declared type where it names no
/// type parameter of the interface (`length: number`; with `undefined`
/// where the property is optional, as a read of it is), which every
/// instance of `ty` is and the getter gives; `ty` otherwise.
pub(super) fn declared_where_generic(owner: &TypeSymbol, name: &str, ty: Type) -> Type {
    let generic = |part: &Type| matches!(part, Type::TypeVar(_) | Type::IndexedAccess { .. });
    if !submilli_front_end::type_size::any_node(&ty, &generic) {
        return ty;
    }
    let TypeKind::Interface { properties, .. } = &owner.kind else {
        return ty;
    };
    match properties.get(name) {
        Some(property) if !submilli_front_end::type_size::any_node(&property.ty, &generic) => {
            if property.optional {
                Type::union(vec![property.ty.clone(), Type::Undefined])
            } else {
                property.ty.clone()
            }
        }
        Some(_) | None => ty,
    }
}
