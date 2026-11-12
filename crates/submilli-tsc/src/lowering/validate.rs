//! The validator of a produced typed AST (`docs/runtime-contract.md` §2.7:
//! the back end checks the tree's height but assumes the rest). Before the
//! lowering returns a tree, this checks what the back end's phases rely on
//! and the first lowering (D-154) could get wrong:
//!
//! - every id names a node of its arena, a node's children come before it
//!   in their arena, and no node has two parents, so a walk of the tree
//!   ends and visits each node once;
//! - each node is of a kind the lowering produces, in the form it
//!   produces it: `null` and `undefined` are of their own types; a cast
//!   is a view through a bound; an optional chain is
//!   a property read through one, of the chain's type; an array is the
//!   packed rest arguments, the last argument of a call of a function or
//!   method of the global scope that packs them, and such a call has one;
//!   a generic method call boxes an argument or its result; a result
//!   cast is to the call's type; and no call has a type predicate;
//! - a local is read or assigned only in its scope: a parameter of its
//!   function, or a `let` or `const` of an enclosing block declared before;
//! - a global or function reference names a global or function of the
//!   tree, or a value or function of the global scope the lowering read
//!   ([`Externals`]), a method call a method and a property read a property
//!   it read there, and a call passes one argument per parameter,
//!   a generic call one type argument per type parameter too;
//! - every expression's type has its runtime test, and the type of every
//!   expression and declaration that is structural (an object, an array,
//!   a tuple, a union) its shape;
//! - a call's authored arguments are expressions of the tree;
//! - `break` and `continue` are inside a `while`, `return` inside a
//!   function, and a local declaration inside one.
//!
//! A tree that fails is an internal failure: a defect of the lowering,
//! reported once, with nothing published.

use std::collections::{BTreeMap, BTreeSet};

use submilli_tsc_contract::compiler_error::{CompilerFailure, CompilerStage};
use submilli_tsc_contract::typed_ast::{
    Intrinsic, TypedArrayElement, TypedChainPart, TypedExprKind, TypedStmtKind,
};
use submilli_tsc_contract::{ExprId, MangledName, Shape, StmtId, Type, TypedAst};

use super::script::MAX_TYPED_HEIGHT;

/// What a tree names outside itself: the values, functions, methods and
/// properties of the global scope the lowering read from their
/// declarations, with what each function and method takes. A name has
/// one declaration; the declarations of a caller that give one name to
/// two (I-081) are told apart by what they take.
#[derive(Debug, Default)]
pub(super) struct Externals {
    pub(super) values: BTreeSet<MangledName>,
    pub(super) functions: BTreeMap<MangledName, BTreeSet<Arity>>,
    /// By declaring interface and method name.
    pub(super) methods: BTreeMap<(MangledName, String), BTreeSet<Arity>>,
    /// The properties read through a getter, by declaring interface and
    /// name.
    pub(super) properties: BTreeSet<(MangledName, String)>,
    /// The properties read as constants (of an interface of static
    /// dispatch), by declaring interface and name: the lowering reads one
    /// by the plain read, never as a part of a chain.
    pub(super) constants: BTreeSet<(MangledName, String)>,
    /// The properties read as fields (of an interface dispatched through
    /// a vtable), by name: a field read names no interface.
    pub(super) fields: BTreeSet<String>,
}

/// Where an expression is in its parent, for the nodes the lowering makes
/// itself and puts in one place only.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    /// An argument of a call into the global scope or of an intrinsic:
    /// where an omitted argument's default is spliced (`null`,
    /// `undefined`).
    Argument,
    /// The last argument of a call into the global scope that packs its
    /// rest arguments: the array literal.
    RestArgument,
    /// The receiver of a member read or of a method call: where a value
    /// is viewed through its type parameter's bound (`Cast`).
    Receiver,
    /// Any other place.
    Other,
}

/// What a function or method of the global scope takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Arity {
    /// One argument per parameter.
    pub(super) params: usize,
    /// Whether the last argument is the packed rest arguments, an array
    /// literal.
    pub(super) packs_rest: bool,
}

/// A function of the tree as its calls must name it.
#[derive(Clone, Copy)]
struct Callee {
    params: usize,
    type_parameters: usize,
}

