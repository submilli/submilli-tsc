//! Private names (`#x`, CD-028, INT-130): a class's `#private` field,
//! method, accessor and static, each its declaring class's own member.
//!
//! The class's entry keys such a member by its name with its `#` and flags
//! it (`private_name`, `classes`' `build_class_member`), as the contract's
//! `TypedClassDecl` documents; the tree's declaration flags it too. An
//! access names the class that declares it (`private_name` on
//! `FieldAccess`, `AssignField`, `MethodCall`, `GenericMethodCall` and
//! `PostfixTarget::Field`): the class the checker resolved the name to,
//! the class whose body the access is in (a class of the script is of the
//! top level, row `nested-classes`), whose member the routes of a class's
//! member read, write and call by it, never by its name through the
//! receiver's chain: a subclass's `#x` is another member. The receiver is
//! that class's instance or a subclass's, viewed as the declaring class's
//! where it is another type (a union of classes, an intersection, a
//! narrowed value).

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

use submilli_front_end::typed_ast::TypedExprKind;
use submilli_front_end::{BinOp, ExprId, MangledName, Span, StmtId, Type, TypeKind, TypeSymbol};

use super::classes::{ClassMember, ClassMemberKind, is_private_name_member};
use super::dispatch::{Tag, Temporary};
use super::script::{Lowerer, Step};
use crate::prelude::{Node, SyntaxKind};

/// The role of the temporary that holds a brand check's value that may
/// be a primitive (`guarded_brand_check`).
pub(super) const BRAND_TEMPORARY: &str = "brand";

