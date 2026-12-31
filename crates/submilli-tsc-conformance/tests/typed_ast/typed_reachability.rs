//! Retained typed-AST nodes, excluding abandoned speculative inference passes.
//!
//! Copied from upstream's TypeScript conformance runner
//! (`tests/support/typed_reachability.rs` of submilli-runtime at
//! `4df3e80e`), with a work stack for its recursion (a tree is as deep as
//! the contract's limits let it be) and the expressions an expression of
//! the same span holds (`inner`): the pieces the lowering writes at a
//! construct's own span, such as a narrowed read's storage read and view.
use std::collections::BTreeSet;
use submilli_front_end::{
    ClosureBody, ExprId, Intrinsic, PostfixTarget, Span, StmtId, Type, TypedArrayElement, TypedAst,
    TypedChainPart, TypedExpr, TypedExprKind, TypedStmtKind, narrowing::BindingId, syntax::BinOp,
};

#[derive(Default)]
pub(super) struct Reachable {
    pub expressions: BTreeSet<ExprId>,
    pub statements: BTreeSet<StmtId>,
    /// Of two expressions of one span, one holding the other, the one that
    /// is not the source's: the held one when the holder is a view of it (a
    /// narrowed read's storage read and view, a cast's value) or a call it
    /// is a lowering-made argument of, the holder when the lowering makes it
    /// of the held one (the keys `for…in` iterates, a `switch`'s
    /// comparisons).
    pub inner: BTreeSet<ExprId>,
    /// The expressions that hold a read of a temporary at their own span.
    of_temporary: BTreeSet<ExprId>,
    /// (Ours.) The sequences that declare a temporary: each is the
    /// lowering of the construct at its span (`typeof y`, `(z = "x")`).
    binding_temporaries: BTreeSet<ExprId>,
}

/// A node left to walk: a statement, or an expression with the expression
/// that holds it.
enum Work {
    Stmt(StmtId),
    Expr(ExprId, Option<Parent>),
}

/// The expression that holds another.
#[derive(Clone, Copy)]
struct Parent {
    id: ExprId,
    span: Span,
    /// Whether the held expression is the one that is not the source's: a
    /// view's value (a narrowed read's, a cast's), or an argument at its
    /// call's own span (the array a rest parameter's arguments are packed
    /// in, a default parameter's `undefined`), rather than an expression the
    /// lowering makes a construct of (the keys `for…in` iterates).
    held_inner: bool,
}

impl Reachable {
    pub fn collect(typed: &TypedAst) -> Self {
        let mut nodes = Self::default();
        let mut work: Vec<Work> = Vec::new();
        for function in &typed.functions {
            work.push(Work::Stmt(function.body));
        }
        for &statement in &typed.top_level_statements {
            work.push(Work::Stmt(statement));
        }
        for statement in typed.class_body_roots() {
            work.push(Work::Stmt(statement));
        }
        for expression in typed.class_field_initializers() {
            work.push(Work::Expr(expression, None));
        }
        nodes.drain(typed, &mut work);
        nodes.mark_unreached_pieces(typed);
        nodes.mark_made_of_temporaries(typed);
        nodes
    }

    fn drain(&mut self, typed: &TypedAst, work: &mut Vec<Work>) {
        while let Some(next) = work.pop() {
            match next {
                Work::Stmt(id) => self.walk_stmt(typed, id, work),
                Work::Expr(id, parent) => self.walk_expr(typed, id, parent, work),
            }
        }
    }

    /// (Ours.) The expressions no root reaches (in a program with errors,
    /// what a placeholder replaced) are candidates too, so the pieces they
    /// hold are found the same way, the last created first, as a holder is
    /// created after what it holds. They stay unreached, and only unreached
    /// expressions are made inner by them.
    fn mark_unreached_pieces(&mut self, typed: &TypedAst) {
        let reached = std::mem::take(&mut self.expressions);
        let statements = self.statements.clone();
        let inner = self.inner.clone();
        let mut work = Vec::new();
        for i in (0..typed.exprs_len()).rev() {
            let Ok(index) = u32::try_from(i) else { break };
            let id = ExprId(index);
            if !reached.contains(&id) && !self.expressions.contains(&id) {
                work.push(Work::Expr(id, None));
                self.drain(typed, &mut work);
            }
        }
        let found = std::mem::replace(&mut self.inner, inner);
        self.inner
            .extend(found.into_iter().filter(|id| !reached.contains(id)));
        self.expressions = reached;
        self.statements = statements;
    }