/// Checks the tree `typed_ast`, which names `externals` outside itself
/// (see the module documentation).
///
/// # Errors
///
/// An internal failure naming the first defect found.
pub(super) fn validate(typed_ast: &TypedAst, externals: &Externals) -> Result<(), CompilerFailure> {
    let globals: BTreeSet<&MangledName> = typed_ast
        .globals
        .iter()
        .map(|global| &global.mangled_name)
        .collect();
    let functions: BTreeMap<&MangledName, Callee> = typed_ast
        .functions
        .iter()
        .map(|function| {
            let callee = Callee {
                params: function.params.len(),
                type_parameters: function.generics.names.len(),
            };
            (&function.mangled_name, callee)
        })
        .collect();
    if globals.len() != typed_ast.globals.len() || functions.len() != typed_ast.functions.len() {
        return Err(invalid("two globals or two functions share a mangled name"));
    }
    let mut validator = Validator {
        typed_ast,
        globals,
        functions,
        externals,
        shapes: typed_ast.shapes.iter().collect(),
        scopes: Vec::new(),
        in_scope: BTreeMap::new(),
        seen_exprs: vec![false; typed_ast.exprs_len()],
        seen_stmts: vec![false; typed_ast.stmts_len()],
        loops: 0,
        in_function: false,
        depth: 0,
    };
    for global in &typed_ast.globals {
        validator.shaped(&global.ty, "a declaration's type has no shape")?;
    }
    for statement in &typed_ast.top_level_statements {
        validator.statement(*statement, None)?;
    }
    for function in &typed_ast.functions {
        for ty in function
            .params
            .iter()
            .map(|param| &param.ty)
            .chain(std::iter::once(&function.return_type))
        {
            validator.shaped(ty, "a declaration's type has no shape")?;
        }
        validator.scopes.clear();
        validator.in_scope.clear();
        validator.scopes.push(Vec::new());
        for param in &function.params {
            validator.declare(&param.name.name)?;
        }
        validator.in_function = true;
        let body = typed_ast.try_stmt(function.body).map_err(arena)?;
        if !matches!(body.kind, TypedStmtKind::Block(_)) {
            return Err(invalid("a function's body is no block"));
        }
        validator.statement(function.body, None)?;
        validator.in_function = false;
    }
    let authored = typed_ast.authored_arguments.values().flatten();
    for argument in authored {
        let reached = usize::try_from(argument.0)
            .ok()
            .and_then(|index| validator.seen_exprs.get(index));
        if reached != Some(&true) {
            return Err(invalid("an authored argument is no expression of the tree"));
        }
    }
    Ok(())
}

struct Validator<'t> {
    typed_ast: &'t TypedAst,
    globals: BTreeSet<&'t MangledName>,
    functions: BTreeMap<&'t MangledName, Callee>,
    externals: &'t Externals,
    shapes: BTreeSet<&'t Shape>,
    /// The locals each enclosing block declared, innermost last.
    scopes: Vec<Vec<String>>,
    /// How many of the enclosing blocks declare each name.
    in_scope: BTreeMap<String, u32>,
    /// The nodes the walk reached.
    seen_exprs: Vec<bool>,
    seen_stmts: Vec<bool>,
    /// The `while` loops around the statement.
    loops: u32,
    in_function: bool,
    /// The recursion of the walk; the lowering bounds the tree's height.
    depth: u32,
}

impl<'t> Validator<'t> {
    fn enter(&mut self) -> Result<(), CompilerFailure> {
        // The lowering stops at `MAX_TYPED_HEIGHT` levels, one a node; twice
        // that is slack.
        if self.depth > MAX_TYPED_HEIGHT.saturating_mul(2) {
            return Err(invalid("the tree is taller than the lowering allows"));
        }
        self.depth = self.depth.saturating_add(1);
        Ok(())
    }