/// The test a brand check makes of a value that is an object
/// (`guarded_brand_check`): an instance's private name, the class's
/// `InstanceOf` of the instance tested; a private static's, whether the
/// value is the class itself and its field is defined
/// ([`Lowerer::private_static_test`]).
enum BrandTest<'l> {
    Instance(&'l TypeSymbol, Type),
    Class(&'l TypeSymbol),
}

/// The global of the private static field `name` (`#s`) of the class
/// `entry`, whose initializer JavaScript defines it at; `None` for a
/// private static method or accessor, which the class has before any
/// initializer runs.
fn private_static_global(entry: &TypeSymbol, name: &str) -> Option<MangledName> {
    let TypeKind::Class { static_fields, .. } = &entry.kind else {
        return None;
    };
    static_fields
        .get(name)
        .filter(|field| field.private_name)
        .map(|_| submilli_front_end::mangle::static_member(&entry.mangled_name, name))
}

/// The class that declares `member` where it is a private name (the
/// access's `private_name`); `None` for a member named by a string.
pub(super) fn private_owner(member: &ClassMember<'_>) -> Option<MangledName> {
    let private = match member.kind {
        ClassMemberKind::Field(_, sig) | ClassMemberKind::StaticField(_, sig) => sig.private_name,
        ClassMemberKind::Method(_, sig) | ClassMemberKind::StaticMethod(_, sig) => sig.private_name,
        ClassMemberKind::StaticAccessor(_, accessor) => accessor.private_name,
    };
    private.then(|| member.owner.mangled_name.clone())
}

/// Whether `access` (`o.#x`, `o.#m`) names a private name.
pub(super) fn is_private_access(ast: &crate::ast::Ast, access: Node) -> bool {
    access.kind(ast) == SyntaxKind::PropertyAccessExpression
        && access.name(ast).kind(ast) == SyntaxKind::PrivateIdentifier
}

impl<'l> Lowerer<'l, '_> {
    /// The name of the member `symbol` as a class's entry keys it: a
    /// private name's text with its `#` (the checker names its symbol for
    /// its class, `__#<class>@#x`), else the symbol's name.
    pub(super) fn member_symbol_name(&self, symbol: crate::prelude::SymbolId) -> String {
        let ast = self.ast;
        let declaration = self.checker.sym(symbol).declarations.first().copied();
        if let Some(declaration) = declaration
            && is_private_name_member(ast, declaration)
        {
            return crate::sources::literal_text(declaration.name(ast).text(ast));
        }
        crate::sources::literal_text(ast.names.text(&self.checker.sym(symbol).name))
    }

    /// The member of the class that declares the private name `access`
    /// (`o.#x`) names, as the checker resolved it, read on its receiver;
    /// or the refusal of an access the checker resolved to none (its
    /// error, TS18013 or TS2339, covers it).
    pub(super) fn private_member(&mut self, access: Node) -> Step<ClassMember<'l>> {
        let member = self.private_member_resolved(access)?;
        // A private name of a class of no script (a package's or the
        // global scope's) is reached by no code of the script but its
        // error (TS18013, TS18016): the class is no class of the tree.
        if self
            .library
            .script()
            .and_then(|script| script.of_entry(member.owner))
            .is_none()
        {
            return Err(self.refuse_kind(access));
        }
        Ok(member)
    }

    /// [`Self::private_member`], of any class.
    fn private_member_resolved(&mut self, access: Node) -> Step<ClassMember<'l>> {
        let ast = self.ast;
        let left = access.expression(ast);
        let Some(symbol) = self.expression_facts(access).and_then(|facts| facts.symbol) else {
            return Err(self.refuse_kind(access));
        };
        // A private static through the `this` of a static member: of the
        // declaring class, whatever class the member runs on (a subclass's
        // `#s` of the name is another member; JavaScript throws where
        // `this` is not the declaring class, `private_static_elsewhere`).
        if !self.is_member_of_refused_class(symbol)
            && let Some(member) = self.class_member(symbol)
            && member.is_static()
            && self.static_this_class(left).is_some()
        {
            return Ok(member.reached_through(member.owner));
        }
        // A receiver of an intersection with the class's instance, or a
        // subclass's (`o.#x` of an `A & { k: number }`), which the contract
        // may write as one object type: viewed as that part, an instance
        // of the declaring class (the contract's private name is read on
        // one).
        if !self.is_member_of_refused_class(symbol)
            && let Some(member) = self.class_member(symbol)
            && !member.is_static()
            && let Some(part) = self.intersection_instance_part(left, symbol, member.owner)
        {
            self.view_as_checked_class(left, part);
            return Ok(member);
        }
        match self.class_member_at(access, left, symbol)? {
            Some(member) => Ok(member),
            None => Err(self.refuse_kind(access)),
        }
    }

    /// The message of the `TypeError` JavaScript throws where the access
    /// `access` (`this.#s`) of the private static `member` runs on a class
    /// other than the one that declares it: the `this` of a static member
    /// in its copy for a subclass (`static_copies`), which is not the
    /// declaring class, whose own private static alone it has; `None`
    /// where it does not (the contract's `TypedClassDecl`: a front end
    /// tests `this === C`, here known where the copy is lowered). (A
    /// subclass's name, `B.#s`, is the checker's TS2339.)
    pub(super) fn private_static_elsewhere(
        &mut self,
        access: Node,
        member: &ClassMember<'l>,
        written: bool,
    ) -> Option<String> {
        if !member.is_static() || private_owner(member).is_none() {
            return None;
        }
        let running = self.static_this_class(access.expression(self.ast))?;
        if running.mangled_name == member.owner.mangled_name {
            return None;
        }
        let name = member.name();
        Some(match member.kind {
            // A method's and an accessor's brand check (JavaScript's
            // message, as Node gives it).
            ClassMemberKind::StaticMethod(..) | ClassMemberKind::StaticAccessor(..) => {
                format!("Receiver must be class {}", member.owner.name)
            }
            _ if written => format!(
                "Cannot write private member {name} to an object whose class did not declare it"
            ),
            _ => format!(
                "Cannot read private member {name} from an object whose class did not declare it"
            ),
        })
    }

    /// The access `node` that JavaScript rejects with a `TypeError` of
    /// `message` (`private_static_elsewhere`), of the checker's type: the
    /// call of a closure of no parameter whose body throws it, as the
    /// access throws before it reads, writes or calls anything (its
    /// receiver, the class's `this`, has no effect).
    fn thrown_access(&mut self, node: Node, message: String) -> Step<(TypedExprKind, Type)> {
        let ty = self.recorded_type(node)?;
        self.thrown_value(node, message, ty)
    }

    /// The call, of the type `ty`, of a closure of no parameter whose body
    /// throws a `TypeError` of `message`: the closure a level below the
    /// call, its body's `throw` (`throw_type_error`) two.
    pub(super) fn thrown_value(
        &mut self,
        node: Node,
        message: String,
        ty: Type,
    ) -> Step<(TypedExprKind, Type)> {
        let span = self.span(node)?;
        let body = self.below(node, 2, |lowerer| lowerer.throw_type_error(node, message))?;
        let closure = TypedExprKind::Closure {
            generics: submilli_front_end::GenericParameters::default(),
            runtime_generics: self.enclosing_type_parameters(),
            params: Vec::new(),
            return_type: ty.clone(),
            body: submilli_front_end::typed_ast::ClosureBody::Block(body),
            captured: Vec::new(),
        };
        let function = Type::Function {
            generics: submilli_front_end::GenericParameters::default(),
            params: Vec::new(),
            optional: 0,
            ret: Box::new(ty.clone()),
            predicate: None,
            has_rest: false,
        };
        let callee = self.below(node, 1, |lowerer| {
            lowerer.push_expr(closure, span, function)
        })?;
        Ok((
            TypedExprKind::CallClosure {
                callee,
                receiver: None,
                args: Vec::new(),
                type_args: Vec::new(),
            },
            ty,
        ))
    }

    /// The read `node` of a private name (`o.#x`): the declaring class's
    /// member read on the receiver.
    pub(super) fn lower_private_read(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        let member = self.private_member(node)?;
        if let Some(message) = self.private_static_elsewhere(node, &member, false) {
            return self.thrown_access(node, message);
        }
        self.lower_class_member_read(node, member)
    }

    /// The call `node` of the private method `callee` (`o.#m(…)`): the
    /// declaring class's method called on the receiver; of a private
    /// field that holds a function, its value called.
    pub(super) fn lower_private_call(
        &mut self,
        node: Node,
        callee: Node,
    ) -> Step<(TypedExprKind, Type)> {
        let member = self.private_member(callee)?;
        if let Some(message) = self.private_static_elsewhere(callee, &member, false) {
            return self.thrown_access(node, message);
        }
        self.lower_class_member_call(node, callee, member)
            .unwrap_or_else(|| Err(self.refuse_kind(node)))
    }

    /// How the assignment to the private name `node` (`o.#x = v`) writes
    /// it: a field's or an accessor's `AssignField` of the declaring
    /// class's member on the receiver; a static's as a static's store.
    pub(super) fn lower_private_written(
        &mut self,
        node: Node,
    ) -> Step<super::elements::WriteRoute<'l>> {
        use super::elements::{WriteRoute, Written};
        let ast = self.ast;
        let member = self.private_member(node)?;
        if let Some(message) = self.private_static_elsewhere(node, &member, true) {
            return Ok(WriteRoute::Store(Written::Static(
                super::classes::StaticWritten::Throws {
                    message,
                    used: None,
                },
            )));
        }
        if member.is_static() {
            return self.lower_written_store(node);
        }
        let ClassMemberKind::Field(name, sig) = member.kind else {
            // A private method written (the pin's TS2803, which covers the
            // refusal): JavaScript throws a
            // `TypeError`.
            let construct = format!(
                "the private method `{}` of the class `{}` written",
                member.name(),
                member.owner.name
            );
            return Err(self.refuse(node, &construct));
        };
        // A private accessor of no setter (the pin's TS2803, which covers
        // the refusal): JavaScript throws a `TypeError`.
        if sig.readonly && self.is_private_getter_alone(node) {
            let construct = format!(
                "the private accessor `{name}` of the class `{}` of no setter, written",
                member.owner.name
            );
            return Err(self.refuse(node, &construct));
        }
        let (receiver, _) = self.lower_receiver(node.expression(ast))?;
        let name = submilli_front_end::Ident {
            name: name.to_string(),
            span: self.span(node.name(ast))?,
        };
        let owner = member.owner.mangled_name.clone();
        self.externals
            .class_fields
            .insert((owner.clone(), name.name.clone()));
        Ok(WriteRoute::Store(Written::Field {
            receiver,
            name,
            private_name: Some(owner),
        }))
    }

    /// Whether the private name the access `node` names is an accessor's of
    /// a getter alone (its symbol's flags, which the checker merged of the
    /// halves the class declares).
    fn is_private_getter_alone(&self, node: Node) -> bool {
        use crate::prelude::SymbolFlags;
        let Some(symbol) = self.expression_facts(node).and_then(|facts| facts.symbol) else {
            return false;
        };
        let flags = self.checker.sym(symbol).flags;
        flags.intersects(SymbolFlags::GET_ACCESSOR) && !flags.intersects(SymbolFlags::SET_ACCESSOR)
    }

    /// The class of the script whose body holds `node` and that declares
    /// the private name `name` (TypeScript's lexical resolution: the
    /// nearest enclosing class that declares it; a class of the script is
    /// of the top level, row `nested-classes`, so the one enclosing it),
    /// with whether the member is static; `None` where none does (the
    /// pin's error at the name covers it).
    fn declaring_class(&mut self, node: Node, name: &str) -> Option<(&'l TypeSymbol, bool)> {
        let class = self.class_around(node)?;
        let is_static = *self.private_names_of(class).get(name)?;
        let entry = self.library.script()?.of_declaration(class)?.built()?;
        Some((entry, is_static))
    }

    /// Whether the class whose body holds `node` declares the private name
    /// `name`, whether or not it was built ([`Self::declaring_class`]).
    fn declares_private_name(&mut self, node: Node, name: &str) -> bool {
        self.class_around(node)
            .is_some_and(|class| self.private_names_of(class).contains_key(name))
    }

    /// The class declaration around `node`.
    fn class_around(&self, node: Node) -> Option<Node> {
        let ast = self.ast;
        let mut class = node.parent(ast);
        while class.is_some() && class.kind(ast) != SyntaxKind::ClassDeclaration {
            class = class.parent(ast);
        }
        class.is_some().then_some(class)
    }

    /// The private names `class` declares, each with whether it is static,
    /// gathered once.
    fn private_names_of(&mut self, class: Node) -> &rustc_hash::FxHashMap<String, bool> {
        let ast = self.ast;
        self.private_declarations.entry(class).or_insert_with(|| {
            let mut declared = rustc_hash::FxHashMap::default();
            for member in class.members(ast).iter() {
                if is_private_name_member(ast, member) {
                    let is_static = member
                        .modifier_flags(ast)
                        .intersects(crate::prelude::ModifierFlags::STATIC);
                    declared
                        .entry(crate::sources::literal_text(member.name(ast).text(ast)))
                        .or_insert(is_static);
                }
            }
            declared
        })
    }

    /// The brand check `node` (`#x in o`): of an instance's private name,
    /// the declaring class's `InstanceOf` (JavaScript's test of the
    /// object's brand, which an instance of the class or of a subclass
    /// has, and no other object: the contract's objects are each made by
    /// their class's constructor, CD-029 being rejected for now); of a
    /// private static, whether `o` is the declaring class itself (`o ===
    /// C`), which neither an instance nor a subclass is, and a field's
    /// initializer has run (`private_static_test`).
    pub(super) fn lower_private_in(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        let name = crate::sources::literal_text(node.left(ast).text(ast));
        let Some((entry, is_static)) = self.declaring_class(node, &name) else {
            // (A class the lowering refused, which the walk goes through for
            // the refusals inside it: its error is the root.)
            return Err(if self.declares_private_name(node, &name) {
                self.refused_elsewhere()
            } else {
                self.refuse_kind(node)
            });
        };
        let right = node.right(ast);
        // A value that may be primitive (the pin's TS2361, which covers the
        // refusal: its right operand is not
        // assignable to `object`, `checkInExpression`): JavaScript throws a
        // `TypeError` where it is one, which no class's test says.
        if let Some(right_ty) = self
            .expression_facts(super::expressions::skip_parentheses(ast, right))
            .map(|facts| facts.ty)
            && !self
                .checker
                .ty(right_ty)
                .flags
                .intersects(crate::prelude::TypeFlags::ANY)
            && !self
                .checker
                .is_type_assignable_to(right_ty, self.checker.get_non_primitive_type())
        {
            let construct = format!("the brand check `{name} in` of a value that may be primitive");
            return Err(self.refuse(node, &construct));
        }
        // `#s in this` where `this` is a class the walk knows (a static
        // block's, a static method's copy's, `static_this_class`): whether
        // it is the declaring class, known here (`this` has no effect), and
        // a field is defined.
        if is_static && let Some(running) = self.static_this_class(right) {
            let is_owner = running.mangled_name == entry.mangled_name;
            let test = match private_static_global(entry, &name) {
                Some(mangled) if is_owner => TypedExprKind::PrivateStaticDefined { mangled },
                _ => TypedExprKind::Boolean(is_owner),
            };
            return Ok((test, Type::Boolean));
        }
        // A value that may be a primitive held at an object type (`{}`,
        // `{ length: number }`, `T extends {}`, D-234): JavaScript throws a
        // `TypeError` where it is one, before it tests the brand.
        let mut primitives: Vec<Tag> = self
            .receiver_values(right)
            .unwrap_or_default()
            .into_iter()
            .map(|(_, tag)| tag)
            .filter(|tag| *tag != Tag::Object)
            .collect();
        primitives.sort_unstable();
        primitives.dedup();
        if !primitives.is_empty() {
            return self.guarded_brand_check(node, (&name, entry, is_static), &primitives);
        }
        if is_static {
            let span = self.span(node)?;
            let test = self.private_static_test(node, span, (entry, &name), |lowerer| {
                lowerer.lower_expression(right).map(|(value, _)| value)
            })?;
            return Ok((test, Type::Boolean));
        }
        let (value, _) = self.lower_expression(right)?;
        let class = self.instance_tested(entry, node)?;
        self.externals.classes.insert(entry.mangled_name.clone());
        Ok((TypedExprKind::InstanceOf { value, class }, Type::Boolean))
    }

    /// The test of the private static `name` of the class `entry` on the
    /// value `value` lowers, at the current level: `<value> === C`, and of a
    /// field `<value> === C && <the field is defined>`, as JavaScript's
    /// class has the field from its initializer on (the contract's
    /// `PrivateStaticDefined`). `value` is run where the `===` is, whose
    /// operand it is.
    fn private_static_test(
        &mut self,
        node: Node,
        span: Span,
        (entry, name): (&'l TypeSymbol, &str),
        value: impl FnOnce(&mut Self) -> Step<ExprId>,
    ) -> Step<TypedExprKind> {
        let Some(mangled) = private_static_global(entry, name) else {
            return self.declaring_class_test(node, span, entry, value);
        };
        let (same, defined) = self.below(node, 1, |lowerer| {
            let same = lowerer.declaring_class_test(node, span, entry, value)?;
            let same = lowerer.push_expr(same, span, Type::Boolean)?;
            let defined = TypedExprKind::PrivateStaticDefined { mangled };
            Ok((same, lowerer.push_expr(defined, span, Type::Boolean)?))
        })?;
        Ok(TypedExprKind::Binary {
            op: BinOp::And,
            lhs: same,
            rhs: defined,
        })
    }

    /// `<value> === C` of the class `entry`, at the current level.
    fn declaring_class_test(
        &mut self,
        node: Node,
        span: Span,
        entry: &'l TypeSymbol,
        value: impl FnOnce(&mut Self) -> Step<ExprId>,
    ) -> Step<TypedExprKind> {
        let value = value(self)?;
        let class = entry.mangled_name.clone();
        self.externals.class_values.insert(class.clone());
        let class = self.below(node, 1, |lowerer| {
            lowerer.push_expr(TypedExprKind::ClassValue { class }, span, Type::Unknown)
        })?;
        Ok(TypedExprKind::Binary {
            op: BinOp::Eq,
            lhs: value,
            rhs: class,
        })
    }

    /// The brand check `node` (`#x in o`, of the private name `name` of the
    /// class `entry`) of a value that may be a primitive of the tags
    /// `primitives`: `Sequence { const #brand_n = o; typeof #brand_n ===
    /// "<tag>" ? <throw> : … : <the test of #brand_n> }`, which throws
    /// JavaScript's `TypeError` where the value is a primitive (its
    /// message names the primitive's type where V8's names the value) and
    /// otherwise is the class's `InstanceOf`, or of a private static its
    /// test (`private_static_test`). The `Sequence` is at the node's level, its
    /// declaration and the chain one below it, the value two; each test of
    /// the chain two levels deeper than the one before.
    fn guarded_brand_check(
        &mut self,
        node: Node,
        (name, entry, is_static): (&str, &'l TypeSymbol, bool),
        primitives: &[Tag],
    ) -> Step<(TypedExprKind, Type)> {
        let span = self.span(node)?;
        self.enter(node)?;
        let built = self.guarded_brand_check_in(node, (name, span), (entry, is_static), primitives);
        self.leave();
        let (stmts, result) = built?;
        Ok((TypedExprKind::Sequence { stmts, result }, Type::Boolean))
    }

    /// The statements and the value of [`Self::guarded_brand_check`], at
    /// their level.
    fn guarded_brand_check_in(
        &mut self,
        node: Node,
        (name, span): (&str, Span),
        (entry, is_static): (&'l TypeSymbol, bool),
        primitives: &[Tag],
    ) -> Step<(Vec<StmtId>, ExprId)> {
        let right = node.right(self.ast);
        let mut stmts = Vec::with_capacity(1);
        let (value, ty) = self.lower_expression(right)?;
        let held = self.declare_temporary(BRAND_TEMPORARY, value, ty, span, &mut stmts)?;
        let test = if is_static {
            BrandTest::Class(entry)
        } else {
            BrandTest::Instance(entry, self.instance_tested(entry, node)?)
        };
        let result = self.brand_chain(node, (name, span), (&held, &test), primitives)?;
        Ok((stmts, result))
    }

    /// The chain of [`Self::guarded_brand_check`] over `primitives` at the
    /// current level: `typeof #brand_n === "<tag>" ? <throw> : <the rest>`,
    /// the class's test last. The recursion is one call a tag, of which
    /// there are at most four.
    fn brand_chain(
        &mut self,
        node: Node,
        (name, span): (&str, Span),
        (held, test): (&Temporary, &BrandTest<'l>),
        primitives: &[Tag],
    ) -> Step<ExprId> {
        let Some((first, rest)) = primitives.split_first() else {
            return self.brand_test(node, (name, span), held, test);
        };
        self.enter(node)?;
        let built = self.typeof_test(node, held, *first).and_then(|cond| {
            let message = format!(
                "Cannot use 'in' operator to search for '{name}' in a {}",
                first.type_name()
            );
            let (thrown, _) = self.thrown_value(node, message, Type::Boolean)?;
            let then_ = self.push_expr(thrown, span, Type::Boolean)?;
            let else_ = self.brand_chain(node, (name, span), (held, test), rest)?;
            Ok((cond, then_, else_))
        });
        self.leave();
        let (cond, then_, else_) = built?;
        self.push_expr(
            TypedExprKind::Ternary { cond, then_, else_ },
            span,
            Type::Boolean,
        )
    }

    /// The test of the held value `held` that [`Self::guarded_brand_check`]
    /// ends in, at the current level: the class's `InstanceOf`, or the test
    /// of a private static.
    fn brand_test(
        &mut self,
        node: Node,
        (name, span): (&str, Span),
        held: &Temporary,
        test: &BrandTest<'l>,
    ) -> Step<ExprId> {
        let read = |lowerer: &mut Self| {
            lowerer.below(node, 1, |lowerer| lowerer.read_temporary(span, held))
        };
        let test = match test {
            BrandTest::Instance(entry, class) => {
                let value = read(self)?;
                self.externals.classes.insert(entry.mangled_name.clone());
                TypedExprKind::InstanceOf {
                    value,
                    class: class.clone(),
                }
            }
            BrandTest::Class(entry) => self.private_static_test(node, span, (entry, name), read)?,
        };
        self.push_expr(test, span, Type::Boolean)
    }

    /// The instance type of the class `entry` that `instanceof` tests: at
    /// `unknown` for each of its type parameters, which the run-time test
    /// does not read (`classes`' `lower_instance_of`).
    fn instance_tested(&mut self, entry: &'l TypeSymbol, at: Node) -> Step<Type> {
        let Some(symbol) = self
            .library
            .script()
            .and_then(|script| script.of_entry(entry))
            .map(|script_type| script_type.symbol)
        else {
            return Err(self.refuse_kind(at));
        };
        let declared = self.checker.get_declared_type_of_symbol(symbol);
        let mut class = self.lower_type_at(declared, at)?;
        let Type::ClassRef { args, .. } = &mut class else {
            return Err(self.refuse_kind(at));
        };
        for argument in args.iter_mut() {
            *argument = Type::Unknown;
        }
        Ok(class)
    }

    /// The class's instance that every value of the receiver `left` of an
    /// intersection's type is, of the class `owner` of the private member
    /// `symbol` or of a subclass: the intersection's part; of a union that
    /// holds one (`(A & { k: number }) | A`, I-642), the one instance of
    /// `owner` that each member's part, or the member, is. `None` where `left`
    /// is of no intersection.
    fn intersection_instance_part(
        &mut self,
        left: Node,
        symbol: crate::prelude::SymbolId,
        owner: &TypeSymbol,
    ) -> Option<crate::prelude::TypeId> {
        let left = super::expressions::skip_parentheses(self.ast, left);
        let ty = self.expression_facts(left)?.ty;
        let apparent = self.checker.get_apparent_type_exported(ty);
        let crate::prelude::TypeData::Union(union) = &self.checker.ty(apparent).data else {
            return self.instance_part_of(apparent, owner);
        };
        let members = union.union_or_intersection.types.to_vec();
        let mut parts = Vec::with_capacity(members.len());
        let mut through_a_part = false;
        for member in members {
            if self.is_instance_extending(member, owner) {
                parts.push(member);
                continue;
            }
            let member = self.checker.get_apparent_type_exported(member);
            parts.push(self.instance_part_of(member, owner)?);
            through_a_part = true;
        }
        if !through_a_part {
            return None;
        }
        self.union_class_view(&parts, symbol, owner)
    }

    /// The part of the intersection `ty` that is an instance of the class
    /// `owner` or of a subclass; `None` where `ty` is no intersection.
    fn instance_part_of(
        &mut self,
        ty: crate::prelude::TypeId,
        owner: &TypeSymbol,
    ) -> Option<crate::prelude::TypeId> {
        let crate::prelude::TypeData::Intersection(intersection) = &self.checker.ty(ty).data else {
            return None;
        };
        let parts = intersection.union_or_intersection.types.to_vec();
        parts
            .into_iter()
            .find(|&part| self.is_instance_extending(part, owner))
    }
}