    /// (Ours.) What the lowering makes at the span of a temporary it binds
    /// is not the source's: at the span of the value a `for…in` iterates,
    /// the keys it takes of it; at a pattern's element, the read of the
    /// element and its default. The temporary's value is the source's
    /// expression, unless it is made of another temporary, as a pattern's
    /// element is read of the pattern's value. It goes by the span, so it
    /// holds of every temporary and expression, reached or not (what a
    /// placeholder of a program with errors replaced): it runs after the
    /// walks, which find what is made of a temporary.
    fn mark_made_of_temporaries(&mut self, typed: &TypedAst) {
        // The temporaries (a `#` name), each by its span and the value it
        // holds. A temporary of the program's top level is a global, which
        // its first assignment declares.
        let temporaries: Vec<(Span, ExprId)> = (0..typed.stmts_len())
            .filter_map(|i| typed.try_stmt(StmtId(u32::try_from(i).ok()?)).ok())
            .filter_map(|statement| match &statement.kind {
                TypedStmtKind::Let { name, value, .. }
                | TypedStmtKind::Const { name, value, .. }
                | TypedStmtKind::AssignGlobal {
                    ident: name, value, ..
                } if name.name.starts_with('#') => Some((name.span, *value)),
                _ => None,
            })
            .collect();
        // (Ours.) Of a value that converts the source's to a string (a
        // key's `#key = String(i)`), which `compare` skips, the operand.
        let converted = |value: ExprId| match typed.try_expr(value).map(|e| &e.kind) {
            Ok(TypedExprKind::IntrinsicCall {
                kind: Intrinsic::ToString,
                args,
            }) => args.clone(),
            _ => Vec::new(),
        };
        let values: BTreeSet<ExprId> = temporaries
            .iter()
            .map(|&(_, value)| value)
            .filter(|value| !self.of_temporary.contains(value))
            .flat_map(|value| std::iter::once(value).chain(converted(value)))
            .collect();
        let spans: BTreeSet<Span> = temporaries.iter().map(|&(span, _)| span).collect();
        for i in 0..typed.exprs_len() {
            let Ok(index) = u32::try_from(i) else { break };
            let id = ExprId(index);
            if values.contains(&id) || self.binding_temporaries.contains(&id) {
                continue;
            }
            if typed.try_expr(id).is_ok_and(|e| spans.contains(&e.span)) {
                self.inner.insert(id);
            }
        }
    }

    fn walk_stmt(&mut self, ta: &TypedAst, id: StmtId, work: &mut Vec<Work>) {
        if !self.statements.insert(id) {
            return;
        }
        let kind = &ta.try_stmt(id).unwrap().kind;
        for child in statement_children(kind) {
            work.push(child);
        }
    }

    fn walk_expr(
        &mut self,
        ta: &TypedAst,
        id: ExprId,
        parent: Option<Parent>,
        work: &mut Vec<Work>,
    ) {
        let expr = ta.try_expr(id).unwrap();
        let span = expr.span;
        if let Some(parent) = parent.filter(|parent| parent.span == span) {
            self.note_same_span(ta, id, expr, parent);
        }
        if !self.expressions.insert(id) {
            return;
        }
        let view = matches!(
            expr.kind,
            TypedExprKind::Narrowed { .. } | TypedExprKind::Cast { .. }
        );
        let held = |child: ExprId, held_inner: bool| {
            Work::Expr(
                child,
                Some(Parent {
                    id,
                    span,
                    held_inner,
                }),
            )
        };
        let mut calls = Vec::new();
        match &expr.kind {
            TypedExprKind::IntrinsicCall {
                kind: Intrinsic::ToString,
                args,
            } => {
                // (Ours.) An implicit conversion to a string (a key, a
                // template's part) at its operand's span is the lowering's,
                // and `compare` skips it: the operand is the source's.
                work.extend(args.iter().map(|&arg| held(arg, false)));
                calls.push(span);
            }
            TypedExprKind::Call { .. }
            | TypedExprKind::VirtualCall { .. }
            | TypedExprKind::SuperCtorCall { .. }
            | TypedExprKind::SuperMethodCall { .. }
            | TypedExprKind::IntrinsicCall { .. }
            | TypedExprKind::CallClosure { .. }
            | TypedExprKind::GenericCall { .. }
            | TypedExprKind::MethodCall { .. }
            | TypedExprKind::GenericMethodCall { .. } => {
                work.extend(
                    call_operands(&expr.kind)
                        .into_iter()
                        .map(|operand| held(operand, view)),
                );
                work.extend(
                    call_arguments(&expr.kind)
                        .into_iter()
                        .map(|arg| held(arg, true)),
                );
                calls.push(span);
            }
            TypedExprKind::Closure { body, .. } => match *body {
                ClosureBody::Expr(expr) => work.push(held(expr, view)),
                ClosureBody::Block(stmt) => work.push(Work::Stmt(stmt)),
            },
            TypedExprKind::Sequence { stmts, result } => {
                let binds_temporary = binds_temporary(ta, stmts, *result, span);
                if binds_temporary {
                    self.binding_temporaries.insert(id);
                }
                work.extend(stmts.iter().map(|&stmt| Work::Stmt(stmt)));
                work.push(held(*result, view || binds_temporary));
            }
            TypedExprKind::OptionalChain { base, parts } => {
                work.push(held(*base, view));
                push_chain_parts((id, span), parts, view, work, &mut calls);
            }
            TypedExprKind::Cast {
                value, target_ty, ..
            } => work.push(held(
                *value,
                !is_conversion_of_a_read(ta, *value, target_ty) && !is_hold(ta, expr),
            )),
            kind => work.extend(
                operands(kind)
                    .into_iter()
                    .map(|operand| held(operand, view)),
            ),
        }
        for call_span in calls {
            push_authored_call_arguments(ta, id, call_span, work);
        }
    }