    /// The statement `id`, the child of a statement `parent` (`None` for a
    /// root).
    fn statement(&mut self, id: StmtId, parent: Option<StmtId>) -> Result<(), CompilerFailure> {
        if parent.is_some_and(|parent| id.0 >= parent.0) {
            return Err(invalid("a statement does not come before its parent"));
        }
        self.enter()?;
        let statement = self.typed_ast.try_stmt(id).map_err(arena)?;
        once(&mut self.seen_stmts, id.0)?;
        match &statement.kind {
            TypedStmtKind::Block(statements) => {
                self.scopes.push(Vec::new());
                for child in statements {
                    self.statement(*child, Some(id))?;
                }
                for name in self.scopes.pop().unwrap_or_default() {
                    if let Some(count) = self.in_scope.get_mut(&name) {
                        *count = count.saturating_sub(1);
                        if *count == 0 {
                            self.in_scope.remove(&name);
                        }
                    }
                }
            }
            TypedStmtKind::Let {
                name, ty, value, ..
            }
            | TypedStmtKind::Const {
                name, ty, value, ..
            } => {
                if !self.in_function {
                    return Err(invalid("a local declaration outside a function"));
                }
                self.shaped(ty, "a declaration's type has no shape")?;
                self.expression(*value, None)?;
                self.declare(&name.name)?;
            }
            TypedStmtKind::Expr(value) => self.expression(*value, None)?,
            TypedStmtKind::If {
                condition,
                then_block,
                else_block,
            } => {
                self.expression(*condition, None)?;
                self.statement(*then_block, Some(id))?;
                if let Some(otherwise) = else_block {
                    self.statement(*otherwise, Some(id))?;
                }
            }
            TypedStmtKind::While { condition, body } => {
                self.expression(*condition, None)?;
                self.loops = self.loops.saturating_add(1);
                let body = self.statement(*body, Some(id));
                self.loops = self.loops.saturating_sub(1);
                body?;
            }
            TypedStmtKind::Break | TypedStmtKind::Continue => {
                if self.loops == 0 {
                    return Err(invalid("`break` or `continue` outside a loop"));
                }
            }
            TypedStmtKind::Return(value) => {
                if !self.in_function {
                    return Err(invalid("`return` outside a function"));
                }
                if let Some(value) = value {
                    self.expression(*value, None)?;
                }
            }
            TypedStmtKind::AssignLocal { ident, value, .. } => {
                self.local(&ident.name)?;
                self.expression(*value, None)?;
            }
            TypedStmtKind::AssignGlobal { mangled, value, .. } => {
                self.global(mangled)?;
                self.expression(*value, None)?;
            }
            _ => {
                return Err(invalid(
                    "a statement of a kind the lowering does not produce",
                ));
            }
        }
        self.depth = self.depth.saturating_sub(1);
        Ok(())
    }

    /// The expression `id`, the child of an expression `parent` (`None` for
    /// one a statement holds).
    fn expression(&mut self, id: ExprId, parent: Option<ExprId>) -> Result<(), CompilerFailure> {
        self.expression_at(id, parent, Place::Other)
    }

