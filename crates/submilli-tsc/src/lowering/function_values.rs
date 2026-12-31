//! Callables read as values (INT-052, D-353).
//!
//! - A function of the global scope (`parseInt`, `isNaN`, a package's
//!   function, a namespace's `Math.abs`) read as a value is the
//!   contract's `FunctionRef` of its mangled name, upstream's own form of
//!   a top-level function read as a value: the back end builds its
//!   closure once, so every read is the same value, as JavaScript's.
//! - `console.log` read off any value of `Console` is a `FieldAccess` of
//!   `log` on it (`members::holds_methods_by_name`): `console` is an
//!   object holding its methods as closures since SUB-2582, as
//!   JavaScript's console holds functions that read no receiver, and any
//!   other object of the interface holds its own (D-705).
//! - A method of an interface of static dispatch read off the built-in
//!   value itself (`Number.isInteger`,
//!   `Temporal.PlainDate.compare`: a receiver that names the global scope)
//!   is the `FunctionRef` of `<iface>#<name>`, upstream's form of such a
//!   method read as a value (`namespace_method_as_value`): its function
//!   takes the method's parameters, with no receiver, as JavaScript's
//!   built-in reads none. `Number.parseFloat` and `Number.parseInt` are
//!   the global `parseFloat` and `parseInt` in JavaScript, so they are
//!   their `FunctionRef`s; `BigInt.fromString` is the back end's intrinsic.
//!   Off any other value of such an interface (`n.isInteger` of an `n:
//!   NumberConstructor`, which may hold an object of its own), the read
//!   is decided by a value
//!   the lowering cannot test, and is a method read off a value below.
//! - An intrinsic (`JSON.parse`, `JSON.stringify`, `assert`,
//!   `BigInt.fromString`), which no function of the global scope stands
//!   behind (the back end calls each by its `IntrinsicCall`), read as a
//!   value is the `FunctionRef` of a function of the tree that takes the
//!   intrinsic's parameters and calls it with them ([`IntrinsicValue`]):
//!   one per intrinsic, so every read is the same value, as JavaScript's
//!   `JSON.parse` is.
//! - A method of a value (`s.charAt`, `xs.push`, a method of an interface
//!   of direct dispatch or of one dispatched through a vtable) is read by
//!   JavaScript off the value's prototype, unbound: a call of it with no
//!   receiver throws `TypeError`, and a call through another object runs
//!   the built-in on that object, which no form of the contract expresses
//!   (D-353; CD-020 (a), rejected for now, D-358: owner EXT-001). Where
//!   the read's value is only tested (its truth, its `typeof`, its
//!   comparison with `undefined` or `null`, or dropped:
//!   [`Lowerer::is_only_tested`]) nothing calls it, and the read is a
//!   function of its type that throws JavaScript's `TypeError` if called
//!   ([`Lowerer::unbound_method`]), after the receiver; elsewhere it is
//!   refused with the repair.

use submilli_front_end::compiler_error::{CompilerFailure, CompilerStage};
use submilli_front_end::typed_ast::{
    ClosureBody, Intrinsic, TypedExprKind, TypedFunction, TypedParam, TypedStmtKind,
};
use submilli_front_end::{
    GenericParameters, Ident, MangledName, Package, Span, StmtId, Type, TypeKind, TypeSymbol,
    ValueKind, ValueSymbol, mangle,
};

use super::members::PropertyRead;
use super::script::{Lowerer, Step, Stop};
use crate::prelude::{Node, SyntaxKind, is_entity_name_expression};

/// A receiver that names the global scope after operands of commas
/// ([`Lowerer::named_receiver`]).
pub(super) struct NamedReceiver {
    /// The operands JavaScript evaluates first and drops, in order.
    pub(super) effects: Vec<Node>,
    /// The entity name they leave (a name, or a member of one by name),
    /// whose read has no effect: `Number` of a `(g(), Number)`; `None`
    /// where a parenthesis, a comma or a cast is inside a member's
    /// receiver (`(g(), Temporal).Now`).
    pub(super) name: Option<Node>,
}

impl NamedReceiver {
    /// A receiver of no effect that is no entity name (a class's whose
    /// statics are a built-in's constructor's, `host_statics`).
    pub(super) fn plain() -> Self {
        Self {
            effects: Vec::new(),
            name: None,
        }
    }
}

/// An intrinsic read as a value: the function of the tree that calls it,
/// declared once the script's own functions are
/// ([`Lowerer::declare_intrinsic_values`]).
pub(super) struct IntrinsicValue {
    intrinsic: Intrinsic,
    /// The function's name ([`intrinsic_function_name`]).
    name: &'static str,
    mangled: MangledName,
    /// The function's type, the checker's type of the intrinsic's read.
    ty: Type,
    /// The first read's span, which the function's nodes take.
    span: Span,
}

/// A function of a virtual package (`@mcp/<server>`, `@tools`) read as a
/// value: the function of the tree that calls it through the package's
/// host dispatch, as no Wasm function is its own, declared once the
/// script's own functions are ([`Lowerer::declare_virtual_values`];
/// upstream's `virtual_function_value`).
pub(super) struct VirtualValue<'l> {
    /// The function's parameters and result, as declared.
    params: &'l [submilli_front_end::Param],
    ret: &'l Type,
    dispatch: &'l submilli_front_end::VirtualDispatch,
    /// The function's name as the dispatch calls it.
    tool: &'l str,
    /// The function of the tree's name.
    pub(super) mangled: MangledName,
    /// The first read's span, which the function's nodes take.
    span: Span,
}

/// What an adapter ([`Lowerer::adapter`]) calls.
#[derive(Clone, Copy)]
pub(super) enum Adapted<'v> {
    /// The function of the mangled name, of another package.
    Package(&'v MangledName),
    /// The function of the name of a virtual package, by its dispatch.
    Virtual(&'v submilli_front_end::VirtualDispatch, &'v str),
}

/// The segment of the functions of the tree that call an intrinsic read as
/// a value ([`added_function`]).
const INTRINSIC: &str = "<intrinsic>";

/// The segment of those that call a virtual package's function.
const VIRTUAL: &str = "tool:value:";

/// The mangled name of a function the lowering adds to the tree for the
/// callable `name` read as a value: past a segment `kind` of its own, as a
/// name a module exports is one segment of any text (`export { f as
/// "#assert" }`).
pub(super) fn added_function(package: &str, kind: &str, name: &str) -> MangledName {
    mangle::extend(&mangle::package_symbol(package, kind), name)
}