    /// Of an expression and its holder of one span, which is inner.
    fn note_same_span(&mut self, ta: &TypedAst, id: ExprId, expr: &TypedExpr, parent: Parent) {
        // (Ours.) A literal, or a read of a temporary, at its holder's span
        // is the lowering's piece of the holder: the `1` a `++x` adds, the
        // element a pattern reads. A placeholder of a program with errors,
        // typed `<error>`, is none: it stands for the source's construct.
        // A temporary of the program's top level is a global.
        let temporary = matches!(&expr.kind,
            TypedExprKind::LocalRef { ident: name, .. } | TypedExprKind::GlobalRef { name, .. }
                if name.name.starts_with('#'));
        if temporary {
            self.of_temporary.insert(parent.id);
        }
        let piece = temporary
            || expr.ty != Type::Error
                && matches!(
                    expr.kind,
                    TypedExprKind::Number(_)
                        | TypedExprKind::BigInt(_)
                        | TypedExprKind::String(_)
                        | TypedExprKind::Boolean(_)
                        | TypedExprKind::Null
                        | TypedExprKind::Undefined
                );
        let holder = ta.try_expr(parent.id).ok().map(|holder| &holder.kind);
        // An object literal at the span of what it holds is a part the
        // lowering writes of the source's (the members a spread splits).
        let part = holder.is_some_and(|kind| matches!(kind, TypedExprKind::ObjectLiteral { .. }));
        // An array or tuple literal at the span of what it holds is one the
        // lowering packs of its own reads (a pattern's rest, of the elements
        // it takes): neither is the source's, which `tsc` types by the
        // element (`...rest`) and the tree holds no expression for.
        let packed = holder.is_some_and(|kind| {
            matches!(
                kind,
                TypedExprKind::ArrayLiteral { .. } | TypedExprKind::TupleLiteral { .. }
            )
        });
        // (An array or tuple holds its elements as operands, never as
        // `held_inner`.)
        if packed {
            self.inner.insert(id);
            self.inner.insert(parent.id);
            return;
        }
        // A template the lowering writes as a chain of `+` at its span
        // (`` `${b} 3` `` as `"" + (b + " 3")`): the outermost is the template,
        // and a `+` it holds at its span is the lowering's. A `+` the source
        // wrote holds none of its own span.
        let add =
            |kind: &TypedExprKind| matches!(kind, TypedExprKind::Binary { op: BinOp::Add, .. });
        let template = add(&expr.kind) && holder.is_some_and(add);
        // (Ours.) A conditional at the span of what it holds is a `?.` the
        // lowering writes as a test of a variable it reads again (D-816):
        // the conditional is the chain the source wrote, and its test and
        // arms, at the chain's span, are the lowering's.
        let chain = holder.is_some_and(|kind| matches!(kind, TypedExprKind::Ternary { .. }));
        // (Ours.) A cast at the span of the call it is the callee of is the
        // view the lowering calls a function's value at (`passed_arguments`):
        // no callee the source writes has its call's span.
        let view = matches!(expr.kind, TypedExprKind::Cast { .. })
            && holder.is_some_and(|kind| matches!(kind, TypedExprKind::CallClosure { .. }));
        self.inner.insert(
            if (parent.held_inner || piece || template || chain || view) && !part {
                id
            } else {
                parent.id
            },
        );
    }
}

/// What the parts of the optional chain `id` at `chain` hold: an index as
/// the chain's operand, and (ours) a call part's arguments held at the
/// part's span, as a call's are.
fn push_chain_parts(
    (id, chain): (ExprId, Span),
    parts: &[TypedChainPart],
    view: bool,
    work: &mut Vec<Work>,
    calls: &mut Vec<Span>,
) {
    for part in parts {
        match part {
            TypedChainPart::Index { idx, .. } => work.push(Work::Expr(
                *idx,
                Some(Parent {
                    id,
                    span: chain,
                    held_inner: view,
                }),
            )),
            TypedChainPart::Call { args, span, .. }
            | TypedChainPart::MethodCall { args, span, .. } => {
                work.extend(args.iter().map(|&arg| {
                    Work::Expr(
                        arg,
                        Some(Parent {
                            id,
                            span: *span,
                            held_inner: true,
                        }),
                    )
                }));
                calls.push(*span);
            }
            TypedChainPart::Field { .. }
            | TypedChainPart::InterfaceProperty { .. }
            | TypedChainPart::NonNull { .. }
            | TypedChainPart::Constraint { .. } => {}
        }
    }
}

/// (Ours.) Whether a cast of `value` to `target_ty` is a conversion the
/// lowering writes of a read, which is then the source's.
fn is_conversion_of_a_read(ta: &TypedAst, value: ExprId, target_ty: &Type) -> bool {
    // (Ours.) A cast at the span of a narrowed read, or of a
    // read of a generic value to its view at the constraint
    // (`Refined`, printed `T & C`), is a conversion the lowering
    // writes (the read viewed at the type its use needs): the
    // read is the source's. Any other is the view of its value,
    // as upstream's (a generic literal built as `{}` is its
    // cast's).
    let held_kind = ta.try_expr(value).ok().map(|held| &held.kind);
    let narrowed = held_kind.is_some_and(|kind| matches!(kind, TypedExprKind::Narrowed { .. }));
    let read = held_kind.is_some_and(|kind| {
        matches!(
            kind,
            TypedExprKind::LocalRef { .. }
                | TypedExprKind::LocalNarrowRef { .. }
                | TypedExprKind::GlobalRef { .. }
                | TypedExprKind::FieldAccess { .. }
                | TypedExprKind::InterfacePropertyAccess { .. }
                | TypedExprKind::IndexAccess { .. }
                | TypedExprKind::NonNullAssert { .. }
        )
    });
    let refined = read && matches!(target_ty, Type::Refined { .. });
    narrowed || refined
}