    /// The expression `id`, the child of `parent`, in the place `place` of
    /// it: the nodes the lowering makes itself are in their places only
    /// ([`Place`]).
    fn expression_at(
        &mut self,
        id: ExprId,
        parent: Option<ExprId>,
        place: Place,
    ) -> Result<(), CompilerFailure> {
        if parent.is_some_and(|parent| id.0 >= parent.0) {
            return Err(invalid("an expression does not come before its parent"));
        }
        self.enter()?;
        let expression = self.typed_ast.try_expr(id).map_err(arena)?;
        once(&mut self.seen_exprs, id.0)?;
        if !self
            .typed_ast
            .runtime_type_tests
            .contains_key(expression.ty.peel())
        {
            return Err(invalid("an expression's type has no runtime test"));
        }
        self.shaped(&expression.ty, "an expression's type has no shape")?;
        match &expression.kind {
            TypedExprKind::Number(_) | TypedExprKind::String(_) | TypedExprKind::Boolean(_) => {}
            // The value a script writes, or a spliced default: of its own
            // type.
            TypedExprKind::Null | TypedExprKind::Undefined => {
                let own = match expression.kind {
                    TypedExprKind::Null => Type::Null,
                    _ => Type::Undefined,
                };
                if expression.ty != own {
                    return Err(invalid("`null` or `undefined` is not of its own type"));
                }
            }
            TypedExprKind::LocalRef { ident, .. } => self.local(&ident.name)?,
            TypedExprKind::GlobalRef { mangled, .. } => self.global(mangled)?,
            TypedExprKind::FunctionRef { mangled, .. } => {
                self.function(mangled)?;
            }
            TypedExprKind::Unary { operand, .. } => self.expression(*operand, Some(id))?,
            TypedExprKind::Binary { lhs, rhs, .. } => {
                self.expression(*lhs, Some(id))?;
                self.expression(*rhs, Some(id))?;
            }
            TypedExprKind::Call {
                mangled,
                args,
                type_predicate,
            } => {
                no_predicate(type_predicate.is_some())?;
                match self.functions.get(mangled) {
                    // A generic function is called by a `GenericCall`.
                    Some(callee) if callee.type_parameters == 0 => {
                        self.arguments(id, callee.params, args.iter().copied())?;
                    }
                    Some(_) => return Err(invalid("a plain call of a generic function")),
                    None => {
                        let arities = self.external_function(mangled)?;
                        self.external_arguments(id, arities, args.iter().copied())?;
                    }
                }
            }
            TypedExprKind::GenericCall {
                mangled,
                type_args,
                args,
                return_cast,
                type_predicate,
            } => {
                no_predicate(type_predicate.is_some())?;
                result_cast(return_cast.as_ref(), &expression.ty)?;
                let callee = self.function(mangled)?;
                // A function of no type parameter is called by a `Call`.
                if callee.type_parameters == 0 || callee.type_parameters != type_args.len() {
                    return Err(invalid(
                        "a generic call's type arguments do not match its type parameters",
                    ));
                }
                self.arguments(id, callee.params, args.iter().map(|arg| arg.expr))?;
            }
            TypedExprKind::CallClosure { callee, args } => {
                self.expression(*callee, Some(id))?;
                let callee = self.typed_ast.try_expr(*callee).map_err(arena)?;
                // A callee typed by an alias's label is the function type
                // it names. (A script's binding has the checker's type, so
                // a callee is never kept as an alias reference.)
                let Type::Function { params, .. } = callee.ty.peel() else {
                    return Err(invalid("a closure call's callee is no function"));
                };
                self.arguments(id, params.len(), args.iter().copied())?;
            }
            TypedExprKind::MethodCall {
                receiver,
                iface,
                name,
                args,
                type_predicate,
            } => {
                no_predicate(type_predicate.is_some())?;
                self.expression_at(*receiver, Some(id), Place::Receiver)?;
                let arities = self.method(iface, &name.name)?;
                self.external_arguments(id, arities, args.iter().copied())?;
            }
            TypedExprKind::GenericMethodCall {
                receiver,
                iface,
                name,
                type_args,
                args,
                return_cast,
                type_predicate,
            } => {
                no_predicate(type_predicate.is_some())?;
                // The lowering calls no method with type parameters of its
                // own.
                if !type_args.is_empty() {
                    return Err(invalid("a method call has type arguments"));
                }
                // A call that boxes nothing is a `MethodCall`.
                if return_cast.is_none() && !args.iter().any(|arg| arg.is_generic) {
                    return Err(invalid("a generic method call boxes nothing"));
                }
                result_cast(return_cast.as_ref(), &expression.ty)?;
                self.expression_at(*receiver, Some(id), Place::Receiver)?;
                let arities = self.method(iface, &name.name)?;
                self.external_arguments(id, arities, args.iter().map(|arg| arg.expr))?;
            }
            TypedExprKind::IntrinsicCall { kind, args } => {
                // `JSON.stringify` takes its value, and the replacer and
                // the indent a call writes.
                let params = match kind {
                    Intrinsic::Assert => 2..=2,
                    Intrinsic::JsonParse => 1..=1,
                    Intrinsic::JsonStringify => 1..=3,
                    _ => return Err(invalid("an intrinsic the lowering does not produce")),
                };
                if !params.contains(&args.len()) {
                    return Err(invalid("a call's arguments do not match its parameters"));
                }
                for arg in args {
                    self.expression_at(*arg, Some(id), Place::Argument)?;
                }
            }
            TypedExprKind::InterfacePropertyAccess {
                receiver,
                iface,
                name,
            } => {
                let key = (iface.clone(), name.name.clone());
                if !self.externals.constants.contains(&key) {
                    self.property(iface, &name.name)?;
                }
                self.expression_at(*receiver, Some(id), Place::Receiver)?;
            }
            TypedExprKind::FieldAccess { receiver, name } => {
                self.field(&name.name)?;
                self.expression_at(*receiver, Some(id), Place::Receiver)?;
            }
            TypedExprKind::ArrayLiteral {
                elements,
                element_ty,
            } => {
                if place != Place::RestArgument {
                    return Err(invalid(
                        "an array literal is no packed rest argument of a call",
                    ));
                }
                if !matches!(&expression.ty, Type::Array(element) if **element == *element_ty) {
                    return Err(invalid(
                        "an array literal is no array of its elements' type",
                    ));
                }
                for element in elements {
                    let TypedArrayElement::Value(element) = element else {
                        return Err(invalid("an array element the lowering does not produce"));
                    };
                    self.expression(*element, Some(id))?;
                }
            }
            // The view of a value through its type parameter's bound: the
            // receiver of a member.
            TypedExprKind::Cast {
                value,
                target_ty,
                check,
            } => {
                if place != Place::Receiver {
                    return Err(invalid("a cast that is no receiver's view"));
                }
                // The refinement of the value's own type, a type
                // parameter, by its bound.
                let viewed = &self.typed_ast.try_expr(*value).map_err(arena)?.ty;
                if check.is_some()
                    || !matches!(viewed, Type::TypeVar(_))
                    || !matches!(target_ty, Type::Refined { original, .. } if **original == *viewed)
                    || *target_ty != expression.ty
                {
                    return Err(invalid("a cast that is no view through a bound"));
                }
                self.expression(*value, Some(id))?;
            }
            // A property read through a type parameter's bound: the view
            // through the bound, then the property, which never
            // short-circuits.
            TypedExprKind::OptionalChain { base, parts } => {
                let [
                    TypedChainPart::Constraint {
                        result_ty: Type::Refined { original, .. },
                        ..
                    },
                    read,
                ] = parts.as_slice()
                else {
                    return Err(invalid("an optional chain the lowering does not produce"));
                };
                // The view is the refinement of the base's own type, a
                // type parameter.
                if !matches!(**original, Type::TypeVar(_))
                    || **original != self.typed_ast.try_expr(*base).map_err(arena)?.ty
                {
                    return Err(invalid("an optional chain the lowering does not produce"));
                }
                let result_ty = match read {
                    TypedChainPart::InterfaceProperty {
                        iface,
                        name,
                        optional: false,
                        result_ty,
                        ..
                    } => {
                        self.property(iface, &name.name)?;
                        result_ty
                    }
                    TypedChainPart::Field {
                        name,
                        optional: false,
                        result_ty,
                        ..
                    } => {
                        self.field(&name.name)?;
                        result_ty
                    }
                    _ => return Err(invalid("an optional chain the lowering does not produce")),
                };
                // The read is the chain's value.
                if *result_ty != expression.ty {
                    return Err(invalid(
                        "an optional chain's read is not of the chain's type",
                    ));
                }
                self.expression(*base, Some(id))?;
            }
            _ => {
                return Err(invalid(
                    "an expression of a kind the lowering does not produce",
                ));
            }
        }
        self.depth = self.depth.saturating_sub(1);
        Ok(())
    }