/// The name of the function of the tree that calls `intrinsic`: one no
/// declaration of the script spells (an identifier has no `#` or `.`).
fn intrinsic_function_name(intrinsic: Intrinsic) -> Option<&'static str> {
    match intrinsic {
        Intrinsic::Assert => Some("#assert"),
        Intrinsic::JsonParse => Some("#JSON.parse"),
        Intrinsic::JsonStringify => Some("#JSON.stringify"),
        Intrinsic::BigIntFromString => Some("#BigInt.fromString"),
        Intrinsic::ToString | Intrinsic::ToObject => None,
    }
}

/// The names of the parameters of the function of the tree that calls
/// `intrinsic`, one per parameter of its declaration.
fn intrinsic_parameter_names(intrinsic: Intrinsic) -> &'static [&'static str] {
    match intrinsic {
        Intrinsic::Assert => &["condition", "message"],
        Intrinsic::JsonParse => &["text"],
        Intrinsic::JsonStringify => &["value", "replacer", "space"],
        Intrinsic::BigIntFromString => &["value"],
        Intrinsic::ToString | Intrinsic::ToObject => &[],
    }
}

/// Whether JavaScript's built-in for the method `name` of the interface
/// `owner` of static dispatch reads its receiver: `Uint8Array.of`
/// (ECMA-262 `%TypedArray%.of`: "Let C be the this value. If
/// IsConstructor(C) is false, throw a TypeError"), which read as a value
/// and called with no receiver throws, as a method read off a value does.
/// Every other method of the runtime's interfaces of static dispatch is a
/// function of its arguments in JavaScript (`Array.from` and `Array.of`
/// make an array where the receiver is no constructor), or Submilli's own.
fn reads_its_receiver(owner: &TypeSymbol, name: &str) -> bool {
    owner.mangled_name == mangle::prelude("Uint8ArrayConstructor") && name == "of"
}

/// Whether the method `name` of the interface `owner` is read as a value
/// off the built-in itself as its function: a method of an interface of
/// static dispatch that does not read its receiver
/// ([`Lowerer::lower_method_read`]).
pub(super) fn is_static_method(owner: &TypeSymbol, name: &str) -> bool {
    PropertyRead::of(owner) == Some(PropertyRead::Constant) && !reads_its_receiver(owner, name)
}

/// The global function JavaScript's built-in for the method `name` of the
/// interface `owner` of static dispatch is (ECMA-262 21.1.2.12 and
/// 21.1.2.13: the initial value of `Number.parseFloat` is `%parseFloat%`,
/// of `Number.parseInt` `%parseInt%`): read as a value, the global's
/// function, so the two reads are one value.
fn global_function_of(owner: &TypeSymbol, name: &str) -> Option<&'static str> {
    if owner.mangled_name != mangle::prelude("NumberConstructor") {
        return None;
    }
    match name {
        "parseFloat" => Some("parseFloat"),
        "parseInt" => Some("parseInt"),
        _ => None,
    }
}

/// Whether the method `name` of the interface `owner` of static dispatch
/// is the back end's intrinsic `BigIntFromString` (`calls`, INT-020).
fn is_big_int_from_string(owner: &TypeSymbol, name: &str) -> bool {
    owner.mangled_name == mangle::prelude("BigIntConstructor") && name == "fromString"
}

/// The message `assert` throws where its call leaves it out (upstream's
/// `Intrinsic::params`, the prelude's default).
const ASSERT_MESSAGE: &str = "assertion failed";