/// (Ours.) Whether `expr` holds the operand at its span to the primitive its
/// type is of, or to the primitives beside a string (`+`, a template, the
/// operands of `&&`, PRF-034): a cast with no check, to no type the operand's
/// own does not fit. The operand is the source's. (A cast of a wider slot's
/// read, or of a generic value to its bound, is to another type.)
pub(super) fn is_hold(ta: &TypedAst, expr: &TypedExpr) -> bool {
    let TypedExprKind::Cast {
        value,
        target_ty,
        check: None,
    } = &expr.kind
    else {
        return false;
    };
    let Ok(operand) = ta.try_expr(*value) else {
        return false;
    };
    let is_primitives = matches!(target_ty, Type::Union(members)
        if [Type::String, Type::Number, Type::Boolean, Type::BigInt, Type::Null, Type::Undefined]
            .iter()
            .all(|primitive| members.contains(primitive)));
    let is_widened = match target_ty {
        Type::String => operand.ty.is_string_shaped(),
        Type::Number | Type::Boolean | Type::BigInt => {
            operand.ty.peel().widen_literal() == *target_ty
        }
        _ => false,
    };
    operand.span == expr.span && (is_primitives || is_widened)
}

/// Whether the sequence at `span` of `stmts` and `result` declares a
/// temporary of a value of another span, or one its result narrows.
fn binds_temporary(ta: &TypedAst, stmts: &[StmtId], result: ExprId, span: Span) -> bool {
    // (Ours.) A sequence that declares a temporary of a value of
    // another span is the construct the source wrote at its span
    // (`typeof y` of `y`, `(z = "x")` of `"x"`), and what it yields
    // there is its lowering's. One of a value at its own span is
    // the lowering's conversion of that value (a key, `#key` of
    // `i` in `xs[i]`): the value is the source's; unless what it yields is
    // that value narrowed (`(f(), v).k`, whose value alone a test narrows,
    // I-762), which is then the read the source wrote.
    let narrowed = match ta.try_expr(result).map(|result| &result.kind) {
        Ok(TypedExprKind::Narrowed { path, .. }) => match &path.root {
            BindingId::Local { name, .. } => Some(name.as_str()),
            _ => None,
        },
        _ => None,
    };
    stmts.iter().any(|&stmt| {
        ta.try_stmt(stmt).is_ok_and(|stmt| {
            matches!(&stmt.kind,
                    TypedStmtKind::Let { name, value, .. }
                    | TypedStmtKind::Const { name, value, .. }
                        if name.name.starts_with('#')
                            && (narrowed == Some(name.name.as_str())
                                || ta.try_expr(*value).is_ok_and(|value| value.span != span)))
        })
    })
}

/// The statements and expressions a statement holds, in the order they are
/// walked.
fn statement_children(kind: &TypedStmtKind) -> Vec<Work> {
    let expr = |id: ExprId| Work::Expr(id, None);
    match kind {
        TypedStmtKind::Let { value, .. }
        | TypedStmtKind::Const { value, .. }
        | TypedStmtKind::Expr(value)
        | TypedStmtKind::AssignLocal { value, .. }
        | TypedStmtKind::AssignGlobal { value, .. }
        | TypedStmtKind::SuperSet { value, .. }
        | TypedStmtKind::Throw { value } => vec![expr(*value)],
        TypedStmtKind::If {
            condition,
            then_block,
            else_block,
        } => {
            let mut children = vec![expr(*condition), Work::Stmt(*then_block)];
            children.extend(else_block.map(Work::Stmt));
            children
        }
        TypedStmtKind::While { condition, body } => vec![expr(*condition), Work::Stmt(*body)],
        TypedStmtKind::For {
            init,
            condition,
            update,
            body,
        } => {
            let mut children: Vec<Work> = init.iter().map(|&init| Work::Stmt(init)).collect();
            children.extend(condition.map(expr));
            children.extend(update.map(Work::Stmt));
            children.push(Work::Stmt(*body));
            children
        }
        TypedStmtKind::ForOf { iter, body, .. } => vec![expr(*iter), Work::Stmt(*body)],
        TypedStmtKind::DoWhile { body, condition } => vec![Work::Stmt(*body), expr(*condition)],
        TypedStmtKind::Switch {
            discriminant,
            cases,
            default,
            ..
        } => {
            let mut children = vec![expr(*discriminant)];
            for case in cases {
                // (Ours.) A label's comparison, which holds the label.
                children.extend(case.label_comparisons().map(expr));
                children.push(Work::Stmt(case.body));
            }
            children.extend(default.map(Work::Stmt));
            children
        }
        TypedStmtKind::Break | TypedStmtKind::Continue | TypedStmtKind::ReboxLocal { .. } => {
            Vec::new()
        }
        TypedStmtKind::Return(value) => value.map(expr).into_iter().collect(),
        TypedStmtKind::Block(stmts) => stmts.iter().map(|&stmt| Work::Stmt(stmt)).collect(),
        TypedStmtKind::AssignField {
            receiver, value, ..
        } => vec![expr(*receiver), expr(*value)],
        TypedStmtKind::AssignIndex {
            receiver,
            index,
            value,
            ..
        } => vec![expr(*receiver), expr(*index), expr(*value)],
        TypedStmtKind::NarrowRegion { source, body, .. } => {
            vec![expr(*source), Work::Stmt(*body)]
        }
        TypedStmtKind::Try {
            body,
            catches,
            finally,
        } => {
            let mut children = vec![Work::Stmt(*body)];
            children.extend(catches.iter().map(|clause| Work::Stmt(clause.body)));
            children.extend(finally.map(Work::Stmt));
            children
        }
    }
}