    /// The structural type `ty` (an object, an array, a tuple, a union)
    /// has its shape among the tree's: the back end's representation of
    /// its values.
    fn shaped(&self, ty: &Type, defect: &str) -> Result<(), CompilerFailure> {
        match Shape::from_type(ty) {
            Some(shape) if !self.shapes.contains(&shape) => Err(invalid(defect)),
            _ => Ok(()),
        }
    }

    /// The arguments `args` of the call `call` of a function of the tree
    /// or of a function value, which takes `params`.
    fn arguments(
        &mut self,
        call: ExprId,
        params: usize,
        args: impl ExactSizeIterator<Item = ExprId>,
    ) -> Result<(), CompilerFailure> {
        if params != args.len() {
            return Err(invalid("a call's arguments do not match its parameters"));
        }
        for arg in args {
            self.expression(arg, Some(call))?;
        }
        Ok(())
    }

    /// The arguments `args` of the call `call` into the global scope, of a
    /// function or method that takes one of `arities`: one argument per
    /// parameter, the last one the packed rest arguments exactly where the
    /// callee packs them.
    fn external_arguments(
        &mut self,
        call: ExprId,
        arities: &BTreeSet<Arity>,
        args: impl ExactSizeIterator<Item = ExprId> + Clone,
    ) -> Result<(), CompilerFailure> {
        let count = args.len();
        let packed = match args.clone().last() {
            Some(last) => matches!(
                self.typed_ast.try_expr(last).map_err(arena)?.kind,
                TypedExprKind::ArrayLiteral { .. }
            ),
            None => false,
        };
        let mut taking = arities
            .iter()
            .filter(|arity| arity.params == count)
            .peekable();
        if taking.peek().is_none() {
            return Err(invalid("a call's arguments do not match its parameters"));
        }
        if !taking.any(|arity| arity.packs_rest == packed) {
            return Err(invalid(if packed {
                "an array literal is no packed rest argument of a call"
            } else {
                "a call does not pack its rest arguments"
            }));
        }
        let last = count.saturating_sub(1);
        for (index, arg) in args.enumerate() {
            let place = if packed && index == last {
                Place::RestArgument
            } else {
                Place::Argument
            };
            self.expression_at(arg, Some(call), place)?;
        }
        Ok(())
    }