impl<'l> Lowerer<'l, '_> {
    /// The read `node` of the function `value` of the global scope, named
    /// `name`: its `FunctionRef`, of the checker's type of the read.
    pub(super) fn lower_function_value(
        &mut self,
        node: Node,
        name: Ident,
        value: &'l ValueSymbol,
    ) -> Step<(TypedExprKind, Type)> {
        self.lower_function_value_at(node, name, value, None)
    }

    /// [`Self::lower_function_value`], of the type `declared` where an
    /// enclosing narrowable access gives it (`None`: the read's own, held
    /// and narrowed where the checker narrowed it, [`Self::callable_read`]).
    pub(super) fn lower_function_value_at(
        &mut self,
        node: Node,
        name: Ident,
        value: &'l ValueSymbol,
        declared: Option<Type>,
    ) -> Step<(TypedExprKind, Type)> {
        // A defence: the callers pass a function.
        if !matches!(value.kind, ValueKind::Function { .. }) {
            return Err(self.refuse_kind(node));
        }
        let mangled = match self.library.virtual_function(&value.mangled_name) {
            Some(virtual_function) => self.virtual_value(node, &name, value, virtual_function)?,
            None => {
                self.externals
                    .function_values
                    .insert(value.mangled_name.clone());
                value.mangled_name.clone()
            }
        };
        let reference = TypedExprKind::FunctionRef { mangled, name };
        match declared {
            // An enclosing narrowable access narrows the read (an element
            // by a literal key, `Math["abs"]`: `lower_narrowable_access`).
            Some(declared) => Ok((reference, declared)),
            None => self.callable_read(node, reference),
        }
    }

    /// The read `node` (`r.m`, `r["m"]`) of the method `name` of the
    /// interface `owner`, not called and not of an interface whose objects
    /// hold it (the script's, a caller's, read by name where it is read):
    /// of an interface of static dispatch read off the built-in itself, its
    /// function (or its intrinsic's); of any other, the method read off the
    /// value.
    pub(super) fn lower_method_read(
        &mut self,
        node: Node,
        left: Node,
        owner: &'l TypeSymbol,
        name: Ident,
        key: Option<Node>,
    ) -> Step<(TypedExprKind, Type)> {
        // (Named inside parentheses or after commas too, after the commas'
        // operands: `(g(), console).log`, INT-054; or by a class that
        // inherits it from a built-in's constructor, `Day.from`,
        // `host_statics`.)
        let named = if is_static_method(owner, &name.name)
            && self.note_host_static_use(node, left, (owner, &name.name))?
        {
            Some(NamedReceiver::plain())
        } else {
            self.named_receiver(left)
        };
        let Some(named) = named.filter(|_| is_static_method(owner, &name.name)) else {
            return self.lower_method_value(node, left, owner, &name.name, key);
        };
        // A key that is no literal (`console[l]`, I-270) runs after the
        // receiver's effects.
        let mut effects = named.effects;
        effects.extend(key);
        let read = |lowerer: &mut Self| {
            lowerer.after_receiver_effects(node, &effects, |lowerer| {
                lowerer.lower_static_method_value(node, owner, name)
            })
        };
        if key.is_some() {
            self.after_host_class(node, left, read)
        } else {
            read(self)
        }
    }

    /// The method `name` of the interface of static dispatch `owner` read
    /// as a value off the built-in itself ([`Self::lower_method_read`]):
    /// its function, or its intrinsic's.
    fn lower_static_method_value(
        &mut self,
        node: Node,
        owner: &'l TypeSymbol,
        name: Ident,
    ) -> Step<(TypedExprKind, Type)> {
        self.lower_static_method_value_at(node, owner, name, None)
    }

    /// [`Self::lower_static_method_value`], of the type `declared` where
    /// the caller gives it (a branch of a key of several names,
    /// `key_names`; `None`: the read's own).
    pub(super) fn lower_static_method_value_at(
        &mut self,
        node: Node,
        owner: &'l TypeSymbol,
        name: Ident,
        declared: Option<Type>,
    ) -> Step<(TypedExprKind, Type)> {
        if is_big_int_from_string(owner, &name.name) {
            return match declared {
                Some(declared) => {
                    self.intrinsic_value_at(node, name, Intrinsic::BigIntFromString, Some(declared))
                }
                None => self.lower_intrinsic_value(node, name, Intrinsic::BigIntFromString),
            };
        }
        if let Some(global) = global_function_of(owner, &name.name)
            && let Some(value) = self.library.prelude_value(global)
        {
            return self.lower_function_value_at(node, name, value, declared);
        }
        let mangled = mangle::extend(&owner.mangled_name, &name.name);
        self.externals.function_values.insert(mangled.clone());
        let reference = TypedExprKind::FunctionRef { mangled, name };
        match declared {
            Some(declared) => Ok((reference, declared)),
            None => self.callable_read(node, reference),
        }
    }

    /// The read `node` of a function or a static method of the global
    /// scope, the `FunctionRef` `reference`: of its symbol's type, the
    /// function the reference names. A read the checker narrowed (a type
    /// guard's branch, `isS(v4)` of a named import) is of another type,
    /// and the reference has no binding of the tree to narrow: the
    /// reference held and the held value narrowed (`narrow_held`, I-269).
    fn callable_read(
        &mut self,
        node: Node,
        reference: TypedExprKind,
    ) -> Step<(TypedExprKind, Type)> {
        let Some(facts) = self.expression_facts(node) else {
            return Err(self.refuse_kind(node));
        };
        let ty = self.recorded_type(node)?;
        if let Some(symbol) = facts.symbol {
            let declared = self.checker.get_type_of_symbol(symbol);
            if declared != facts.ty {
                let declared = self.lower_type_at(declared, node)?;
                if declared != ty {
                    return self.narrow_held(node, declared.clone(), ty, None, |_, _| {
                        Ok((reference, declared))
                    });
                }
            }
        }
        Ok((reference, ty))
    }

    /// Whether `node` is a name of the global scope or a member of one
    /// by name (`console`, `Temporal.PlainDate`, a package's namespace
    /// binding): the built-in value or the namespace itself, whose read has
    /// no effect, not a value of the script that a type of theirs types
    /// (`m: Pick<typeof Math, "abs">`, `j: typeof JSON`).
    pub(super) fn names_the_global_scope(&self, node: Node) -> bool {
        let ast = self.ast;
        if !is_entity_name_expression(ast, node) {
            return false;
        }
        // An entity name is an identifier or a property access of one, with
        // no parentheses.
        let mut root = node;
        while root.kind(ast) == SyntaxKind::PropertyAccessExpression {
            root = root.expression(ast);
        }
        root.kind(ast) == SyntaxKind::Identifier && self.unbound_symbol(root).is_some()
    }

    /// The receiver `node` of a member, where it names the global scope
    /// as [`Self::names_the_global_scope`] does, but for parentheses,
    /// commas, `satisfies` and casts to its own type around a name or a
    /// member of one (`(Math).floor`, `(g(), Math).PI`, `(g(),
    /// Temporal).Now.instant`; I-041, INT-054; `(Math as typeof
    /// Math).max`, INT-023):
    /// the operands of the commas, which JavaScript evaluates before the
    /// name and whose values it drops, in order, and the name. A member
    /// named so is read as the name's member, after those operands
    /// ([`Self::after_receiver_effects`]). `None` where it names none.
    pub(super) fn named_receiver(&self, node: Node) -> Option<NamedReceiver> {
        let ast = self.ast;
        let mut effects = Vec::new();
        let mut at = node;
        // Down the source, one step per member, parenthesis or comma:
        // bounded by its size. An outer comma's operand is evaluated
        // before an inner one's, so the effects are in that order. The
        // entity name is the outermost member (or the name) after the last
        // other step, which it holds none of (`inside`).
        let mut name = None;
        let mut inside = false;
        let root = loop {
            match at.kind(ast) {
                SyntaxKind::PropertyAccessExpression
                    if !at.question_dot_token(ast).is_some()
                        && at.name(ast).kind(ast) == SyntaxKind::Identifier =>
                {
                    name.get_or_insert(at);
                    at = at.expression(ast);
                }
                SyntaxKind::Identifier => {
                    name.get_or_insert(at);
                    break at;
                }
                // Parentheses, a comma's right operand, `!` (a name of the
                // global scope is never nullish) and a `satisfies` or a
                // cast to the operand's own type (`(Math as typeof
                // Math).max`, INT-023) name what their operand names: no
                // value is converted or tested (`call_like::named_step`).
                _ => {
                    inside |= name.is_some();
                    match crate::call_like::named_step(self.checker, ast, at)? {
                        crate::call_like::NamedStep::Operand(operand) => at = operand,
                        crate::call_like::NamedStep::Comma { effect, right } => {
                            effects.push(effect);
                            at = right;
                        }
                    }
                }
            }
        };
        self.unbound_symbol(root).is_some().then(|| NamedReceiver {
            effects,
            name: name.filter(|_| !inside),
        })
    }

    /// `route`'s lowering of the member `node`, whose receiver names the
    /// global scope after `effects` ([`Self::named_receiver`]): each
    /// effect, in order, then the member (`EffectThen`, a level of the
    /// tree per effect, the member below them all), of the member's type.
    /// JavaScript evaluates the receiver before the member's read and the
    /// call's arguments, so the effects come first.
    pub(super) fn after_receiver_effects(
        &mut self,
        node: Node,
        effects: &[Node],
        route: impl FnOnce(&mut Self) -> Step<(TypedExprKind, Type)>,
    ) -> Step<(TypedExprKind, Type)> {
        if effects.is_empty() {
            return route(self);
        }
        let span = self.span(node)?;
        let mut lowered = Vec::with_capacity(effects.len());
        let mut entered = 0_usize;
        let outcome = self.effects_then(node, effects, route, &mut lowered, &mut entered);
        for _ in 0..entered {
            self.leave();
        }
        let (kind, ty) = outcome?;
        let mut kind = kind;
        // From the innermost level out: the member, then each effect's
        // `EffectThen` around what follows it.
        for effect in lowered.into_iter().rev() {
            let result = self.push_expr(kind, span, ty.clone())?;
            kind = TypedExprKind::EffectThen { effect, result };
        }
        Ok((kind, ty))
    }

    /// The effects of [`Self::after_receiver_effects`], each a level below
    /// the one before (`entered` counts the levels entered), then the
    /// member, below them all.
    fn effects_then(
        &mut self,
        node: Node,
        effects: &[Node],
        route: impl FnOnce(&mut Self) -> Step<(TypedExprKind, Type)>,
        lowered: &mut Vec<submilli_front_end::ExprId>,
        entered: &mut usize,
    ) -> Step<(TypedExprKind, Type)> {
        for effect in effects {
            lowered.push(self.lower_expression(*effect)?.0);
            self.enter(node)?;
            *entered = entered.saturating_add(1);
        }
        route(self)
    }

    /// The read `node` of the intrinsic `intrinsic`, named `name`: the
    /// `FunctionRef` of the tree's function that calls it, of the
    /// intrinsic's declared type; where the checker narrowed the read (a
    /// type guard of `JSON.parse`, a property of the intrinsics' object),
    /// the `Narrowed` around it (`lower_narrowable_access`), so the function
    /// and each of its reads are of the one declared type.
    pub(super) fn lower_intrinsic_value(
        &mut self,
        node: Node,
        name: Ident,
        intrinsic: Intrinsic,
    ) -> Step<(TypedExprKind, Type)> {
        self.lower_narrowable_access(node, |lowerer, declared| {
            lowerer.intrinsic_value_at(node, name, intrinsic, declared)
        })
    }

    /// The `FunctionRef` of the intrinsic `intrinsic` read at `node`, of
    /// the type `declared` (`None`: the checker's type of the read, which
    /// no narrowing changed).
    pub(super) fn intrinsic_value_at(
        &mut self,
        node: Node,
        name: Ident,
        intrinsic: Intrinsic,
        declared: Option<Type>,
    ) -> Step<(TypedExprKind, Type)> {
        let ty = match declared {
            Some(declared) => declared,
            None => self.recorded_type(node)?,
        };
        // A defence: each intrinsic read as a value has a function of the
        // tree, of the function type of no type parameters it is declared.
        let (Some(function_name), Type::Function { generics, .. }) =
            (intrinsic_function_name(intrinsic), &ty)
        else {
            return Err(self.refuse_kind(node));
        };
        if !generics.is_empty() {
            return Err(self.refuse_kind(node));
        }
        let mangled = match self
            .intrinsic_values
            .iter()
            .find(|value| value.intrinsic == intrinsic)
        {
            Some(value) => value.mangled.clone(),
            None => {
                let mangled = added_function(self.package_name(), INTRINSIC, function_name);
                self.keep_intrinsic_value(IntrinsicValue {
                    intrinsic,
                    name: function_name,
                    mangled: mangled.clone(),
                    ty: ty.clone(),
                    span: name.span,
                });
                mangled
            }
        };
        Ok((TypedExprKind::FunctionRef { mangled, name }, ty))
    }

    /// The functions of the intrinsics read as values: each takes the
    /// parameters of the intrinsic's type and returns its call with them
    /// (`assert`'s message, where the call leaves it out, the default its
    /// own call splices).
    pub(super) fn declare_intrinsic_values(&mut self) -> Step<()> {
        let values = std::mem::take(&mut self.intrinsic_values);
        let declared = values.iter().try_for_each(|value| {
            let function = self.intrinsic_function(value)?;
            self.typed_ast.functions.push(function);
            Ok(())
        });
        self.intrinsic_values = values;
        declared
    }

    /// The function of the tree that calls the intrinsic of `value`.
    fn intrinsic_function(&mut self, value: &IntrinsicValue) -> Step<TypedFunction> {
        let span = value.span;
        let Type::Function {
            params: types,
            ret,
            optional,
            has_rest: false,
            ..
        } = &value.ty
        else {
            return Err(self.fail_intrinsic_value());
        };
        let names = intrinsic_parameter_names(value.intrinsic);
        if names.len() != types.len() {
            return Err(self.fail_intrinsic_value());
        }
        let required = types.len().saturating_sub(*optional);
        let mut params = Vec::with_capacity(types.len());
        let mut args = Vec::with_capacity(types.len());
        for (index, (name, ty)) in names.iter().zip(types).enumerate() {
            let ident = Ident {
                name: (*name).to_string(),
                span,
            };
            params.push(TypedParam {
                name: ident.clone(),
                optional: index >= required,
                ty: ty.clone(),
                boxed: false,
                rest: false,
                default: None,
            });
            let read = self.push_expr(
                TypedExprKind::LocalRef {
                    ident,
                    boxed: false,
                },
                span,
                ty.clone(),
            )?;
            let arg = if value.intrinsic == Intrinsic::Assert && index >= required {
                let message = self.push_expr(
                    TypedExprKind::String(ASSERT_MESSAGE.to_string()),
                    span,
                    Type::String,
                )?;
                self.push_expr(
                    TypedExprKind::NullishCoalesce {
                        lhs: read,
                        rhs: message,
                    },
                    span,
                    Type::String,
                )?
            } else {
                read
            };
            args.push(arg);
        }
        let call = self.push_expr(
            TypedExprKind::IntrinsicCall {
                kind: value.intrinsic,
                args,
            },
            span,
            (**ret).clone(),
        )?;
        let statement = if **ret == Type::Void {
            TypedStmtKind::Expr(call)
        } else {
            TypedStmtKind::Return(Some(call))
        };
        let statement = self.push_stmt(statement, span)?;
        let body = self.push_stmt(TypedStmtKind::Block(vec![statement]), span)?;
        Ok(TypedFunction {
            name: Ident {
                name: value.name.to_string(),
                span,
            },
            mangled_name: value.mangled.clone(),
            generics: GenericParameters::default(),
            params,
            return_type: (**ret).clone(),
            type_predicate: None,
            body,
            doc: None,
            span,
        })
    }

    /// The name of the function of the tree that stands for `value`, the
    /// function `tool` of a virtual package of the dispatch `dispatch`,
    /// read at `node` as `name` ([`VirtualValue`]): one name per function,
    /// which no declaration of the script spells (an identifier has no
    /// `:`), as upstream names it. A function of type parameters or of
    /// several declarations is refused, and so is one with a defaulted
    /// parameter, one of parameters no function of the tree takes, and
    /// one whose result the back end cannot test (a call's `Cast`,
    /// `calls`' `virtual_call`).
    fn virtual_value(
        &mut self,
        node: Node,
        name: &Ident,
        value: &'l ValueSymbol,
        (dispatch, tool): (&'l submilli_front_end::VirtualDispatch, &'l str),
    ) -> Step<MangledName> {
        let ValueKind::Function {
            generics,
            params,
            ret,
            overloads,
            ..
        } = &value.kind
        else {
            // A defence: the caller passes a function.
            return Err(self.refuse_kind(node));
        };
        if !generics.names.is_empty() || !overloads.is_empty() {
            return Err(self.refuse(
                node,
                "a generic or overloaded function of a virtual package read as a value",
            ));
        }
        // A call of the adapter that leaves an argument out passes it
        // `undefined`, where a direct call fills the declared default in
        // (the catalog's `args = {}`, `default_argument`): the adapter
        // would have to fill it in itself.
        if fills_defaults(params) {
            return Err(self.refuse(
                node,
                "a function of a virtual package with a defaulted parameter read as a value",
            ));
        }
        if !adapter_takes(params, name.span) {
            return Err(self.refuse(
                node,
                "a function of a virtual package whose parameters an adapter cannot take, read as a value",
            ));
        }
        if !matches!(ret.peel(), Type::Unknown) && self.untested_part(ret).is_some() {
            return Err(self.refuse_untested_tool(
                node,
                (dispatch, tool),
                "a function of a virtual package whose result the back end cannot test, read as a value",
            ));
        }
        let mangled = added_function(self.package_name(), VIRTUAL, value.mangled_name.as_str());
        if !self.virtual_value_names.contains(&mangled) {
            self.keep_virtual_value(VirtualValue {
                params,
                ret,
                dispatch,
                tool,
                mangled: mangled.clone(),
                span: name.span,
            });
        }
        Ok(mangled)
    }

    /// The functions of the virtual packages' functions read as values:
    /// each takes the function's parameters and returns its
    /// `VirtualCall` with them, checked at its declared result as a
    /// call's is (`calls`' `virtual_call`).
    pub(super) fn declare_virtual_values(&mut self) -> Step<()> {
        let values = std::mem::take(&mut self.virtual_values);
        let declared = values.iter().try_for_each(|value| {
            let function = self.virtual_function_of(value)?;
            self.typed_ast.functions.push(function);
            Ok(())
        });
        self.virtual_values = values;
        declared
    }

    /// The function of the tree that calls the function of `value`.
    fn virtual_function_of(&mut self, value: &VirtualValue<'l>) -> Step<TypedFunction> {
        let callee = Adapted::Virtual(value.dispatch, value.tool);
        // Named as the program spells the function, as upstream names it: no
        // declaration's name has a `.`.
        let name = Ident {
            name: format!("{}.{}", value.dispatch.package_name(), value.tool),
            span: value.span,
        };
        self.adapter(
            (name, value.mangled.clone()),
            callee,
            (value.params, value.ret),
        )
    }

    /// The function `mangled` of the tree, named `name`, that passes its
    /// parameters, those of `callee`, on to it and returns its result `ret`:
    /// of a virtual package, checked at its declared result as a call's is
    /// (`calls`' `virtual_call`).
    pub(super) fn adapter(
        &mut self,
        (name, mangled): (Ident, MangledName),
        callee: Adapted<'_>,
        (params, ret): (&'l [submilli_front_end::Param], &Type),
    ) -> Step<TypedFunction> {
        let span = name.span;
        let typed_params = adapter_parameters(params, span);
        let mut args = Vec::with_capacity(typed_params.len());
        for param in &typed_params {
            args.push(self.push_expr(
                TypedExprKind::LocalRef {
                    ident: param.name.clone(),
                    boxed: false,
                },
                span,
                param.ty.clone(),
            )?);
        }
        let facts = self.parameter_facts(params);
        // The rest parameter is passed on as the array it holds, which a
        // call packs its rest arguments into (upstream's adapter,
        // `virtual_values.rs`): no array literal of its own.
        let arity = super::validate::Arity {
            packs_rest: false,
            ..facts.arity(params, 0, false)
        };
        let statement = match callee {
            Adapted::Virtual(dispatch, tool) => {
                self.externals
                    .virtual_functions
                    .entry((dispatch.package_name(), tool.to_string()))
                    .or_default()
                    .insert(arity);
                let call = TypedExprKind::VirtualCall {
                    target: dispatch.clone(),
                    tool: tool.to_string(),
                    args,
                };
                let call = self.push_expr(call, span, Type::Unknown)?;
                let result = if matches!(ret.peel(), Type::Unknown) {
                    call
                } else {
                    self.push_expr(
                        TypedExprKind::Cast {
                            value: call,
                            target_ty: ret.clone(),
                            check: Some(Box::new(ret.clone())),
                        },
                        span,
                        ret.clone(),
                    )?
                };
                TypedStmtKind::Return(Some(result))
            }
            Adapted::Package(function) => {
                self.externals
                    .functions
                    .entry(function.clone())
                    .or_default()
                    .insert(arity);
                // (A type guard's predicate narrows nothing here.)
                let call = TypedExprKind::Call {
                    mangled: function.clone(),
                    args,
                    type_predicate: None,
                };
                let call = self.push_expr(call, span, ret.clone())?;
                if *ret == Type::Void {
                    TypedStmtKind::Expr(call)
                } else {
                    TypedStmtKind::Return(Some(call))
                }
            }
        };
        let statement = self.push_stmt(statement, span)?;
        let body = self.push_stmt(TypedStmtKind::Block(vec![statement]), span)?;
        Ok(TypedFunction {
            name,
            mangled_name: mangled,
            generics: GenericParameters::default(),
            params: typed_params,
            return_type: ret.clone(),
            type_predicate: None,
            body,
            doc: None,
            span,
        })
    }

    /// The internal failure of an intrinsic whose type is not the
    /// function of its parameters the internal file declares.
    fn fail_intrinsic_value(&self) -> Stop {
        Stop::Failed(CompilerFailure::Internal {
            stage: CompilerStage::Infer,
            span: None,
            message: "lowering: an intrinsic read as a value is of no type of its parameters"
                .to_string(),
        })
    }

    /// Whether the value of the expression `node` is only tested: the
    /// operand of `typeof`, `!` or `void`, a condition (of `if`, `while`,
    /// `do`, `for` or `?:`), the left operand of `&&` (a function's truth
    /// gives the right one) or of the comma, compared by `===`, `!==`,
    /// `==` or `!=` with `undefined` or `null`, or an expression
    /// statement; through parentheses and `!` (the non-null assertion,
    /// which a function passes). Nothing calls such a value or keeps it.
    pub(super) fn is_only_tested(&self, node: Node) -> bool {
        let ast = self.ast;
        let mut node = node;
        loop {
            let parent = node.parent(ast);
            match parent.kind(ast) {
                SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression => {
                    node = parent;
                }
                SyntaxKind::TypeOfExpression
                | SyntaxKind::VoidExpression
                | SyntaxKind::ExpressionStatement => return true,
                SyntaxKind::PrefixUnaryExpression => {
                    return parent.operator(ast) == SyntaxKind::ExclamationToken;
                }
                SyntaxKind::IfStatement | SyntaxKind::WhileStatement | SyntaxKind::DoStatement => {
                    return parent.expression(ast) == node;
                }
                SyntaxKind::ForStatement | SyntaxKind::ConditionalExpression => {
                    return parent.condition(ast) == node;
                }
                SyntaxKind::BinaryExpression => {
                    let left = parent.left(ast) == node;
                    let other = if left {
                        parent.right(ast)
                    } else {
                        parent.left(ast)
                    };
                    return match parent.operator_token(ast).kind(ast) {
                        SyntaxKind::AmpersandAmpersandToken | SyntaxKind::CommaToken => left,
                        SyntaxKind::EqualsEqualsEqualsToken
                        | SyntaxKind::ExclamationEqualsEqualsToken
                        | SyntaxKind::EqualsEqualsToken
                        | SyntaxKind::ExclamationEqualsToken => self.is_nullish_literal(other),
                        _ => false,
                    };
                }
                _ => return false,
            }
        }
    }

    /// Whether the expression `node` is the callee of a call, through
    /// parentheses and `!` (`(x.m)!(…)`).
    pub(super) fn is_called(&self, node: Node) -> bool {
        let ast = self.ast;
        let mut node = node;
        loop {
            let parent = node.parent(ast);
            match parent.kind(ast) {
                SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression => {
                    node = parent;
                }
                SyntaxKind::CallExpression => return parent.expression(ast) == node,
                _ => return false,
            }
        }
    }

    /// Whether `node` is `null`, or `undefined` of the global scope.
    fn is_nullish_literal(&self, node: Node) -> bool {
        let node = super::expressions::skip_parentheses(self.ast, node);
        match node.kind(self.ast) {
            SyntaxKind::NullKeyword => true,
            SyntaxKind::Identifier => {
                node.text(self.ast) == "undefined" && self.unbound_symbol(node).is_some()
            }
            _ => false,
        }
    }

    /// The read `node` (`r.m`) of the method `name` of the interface
    /// `owner`, which a value reads off its prototype: where its value is
    /// only tested, the function that throws if called
    /// ([`Self::unbound_method`]) after the receiver `left`; elsewhere
    /// refused, with the repair.
    pub(super) fn lower_method_value(
        &mut self,
        node: Node,
        left: Node,
        owner: &TypeSymbol,
        name: &str,
        key: Option<Node>,
    ) -> Step<(TypedExprKind, Type)> {
        self.lower_method_value_at(node, left, owner, name, key, None)
    }

    /// [`Self::lower_method_value`], of the type `ty` where the read is
    /// one branch of a read by a key of several names (`class_keys`: the
    /// method's own, not the element's union of the names' types); `None`:
    /// the checker's type of the read.
    pub(super) fn lower_method_value_at(
        &mut self,
        node: Node,
        left: Node,
        owner: &TypeSymbol,
        name: &str,
        key: Option<Node>,
        ty: Option<Type>,
    ) -> Step<(TypedExprKind, Type)> {
        if !self.is_only_tested(node) {
            if PropertyRead::of(owner) == Some(PropertyRead::Constant)
                && !reads_its_receiver(owner, name)
            {
                return self.lower_static_value_method(node, left, name, key, ty);
            }
            return Err(self.refuse_method_value(node));
        }
        let ty = match ty {
            Some(ty) => ty,
            None => self.recorded_type(node)?,
        };
        // A key that is no literal (`typeof s[k]` of a `const k =
        // "charAt"`, I-270): the receiver and the key for their effects, in
        // that order, then the function.
        if let Some(key) = key {
            let receiver = super::expressions::skip_parentheses(self.ast, left);
            return self.after_receiver_effects(node, &[receiver, key], |lowerer| {
                let read = lowerer.unbound_method_of_read(node, &ty, &owner.name, name)?;
                Ok((read, ty.clone()))
            });
        }
        // The receiver for its effect, as it is (no view: nothing reads a
        // member of it).
        let (effect, _) =
            self.lower_expression(super::expressions::skip_parentheses(self.ast, left))?;
        let span = self.span(node)?;
        let value = self.below(node, 1, |lowerer| {
            let read = lowerer.unbound_method_of_read(node, &ty, &owner.name, name)?;
            lowerer.push_expr(read, span, ty.clone())
        })?;
        Ok((
            TypedExprKind::EffectThen {
                effect,
                result: value,
            },
            ty,
        ))
    }

    /// The method `name` read as a value, kept, off a value `left` of an
    /// interface of static dispatch that is not the built-in's own name
    /// (`x.isInteger` of an `x: NumberConstructor`, INT-131): the value may
    /// be the built-in or another object that has the method, and the
    /// method is the one the object it is holds, read by name on the view
    /// of the value as an object of the member alone (`Reading::Own`),
    /// after the receiver and the key `key`.
    fn lower_static_value_method(
        &mut self,
        node: Node,
        left: Node,
        name: &str,
        key: Option<Node>,
        ty: Option<Type>,
    ) -> Step<(TypedExprKind, Type)> {
        let receiver = super::expressions::skip_parentheses(self.ast, left);
        let (Some(receiver_ty), Some(member)) = (
            self.expression_facts(receiver).map(|facts| facts.ty),
            self.expression_facts(node).map(|facts| facts.ty),
        ) else {
            // A defence: the check records both.
            return Err(self.refuse_kind(node));
        };
        if let Some(key) = key {
            self.held_key(left, key);
        }
        let group = super::dispatch::Group {
            tag: super::dispatch::Tag::Object,
            test: super::dispatch::Test::Tag,
            types: vec![receiver_ty],
            reading: super::dispatch::Reading::Own { ty: member },
            admits: false,
        };
        let name = Ident {
            name: name.to_string(),
            span: self.span(node)?,
        };
        self.read_by_groups(
            node,
            left,
            name,
            super::dispatch::Groups::of(vec![group]),
            ty,
        )
    }

    /// The unbound method `name` of `interface` read off a value, of the
    /// read's type `ty`, its nodes below the walk's level: its closure
    /// ([`Self::unbound_method`]); off a union's values of one interface
    /// (`xs.push` of a `string[] | number[]`), whose read is of the union
    /// of the method's types at each, the closure of the first, viewed as
    /// the union (a `Cast` with no check: it is one of the union's).
    pub(super) fn unbound_method_of_read(
        &mut self,
        node: Node,
        ty: &Type,
        interface: &str,
        name: &str,
    ) -> Step<TypedExprKind> {
        let (Type::Union(members) | Type::Intersection(members)) = ty else {
            return self.unbound_method(node, ty, interface, name);
        };
        // A defence: a method's type at each of a union's values, or of an
        // intersection's parts, is a function type.
        let Some(first) = members.first().filter(|_| {
            members
                .iter()
                .all(|member| matches!(member, Type::Function { .. }))
        }) else {
            return Err(self.refuse_kind(node));
        };
        let first = first.clone();
        let span = self.span(node)?;
        let closure = self.below(node, 1, |lowerer| {
            let closure = lowerer.unbound_method(node, &first, interface, name)?;
            lowerer.push_expr(closure, span, first.clone())
        })?;
        Ok(TypedExprKind::Cast {
            value: closure,
            target_ty: ty.clone(),
            check: None,
        })
    }

    /// The STC0025 error of the method `node` read as a value where its
    /// value is more than tested, with the repair: read off a value's
    /// prototype, JavaScript's unbound method (CD-020 (a), rejected for
    /// now, D-358: owner EXT-001).
    pub(super) fn refuse_method_value(&mut self, node: Node) -> Stop {
        let text = self.source_text(node);
        let construct = format!("the method `{text}` read as a value");
        // The callee of a call through a cast, which JavaScript erases,
        // calling the method on its receiver: the lowering calls it as it
        // calls the member without the cast (I-340), which reads this one
        // as a value (a method named by a key of several names, I-270).
        if self.is_cast_callee(node) {
            let note = format!(
                "JavaScript erases the cast and calls `{text}` on its receiver; the lowering calls a member through a cast as it calls the member without one, which reads this one as a value (a method named by a key of several names is called as its value is read), and a built-in method read as a value has no form yet (the operator's decision on CD-020, owner EXT-001); call the method by its name"
            );
            return self.refuse_with_note(node, &construct, note);
        }
        let note = format!(
            "JavaScript reads `{text}` off its receiver unbound: a call of it runs the built-in on the receiver the call gives (with none, on `undefined`, where most built-ins throw `TypeError`), which the runtime's typed AST has no form for yet (the operator's decision on CD-020, owner EXT-001); call the method where it is read, or pass a function that calls it on its receiver"
        );
        // (The method is the receiver's built-in whatever an error made of
        // its parts, `a.push` of an evolving `any[]`: covered by an error
        // inside it alone, I-524.)
        self.refuse_unless_within_with_note(node, &construct, note)
    }

    /// Whether the member read `node` is, out of parentheses, the operand
    /// of a cast (`as`, `<T>`) that is, out of parentheses,
    /// the callee of a call (`(xs.push as F)(1)`).
    pub(super) fn is_cast_callee(&self, node: Node) -> bool {
        let ast = self.ast;
        let mut at = node;
        // Up the source: bounded by its size.
        while at.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
            at = at.parent(ast);
        }
        let cast = at.parent(ast);
        // (A `satisfies` callee is the member's call since I-309: it never
        // reads the method as a value.)
        if !matches!(
            cast.kind(ast),
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression
        ) || cast.expression(ast) != at
        {
            return false;
        }
        let mut callee = cast;
        while callee.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
            callee = callee.parent(ast);
        }
        let call = callee.parent(ast);
        call.kind(ast) == SyntaxKind::CallExpression && call.expression(ast) == callee
    }

    /// The function a method of `interface`, `name`, read off a value is,
    /// of the read's type `ty`: a closure of its parameters that throws
    /// JavaScript's `TypeError` for a call with no receiver (`new
    /// TypeError(…)`), its body a level below the walk's.
    pub(super) fn unbound_method(
        &mut self,
        node: Node,
        ty: &Type,
        interface: &str,
        name: &str,
    ) -> Step<TypedExprKind> {
        let span = self.span(node)?;
        let Type::Function {
            generics,
            params: types,
            ret,
            has_rest,
            optional,
            ..
        } = ty
        else {
            // A defence: a method's read is of a function type (one of a
            // union's values', `unbound_method_of_read`).
            return Err(self.refuse_kind(node));
        };
        // `optional` counts the trailing fixed parameters a call may leave
        // out, before the rest parameter (`splice(start, deleteCount?,
        // ...items)`).
        let count = types.len();
        let fixed = count.saturating_sub(usize::from(*has_rest));
        let required = fixed.saturating_sub(*optional);
        let params: Vec<TypedParam> = types
            .iter()
            .enumerate()
            .map(|(index, ty)| {
                let rest = *has_rest && index.saturating_add(1) == count;
                TypedParam {
                    name: Ident {
                        name: format!("arg{index}"),
                        span,
                    },
                    optional: !rest && index >= required,
                    ty: ty.clone(),
                    boxed: false,
                    rest,
                    default: None,
                }
            })
            .collect();
        let message = format!("{interface}.prototype.{name} called on null or undefined");
        let body = self.below(node, 1, |lowerer| lowerer.throw_type_error(node, message))?;
        Ok(TypedExprKind::Closure {
            generics: generics.clone(),
            runtime_generics: self.enclosing_type_parameters(),
            params,
            return_type: (**ret).clone(),
            body: ClosureBody::Block(body),
            captured: Vec::new(),
        })
    }

    /// A block of `throw new TypeError(message)`, at the walk's level: the
    /// `throw` a level below, the constructor's call two, its arguments
    /// three.
    pub(super) fn throw_type_error(&mut self, node: Node, message: String) -> Step<StmtId> {
        self.throw_error(node, "TypeError", message)
    }

    /// A block of `throw new <class>(message)` of the prelude's error class
    /// `class` (`TypeError`, `ReferenceError`), at the walk's level, as
    /// [`Self::throw_type_error`] says.
    pub(super) fn throw_error(&mut self, node: Node, class: &str, message: String) -> Step<StmtId> {
        self.throw_error_after(node, class, message, None)
    }

    /// [`Self::throw_error`] after a use of the class of the instance type
    /// `used`, which throws where the class is not defined yet
    /// (`class_own_names`): the message's own level, its parts below it.
    pub(super) fn throw_error_after(
        &mut self,
        node: Node,
        class: &str,
        message: String,
        mut used: Option<Type>,
    ) -> Step<StmtId> {
        let span = self.span(node)?;
        // A defence: the prelude declares the error classes.
        let Some(class) = self.library.prelude_type(class) else {
            return Err(self.refuse_kind(node));
        };
        let TypeKind::Class { constructor, .. } = &class.kind else {
            return Err(self.refuse_kind(node));
        };
        let instance = Type::class_ref(
            Package::prelude(),
            class.name.clone(),
            class.mangled_name.clone(),
            Vec::new(),
        );
        let mangled = mangle::extend(&class.mangled_name, "constructor");
        let facts = self.parameter_facts(constructor);
        self.externals
            .functions
            .entry(mangled.clone())
            .or_default()
            .insert(facts.arity(constructor, 0, false));
        // The message, then `undefined` for the options.
        let count = constructor.len();
        let args = self.below(node, 3, |lowerer| {
            let mut args = Vec::with_capacity(count);
            for index in 0..count {
                let arg = if index == 0 {
                    let mut text = TypedExprKind::String(message.clone());
                    if let Some(used) = used.take() {
                        text = lowerer.after_class_use(node, used, text, &Type::String)?;
                    }
                    lowerer.push_expr(text, span, Type::String)?
                } else {
                    lowerer.push_expr(TypedExprKind::Undefined, span, Type::Undefined)?
                };
                args.push(arg);
            }
            Ok(args)
        })?;
        let call = self.below(node, 2, |lowerer| {
            lowerer.push_expr(
                TypedExprKind::Call {
                    mangled,
                    args,
                    type_predicate: None,
                },
                span,
                instance,
            )
        })?;
        let throw = self.below(node, 1, |lowerer| {
            lowerer.push_stmt(TypedStmtKind::Throw { value: call }, span)
        })?;
        self.push_stmt(TypedStmtKind::Block(vec![throw]), span)
    }
}