/// The operands of an expression that holds no call's arguments,
/// statements or casts, in the order they are walked.
fn operands(kind: &TypedExprKind) -> Vec<ExprId> {
    match kind {
        TypedExprKind::Binary { lhs, rhs, .. }
        | TypedExprKind::NullishCoalesce { lhs, rhs }
        | TypedExprKind::EffectThen {
            effect: lhs,
            result: rhs,
        }
        | TypedExprKind::IndexAccess {
            receiver: lhs,
            index: rhs,
        }
        | TypedExprKind::Narrowed {
            source: lhs,
            inner: rhs,
            ..
        }
        | TypedExprKind::PostfixUnary {
            target:
                PostfixTarget::Index {
                    receiver: lhs,
                    index: rhs,
                    ..
                },
            ..
        } => vec![*lhs, *rhs],
        TypedExprKind::Unary { operand, .. }
        | TypedExprKind::TypeofTag { value: operand, .. }
        | TypedExprKind::InstanceOf { value: operand, .. }
        | TypedExprKind::NonNullAssert { value: operand }
        | TypedExprKind::InstantiateFunction { value: operand, .. }
        | TypedExprKind::FieldAccess {
            receiver: operand, ..
        }
        | TypedExprKind::DeleteField {
            receiver: operand, ..
        }
        | TypedExprKind::InterfacePropertyAccess {
            receiver: operand, ..
        }
        | TypedExprKind::PostfixUnary {
            target: PostfixTarget::Field {
                receiver: operand, ..
            },
            ..
        } => vec![*operand],
        TypedExprKind::ObjectLiteral { members, .. } => {
            members.iter().map(|member| member.expr_id()).collect()
        }
        TypedExprKind::ArrayLiteral { elements, .. } => {
            elements.iter().map(TypedArrayElement::expr_id).collect()
        }
        TypedExprKind::TupleLiteral { elements, .. } => elements.clone(),
        TypedExprKind::Ternary { cond, then_, else_ } => vec![*cond, *then_, *else_],
        // What `walk_expr` walks itself, and the leaves.
        TypedExprKind::Call { .. }
        | TypedExprKind::VirtualCall { .. }
        | TypedExprKind::SuperCtorCall { .. }
        | TypedExprKind::SuperMethodCall { .. }
        | TypedExprKind::IntrinsicCall { .. }
        | TypedExprKind::CallClosure { .. }
        | TypedExprKind::GenericCall { .. }
        | TypedExprKind::MethodCall { .. }
        | TypedExprKind::GenericMethodCall { .. }
        | TypedExprKind::Closure { .. }
        | TypedExprKind::Sequence { .. }
        | TypedExprKind::OptionalChain { .. }
        | TypedExprKind::Cast { .. }
        | TypedExprKind::PostfixUnary {
            target: PostfixTarget::Local { .. } | PostfixTarget::Global { .. },
            ..
        }
        | TypedExprKind::Number(_)
        | TypedExprKind::BigInt(_)
        | TypedExprKind::String(_)
        | TypedExprKind::Boolean(_)
        | TypedExprKind::Null
        | TypedExprKind::Undefined
        | TypedExprKind::This
        | TypedExprKind::SuperGet { .. }
        | TypedExprKind::Regex { .. }
        | TypedExprKind::TemplateObject { .. }
        | TypedExprKind::LocalRef { .. }
        | TypedExprKind::LocalNarrowRef { .. }
        | TypedExprKind::GlobalRef { .. }
        | TypedExprKind::FunctionRef { .. }
        | TypedExprKind::ClassValue { .. }
        | TypedExprKind::PrivateStaticDefined { .. }
        | TypedExprKind::NumberEnumMember { .. }
        | TypedExprKind::StringEnumMember { .. } => Vec::new(),
    }
}

/// The callee and receiver of a call, in the order they are walked.
fn call_operands(kind: &TypedExprKind) -> Vec<ExprId> {
    match kind {
        TypedExprKind::CallClosure {
            receiver, callee, ..
        } => std::iter::once(*callee).chain(*receiver).collect(),
        TypedExprKind::MethodCall { receiver, .. }
        | TypedExprKind::GenericMethodCall { receiver, .. } => vec![*receiver],
        _ => Vec::new(),
    }
}