    /// Declares the local `name` in the innermost block.
    fn declare(&mut self, name: &str) -> Result<(), CompilerFailure> {
        let Some(scope) = self.scopes.last_mut() else {
            return Err(invalid("a local declaration outside a block"));
        };
        scope.push(name.to_string());
        let count = self.in_scope.entry(name.to_string()).or_insert(0);
        *count = count.saturating_add(1);
        Ok(())
    }

    fn local(&self, name: &str) -> Result<(), CompilerFailure> {
        if self.in_scope.contains_key(name) {
            Ok(())
        } else {
            Err(invalid("a local is used outside its scope"))
        }
    }

    fn global(&self, mangled: &MangledName) -> Result<(), CompilerFailure> {
        if self.globals.contains(mangled) || self.externals.values.contains(mangled) {
            Ok(())
        } else {
            Err(invalid(
                "a global reference names no global of the tree or of the global scope",
            ))
        }
    }

    /// The function of the tree `mangled` names.
    fn function(&self, mangled: &MangledName) -> Result<Callee, CompilerFailure> {
        self.functions
            .get(mangled)
            .copied()
            .ok_or_else(|| invalid("a function reference names no function of the tree"))
    }

    /// What the function of the global scope `mangled` names takes.
    fn external_function(
        &self,
        mangled: &MangledName,
    ) -> Result<&'t BTreeSet<Arity>, CompilerFailure> {
        self.externals
            .functions
            .get(mangled)
            .ok_or_else(|| invalid("a call names no function of the tree or of the global scope"))
    }

    /// The property `name` of the interface `iface` is one the lowering
    /// read through its getter.
    fn property(&self, iface: &MangledName, name: &str) -> Result<(), CompilerFailure> {
        if self
            .externals
            .properties
            .contains(&(iface.clone(), name.to_string()))
        {
            Ok(())
        } else {
            Err(invalid(
                "a property read names no property of the global scope",
            ))
        }
    }

    /// The field `name` is a property the lowering read as a field.
    fn field(&self, name: &str) -> Result<(), CompilerFailure> {
        if self.externals.fields.contains(name) {
            Ok(())
        } else {
            Err(invalid(
                "a field read names no property of the global scope",
            ))
        }
    }

    /// What the method `name` of the interface `iface` takes.
    fn method(
        &self,
        iface: &MangledName,
        name: &str,
    ) -> Result<&'t BTreeSet<Arity>, CompilerFailure> {
        self.externals
            .methods
            .get(&(iface.clone(), name.to_string()))
            .ok_or_else(|| invalid("a method call names no method of the global scope"))
    }
}

/// The lowering refuses every call of a type guard: no call has a type
/// predicate.
fn no_predicate(has_predicate: bool) -> Result<(), CompilerFailure> {
    if has_predicate {
        Err(invalid("a call has a type predicate"))
    } else {
        Ok(())
    }
}

/// The cast of a call's result that comes back in the erased slot,
/// `return_cast`, is to the call's type `ty`.
fn result_cast(return_cast: Option<&Type>, ty: &Type) -> Result<(), CompilerFailure> {
    match return_cast {
        Some(cast) if cast != ty => Err(invalid("a result cast is not to the call's type")),
        _ => Ok(()),
    }
}

/// Marks the node `index` of a walk reached, which must be the first time.
fn once(seen: &mut [bool], index: u32) -> Result<(), CompilerFailure> {
    let slot = usize::try_from(index)
        .ok()
        .and_then(|index| seen.get_mut(index))
        .ok_or_else(|| invalid("a node is outside its arena"))?;
    if *slot {
        return Err(invalid("a node has two parents"));
    }
    *slot = true;
    Ok(())
}

fn invalid(defect: &str) -> CompilerFailure {
    CompilerFailure::Internal {
        stage: CompilerStage::Infer,
        span: None,
        message: format!("lowering: the typed AST is invalid: {defect}"),
    }
}

fn arena(error: submilli_tsc_contract::arena::ArenaError) -> CompilerFailure {
    error.into_compiler_failure(CompilerStage::Infer)
}
