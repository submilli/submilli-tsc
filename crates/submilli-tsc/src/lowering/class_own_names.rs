//! A class's own `name` and `length` over a static of the name a class
//! above declares (I-661, D-1781).
//!
//! JavaScript gives every class two own properties, those of a function:
//! its `name`, and its `length`, the parameters its constructor takes
//! before the first with a default or the rest. A `static name` of a base
//! replaces the base's own alone, so `Sub.name` of a `class Sub extends
//! Base {}` is `"Sub"`, where TypeScript reads `Base`'s static of the name
//! (and types it as that). A read through a class that declares no static
//! of the name is then the class's own value, where the static's type takes
//! it (`string`, `string | undefined`, `number`), at that type; a write throws
//! JavaScript's `TypeError` (the own property is not writable). A read of
//! any other type and a call of a static method of the name (JavaScript
//! calls a string or a number) are refused, by `dependency_statics`'
//! `crossing`, but in a static member's copy for a subclass
//! (`static_copies`), which the member's own class needs none of: there the
//! use of `this` throws a `TypeError` where it runs, as JavaScript's call
//! does ([`Lowerer::own_name_thrown`]). A package's class says its own name
//! nowhere in its declaration (`export { Foo as Bar }` lists `Bar`), nor its
//! constructor's defaults, so neither is known through one: refused.
//!
//! A use by the class's name before the class is defined throws JavaScript's
//! `ReferenceError`: the tree tests `undefined instanceof Sub` first, which
//! the back end guards as any use of the class and which does nothing more.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::dbg_macro,
    clippy::exit,
    clippy::string_slice,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]

use submilli_front_end::typed_ast::{TypedExprKind, TypedStmtKind};
use submilli_front_end::{ObjectField, Type, TypeSymbol};

use super::classes::{ClassMember, ClassMemberKind, skip_parentheses_and_assertions};
use super::dispatch::Temporary;
use super::script::{Lowerer, Step};
use crate::prelude::{Node, SyntaxKind};

/// The role of the temporary that holds a class's own `name` or `length` at
/// its static's type, `#classname_<n>` (the validator tells it by it).
pub(super) const OWN_NAME_TEMPORARY: &str = "classname";

/// A class's own `name` or `length`, a literal.
pub(super) struct OwnName {
    literal: TypedExprKind,
    /// The literal's type, `string` or `number`.
    ty: Type,
    /// The type of the static it is read as, which takes it.
    declared: Type,
}

/// Whether JavaScript gives every class an own property `name` (its
/// `name` and `length`, a function's), which a static of the name a base
/// declares does not reach through a subclass: such a static is not
/// listed as inherited either (`inherited_statics`).
pub(super) fn is_own_of_every_class(name: &str) -> bool {
    matches!(name, "name" | "length")
}