/// The arguments of a call as the tree passes them: each held by the call,
/// as the lowering may make it at the call's span.
fn call_arguments(kind: &TypedExprKind) -> Vec<ExprId> {
    match kind {
        TypedExprKind::Call { args, .. }
        | TypedExprKind::VirtualCall { args, .. }
        | TypedExprKind::SuperCtorCall { args, .. }
        | TypedExprKind::SuperMethodCall { args, .. }
        | TypedExprKind::IntrinsicCall { args, .. }
        | TypedExprKind::CallClosure { args, .. }
        | TypedExprKind::MethodCall { args, .. } => args.clone(),
        TypedExprKind::GenericCall { args, .. } | TypedExprKind::GenericMethodCall { args, .. } => {
            args.iter().map(|arg| arg.expr).collect()
        }
        _ => Vec::new(),
    }
}

/// The arguments the source wrote of the call at `span`, where the
/// lowering's differ: each is held by the call, as the source's.
fn push_authored_call_arguments(ta: &TypedAst, call: ExprId, span: Span, work: &mut Vec<Work>) {
    let Some(authored) = ta.authored_call_arguments(span) else {
        return;
    };
    let parent = Parent {
        id: call,
        span,
        held_inner: false,
    };
    for elem in authored {
        work.push(Work::Expr(elem.expr_id(), Some(parent)));
    }
}

#[cfg(test)]
mod tests {
    use submilli_front_end::narrowing::{BindingId, CastInfo, CastKind, ReferencePath, ScopeId};
    use submilli_front_end::syntax::{BinOp, Ident};
    use submilli_front_end::typed_ast::{TypedExpr, TypedObjectMember, TypedStmt};
    use submilli_front_end::{FileId, Type, mangle::package_symbol};

    use super::*;

    /// A tree built by hand, each node at a span of its own choosing.
    #[derive(Default)]
    struct Tree(TypedAst);

    fn span(start: u32, end: u32) -> Span {
        Span {
            file: FileId(0),
            start,
            end,
        }
    }

    impl Tree {
        fn expr(&mut self, kind: TypedExprKind, (start, end): (u32, u32)) -> ExprId {
            let expr = TypedExpr {
                kind,
                span: span(start, end),
                ty: Type::Unknown,
            };
            self.0.try_push_expr(expr).unwrap()
        }

        fn local(&mut self, name: &str, at: (u32, u32)) -> ExprId {
            let ident = Ident {
                name: name.to_string(),
                span: span(at.0, at.1),
            };
            self.expr(
                TypedExprKind::LocalRef {
                    ident,
                    boxed: false,
                },
                at,
            )
        }

        /// A statement of the program's top level evaluating `value`.
        fn root(&mut self, value: ExprId) {
            let statement = TypedStmt {
                kind: TypedStmtKind::Expr(value),
                span: span(0, 0),
            };
            let id = self.0.try_push_stmt(statement).unwrap();
            self.0.top_level_statements.push(id);
        }

        /// A `let` of the program's top level binding `name` to `value`.
        fn bind(&mut self, name: &str, at: (u32, u32), value: ExprId) {
            let statement = TypedStmt {
                kind: TypedStmtKind::Let {
                    name: Ident {
                        name: name.to_string(),
                        span: span(at.0, at.1),
                    },
                    ty: Type::Unknown,
                    value,
                    boxed: false,
                    doc: None,
                },
                span: span(at.0, at.1),
            };
            let id = self.0.try_push_stmt(statement).unwrap();
            self.0.top_level_statements.push(id);
        }

        fn field(&mut self, receiver: ExprId, at: (u32, u32)) -> ExprId {
            self.expr(
                TypedExprKind::FieldAccess {
                    receiver,
                    name: Ident {
                        name: "a".to_string(),
                        span: span(at.0, at.1),
                    },
                    private_name: None,
                },
                at,
            )
        }

        fn reachable(&self) -> Reachable {
            Reachable::collect(&self.0)
        }
    }

    fn narrowed(tree: &mut Tree, source: ExprId, inner: ExprId, at: (u32, u32)) -> ExprId {
        let binding = Ident {
            name: "#narrow_0".to_string(),
            span: span(at.0, at.1),
        };
        let path = ReferencePath {
            root: BindingId::Local {
                name: "x".to_string(),
                decl_scope: ScopeId(0),
            },
            chain: Vec::new(),
        };
        let cast_info = CastInfo {
            from_ty: Type::Unknown,
            to_ty: Type::Number,
            cast_kind: CastKind::NonNull,
        };
        tree.expr(
            TypedExprKind::Narrowed {
                path,
                source,
                binding,
                cast_info,
                inner,
            },
            at,
        )
    }

    fn cast(tree: &mut Tree, value: ExprId, at: (u32, u32)) -> ExprId {
        tree.expr(
            TypedExprKind::Cast {
                value,
                target_ty: Type::Number,
                check: None,
            },
            at,
        )
    }