/// The parameters of the adapter of a function of `params`, at `span`:
/// the declared ones, an omittable one optional, as upstream's adapter
/// writes them (`virtual_values.rs`), each named by its place, which no
/// source writes: a declared name can be a destructured parameter's, which
/// tells a function that destructures it, or, in another compiler's
/// declaration, two parameters' at once.
fn adapter_parameters(params: &[submilli_front_end::Param], span: Span) -> Vec<TypedParam> {
    params
        .iter()
        .enumerate()
        .map(|(index, param)| TypedParam {
            name: Ident {
                name: format!("#arg_{index}"),
                span,
            },
            optional: param.is_omittable(),
            ty: param.ty.clone(),
            boxed: false,
            rest: param.rest,
            default: None,
        })
        .collect()
}

/// Whether a call of a function of `params` that leaves an argument out
/// fills in a default other than `undefined`, which an adapter that is
/// passed `undefined` would have to fill in itself.
pub(super) fn fills_defaults(params: &[submilli_front_end::Param]) -> bool {
    params
        .iter()
        .any(|param| !param.rest && param.is_omittable() && !omitted_is_undefined(param))
}

/// Whether an adapter takes the parameters `params`: it writes them as its
/// own, which a function of the tree holds to the validator's form (a rest
/// parameter last, of an array or a tuple, neither optional nor defaulted).
/// A declaration of another form (a caller's, INT-133) has no adapter.
pub(super) fn adapter_takes(params: &[submilli_front_end::Param], span: Span) -> bool {
    super::validate::writes_parameters(&adapter_parameters(params, span))
}

/// Whether an argument left out of a call of `param` is `undefined` as
/// the declaration means it: a parameter of no default, or of the default
/// `undefined`, whose type holds `undefined` (as the validator's
/// `parameters` asks of an optional slot).
fn omitted_is_undefined(param: &submilli_front_end::Param) -> bool {
    let default_is_undefined = param
        .default
        .as_ref()
        .is_none_or(|default| *default == submilli_front_end::DefaultValue::Undefined);
    let holds_undefined = match param.ty.peel() {
        Type::Undefined | Type::Unknown | Type::Error => true,
        Type::Union(members) => members.contains(&Type::Undefined),
        _ => false,
    };
    default_is_undefined && holds_undefined
}