impl<'l> Lowerer<'l, '_> {
    /// The value the read `node` of the static `member` through the class it is
    /// reached through ([`ClassMember::runs_on`]) gives, where that is the
    /// class's own `name` or `length` (module documentation): `None` where
    /// the class declares the static, or where the static's type is not the
    /// value's.
    pub(super) fn own_name_read(
        &mut self,
        node: Node,
        member: ClassMember<'l>,
    ) -> Option<Step<(TypedExprKind, Type)>> {
        let through = member.runs_on?;
        if through.mangled_name == member.owner.mangled_name {
            return None;
        }
        let own = self.own_name_of(member, through)?;
        Some(
            self.class_named_before(node, through)
                .and_then(|used| self.own_name_value(node, own, used)),
        )
    }

    /// The instance type of the class `through` where the access `node` names
    /// the class outside its declaration, which may run before the class is
    /// defined; `None` through `this` or `super`, and of a class that no
    /// source of the compile declares.
    pub(super) fn class_named_before(
        &mut self,
        node: Node,
        through: &TypeSymbol,
    ) -> Step<Option<Type>> {
        let ast = self.ast;
        if !matches!(
            node.kind(ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        ) || matches!(
            skip_parentheses_and_assertions(ast, node.expression(ast)).kind(ast),
            SyntaxKind::ThisKeyword | SyntaxKind::SuperKeyword
        ) {
            return Ok(None);
        }
        let Some((symbol, declaration)) = self
            .library
            .script()
            .and_then(|script| script.of_entry(through))
            .map(|script_type| (script_type.symbol, script_type.declaration))
        else {
            return Ok(None);
        };
        if crate::ast::is_node_descendant_of(ast, node, declaration) {
            return Ok(None);
        }
        let declared = self.checker.get_declared_type_of_symbol(symbol);
        let mut class = self.lower_type_at(declared, node)?;
        let Type::ClassRef { args, .. } = &mut class else {
            return Err(self.refuse_kind(node));
        };
        // (Tested whatever its type arguments, as `x instanceof Box` is.)
        for argument in args.iter_mut() {
            *argument = Type::Unknown;
        }
        self.externals.classes.insert(through.mangled_name.clone());
        Ok(Some(class))
    }

    /// `value`, of the type `ty`, after a use of the class of the instance
    /// type `class`, at the current level: `undefined instanceof <class>`,
    /// discarded, a level below, its operand two.
    pub(super) fn after_class_use(
        &mut self,
        node: Node,
        class: Type,
        value: TypedExprKind,
        ty: &Type,
    ) -> Step<TypedExprKind> {
        let span = self.span(node)?;
        let operand = self.below(node, 2, |lowerer| {
            lowerer.push_expr(TypedExprKind::Undefined, span, Type::Undefined)
        })?;
        let (effect, result) = self.below(node, 1, |lowerer| {
            let test = TypedExprKind::InstanceOf {
                value: operand,
                class,
            };
            let effect = lowerer.push_expr(test, span, Type::Boolean)?;
            Ok((effect, lowerer.push_expr(value, span, ty.clone())?))
        })?;
        Ok(TypedExprKind::EffectThen { effect, result })
    }

    /// The value `own`, read at `node` at its static's type: the literal, held
    /// in a temporary of that type where it is another (`string | undefined`),
    /// after a use of the class `used` (its instance type) where there is one.
    pub(super) fn own_name_value(
        &mut self,
        node: Node,
        own: OwnName,
        used: Option<Type>,
    ) -> Step<(TypedExprKind, Type)> {
        let OwnName {
            literal,
            ty,
            declared,
        } = own;
        let value = |lowerer: &mut Self| match used {
            Some(class) => lowerer.after_class_use(node, class, literal, &ty),
            None => Ok(literal),
        };
        if declared == ty {
            return Ok((value(self)?, declared));
        }
        let span = self.span(node)?;
        let value = self.below(node, 2, |lowerer| {
            let value = value(lowerer)?;
            lowerer.push_expr(value, span, ty.clone())
        })?;
        let held = Temporary {
            name: self.temporary(OWN_NAME_TEMPORARY, span),
            ty: declared.clone(),
        };
        let (stmt, result) = self.below(node, 1, |lowerer| {
            let stmt = lowerer.push_stmt(
                TypedStmtKind::Const {
                    name: held.name.clone(),
                    ty: held.ty.clone(),
                    value,
                    doc: None,
                },
                span,
            )?;
            Ok((stmt, lowerer.read_temporary(span, &held)?))
        })?;
        Ok((
            TypedExprKind::Sequence {
                stmts: vec![stmt],
                result,
            },
            declared,
        ))
    }

    /// The message of the `TypeError` that a write of the static `member`
    /// through the class it is reached through throws, where it is of the
    /// class's own `name` or `length`, which are not writable; `None` where
    /// it is of the static. Through `super` (`through_super`) the write is
    /// the base's setter's where the base declares one, else of the own
    /// property of the class the member runs on.
    pub(super) fn own_name_write(
        &mut self,
        member: ClassMember<'l>,
        through_super: bool,
    ) -> Option<String> {
        let through = member.runs_on?;
        let name = member.name();
        if !is_own_of_every_class(name) || through.mangled_name == member.owner.mangled_name {
            return None;
        }
        if through_super
            && matches!(member.kind, ClassMemberKind::StaticAccessor(..))
            && self
                .current_base()
                .is_some_and(|base| base.mangled_name == member.owner.mangled_name)
        {
            return None;
        }
        Some(format!(
            "Cannot assign to read only property '{name}' of class '{}'",
            through.name
        ))
    }

    /// The own `name` or `length` of the class `through`, which declares no
    /// static of the name of `member` ([`Self::own_name_read`]).
    pub(super) fn own_name_of(
        &mut self,
        member: ClassMember<'l>,
        through: &TypeSymbol,
    ) -> Option<OwnName> {
        // (As the static's own read is typed, `lower_class_member_read_named`.)
        let declared = match member.kind {
            ClassMemberKind::StaticField(_, sig) => {
                ObjectField::widen_optional(sig.optional, sig.ty.clone())
            }
            ClassMemberKind::StaticAccessor(_, accessor) => accessor.getter.clone()?,
            _ => return None,
        };
        // (A package's class says neither, module documentation.)
        let declaration = self
            .library
            .script()
            .and_then(|script| script.of_entry(through))?
            .declaration;
        match member.name() {
            "name" if takes(&declared, &Type::String) => {
                // (One the script gives no name takes the name of what it is
                // assigned to: refused.)
                let name = declaration.name(self.ast);
                name.is_some().then(|| OwnName {
                    literal: TypedExprKind::String(crate::sources::literal_text(
                        name.text(self.ast),
                    )),
                    ty: Type::String,
                    declared,
                })
            }
            "length" if takes(&declared, &Type::Number) => {
                let length = self.constructor_length(declaration)?;
                Some(OwnName {
                    literal: TypedExprKind::Number(length),
                    ty: Type::Number,
                    declared,
                })
            }
            _ => None,
        }
    }

    /// The `TypeError` that `node`, a read or a call of the static `member`
    /// through `this`, throws in a copy of a static member, where it is of the
    /// running class's own `name` or `length` and the static is of no type
    /// that takes it, or a method (module documentation); `None` elsewhere.
    pub(super) fn own_name_thrown(
        &mut self,
        node: Node,
        member: ClassMember<'l>,
    ) -> Option<Step<(TypedExprKind, Type)>> {
        let through = member.runs_on?;
        if through.mangled_name == member.owner.mangled_name
            || !self.throws_own_name(member, through)
            || self.own_name_of(member, through).is_some()
        {
            return None;
        }
        let (class, name) = (&through.name, member.name());
        let message = match member.kind {
            ClassMemberKind::StaticMethod(..) => format!("{class}.{name} is not a function"),
            _ => format!(
                "'{name}' of class '{class}' is its own, not the static of class '{}'",
                member.owner.name
            ),
        };
        Some(
            self.recorded_type(node)
                .and_then(|ty| self.thrown_value(node, message, ty)),
        )
    }

    /// Whether a use of the static `member` of a class of the tree, reached
    /// through the `this` of a copy that runs on `through`, throws where
    /// the own property is not of its type ([`Self::own_name_thrown`]).
    pub(super) fn throws_own_name(&self, member: ClassMember<'l>, through: &TypeSymbol) -> bool {
        is_own_of_every_class(member.name())
            && self.is_script_entry(member.owner)
            && self
                .class_context
                .as_ref()
                .and_then(|context| context.running.as_ref())
                .is_some_and(|running| *running == through.mangled_name)
    }

    /// JavaScript's `length` of the class declared at `declaration`, which
    /// extends another: the parameters of its constructor before the first
    /// with a default or the rest, none where it declares no constructor.
    fn constructor_length(&self, declaration: Node) -> Option<f64> {
        let ast = self.ast;
        let constructor = declaration.members(ast).iter().find(|&member| {
            member.kind(ast) == SyntaxKind::Constructor && member.body(ast).is_some()
        });
        let count = constructor.map_or(0, |constructor| {
            constructor
                .parameters(ast)
                .iter()
                .take_while(|parameter| {
                    !parameter.initializer(ast).is_some()
                        && !parameter.dot_dot_dot_token(ast).is_some()
                })
                .count()
        });
        u32::try_from(count).ok().map(f64::from)
    }
}

/// Whether a value of the primitive type `value` is one of `ty`: the type
/// itself, a union that has it, `unknown` or `{}`.
fn takes(ty: &Type, value: &Type) -> bool {
    match ty.peel() {
        Type::Union(members) => members.iter().any(|member| takes(member, value)),
        Type::Unknown => true,
        Type::Object {
            fields,
            index: None,
            more_indexes,
        } => fields.is_empty() && more_indexes.is_empty(),
        ty => ty == value,
    }
}