    #[test]
    fn a_literal_at_its_holder_s_span_is_the_lowering_s_piece() {
        // `x++`'s `x + 1`: the `1` is the piece.
        let mut tree = Tree::default();
        let x = tree.local("x", (0, 3));
        let one = tree.expr(TypedExprKind::Number(1.0), (0, 3));
        let sum = tree.expr(
            TypedExprKind::Binary {
                op: BinOp::Add,
                lhs: x,
                rhs: one,
            },
            (0, 3),
        );
        tree.root(sum);
        let reachable = tree.reachable();
        assert!(reachable.inner.contains(&one));
        // A holder of an operand of its own span that is no piece is the
        // lowering's: the operand is the source's.
        assert!(reachable.inner.contains(&sum));
        assert!(!reachable.inner.contains(&x));
    }

    #[test]
    fn a_temporary_s_read_is_a_piece_and_marks_its_holder() {
        let mut tree = Tree::default();
        let temporary = tree.local("#t", (0, 3));
        let field = tree.expr(
            TypedExprKind::FieldAccess {
                receiver: temporary,
                name: Ident {
                    name: "a".to_string(),
                    span: span(0, 3),
                },
                private_name: None,
            },
            (0, 3),
        );
        tree.root(field);
        let reachable = tree.reachable();
        assert!(reachable.inner.contains(&temporary));
        assert!(!reachable.inner.contains(&field));
        assert!(reachable.of_temporary.contains(&field));
    }

    #[test]
    fn an_object_literal_at_a_member_s_span_is_a_part_the_lowering_writes() {
        // `{ ...m, t: undefined }`'s part `{ t: undefined }`, at the span of
        // `undefined`: the literal `undefined` is the source's.
        let mut tree = Tree::default();
        let undefined = tree.expr(TypedExprKind::Undefined, (14, 23));
        let part = tree.expr(
            TypedExprKind::ObjectLiteral {
                members: vec![TypedObjectMember::Value(undefined)],
                fields: Vec::new(),
            },
            (14, 23),
        );
        tree.root(part);
        let reachable = tree.reachable();
        assert!(reachable.inner.contains(&part));
        assert!(!reachable.inner.contains(&undefined));
    }

    #[test]
    fn an_object_literal_of_its_own_span_is_the_source_s() {
        let mut tree = Tree::default();
        let undefined = tree.expr(TypedExprKind::Undefined, (5, 14));
        let literal = tree.expr(
            TypedExprKind::ObjectLiteral {
                members: vec![TypedObjectMember::Value(undefined)],
                fields: Vec::new(),
            },
            (0, 16),
        );
        tree.root(literal);
        assert!(tree.reachable().inner.is_empty());
    }

    #[test]
    fn a_call_s_argument_at_its_span_is_the_lowering_s() {
        // The array a rest packs, a default's `undefined`: at the call's
        // span, made by the lowering.
        let mut tree = Tree::default();
        let packed = tree.local("xs", (0, 7));
        let written = tree.local("a", (2, 3));
        let call = tree.expr(
            TypedExprKind::Call {
                mangled: package_symbol("main", "g"),
                args: vec![packed, written],
                type_predicate: None,
            },
            (0, 7),
        );
        tree.root(call);
        let reachable = tree.reachable();
        assert!(reachable.inner.contains(&packed));
        assert!(!reachable.inner.contains(&written));
        assert!(!reachable.inner.contains(&call));
    }

    #[test]
    fn a_cast_of_a_narrowed_read_at_its_span_is_the_lowering_s() {
        // The narrowed read viewed at the type its use needs.
        let mut tree = Tree::default();
        let source = tree.local("x", (0, 1));
        let inner = tree.local("#narrow_0", (0, 1));
        let read = narrowed(&mut tree, source, inner, (0, 1));
        let conversion = cast(&mut tree, read, (0, 1));
        tree.root(conversion);
        let reachable = tree.reachable();
        assert!(reachable.inner.contains(&conversion));
        assert!(!reachable.inner.contains(&read));
    }

    #[test]
    fn a_cast_of_another_value_at_its_span_is_its_view() {
        let mut tree = Tree::default();
        let read = tree.local("x", (0, 1));
        let view = cast(&mut tree, read, (0, 1));
        tree.root(view);
        let reachable = tree.reachable();
        assert!(reachable.inner.contains(&read));
        assert!(!reachable.inner.contains(&view));
    }

    #[test]
    fn the_pieces_of_an_unreached_expression_are_inner_and_stay_unreached() {
        // A placeholder replaced `{ c: this as Foo, ...b }`: its part at the
        // span of `this as Foo` is unreached, as is the cast it holds.
        let mut tree = Tree::default();
        let this = tree.expr(TypedExprKind::This, (3, 7));
        let source_cast = cast(&mut tree, this, (3, 14));
        let part = tree.expr(
            TypedExprKind::ObjectLiteral {
                members: vec![TypedObjectMember::Value(source_cast)],
                fields: Vec::new(),
            },
            (3, 14),
        );
        let placeholder = tree.expr(TypedExprKind::Null, (0, 20));
        tree.root(placeholder);
        let reachable = tree.reachable();
        assert!(reachable.inner.contains(&part));
        assert!(!reachable.inner.contains(&source_cast));
        assert!(!reachable.expressions.contains(&part));
        assert!(!reachable.expressions.contains(&source_cast));
        assert!(reachable.expressions.contains(&placeholder));
    }

    #[test]
    fn an_unreached_view_makes_no_reached_expression_inner() {
        // An abandoned narrowed copy of a read the tree keeps.
        let mut tree = Tree::default();
        let read = tree.local("x", (0, 1));
        tree.root(read);
        let inner = tree.local("#narrow_0", (0, 1));
        let _abandoned = narrowed(&mut tree, read, inner, (0, 1));
        let reachable = tree.reachable();
        assert!(!reachable.inner.contains(&read));
        assert!(reachable.inner.contains(&inner));
    }

    #[test]
    fn a_literal_packed_at_the_span_of_its_elements_and_they_are_the_lowering_s() {
        // A pattern's rest, `[…]` of the element reads at `...rest`'s span.
        let mut tree = Tree::default();
        let first = tree.local("#t", (4, 11));
        let second = tree.local("#u", (4, 11));
        let rest = tree.expr(
            TypedExprKind::TupleLiteral {
                elements: vec![first, second],
                element_types: vec![Type::Number, Type::Number],
            },
            (4, 11),
        );
        tree.root(rest);
        let reachable = tree.reachable();
        assert!(reachable.inner.contains(&rest));
        assert!(reachable.inner.contains(&first));
        assert!(reachable.inner.contains(&second));
    }

    #[test]
    fn a_placeholder_at_its_holder_s_span_is_the_source_s() {
        // A `case Foo:` label of a program with errors: its comparison holds
        // the placeholder that stands for the label.
        let mut tree = Tree::default();
        let discriminant = tree.local("d", (8, 9));
        let placeholder = tree
            .0
            .try_push_expr(TypedExpr {
                kind: TypedExprKind::Null,
                span: span(20, 23),
                ty: Type::Error,
            })
            .unwrap();
        let comparison = tree.expr(
            TypedExprKind::Binary {
                op: BinOp::Eq,
                lhs: discriminant,
                rhs: placeholder,
            },
            (20, 23),
        );
        tree.root(comparison);
        let reachable = tree.reachable();
        assert!(reachable.inner.contains(&comparison));
        assert!(!reachable.inner.contains(&placeholder));
        // The source's `null` is a piece there.
        let mut tree = Tree::default();
        let discriminant = tree.local("d", (8, 9));
        let null = tree.expr(TypedExprKind::Null, (20, 24));
        let comparison = tree.expr(
            TypedExprKind::Binary {
                op: BinOp::Eq,
                lhs: discriminant,
                rhs: null,
            },
            (20, 24),
        );
        tree.root(comparison);
        let reachable = tree.reachable();
        assert!(reachable.inner.contains(&null));
        assert!(!reachable.inner.contains(&comparison));
    }

    #[test]
    fn what_is_made_at_a_temporary_s_span_is_the_lowering_s_but_its_value() {
        // `for (const k in obj)`: `#t` holds `obj`, at `obj`'s span, and the
        // keys the lowering takes of it are at that span too.
        let mut tree = Tree::default();
        let obj = tree.local("obj", (10, 13));
        tree.bind("#t", (10, 13), obj);
        let elsewhere = tree.local("o", (0, 1));
        let keys = tree.field(elsewhere, (10, 13));
        tree.root(keys);
        let reachable = tree.reachable();
        assert!(!reachable.inner.contains(&obj));
        assert!(reachable.inner.contains(&keys));
        // What is at no temporary's span is the source's.
        assert!(!reachable.inner.contains(&elsewhere));
    }

    #[test]
    fn a_temporary_s_value_made_of_another_temporary_is_the_lowering_s() {
        // A pattern's element, `#u`, read of the pattern's value `#t`.
        let mut tree = Tree::default();
        let read = tree.local("#t", (20, 25));
        let element = tree.field(read, (20, 25));
        tree.bind("#u", (20, 25), element);
        let reachable = tree.reachable();
        assert!(reachable.of_temporary.contains(&element));
        assert!(reachable.inner.contains(&element));
        // Its value of the source's, as `what_is_made_at_…`: the same
        // element read of a source name is the source's.
        let mut tree = Tree::default();
        let name = tree.local("p", (0, 1));
        let element = tree.field(name, (20, 25));
        tree.bind("#u", (20, 25), element);
        let reachable = tree.reachable();
        assert!(!reachable.inner.contains(&element));
    }

    #[test]
    fn an_optional_call_s_argument_at_the_call_s_span_is_the_lowering_s() {
        // `f?.(a)` of `function f(a: number, ...rest: number[])`: the array
        // the rest packs is at the call part's span (not a literal, which
        // is a piece anyway); `a` is the source's.
        let mut tree = Tree::default();
        let callee = tree.local("f", (0, 1));
        let written = tree.local("a", (4, 5));
        let passed = tree.local("xs", (0, 6));
        let chain = tree.expr(
            TypedExprKind::OptionalChain {
                base: callee,
                parts: vec![TypedChainPart::Call {
                    args: vec![written, passed],
                    optional: true,
                    result_ty: Type::Void,
                    union_signature: None,
                    span: span(0, 6),
                }],
            },
            (0, 6),
        );
        tree.root(chain);
        let reachable = tree.reachable();
        assert!(reachable.inner.contains(&passed));
        assert!(!reachable.inner.contains(&written));
        assert!(!reachable.inner.contains(&chain));
        assert!(!reachable.inner.contains(&callee));
    }
}
