//! Closures, through the API (INT-021, D-281): arrow functions, function
//! expressions and nested functions as the contract's `Closure`, their
//! side tables (`closure_this`, `closure_names`, `nested_function_names`,
//! `placeholder_closures`, `runtime_generics`), where a nested function's
//! closure is created, a local (CD-014, INT-040) or a global used before
//! its declaration,
//! a call of any expression of a plain function type, and a local of a
//! block at the top level. The parity crate runs such trees through
//! upstream's back end (`submilli-tsc-contract-parity/tests/lowering/
//! 336_*.ts` and on); these tests hold the tree's form.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{ClosureBody, TypedExpr, TypedExprKind, TypedStmtKind};
use submilli_front_end::{ExprId, FileId, StmtId, Type, TypedAst};

const FILE: FileId = FileId(4);

/// The typed AST of `source`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

/// The messages of the diagnostics of `source`.
fn messages(source: &str) -> Vec<String> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    diagnostics
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

/// The warning at each `// @ts-ignore` (row `suppression-directives`).
const IGNORED: &str =
    "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors";

fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

fn expr(typed_ast: &TypedAst, id: ExprId) -> &TypedExpr {
    typed_ast.try_expr(id).unwrap()
}

fn stmt(typed_ast: &TypedAst, id: StmtId) -> &TypedStmtKind {
    &typed_ast.try_stmt(id).unwrap().kind
}

fn expressions(typed_ast: &TypedAst) -> Vec<(ExprId, &TypedExpr)> {
    (0..typed_ast.exprs_len())
        .map(|index| ExprId(u32::try_from(index).unwrap()))
        .map(|id| (id, expr(typed_ast, id)))
        .collect()
}

/// The closures of the tree, in the order they were made.
fn closures(typed_ast: &TypedAst) -> Vec<(ExprId, &TypedExpr)> {
    expressions(typed_ast)
        .into_iter()
        .filter(|(_, e)| matches!(e.kind, TypedExprKind::Closure { .. }))
        .collect()
}

fn function_type(params: Vec<Type>, ret: Type) -> Type {
    Type::Function {
        generics: submilli_front_end::GenericParameters::default(),
        params,
        optional: 0,
        ret: Box::new(ret),
        predicate: None,
        has_rest: false,
    }
}

/// The statements of the body of the script's function `name`.
fn body_of<'t>(typed_ast: &'t TypedAst, name: &str) -> &'t [StmtId] {
    let function = typed_ast
        .functions
        .iter()
        .find(|function| function.name.name == name)
        .unwrap();
    match stmt(typed_ast, function.body) {
        TypedStmtKind::Block(statements) => statements,
        other => panic!("{other:?}"),
    }
}

/// What a statement of a block is, for the tests of a nested function's
/// places.
fn shape(typed_ast: &TypedAst, id: StmtId) -> String {
    let closure_of = |value: ExprId| match &expr(typed_ast, value).kind {
        TypedExprKind::Closure {
            body: ClosureBody::Block(body),
            ..
        } => match stmt(typed_ast, *body) {
            TypedStmtKind::Block(statements) => match statements.as_slice() {
                [] => "empty",
                _ => "body",
            },
            other => panic!("{other:?}"),
        },
        TypedExprKind::Closure { .. } => "expression",
        _ => "value",
    };
    match stmt(typed_ast, id) {
        TypedStmtKind::Let { name, value, .. } => {
            format!("let {} = {}", name.name, closure_of(*value))
        }
        TypedStmtKind::Const { name, value, .. } => {
            format!("const {} = {}", name.name, closure_of(*value))
        }
        TypedStmtKind::AssignLocal { ident, value, .. } => {
            format!("{} = {}", ident.name, closure_of(*value))
        }
        TypedStmtKind::Return(_) => "return".to_string(),
        TypedStmtKind::Expr(_) => "expression".to_string(),
        other => format!("{other:?}"),
    }
}

fn shapes(typed_ast: &TypedAst, name: &str) -> Vec<String> {
    body_of(typed_ast, name)
        .iter()
        .map(|id| shape(typed_ast, *id))
        .collect()
}

/// The types of the reads of the local `name` anywhere in the tree.
fn local_uses(typed_ast: &TypedAst, name: &str) -> Vec<Type> {
    expressions(typed_ast)
        .into_iter()
        .filter(
            |(_, e)| matches!(&e.kind, TypedExprKind::LocalRef { ident, .. } if ident.name == name),
        )
        .map(|(_, e)| e.ty.clone())
        .collect()
}

/// The statements of the tree.
fn statements(typed_ast: &TypedAst) -> Vec<&TypedStmtKind> {
    (0..typed_ast.stmts_len())
        .map(|index| stmt(typed_ast, StmtId(u32::try_from(index).unwrap())))
        .collect()
}

/// The type the local `name` is declared with (its first declaration).
fn declared_type(typed_ast: &TypedAst, name: &str) -> Type {
    statements(typed_ast)
        .into_iter()
        .find_map(|statement| match statement {
            TypedStmtKind::Let {
                name: local, ty, ..
            }
            | TypedStmtKind::Const {
                name: local, ty, ..
            } if local.name == name => Some(ty.clone()),
            _ => None,
        })
        .unwrap()
}

/// Whether every nested function's closure of a block of `shapes` is
/// assigned right after the bindings that open it, before any other
/// statement.
fn assigned_at_start(shapes: &[String]) -> bool {
    let is_assignment = |shape: &String| {
        !shape.starts_with("let ") && !shape.starts_with("const ") && shape.ends_with("= body")
    };
    let rest: Vec<&String> = shapes
        .iter()
        .skip_while(|shape| shape.starts_with("let ") && shape.ends_with("= empty"))
        .collect();
    let leading = rest.iter().take_while(|shape| is_assignment(shape)).count();
    leading > 0 && leading == rest.iter().filter(|shape| is_assignment(shape)).count()
}

#[test]
fn an_arrow_function_is_a_closure_of_its_signature() {
    let typed_ast = lowered(
        "function main(): number { const add = (a: number, b: number): number => a + b; const log = (s: string): void => { const t = s; }; return add(1, 2); }",
    );
    let found = closures(&typed_ast);
    assert_eq!(found.len(), 2);
    let (_, add) = found[0];
    let TypedExprKind::Closure {
        generics,
        runtime_generics,
        params,
        return_type,
        body,
        captured,
    } = &add.kind
    else {
        panic!()
    };
    assert!(generics.names.is_empty() && runtime_generics.is_empty() && captured.is_empty());
    let names: Vec<&str> = params
        .iter()
        .map(|param| param.name.name.as_str())
        .collect();
    assert_eq!(names, ["a", "b"]);
    assert!(params.iter().all(|param| param.ty == Type::Number
        && !param.optional
        && !param.rest
        && !param.boxed
        && param.default.is_none()));
    assert_eq!(*return_type, Type::Number);
    assert_eq!(
        add.ty,
        function_type(vec![Type::Number, Type::Number], Type::Number)
    );
    // An expression body is the closure's value; a block body its block.
    assert!(matches!(body, ClosureBody::Expr(value)
        if matches!(expr(&typed_ast, *value).kind, TypedExprKind::Binary { .. })));
    let (_, log) = found[1];
    let TypedExprKind::Closure { body, .. } = &log.kind else {
        panic!()
    };
    assert!(matches!(body, ClosureBody::Block(block)
        if matches!(stmt(&typed_ast, *block), TypedStmtKind::Block(statements) if statements.len() == 1)));
    assert_eq!(log.ty, function_type(vec![Type::String], Type::Void));
    // An arrow function has no receiver and no name of its own.
    assert!(typed_ast.closure_this.is_empty() && typed_ast.closure_names.is_empty());
    assert!(typed_ast.nested_function_names.is_empty());
    assert!(typed_ast.placeholder_closures.is_empty());
    // Each parameter's declared type is kept by its name's span.
    assert_eq!(typed_ast.authored_parameter_types.len(), 3);
}

#[test]
fn a_function_expression_has_its_receiver_and_binds_its_own_name() {
    let typed_ast = lowered(
        "function main(): number { const fact = function go(n: number): number { return n <= 1 ? 1 : n * go(n - 1); }; const twice = function (x: number): number { return x * 2; }; return fact(3) + twice(1); }",
    );
    let found = closures(&typed_ast);
    assert_eq!(found.len(), 2);
    // Each function expression's receiver is `unknown` (nothing reads it:
    // O-60 rejects `this` outside a class, INT-039).
    let receivers: Vec<(ExprId, Type)> = typed_ast
        .closure_this
        .iter()
        .map(|(id, ty)| (*id, ty.clone()))
        .collect();
    assert_eq!(
        receivers,
        [(found[0].0, Type::Unknown), (found[1].0, Type::Unknown)]
    );
    // The named one binds its own name, which its body calls.
    let names: Vec<(ExprId, &str)> = typed_ast
        .closure_names
        .iter()
        .map(|(id, name)| (*id, name.name.as_str()))
        .collect();
    assert_eq!(names, [(found[0].0, "go")]);
    assert!(expressions(&typed_ast).iter().any(|(_, e)| {
        matches!(&e.kind, TypedExprKind::CallClosure { callee, .. }
            if matches!(&expr(&typed_ast, *callee).kind, TypedExprKind::LocalRef { ident, .. } if ident.name == "go"))
    }));
}

#[test]
fn a_local_const_that_its_closure_reads_is_the_closures_own_name() {
    // The closure reads the `const` it initializes: its own name.
    let typed_ast = lowered(
        "function main(): number { const fact = (n: number): number => n <= 1 ? 1 : n * fact(n - 1); return fact(3); }",
    );
    let names: Vec<&str> = typed_ast
        .closure_names
        .values()
        .map(|name| name.name.as_str())
        .collect();
    assert_eq!(names, ["fact"]);
    // In parentheses too, and a function expression of no name.
    let typed_ast = lowered(
        "function main(): number { const a = ((n: number): number => (n === 0 ? 0 : a(n - 1))); const b = function (n: number): number { return n === 0 ? 0 : b(n - 1); }; return a(1) + b(1); }",
    );
    let mut names: Vec<&str> = typed_ast
        .closure_names
        .values()
        .map(|name| name.name.as_str())
        .collect();
    names.sort_unstable();
    assert_eq!(names, ["a", "b"]);
    // None where the body does not read it, or at the top level (a
    // global, read as one).
    for source in [
        "function main(): number { const f = (n: number): number => n; return f(1); }",
        "const f = (n: number): number => (n === 0 ? 0 : f(n - 1));\nfunction main(): number { return f(1); }",
    ] {
        let typed_ast = lowered(source);
        assert!(typed_ast.closure_names.is_empty(), "{source}");
    }
    // Nor for a `let` (which may hold another closure by then), for a
    // `const` declared with another type than the closure's own (read at
    // that type), or for a function expression with a name of its own:
    // each reads the local, declared after the closure is created, by its
    // name (CD-014, INT-040).
    for (source, own) in [
        (
            "function main(): number { let f = (n: number): number => (n === 0 ? 0 : f(n - 1)); return f(1); }",
            None,
        ),
        (
            "function main(): number { const f: (n: number, m: number) => number = (n) => (n === 0 ? 0 : f(n - 1, 0)); return f(1, 0); }",
            None,
        ),
        (
            "function main(): number { const f = function g(n: number): number { return n === 0 ? 0 : f(n - 1) + g(0); }; return f(1); }",
            Some("g"),
        ),
    ] {
        let typed_ast = lowered(source);
        let names: Vec<&str> = typed_ast
            .closure_names
            .values()
            .map(|name| name.name.as_str())
            .collect();
        assert_eq!(names, own.into_iter().collect::<Vec<_>>(), "{source}");
        assert_eq!(
            local_uses(&typed_ast, "f"),
            vec![declared_type(&typed_ast, "f"); 2],
            "{source}"
        );
    }
    // The global's closure reads the global.
    let typed_ast = lowered(
        "const f = (n: number): number => (n === 0 ? 0 : f(n - 1));\nfunction main(): number { return f(1); }",
    );
    assert!(expressions(&typed_ast).iter().any(
        |(_, e)| matches!(&e.kind, TypedExprKind::GlobalRef { name, .. } if name.name == "f")
    ));
}

#[test]
fn a_nested_function_is_bound_and_created_when_its_block_starts() {
    // `late` reads `base`, declared by the block's second statement, and
    // `early` reads no local: each is created when the block starts,
    // whatever its own place, and may use any local of the block, whose
    // scope is the whole block (CD-014, INT-040). Each binding first holds
    // a placeholder that nothing calls.
    let typed_ast = lowered(
        "function main(): number { function late(x: number): number { return x + base; } const a = early(); const base = 10; const b = 2; return late(a) + b; function early(): number { return 1; } }",
    );
    assert_eq!(
        shapes(&typed_ast, "main"),
        [
            "let late = empty",
            "let early = empty",
            "late = body",
            "early = body",
            "const a = value",
            "const base = value",
            "const b = value",
            "return",
        ]
    );
    // `late` reads `base` by its name, at the type it is declared with.
    assert_eq!(
        local_uses(&typed_ast, "base"),
        [declared_type(&typed_ast, "base")]
    );
    // The closures are named as the functions they are, and each
    // binding's placeholder is listed as one, of its function's type.
    let mut names: Vec<&str> = typed_ast
        .nested_function_names
        .values()
        .map(|name| name.name.as_str())
        .collect();
    names.sort_unstable();
    assert_eq!(names, ["early", "late"]);
    let mut placeholders: Vec<Type> = typed_ast
        .placeholder_closures
        .iter()
        .map(|id| expr(&typed_ast, *id).ty.clone())
        .collect();
    placeholders.sort_by_key(|ty| format!("{ty:?}").len());
    assert_eq!(
        placeholders,
        [
            function_type(vec![], Type::Number),
            function_type(vec![Type::Number], Type::Number)
        ]
    );
    // Nothing in the tree throws: a call of `late` before `base` is
    // declared throws the back end's `ReferenceError` (parity 400).
    assert!(
        (0..typed_ast.stmts_len())
            .map(|index| StmtId(u32::try_from(index).unwrap()))
            .all(|id| !matches!(stmt(&typed_ast, id), TypedStmtKind::Throw { .. }))
    );
}

#[test]
fn a_nested_function_is_created_before_the_declarators_it_reads() {
    // `f` reads `a`: it is created when the block starts, so any
    // declarator may call it.
    let typed_ast = lowered(
        "function main(): number { function f(): number { return a; } let a = 1, b = f(); return a + b; }",
    );
    assert_eq!(
        shapes(&typed_ast, "main"),
        [
            "let f = empty",
            "f = body",
            "let a = value",
            "let b = value",
            "return"
        ]
    );
    // A later declarator the lowering refuses refuses the statement: the
    // local `f` reads is declared after the statement's placeholder,
    // holding one (INT-026), once.
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(
        "function main(): number { function f(): number { return a; } const a = 1, b = ({ get v() { return 2; } }).v; return f(); }",
        FILE,
    );
    let found: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(found, [not_lowered("a `GetAccessor`")]);
    assert_eq!(
        shapes(&typed_ast, "main"),
        [
            "let f = empty",
            "f = body",
            "expression",
            "const a = value",
            "return"
        ]
    );
}

#[test]
fn two_declarations_of_one_nested_function_that_wait_are_both_assigned() {
    // The pin's error (TS2393): the tree is whole, each closure of the one
    // symbol assigned after the enum both read, whether a statement
    // between lowers or is refused.
    for (source, errors) in [
        (
            "function main(): number { function f(): number { return E.A; } function f(): number { return E.A + 1; } const a = 1; enum E { A = 1 } return f() + a; }",
            2,
        ),
        (
            "function main(): number { function f(): number { return E.A; } function f(): number { return E.A + 1; } const a = 1, bad = ({ get v() { return 2; } }).v; enum E { A = 1 } return f(); }",
            3,
        ),
    ] {
        let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
        let found: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(found.len(), errors, "{found:#?}");
        assert_eq!(
            found[..2],
            ["Duplicate function implementation."; 2],
            "{source}"
        );
        let shapes = shapes(&typed_ast, "main");
        let tail: Vec<&str> = shapes
            .iter()
            .rev()
            .take(3)
            .rev()
            .map(String::as_str)
            .collect();
        assert_eq!(tail, ["f = body", "f = body", "return"], "{source}");
        assert_eq!(typed_ast.nested_function_names.len(), 2);
    }
    // Two that read a local alone are both assigned when the block starts.
    let (typed_ast, _) = typecheck_to_typed_ast(
        "function main(): number { function f(): number { return x; } function f(): number { return x + 1; } const x = 1; return f(); }",
        FILE,
    );
    assert_eq!(
        shapes(&typed_ast, "main"),
        [
            "let f = empty",
            "let f = empty",
            "f = body",
            "f = body",
            "const x = value",
            "return"
        ]
    );
}

#[test]
fn a_nested_function_waits_with_the_functions_of_its_block_that_it_names() {
    // `a` names `b`, which reads the enum `E`: both are created after the
    // enum's declaration, in the order of their declarations; `c` names
    // neither. (The contract has no variable of an enum, EXT-001.)
    let typed_ast = lowered(
        "function main(): number { function a(): number { return b(); } function b(): number { return E.A; } function c(): number { return 1; } const x = 1; enum E { A = 1 } return a() + c() + x; }",
    );
    assert_eq!(
        shapes(&typed_ast, "main"),
        [
            "let a = empty",
            "let b = empty",
            "let c = empty",
            "c = body",
            "const x = value",
            "a = body",
            "b = body",
            "return"
        ]
    );
    // Two that name each other wait for the last enum either reads, and
    // one that only names them through a third waits too.
    let typed_ast = lowered(
        "function main(): number { function even(n: number): boolean { return n === 0 ? true : odd(n - 1) && Lo.A < 1; } enum Lo { A = 0 } const lo = 0; function odd(n: number): boolean { return n === 0 ? false : even(n - 1) || Hi.A < 1; } const mid = 1; function start(): boolean { return go(); } function go(): boolean { return even(2); } enum Hi { A = 2 } const hi = 2; return start() && mid > lo ? hi : 0; }",
    );
    assert_eq!(
        shapes(&typed_ast, "main"),
        [
            "let even = empty",
            "let odd = empty",
            "let start = empty",
            "let go = empty",
            "const lo = value",
            "const mid = value",
            "even = body",
            "odd = body",
            "start = body",
            "go = body",
            "const hi = value",
            "return"
        ]
    );
    // Locals make none of them wait: each reads its locals by their names
    // (CD-014).
    let typed_ast = lowered(
        "function main(): number { function even(n: number): boolean { return n === 0 ? true : odd(n - 1) && lo < 1; } const lo = 0; function odd(n: number): boolean { return n === 0 ? false : even(n - 1) || hi < 1; } const mid = 1; function start(): boolean { return go(); } function go(): boolean { return even(2); } const hi = 2; return start() && mid > 0 ? 1 : 0; }",
    );
    assert_eq!(
        shapes(&typed_ast, "main"),
        [
            "let even = empty",
            "let odd = empty",
            "let start = empty",
            "let go = empty",
            "even = body",
            "odd = body",
            "start = body",
            "go = body",
            "const lo = value",
            "const mid = value",
            "const hi = value",
            "return"
        ]
    );
    // A function of a block inside one of them that names a function of
    // the block around: the function around waits.
    let typed_ast = lowered(
        "function main(): number { function a(): number { { function inner(): number { return b(); } return inner(); } } function b(): number { return E.A; } const x = 1; enum E { A = 1 } return a() + x; }",
    );
    assert_eq!(
        shapes(&typed_ast, "main"),
        [
            "let a = empty",
            "let b = empty",
            "const x = value",
            "a = body",
            "b = body",
            "return"
        ]
    );
}

#[test]
fn a_use_of_a_nested_function_before_the_locals_it_reads_is_of_the_function() {
    // The function's binding holds it from its block's start (CD-014,
    // INT-040): a call, a read as a value, a use from a closure created
    // before the local, one through a function of the block that names
    // it, one from an inner block's function, one in the local's own
    // initializer, and one in the closure that is the local's value (of a
    // `const` and of a `let`). Parity 398 and 400 run such programs.
    for (source, name) in [
        (
            "function main(): number { function get(): number { return value; } const early = get(); const value = 5; return early; }",
            "get",
        ),
        (
            "function main(): number { function get(): number { return value; } const g = get; const value = 5; return g === get ? 1 : 0; }",
            "get",
        ),
        (
            "function main(): number { function get(): number { return value; } const later = (): number => get(); const value = 5; return later(); }",
            "get",
        ),
        (
            "function main(): number { function outer(): number { return get(); } function get(): number { return value; } const f = outer; const value = 5; return f(); }",
            "outer",
        ),
        (
            "function main(): number { function get(): number { return value; } { function inner(): number { return get(); } inner(); } const value = 5; return get(); }",
            "get",
        ),
        (
            "function main(): number { function get(): number { return value; } const value: number = [get].length; return value; }",
            "get",
        ),
        (
            "function main(): number { const value = (n: number): number => (n <= 1 ? 1 : n * get(n - 1)); function get(n: number): number { return value(n); } return value(3); }",
            "get",
        ),
        (
            "function main(): number { let value = (n: number): number => (n <= 0 ? 0 : get(n - 1)); function get(n: number): number { return value(n); } const first = value; value = (n) => 7; return first(2); }",
            "get",
        ),
    ] {
        let typed_ast = lowered(source);
        assert!(!local_uses(&typed_ast, name).is_empty(), "{source}");
        assert!(
            assigned_at_start(&shapes(&typed_ast, "main")),
            "{source}\n{:#?}",
            shapes(&typed_ast, "main")
        );
    }
    // An enum the function reads makes it wait for the enum's declaration,
    // as the contract has no variable of an enum (EXT-001): a use of its
    // name before then is refused, in each form, with the repair.
    for (source, name) in [
        (
            "function main(): number { function read(): number { return E.A; } const early = read(); enum E { A = 1 } return early; }",
            "read",
        ),
        (
            "function main(): number { function read(): number { return E.A; } const g = read; enum E { A = 1 } return g(); }",
            "read",
        ),
        (
            "function main(): number { function read(): number { return E.A; } const later = (): number => read(); enum E { A = 1 } return later(); }",
            "read",
        ),
        (
            "function main(): number { function outer(): number { return read(); } function read(): number { return E.A; } const f = outer; enum E { A = 1 } return f(); }",
            "outer",
        ),
        (
            "function main(): number { function read(): number { return E.A; } { function inner(): number { return read(); } inner(); } enum E { A = 1 } return read(); }",
            "read",
        ),
    ] {
        let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
        let found: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(
            found,
            [not_lowered(&format!(
                "a use of `{name}` before `E`, which it needs, is declared"
            ))],
            "{source}"
        );
        assert_eq!(
            diagnostics[0].notes[0].1,
            format!(
                "the function `{name}` reads the enum `E`, itself or through a function it names, so it is created once `E` is declared; use `{name}` after the declaration of `E`, or declare `E` first"
            ),
            "{source}"
        );
    }
    // After the declaration, each use is the function's.
    lowered(
        "function main(): number { function read(): number { return E.A; } enum E { A = 1 } const g = read; const later = (): number => read(); return g === read ? later() : 0; }",
    );
}

#[test]
fn a_nested_function_waits_for_the_last_enum_it_or_a_closure_in_it_reads() {
    // The last of two enums; one a closure inside the function reads;
    // none for a sibling function, whose binding opens the block, or for
    // a local (CD-014) or an enum of a block around.
    let typed_ast = lowered(
        "function main(): number { const p = 1; function f(): number { const g = (): number => Two.A + p; return g() + h() + One.A + q; } enum One { A = 1 } const q = 2; enum Two { A = 2 } const r = 3; function h(): number { return 0; } return f() + r; }",
    );
    assert_eq!(
        shapes(&typed_ast, "main"),
        [
            "let f = empty",
            "let h = empty",
            "h = body",
            "const p = value",
            "const q = value",
            "f = body",
            "const r = value",
            "return",
        ]
    );
    let typed_ast = lowered(
        "function main(): number { const outer = 1; if (outer > 0) { function f(): number { return outer; } return f(); } return 0; }",
    );
    let block = expressions(&typed_ast)
        .iter()
        .filter(|(id, _)| typed_ast.placeholder_closures.contains(id))
        .count();
    assert_eq!(block, 1, "a local of a block around is declared already");
    // An enum of a block around is read by a function created before its
    // declaration, which is refused as any closure's read is (I-127).
    assert_eq!(
        messages(
            "function main(): number { let r = 0; { function f(): number { return E.A; } r = f(); } enum E { A = 1 } return r; }"
        ),
        [not_lowered(
            "the enum member `E.A` read in a closure before the enum is declared"
        )]
    );
}

#[test]
fn a_nested_function_in_a_block_of_any_statement_and_at_the_top_level() {
    // In a `while`'s body, a closure's body and a block at the top level.
    let typed_ast = lowered(
        "let total = 0;\n{\n  const step = 2;\n  function add(): void { total = total + step; }\n  add();\n}\nfunction main(): number { let i = 0; while (i < 2) { function bump(): void { i = i + 1; } bump(); } const f = (): number => { function one(): number { return 1; } return one(); }; return f() + total; }",
    );
    let mut names: Vec<&str> = typed_ast
        .nested_function_names
        .values()
        .map(|name| name.name.as_str())
        .collect();
    names.sort_unstable();
    assert_eq!(names, ["add", "bump", "one"]);
    // The top level's block declares locals: `step`, and `add`'s binding.
    let top: Vec<String> = typed_ast
        .top_level_statements
        .iter()
        .map(|id| shape(&typed_ast, *id))
        .collect();
    let TypedStmtKind::Block(block) = stmt(&typed_ast, typed_ast.top_level_statements[1]) else {
        panic!("{top:?}")
    };
    let block: Vec<String> = block.iter().map(|id| shape(&typed_ast, *id)).collect();
    assert_eq!(
        block,
        [
            "let add = empty",
            "add = body",
            "const step = value",
            "expression"
        ]
    );
    // A `let` or `const` at the top level itself is a global still.
    assert_eq!(typed_ast.globals.len(), 1);
}

#[test]
fn a_closure_reads_a_variable_declared_after_it_by_its_name() {
    // A global: read as a global, with its declared type (the back end's
    // guard throws until its declaration has run).
    let typed_ast = lowered(
        "const g = (): number => late + 1;\nlet late: number = 1;\nfunction main(): number { return g(); }",
    );
    assert!(expressions(&typed_ast).iter().any(
        |(_, e)| matches!(&e.kind, TypedExprKind::GlobalRef { name, .. } if name.name == "late")
            && e.ty == Type::Number
    ));
    // A local: by its name too, at the type it is declared with. Its scope
    // is its whole block, with a cell from the block's start, so a read or
    // a write before its declaration has run throws `ReferenceError`
    // (CD-014, INT-040; parity 397 and 399 to 403 run such programs): a
    // read, a write, one of a later local that shadows an outer one, two
    // closures that call each other, a `let` closure that calls itself, a
    // `const` one of another declared type than its own, a closure in its
    // local's own initializer, a function expression's call of its local,
    // and a function declaration of a block inside the local's.
    for (source, name) in [
        (
            "function main(): number { const g = (): number => x + 1; const x = 1; return g(); }",
            "x",
        ),
        (
            "function main(): number { const set = (v: number): void => { y = v; }; let y = 0; set(2); return y; }",
            "y",
        ),
        (
            "function main(): number { const x = 1; { const g = (): number => x; const x = 2; return g(); } }",
            "x",
        ),
        (
            "function main(): number { const even = (n: number): boolean => (n === 0 ? true : odd(n - 1)); const odd = (n: number): boolean => (n === 0 ? false : even(n - 1)); return even(2) ? 1 : 0; }",
            "odd",
        ),
        (
            "function main(): number { let fib = (n: number): number => (n < 2 ? n : fib(n - 1) + fib(n - 2)); return fib(3); }",
            "fib",
        ),
        (
            "function main(): number { const count: (n: number) => number | undefined = (n: number): number => (n < 1 ? 0 : (count(n - 1) ?? 0)); return count(2) ?? 0; }",
            "count",
        ),
        (
            "function main(): number { const table = [(n: number): number => (n < 1 ? 0 : table[0](n - 1))]; return table[0](2); }",
            "table",
        ),
        (
            "function main(): number { let n: number = [(): number => n].length; return n; }",
            "n",
        ),
        (
            "function main(): number { let walk = function step(n: number): number { return n < 1 ? 0 : walk(n - 1); }; return walk(2); }",
            "walk",
        ),
        (
            "function main(): number { let r = 0; { function f(): number { return late; } r = 1; } const late = 2; return r + late; }",
            "late",
        ),
    ] {
        let typed_ast = lowered(source);
        let written = statements(&typed_ast).into_iter().any(
            |statement| matches!(statement, TypedStmtKind::AssignLocal { ident, .. } if ident.name == name),
        );
        let declared = declared_type(&typed_ast, name);
        let read = local_uses(&typed_ast, name);
        assert!(written || !read.is_empty(), "{source}");
        // (The shadowed `x` is read at the inner one's type.)
        assert!(
            read.iter().all(|ty| *ty == declared || name == "x"),
            "{source}\n{read:#?}"
        );
    }
}

#[test]
fn a_local_read_ahead_whose_declaration_is_refused_is_still_a_local_of_the_tree() {
    // The nested function's read is lowered before the declaration is
    // refused (an object literal's accessor, its value): the local is declared with
    // a placeholder, so the tree is whole (INT-026).
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(
        "function main(): number { function g(): number { return x; } const x = ({ get v() { return 1; } }).v; return g(); }",
        FILE,
    );
    let found: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(found, [not_lowered("a `GetAccessor`")]);
    let declared: Vec<String> = shapes(&typed_ast, "main");
    assert_eq!(
        declared,
        [
            "let g = empty",
            "g = body",
            "expression",
            "const x = value",
            "return"
        ]
    );
    // A closure's read, likewise.
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(
        "function main(): number { const g = (): number => x; const x = ({ get v() { return 1; } }).v; return g(); }",
        FILE,
    );
    let found: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(found, [not_lowered("a `GetAccessor`")]);
    assert_eq!(
        shapes(&typed_ast, "main"),
        [
            "const g = expression",
            "expression",
            "const x = value",
            "return"
        ]
    );
    // A global read ahead, likewise.
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(
        "const g = (): number => x;\nconst x = ({ get v() { return 1; } }).v;\nfunction main(): number { return g(); }",
        FILE,
    );
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    let globals: Vec<&str> = typed_ast
        .globals
        .iter()
        .map(|global| global.name.name.as_str())
        .collect();
    assert_eq!(globals, ["g", "x"]);
    // A declaration the lowering refuses (an object literal's accessor as a pattern's
    // computed key, refused for its syntax) is the one error: the read is
    // none. (A `let` of no value lowers since INT-022, a pattern since
    // INT-057.)
    assert_eq!(
        messages(
            "function main(): number { const g = (): number => x + y; const { [({ get v() { return \"x\"; } }).v as \"x\"]: x } = { x: 1 }; let y: number; y = 2; return g(); }"
        ),
        [not_lowered("a `GetAccessor`")]
    );
}

#[test]
fn a_closure_in_a_generic_function_lists_the_type_parameters_in_scope() {
    let typed_ast = lowered(
        "function pair<B, A>(a: A, b: B): () => [A, B] { function make(): [A, B] { return [a, b]; } return () => make(); }\nfunction main(): number { return 0; }",
    );
    for (_, closure) in closures(&typed_ast) {
        let TypedExprKind::Closure {
            runtime_generics, ..
        } = &closure.kind
        else {
            panic!()
        };
        assert_eq!(runtime_generics, &["A".to_string(), "B".to_string()]);
    }
    assert_eq!(closures(&typed_ast).len(), 3);
}

#[test]
fn a_call_of_any_expression_of_a_function_type_calls_its_value() {
    let typed_ast = lowered(
        "function make(): () => number { return () => 1; }\nfunction main(): number { const fs: (() => number)[] = [() => 2]; const a = (() => 3)(); const b = make()(); const c = fs[0](); const d = (true ? make() : make())(); return a + b + c + d; }",
    );
    let callees: Vec<&str> = expressions(&typed_ast)
        .into_iter()
        .filter_map(|(_, e)| match &e.kind {
            TypedExprKind::CallClosure {
                callee, type_args, ..
            } => {
                assert!(type_args.is_empty());
                Some(match &expr(&typed_ast, *callee).kind {
                    TypedExprKind::Closure { .. } => "closure",
                    TypedExprKind::Call { .. } => "call",
                    TypedExprKind::IndexAccess { .. } => "element",
                    TypedExprKind::Ternary { .. } => "ternary",
                    other => panic!("{other:?}"),
                })
            }
            _ => None,
        })
        .collect();
    assert_eq!(callees, ["closure", "call", "element", "ternary"]);
    // A callee in parentheses is the callee: a function is called by its
    // name, a method with its receiver.
    let typed_ast = lowered(
        "function g(n: number): number { return n; }\nfunction main(): number { return (g)(1) + (\"a\".trim)().length; }",
    );
    assert!(
        expressions(&typed_ast)
            .iter()
            .all(|(_, e)| !matches!(e.kind, TypedExprKind::CallClosure { .. }))
    );
    // A function type whose calls bind their arguments (INT-037): an
    // omitted optional argument is `undefined`, the rest's are packed.
    for (source, args) in [
        (
            "function make(): (a?: number) => number { return make(); }\nfunction main(): number { return make()(); }",
            "undefined",
        ),
        (
            "function make(): (a?: number) => number { return make(); }\nfunction main(): number { return make()(1); }",
            "1",
        ),
        (
            "function make(): (...a: number[]) => number { return make(); }\nfunction main(): number { return make()(1); }",
            "[1]",
        ),
    ] {
        let typed_ast = lowered(source);
        let arguments: Vec<String> = expressions(&typed_ast)
            .iter()
            .filter_map(|(_, e)| match &e.kind {
                TypedExprKind::CallClosure { args, .. } => Some(
                    args.iter()
                        .map(|arg| match &typed_ast.try_expr(*arg).unwrap().kind {
                            TypedExprKind::Undefined => "undefined".to_string(),
                            TypedExprKind::Number(n) => n.to_string(),
                            TypedExprKind::ArrayLiteral { elements, .. } => {
                                format!("[{}]", elements.len())
                            }
                            other => format!("{other:?}"),
                        })
                        .collect::<Vec<_>>()
                        .join(","),
                ),
                _ => None,
            })
            .collect();
        assert_eq!(arguments, [args], "{source}");
    }
    // Arguments that are spread bind by their positions (INT-044,
    // `tests/lowering_spread_arguments.rs`).
    let source = "function make(): (a: number, b: number) => number { return make(); }\nfunction main(): number { const p: [number, number] = [1, 2]; return make()(...p); }";
    assert_eq!(messages(source), Vec::<String>::new(), "{source}");
    // A callee that is a call that matched no signature is a placeholder,
    // which has no value to call: the pin's error alone.
    assert_eq!(
        messages(
            "function f(a: number): () => number { return () => a; }\nfunction main(): number { return f(\"x\")(); }"
        ),
        ["Argument of type 'string' is not assignable to parameter of type 'number'."]
    );
}

#[test]
fn a_read_the_checker_narrowed_in_a_closure_is_narrowed_there() {
    let typed_ast = lowered(
        "function size(x: string | number): number { if (typeof x === \"string\") { const len = (): number => x.length; return len(); } return 0; }\nfunction main(): number { return size(\"a\"); }",
    );
    assert!(expressions(&typed_ast).iter().any(|(_, e)| matches!(
        &e.kind,
        TypedExprKind::Narrowed { .. }
    ) && e.ty == Type::String));
}

#[test]
fn a_narrowed_path_of_a_local_a_nested_function_reads_ahead_has_that_local_as_its_root() {
    // `read` is lowered when its block starts, before `h` is declared:
    // the narrowed `h.b` reads the path of the local the function waits
    // for.
    let typed_ast = lowered(
        "function f(a: number | null): number { function read(): number { return h.b !== null ? h.b : 0; } const h = { b: a }; return read(); }\nfunction main(): number { return f(1); }",
    );
    assert!(expressions(&typed_ast).iter().any(|(_, e)| matches!(
        &e.kind,
        TypedExprKind::Narrowed { path, .. }
            if matches!(&path.root, submilli_front_end::narrowing::BindingId::Local { name, .. } if name == "h")
    )));
    // The local is of its block's scope (the function's body, the second
    // scope), not of the scope the read is lowered in.
    let typed_ast = lowered(
        "function main(): number { function f(): number { if (typeof o.a === \"string\") { return o.a.length; } return 0; } const o: { a: string | number } = { a: \"x\" }; return f(); }",
    );
    let scopes: Vec<u32> = expressions(&typed_ast)
        .iter()
        .filter_map(|(_, e)| match &e.kind {
            TypedExprKind::Narrowed { path, .. } => match &path.root {
                submilli_front_end::narrowing::BindingId::Local { name, decl_scope }
                    if name == "o" =>
                {
                    Some(decl_scope.0)
                }
                _ => None,
            },
            _ => None,
        })
        .collect();
    assert_eq!(scopes, [2]);
}

/// The types of the reads of the local `name` of the source, not the
/// reads of an argument that initialize a parameter
/// (`parameter_inputs`).
fn source_uses(typed_ast: &TypedAst, name: &str) -> Vec<Type> {
    expressions(typed_ast)
        .into_iter()
        .filter(|(id, e)| {
            !typed_ast.parameter_inputs.contains(id)
                && matches!(&e.kind, TypedExprKind::LocalRef { ident, .. } if ident.name == name)
        })
        .map(|(_, e)| e.ty.clone())
        .collect()
}

/// The types of the reads of the local `name` that are narrowed, the
/// `Narrowed` of a path rooted at it.
fn narrowed_uses(typed_ast: &TypedAst, name: &str) -> Vec<Type> {
    expressions(typed_ast)
        .into_iter()
        .filter(|(_, e)| matches!(
            &e.kind,
            TypedExprKind::Narrowed { path, .. }
                if matches!(&path.root, submilli_front_end::narrowing::BindingId::Local { name: root, .. } if root == name)
        ))
        .map(|(_, e)| e.ty.clone())
        .collect()
}

#[test]
fn a_parameter_declared_with_a_type_beside_one_that_is_not_is_read_as_declared() {
    // A closure checked against a contextual signature with a parameter
    // declared with a type beside one that is not (a default or a
    // parameter with no type makes the closure context-sensitive): the
    // checker's links keep no type of the declared one, and its read is
    // of the type it is declared with, no narrowing (INT-046, D-313). At a
    // variable's type, as an argument of a script function, of a generic
    // one that infers from the declared parameter, and of `forEach`,
    // `filter` and `map`, of an arrow function and a function expression,
    // with an expression body and a block, a rest parameter, and a read
    // from a closure inside, which captures the parameter.
    for (source, name, ty) in [
        (
            "const f: (x: number, i?: number) => number = (x: number, i = 5): number => x + i;",
            "x",
            Type::Number,
        ),
        (
            "const f: (x: number, i?: number) => number = (x: number, i = 5) => x + i;",
            "x",
            Type::Number,
        ),
        (
            "function apply(f: (x: number, i?: number) => number): number { return f(1); }\nconst r = apply((x: number, i = 5): number => x * i);",
            "x",
            Type::Number,
        ),
        (
            "function app<T>(f: (x: T, i?: number) => T, v: T): T { return f(v); }\nconst r = app((x: number, i = 1) => x + i, 2);",
            "x",
            Type::Number,
        ),
        (
            "const xs = [1, 2]; let s = 0; xs.forEach((x, i: number) => { s = s + i; });",
            "i",
            Type::Number,
        ),
        (
            "const xs = [1, 2]; const ys = xs.filter((x: number, i = 0): boolean => x > i);",
            "x",
            Type::Number,
        ),
        (
            "const xs = [\"a\"]; const ys = xs.map((s: string, i) => s + i);",
            "s",
            Type::String,
        ),
        (
            "const g: (x: number, i?: number) => number = function (x: number, i = 2): number { return x - i; };",
            "x",
            Type::Number,
        ),
        (
            "const f: (x: number, i?: number) => number = (x: number, i = 1) => { const g = (): number => x * 2; return g() + i; };",
            "x",
            Type::Number,
        ),
        (
            "const f: (x: number, ...r: number[]) => number = (x, ...r: number[]) => x + r.length;",
            "r",
            Type::Array(Box::new(Type::Number)),
        ),
    ] {
        let typed_ast = lowered(source);
        assert_eq!(source_uses(&typed_ast, name), [ty], "{source}");
        assert_eq!(narrowed_uses(&typed_ast, name), [], "{source}");
    }
}

#[test]
fn a_parameter_declared_with_a_type_in_a_context_sensitive_closure_is_narrowed_from_it() {
    // The declared type is the parameter's (a union), and the reads the
    // checker narrowed from it are narrowed: by `typeof`, by `!==
    // undefined` of a parameter declared optional, and after a write in a
    // loop (INT-046).
    for (source, name, narrowed) in [
        (
            "const n: (x: number | string, i?: number) => number = (x: number | string, i = 1) => typeof x === \"string\" ? x.length + i : x * i;",
            "x",
            vec![Type::String, Type::Number],
        ),
        (
            "const h: (x?: number, i?: number) => number = (x?: number, i = 1) => (x === undefined ? 10 : x) + i;",
            "x",
            vec![Type::Number],
        ),
        (
            "const f: (x: number | string, i?: number) => number = (x: number | string, i = 0) => { while (typeof x === \"string\") { x = x.length; } return x + i; };",
            "x",
            vec![Type::String, Type::Number],
        ),
    ] {
        let typed_ast = lowered(source);
        assert_eq!(narrowed_uses(&typed_ast, name), narrowed, "{source}");
    }
}

#[test]
fn many_reads_of_a_parameter_declared_with_a_type_in_a_context_sensitive_closure_in_linear_work() {
    // Each read's record takes the type its check read (D-313), after a
    // walk up the binding pattern the parameter's element is in: a read
    // of a plain parameter, and of an element of a destructured one 30
    // patterns deep (INT-057), each a read of its local.
    let time = |count: usize| {
        let reads = |name: &str| "t = t + ".to_string() + name + "; ";
        let plain = format!(
            "const f: (x: number, i?: number) => number = (x: number, i = 1) => {{ let t = i; {}return t; }};",
            reads("x").repeat(count)
        );
        let depth = 30;
        let ty = (0..depth).fold("{ v: number }".to_string(), |inner, _| {
            format!("{{ a: {inner} }}")
        });
        let pattern = (0..depth).fold("{ v }".to_string(), |inner, _| format!("{{ a: {inner} }}"));
        let deep = format!(
            "const g: (o: {ty}, i?: number) => number = ({pattern}: {ty}, i = 1) => {{ let t = i; {}return t; }};",
            reads("v").repeat(count)
        );
        let started = std::time::Instant::now();
        let typed_ast = lowered(&plain);
        assert_eq!(source_uses(&typed_ast, "x").len(), count);
        let typed_ast = lowered(&deep);
        assert_eq!(source_uses(&typed_ast, "v").len(), count);
        started.elapsed()
    };
    let small = time(500);
    let large = time(2_000);
    // Four times the input in well under sixteen times the time.
    assert!(
        large < small * 10 + std::time::Duration::from_millis(200),
        "{small:?} -> {large:?}"
    );
}

#[test]
fn a_closure_has_its_own_frame() {
    // A `return` at the top level is the pin's error, and one in a
    // closure there the closure's; a `break` in a closure ends no loop
    // around it.
    lowered("const f = (): number => { return 1; };\nfunction main(): number { return f(); }");
    let found = messages(
        "function main(): number { let i = 0; while (i < 1) { const f = (): void => { break; }; f(); i = i + 1; } return i; }",
    );
    assert_eq!(found, ["Jump target cannot cross function boundary."]);
    // A `while` in a closure is one of its own.
    lowered(
        "function main(): number { const f = (): number => { let i = 0; while (true) { i = i + 1; if (i > 2) { break; } } return i; }; return f(); }",
    );
}

#[test]
fn each_form_of_closure_the_lowering_does_not_take_is_refused_at_it() {
    // `async` and a generator: the modifier and the `*`, beside the pin's
    // errors of the types the prelude lacks.
    for (source, construct) in [
        (
            "function main(): number { const f = async (): Promise<number> => 1; return 0; }",
            "an `AsyncKeyword`",
        ),
        (
            "function main(): number { function* g(): number { return 1; } return 0; }",
            "an `AsteriskToken`",
        ),
    ] {
        let found = messages(source);
        assert!(
            found.contains(&not_lowered(construct)),
            "{source}\n{found:#?}"
        );
        assert_eq!(
            found
                .iter()
                .filter(|m| m.starts_with("this compiler"))
                .count(),
            1,
            "{source}\n{found:#?}"
        );
    }
    for (source, expected) in [
        // (A generic closure lowers since INT-038,
        // `tests/lowering_generic_values.rs`.)
        // A parameter that is no name (a pattern lowers since INT-057, a
        // computed key in it since INT-060, an assertion there is refused
        // for its syntax; `this`, O-60's rejection,
        // `tests/lowering_methods.rs`),
        // each one of a function. (Optional, defaulted and rest parameters
        // lower since INT-037, `tests/lowering_parameters.rs`, a rest
        // parameter of a tuple's type since INT-044 and of a type
        // parameter's since INT-050, `tests/lowering_spread_arguments.rs`.)
        (
            "function main(): number { const f = (x = 1): number => x; function g({ [({ get v() { return \"a\"; } }).v as \"a\"]: a }: { a: number }): number { return a; } return f() + g({ a: 1 }); }",
            vec![not_lowered("a `GetAccessor`")],
        ),
        (
            "type O = { v: number };\nfunction main(): number { const f = function (this: O, x: number): number { return x; }; return 0; }",
            vec![not_lowered("a `this` parameter")],
        ),
        // A function's own type that is more than its signature: a
        // property, which O-84 rejects (INT-053). (A type guard's and an assertion's have their
        // predicate, INT-036; a `void` parameter a call may leave out
        // lowers, INT-037.)
        // O-84's rule reports it at the write (PRF-013).
        (
            "function main(): number { function f(): number { return 1; } f.extra = 2; return f(); }",
            vec!["Properties on functions are excluded from this language profile.".to_string()],
        ),
        // A documentation comment of a nested function lowers (INT-118),
        // with no doc, as upstream's front end writes it (`lowering_docs`).
        (
            "function main(): number {\n  /** Adds one. */\n  function inc(x: number): number { return x + 1; }\n  return inc(1);\n}",
            vec![],
        ),
        // Overloads: each signature, as at the top level, and the
        // implementation no second error.
        (
            "function main(): number { function f(x: number): number; function f(x: string): number; function f(x: number | string): number { return 1; } return f(1); }",
            vec![
                not_lowered("a `FunctionDeclaration`"),
                not_lowered("a `FunctionDeclaration`"),
            ],
        ),
        // `this` in a function expression is the pin's error (TS2683),
        // and `arguments` its type's (the prelude has no `IArguments`
        // member).
        // A type outside the subset, at its annotation.
        (
            "function main(): number { const f = (x: symbol): number => 1; return 0; }",
            vec![not_lowered("the type `symbol`")],
        ),
    ] {
        assert_eq!(messages(source), expected, "{source}");
    }
}

#[test]
fn a_refused_nested_function_is_one_error_and_its_reads_none() {
    // A refusal in its body: the statement is a placeholder in the
    // function's closure, and its binding and its calls stay.
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(
        "function main(): number { function inner(): number { for (;;) { class L {} } } return inner() + inner(); }",
        FILE,
    );
    let found: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(
        found,
        [not_lowered("the class `L` declared below the top level")]
    );
    assert_eq!(
        shapes(&typed_ast, "main"),
        ["let inner = empty", "inner = body", "return"]
    );
    assert_eq!(typed_ast.nested_function_names.len(), 1);
    // A refusal of its header: no binding, and its reads are that
    // error's.
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(
        "function main(): number { function inner(x: number, s?: symbol): number { return x; } const a = inner(1); return a + inner(2); }",
        FILE,
    );
    let found: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(found, [not_lowered("the type `symbol | undefined`")]);
    assert_eq!(
        shapes(&typed_ast, "main"),
        ["expression", "expression", "expression"]
    );
}

#[test]
fn a_closure_in_a_program_with_errors_adds_no_error_of_the_lowerings() {
    for (source, expected) in [
        // An error in a closure's body: the statement is a placeholder,
        // the closure lowers.
        (
            "function main(): number { const f = (x: number): number => { const y: string = x; return x + 1; }; return f(1); }",
            vec!["Type 'number' is not assignable to type 'string'."],
        ),
        (
            "function main(): number { function g(a: number): number { const z: string = a; return a; } return g(2); }",
            vec!["Type 'number' is not assignable to type 'string'."],
        ),
        // An error in its header.
        (
            "function main(): number { const f = (x: Missing): number => 1; return 0; }",
            vec!["Cannot find name 'Missing'."],
        ),
        // A closure that is an argument of a call that matched no
        // signature: its parameters have no settled types.
        (
            "function g<T>(a: T, b: T, c: (t: T) => T): T { return a; }\nfunction main(): number { g(\"\", 3, (a) => a); return 0; }",
            vec!["Argument of type '3' is not assignable to parameter of type '\"\"'."],
        ),
        // A closure the checker rejects where it flows.
        (
            "const f: (x: number) => void = (x: string) => {};\nfunction main(): number { return 0; }",
            vec!["Type '(x: string) => void' is not assignable to type '(x: number) => void'."],
        ),
        // A read before the declaration in its own frame is the pin's.
        (
            "function main(): number { const a = b; const b = 1; return a; }",
            vec![
                "Block-scoped variable 'b' used before its declaration.",
                "Variable 'b' is used before being assigned.",
            ],
        ),
    ] {
        assert_eq!(messages(source), expected, "{source}");
    }
    // What the lowering does not take by its syntax is reported beside
    // the error, in a closure the walk does not reach (an argument of a
    // call that matched no signature), its parameters unbound: the
    // header's refusal and each statement's, no read's; and in a nested
    // function of it, likewise.
    let found = messages(
        "function g<T>(a: T, b: T, c: (t: T) => T): T { return a; }\nfunction main(): number { g(\"\", 3, (x, { [({ get v() { return \"y\"; } }).v as \"y\"]: y } = { y: 1 }) => { class L {} }); return 0; }",
    );
    assert_eq!(
        found,
        [
            "Argument of type '3' is not assignable to parameter of type '\"\"'.".to_string(),
            not_lowered("a `GetAccessor`"),
            not_lowered("the class `L` declared below the top level"),
        ]
    );
    let found = messages(
        "function g<T>(a: T, b: T, c: (t: T) => T): T { return a; }\nfunction main(): number { g(\"\", 3, (x) => { function inner<U>(u: U): U { for (;;) { class L {} } } const k = function* (): number { return x; }; return x; }); return 0; }",
    );
    assert_eq!(
        found
            .iter()
            .filter(|message| message.starts_with("this compiler"))
            .cloned()
            .collect::<Vec<_>>(),
        // (A generic nested function lowers since INT-038: no refusal of its
        // own; INT-049 retired the search's.)
        [
            not_lowered("the class `L` declared below the top level"),
            not_lowered("an `AsteriskToken`"),
        ]
    );
    // Each form of a header the walk refuses, in such a closure.
    for (closure, construct) in [
        ("async (x) => x", "an `AsyncKeyword`"),
        // (A documentation comment lowers since INT-118.)
        (
            "(x) => {\n  /** Doc. */\n  function d(this: number): number { return 1; }\n  return x;\n}",
            "a `this` parameter",
        ),
        (
            "(x) => { function o(a: number): number; function o(a: number): number { return a; } return x; }",
            "a `FunctionDeclaration`",
        ),
    ] {
        let source = format!(
            "function g<T>(a: T, b: T, c: (t: T) => T): T {{ return a; }}\nfunction main(): number {{ g(\"\", 3, {closure}); return 0; }}"
        );
        let found = messages(&source);
        assert_eq!(
            found
                .iter()
                .filter(|message| message.starts_with("this compiler"))
                .cloned()
                .collect::<Vec<_>>(),
            [not_lowered(construct)],
            "{source}\n{found:#?}"
        );
    }
    // Any other argument of a call that matched no signature is walked:
    // what it refuses for its facts is reported.
    assert_eq!(
        messages(
            "function h(a: string, b: unknown): number { return 0; }\nfunction main(): number { return h(1, Math); }"
        ),
        [
            "Argument of type 'number' is not assignable to parameter of type 'string'."
                .to_string(),
            not_lowered("the namespace `Math` read as a value"),
        ]
    );
    // A closure that is an argument of a call whose callee is unresolved
    // is walked: what it refuses for its facts is reported.
    assert_eq!(
        messages("function main(): number { nope((x: symbol): number => 1); return 0; }"),
        [
            "Cannot find name 'nope'.".to_string(),
            not_lowered("the type `symbol`"),
        ]
    );
}

#[test]
fn an_enum_read_by_a_closure_created_before_its_declaration() {
    // A nested function of the enum's block is created after the enum's
    // declaration, as after a local's.
    let typed_ast = lowered(
        "function main(): number { function read(): number { return E.A; } enum E { A = 1 } return read(); }",
    );
    assert_eq!(
        shapes(&typed_ast, "main"),
        ["let read = empty", "read = body", "return"]
    );
    // A closure created after the declaration reads its member.
    lowered(
        "function main(): number { enum E { A = 1 } const read = (): number => E.A; return read(); }",
    );
    lowered(
        "enum E { A = 1 }\nconst read = (): number => E.A;\nfunction main(): number { return read(); }",
    );
    // The enum's object is no value, read ahead or not.
    assert_eq!(
        messages(
            "function main(): number { const keys = (): number => Object.keys(E).length; enum E { A = 1 } return keys(); }"
        ),
        [not_lowered("the enum `E` as a value")]
    );
    // One created before it is refused, in a block and at the top level
    // (I-127).
    for source in [
        "function main(): number { const read = (): number => E.A; enum E { A = 1 } return read(); }",
        "const read = (): number => E.A;\nenum E { A = 1 }\nfunction main(): number { return read(); }",
    ] {
        let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
        let found: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(
            found,
            [not_lowered(
                "the enum member `E.A` read in a closure before the enum is declared"
            )],
            "{source}"
        );
        assert_eq!(
            diagnostics[0].notes[0].1,
            "the closure is created before `E` is declared, and a call of it before then fails in JavaScript; declare `E` before the closure, or make it a `const enum`"
        );
    }
    // A `const enum` has no variable to initialize: its members are read
    // anywhere, in a closure or a nested function, which waits for
    // nothing.
    for source in [
        "function main(): number { const read = (): number => E.A; const enum E { A = 1 } return read(); }",
        "const read = (): number => E.A;\nconst enum E { A = 1 }\nfunction main(): number { return read(); }",
    ] {
        lowered(source);
    }
    let typed_ast = lowered(
        "function main(): number { function read(): number { return E.A; } const early = read(); const enum E { A = 1 } return early; }",
    );
    assert_eq!(
        shapes(&typed_ast, "main"),
        [
            "let read = empty",
            "read = body",
            "const early = value",
            "return"
        ]
    );
    // A read in the frame that declares the enum is no closure's: the
    // pin's error (TS2450) alone, which no suppression directive hides,
    // in a function and at the top level, after a closure too.
    for source in [
        "function main(): number {\n  // @ts-ignore\n  const a: number = E.A;\n  enum E { A = 1 }\n  return a;\n}",
        "// @ts-ignore\nconst a: number = E.A;\nenum E { A = 1 }\nfunction main(): number { return a; }",
        "function main(): number {\n  const f = (): number => 1;\n  // @ts-ignore\n  const a: number = E.A + f();\n  enum E { A = 1 }\n  return a;\n}",
    ] {
        assert_eq!(
            messages(source),
            ["Enum 'E' used before its declaration.", IGNORED],
            "{source}"
        );
    }
}

#[test]
fn a_variable_read_ahead_whose_declaration_the_lowering_refuses_is_one_error() {
    // Each declaration is refused where it is, for its syntax or its
    // type; the closure's read before it is no second error.
    for (source, expected) in [
        (
            // (A `var` is the syntax gate's error: row `var`, PRF-001.)
            "function main(): number { const g = (): number => v; var v = 1; return g(); }",
            "'var' declarations are excluded from this language profile.".to_string(),
        ),
        // (A documentation comment lowers since INT-118: its name is
        // declared with its doc, `lowering_docs`.)
        (
            "function main(): number {\n  const g = (): number => d;\n  /** One. */\n  const d = ({ get v(): number { return 1; } }).v;\n  return g();\n}",
            not_lowered("a `GetAccessor`"),
        ),
        (
            "function main(): number { const g = (): number => (typeof s === \"symbol\" ? 1 : 0); const s: symbol = Symbol(); return g(); }",
            not_lowered("the type `symbol`"),
        ),
        // A name of a pattern the lowering refuses for its syntax, with a
        // default too (an object literal's accessor as its computed key). (A `let` of no value
        // lowers since INT-022, a pattern since INT-057.)
        (
            "function main(): number { const g = (): number => p; const { [({ get v() { return \"p\"; } }).v as \"p\"]: p = 1 } = { p: 2 }; return g(); }",
            not_lowered("a `GetAccessor`"),
        ),
    ] {
        let found = messages(source);
        assert_eq!(
            found
                .iter()
                .filter(|message| message.starts_with("this compiler")
                    || message.ends_with(" this language profile."))
                .collect::<Vec<_>>(),
            [&expected],
            "{source}\n{found:#?}"
        );
    }
    // A `let` read ahead whose value is refused is declared as a `let`,
    // and a global `let` stays one the script may rebind.
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(
        "function main(): number { function g(): number { return x; } let x = ({ get v() { return 1; } }).v; return g(); }",
        FILE,
    );
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(
        shapes(&typed_ast, "main"),
        [
            "let g = empty",
            "g = body",
            "expression",
            "let x = value",
            "return"
        ]
    );
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(
        "const g = (): number => x;\nlet x = ({ get v() { return 1; } }).v;\nfunction main(): number { return g(); }",
        FILE,
    );
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(typed_ast.rebindable_globals.len(), 1);
    // Two declarations of the global (the pin's TS2451): one in the tree.
    let (typed_ast, _) = typecheck_to_typed_ast(
        "const g = (): number => x;\nconst x = ({ get v() { return 1; } }).v;\nconst x = ({ get v() { return 2; } }).v;\nfunction main(): number { return g(); }",
        FILE,
    );
    let globals: Vec<&str> = typed_ast
        .globals
        .iter()
        .map(|global| global.name.name.as_str())
        .collect();
    assert_eq!(globals, ["g", "x"]);
}

#[test]
fn a_read_before_the_declaration_in_its_own_frame_is_no_closures() {
    // The pin's error (TS2448) covers it, under a suppression directive
    // too (which hides nothing): no read of a local the frame has not
    // declared, and no refusal of the lowering's.
    let found = messages(
        "function main(): number {\n  // @ts-ignore\n  const a = b;\n  const b = 1;\n  return a;\n}",
    );
    assert_eq!(
        found,
        [
            "Block-scoped variable 'b' used before its declaration.",
            "Variable 'b' is used before being assigned.",
            IGNORED
        ]
    );
    // A write, likewise: of a local, and of a global (which a closure
    // would write through its guard).
    for source in [
        "function main(): number {\n  // @ts-ignore\n  b = 2;\n  let b = 1;\n  return b;\n}",
        "// @ts-ignore\nb = 2;\nlet b = 1;\nfunction main(): number {\n  return b;\n}",
    ] {
        let found = messages(source);
        assert_eq!(
            found,
            [
                "Block-scoped variable 'b' used before its declaration.",
                IGNORED
            ],
            "{source}"
        );
    }
}

#[test]
fn a_nested_function_reads_a_later_local_of_a_block_around_its_own() {
    // `f`, of the inner block, reads `late`, which the block around
    // declares after it: `f` is created when its own block starts, and
    // reads `late` by its name (CD-014, INT-040).
    let typed_ast = lowered(
        "function main(): number { let r = 0; { function f(): number { return late; } const pad = 1; r = pad; } const late = 2; return r + late; }",
    );
    assert_eq!(local_uses(&typed_ast, "late").len(), 2);
    let inner = body_of(&typed_ast, "main")
        .iter()
        .find_map(|id| match stmt(&typed_ast, *id) {
            TypedStmtKind::Block(statements) => Some(statements.clone()),
            _ => None,
        })
        .unwrap();
    let inner: Vec<String> = inner.iter().map(|id| shape(&typed_ast, *id)).collect();
    assert_eq!(
        inner,
        [
            "let f = empty",
            "f = body",
            "const pad = value",
            "r = value"
        ]
    );
}

#[test]
fn a_closure_in_a_function_of_two_type_parameters_of_one_name_lists_it_once() {
    // The pin's error (TS2300); the tree is whole.
    let found = messages(
        "function f<T, T>(x: number): () => number { return () => x; }\nfunction main(): number { return f(1)(); }",
    );
    assert!(
        found.iter().all(|message| !message.contains("internal")),
        "{found:#?}"
    );
    assert!(
        found
            .iter()
            .any(|message| message.contains("Duplicate identifier"))
    );
}

#[test]
fn many_closures_are_linear() {
    // Many functions of closures, and one block of many nested functions
    // that each wait for a local of their own.
    let mut source = String::new();
    for index in 0..2_000 {
        writeln!(
            source,
            "function f{index}(a: number): number {{ const g = (x: number): number => x + a; function h(y: number): number {{ return g(y) + a; }} const k = function (z: number): number {{ return h(z); }}; return k(a); }}"
        )
        .unwrap();
    }
    source.push_str("function main(): number {\n");
    for index in 0..2_000 {
        writeln!(
            source,
            "  function n{index}(): number {{ return v{index}; }}\n  const v{index} = {index};"
        )
        .unwrap();
    }
    source.push_str("  return n0();\n}\n");
    let started = std::time::Instant::now();
    let typed_ast = lowered(&source);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(typed_ast.nested_function_names.len(), 2_000 * 2);
    assert_eq!(typed_ast.closure_this.len(), 2_000);
}

#[test]
fn deep_closures_under_a_placeholder_meet_the_trees_bound() {
    // The search of a closure in a closure under a placeholder is bounded
    // as the walk is: a limit, no overflow.
    let depth = 1_100;
    let mut source = String::from("function main(): number { const v: string = 1 + ");
    for _ in 0..depth {
        source.push_str("(() => ");
    }
    source.push('1');
    for _ in 0..depth {
        source.push_str(")()");
    }
    source.push_str("; return 0; }\n");
    let is_limit = |source: &str| {
        let failure = common::check_script(source, FILE)
            .err()
            .and_then(|error| error.fatal);
        assert!(
            matches!(&failure, Some(submilli_front_end::compiler_error::CompilerFailure::Limit { message, .. })
                if message.contains("nesting exceeds the compiler limit")),
            "{failure:?}"
        );
    };
    is_limit(&source);
    // And the search of a closure the walk does not reach (an argument
    // of a call that matched no signature).
    let mut source = String::from(
        "function g<T>(a: T, b: T, c: (t: T) => T): T { return a; }\nfunction main(): number { g(\"\", 3, (x) => ",
    );
    for _ in 0..depth {
        source.push_str("(() => ");
    }
    source.push('1');
    for _ in 0..depth {
        source.push_str(")()");
    }
    source.push_str("); return 0; }\n");
    is_limit(&source);
    // Nested functions, each in the one before: three levels each (the
    // assignment, the closure, its block).
    let nested = |depth: usize| {
        let mut source = String::from("function main(): number { ");
        for index in 0..depth {
            write!(source, "function f{index}(): number {{ ").unwrap();
        }
        source.push_str("return 1; ");
        for index in (0..depth).rev() {
            write!(source, "}} return f{index}(); ").unwrap();
        }
        source.push_str("}\n");
        source
    };
    lowered(&nested(300));
    is_limit(&nested(400));
}

#[test]
fn what_a_refused_statement_kept_of_its_closures_is_discarded() {
    // The statement's second declarator is refused after its first made
    // a closure: the closure's entries in the side tables go with it, so
    // the one error is the refusal (no table names a closure that is not
    // in the tree).
    for source in [
        // `closure_this`.
        "function main(): number { const a = function (): number { return 1; }, bad = class {}; return 1; }",
        // `closure_names`.
        "function main(): number { const a = function me(): number { return 1; }, bad = class {}; return 1; }",
        "function main(): number { const a = (n: number): number => (n < 1 ? 0 : a(n - 1)), bad = class {}; return 1; }",
        // `nested_function_names` and `placeholder_closures`.
        "function main(): number { const g = (): number => { function f(): number { return 1; } return f(); }, bad = class {}; return 1; }",
    ] {
        let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
        let found: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(found, [not_lowered("a class expression")], "{source}");
        assert!(typed_ast.closure_this.is_empty(), "{source}");
        assert!(typed_ast.closure_names.is_empty(), "{source}");
        assert!(typed_ast.nested_function_names.is_empty(), "{source}");
        assert!(typed_ast.placeholder_closures.is_empty(), "{source}");
    }
}

#[test]
fn a_closure_leaves_the_frame_around_it_as_it_was() {
    // The loop around a closure is still one to `break`.
    lowered(
        "function main(): number { let n = 0; while (n < 3) { const f = (): number => 1; n = n + f(); if (n > 1) { break; } } return n; }",
    );
    // The top level after a closure is still no function: its `return`
    // is the pin's error, which no suppression directive hides.
    let found = messages(
        "const f = (): number => 1;\n// @ts-ignore\nreturn;\nfunction main(): number { return f(); }",
    );
    assert_eq!(
        found,
        [
            "A 'return' statement can only be used within a function body.",
            IGNORED
        ]
    );
    // A read before the declaration in the frame after a closure is
    // still the frame's, no closure's: the pin's errors alone.
    let found = messages(
        "function main(): number {\n  const f = (): number => 1;\n  // @ts-ignore\n  const a: number = b + f();\n  const b = 1;\n  return a;\n}",
    );
    assert_eq!(
        found,
        [
            "Block-scoped variable 'b' used before its declaration.",
            "Variable 'b' is used before being assigned.",
            IGNORED
        ]
    );
}

#[test]
fn a_nested_function_an_error_covers_is_searched_header_and_body() {
    // The parameter's type has the pin's error, which covers the
    // function; what the lowering would refuse in it is still reported.
    let found = messages(
        "function main(): number { function f(a: { s: keyof Missing }): number { class C {} return 1; } return 1; }",
    );
    assert_eq!(found.len(), 2, "{found:#?}");
    assert!(found[0].contains("Missing"), "{found:#?}");
    assert_eq!(
        found[1],
        not_lowered("the class `C` declared below the top level")
    );
}

#[test]
fn many_functions_that_read_later_locals_and_enums_are_linear() {
    // A `let` of many declarators, each read by a function of its own,
    // and a chain of functions that each name the next, the last reading
    // the last local: each is created when the block starts.
    let count = 16_000;
    let mut source = String::from("function main(): number {\n");
    for index in 0..count {
        writeln!(
            source,
            "  function n{index}(): number {{ return v{index}; }}"
        )
        .unwrap();
    }
    for index in 0..count {
        writeln!(
            source,
            "  function c{index}(): number {{ return c{}(); }}",
            index + 1
        )
        .unwrap();
    }
    writeln!(
        source,
        "  function c{count}(): number {{ return v{}; }}",
        count - 1
    )
    .unwrap();
    source.push_str("  let v0 = 0");
    for index in 1..count {
        write!(source, ", v{index} = {index}").unwrap();
    }
    source.push_str(";\n  return n0() + c0();\n}\n");
    let started = std::time::Instant::now();
    let typed_ast = lowered(&source);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(typed_ast.nested_function_names.len(), 2 * count + 1);
    let body = shapes(&typed_ast, "main");
    assert_eq!(body.len(), 2 * (2 * count + 1) + count + 1);
    assert!(assigned_at_start(&body));
    // Many enums, each read by a function of its own, and a chain of
    // functions that each name the next, the last reading the last enum:
    // the chain is created after the last enum, in declaration order.
    let count = 2_000;
    let mut source = String::from("function main(): number {\n");
    for index in 0..count {
        writeln!(
            source,
            "  function n{index}(): number {{ return E{index}.A; }}"
        )
        .unwrap();
    }
    for index in 0..count {
        writeln!(
            source,
            "  function c{index}(): number {{ return c{}(); }}",
            index + 1
        )
        .unwrap();
    }
    writeln!(
        source,
        "  function c{count}(): number {{ return E{}.A; }}",
        count - 1
    )
    .unwrap();
    for index in 0..count {
        writeln!(source, "  enum E{index} {{ A = {index} }}").unwrap();
    }
    source.push_str("  return n0() + c0();\n}\n");
    let started = std::time::Instant::now();
    let typed_ast = lowered(&source);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    let body = shapes(&typed_ast, "main");
    assert_eq!(body.len(), 2 * (2 * count + 1) + 1);
    assert_eq!(body[body.len() - 2], format!("c{count} = body"));
    assert_eq!(body[body.len() - 3], format!("c{} = body", count - 1));
}

#[test]
fn the_search_under_a_closure_leaves_the_search_after_it_as_it_was() {
    // Each declaration's value has the checker's error (TS2322) and is
    // searched for what the lowering would refuse. The closure in the
    // first is searched without a walk; the second's refusal, found by a
    // walk, is still reported.
    let found = messages(
        "function main(): number { const a: string = 1 + ((): number => { return missing; })(); const b: string = 2 + [\"ab\".charAt].length; return 0; }",
    );
    assert_eq!(found.len(), 4, "{found:#?}");
    assert_eq!(
        found[3],
        not_lowered("the method `\"ab\".charAt` read as a value")
    );
}

#[test]
fn a_call_of_a_variable_a_closure_reads_ahead_is_by_the_variables_type() {
    // `S` and `T` hold an interface with a call signature (`String`):
    // a closure and a nested function call each before its declaration
    // is lowered, by the type the variable is declared with.
    lowered(
        "const f = (): string => S(1);\nconst S = String;\nfunction main(): number { function g(): string { return T(2); } const T = String; return f().length + g().length; }",
    );
}

#[test]
fn a_let_of_the_top_level_after_a_block_is_no_local() {
    // The block is left: a `let` that is the body of a statement of the
    // top level is no local of a block, and a global is declared by a
    // statement of the top level only: the pin's error, which no
    // suppression directive hides, and no refusal.
    let found =
        messages("{ }\n// @ts-ignore\nif (true) let x = 1;\nfunction main(): number { return 0; }");
    assert_eq!(
        found,
        [
            "'let' declarations can only be declared inside a block.",
            IGNORED
        ]
    );
}

#[test]
fn a_call_of_a_variable_whose_closure_has_the_checkers_error_adds_none() {
    // The parameters are implicitly `any` (TS7006): the variable holds a
    // placeholder, and that error covers each call of it (INT-026).
    let found = messages(
        "function main(): number { const add = (a, b) => a + b; const r: number = add(1, 2); add(3, 4); return r; }",
    );
    assert_eq!(
        found,
        [
            "Parameter 'a' implicitly has an 'any' type.",
            "Parameter 'b' implicitly has an 'any' type."
        ]
    );
}

#[test]
fn an_empty_statement_runs_nothing() {
    // After a block, after a nested function, alone, as a loop's body,
    // and at the top level.
    let typed_ast = lowered(
        ";\nlet g = 0;;\nfunction main(): number { let n = 0; if (n === 0) { n = 1; }; function f(): number { return 1; }; ; while (n > 5) ; return n + f() + g; }",
    );
    let kinds: Vec<&str> = body_of(&typed_ast, "main")
        .iter()
        .map(|id| match stmt(&typed_ast, *id) {
            TypedStmtKind::Let { .. } => "let",
            TypedStmtKind::AssignLocal { .. } => "assign",
            TypedStmtKind::If { .. } => "if",
            TypedStmtKind::While { .. } => "while",
            TypedStmtKind::Return(_) => "return",
            _ => "other",
        })
        .collect();
    assert_eq!(kinds, ["let", "assign", "let", "if", "while", "return"]);
    // The loop's body is an empty block.
    let TypedStmtKind::While { body, .. } = stmt(&typed_ast, body_of(&typed_ast, "main")[4]) else {
        panic!()
    };
    assert!(
        matches!(stmt(&typed_ast, *body), TypedStmtKind::Block(statements) if statements.is_empty())
    );
    // The top level's `;` are no statements: only the global's.
    assert_eq!(typed_ast.top_level_statements.len(), 1);
    // One in a statement an error covers is no refusal either.
    assert_eq!(
        messages(
            "function main(): number { function f(a: { s: keyof Missing }): number { ; return 1; } return 1; }"
        ),
        ["Cannot find name 'Missing'."]
    );
}

/// The diagnostics of `source` as (start, end, message).
fn located(source: &str) -> Vec<(u64, u64, String)> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    diagnostics
        .into_iter()
        .map(|d| (u64::from(d.span.start), u64::from(d.span.end), d.message))
        .collect()
}

fn offset(source: &str, needle: &str) -> u64 {
    u64::try_from(source.find(needle).unwrap()).unwrap()
}

#[test]
fn a_documentation_comment_before_a_closure_is_no_refusal() {
    // A nested function's is its declaration's (INT-007, D-446); an arrow
    // function or a function expression has none.
    lowered(
        "function main(): number { const h = /** d */ (): number => 1; const k = [/** e */ function (): number { return 2; }]; return h() + k[0](); }",
    );
}

#[test]
fn a_closures_type_outside_the_subset_is_refused_at_what_writes_it() {
    // A result of no annotation: at a nested function's name, and at the
    // whole function expression.
    let source = "function main(): number { function f() { return f; } const g = function named() { return named; }; return 0; }";
    let found = located(source);
    let name = offset(source, "f() {");
    let expression = offset(source, "function named");
    assert_eq!(
        found
            .iter()
            .map(|(start, end, _)| (*start, *end))
            .collect::<Vec<_>>(),
        [(name, name + 1), (expression, offset(source, "; return 0"))],
        "{found:#?}"
    );
    // A parameter's type: at its annotation.
    let source = "function main(): number { const f = (a: symbol, b: number): number => 1; function g(a: number, b: symbol): number { return 1; } return 0; }";
    let found = located(source);
    let first = offset(source, "symbol");
    let second = u64::try_from(source.rfind("symbol").unwrap()).unwrap();
    assert_eq!(
        found,
        [
            (first, first + 6, not_lowered("the type `symbol`")),
            (second, second + 6, not_lowered("the type `symbol`"))
        ]
    );
}

#[test]
fn a_read_before_the_declaration_in_a_closures_own_frame_is_no_closures() {
    // The frame is the closure's: the pin's errors (TS2448, TS2454),
    // which no suppression directive hides, and no use from a closure
    // created before the declaration.
    let found = messages(
        "function main(): number { const f = (): number => {\n // @ts-ignore\n const a = b; const b = 1; return a; }; return f(); }",
    );
    assert_eq!(
        found,
        [
            "Block-scoped variable 'b' used before its declaration.",
            "Variable 'b' is used before being assigned.",
            IGNORED
        ]
    );
}

#[test]
fn a_global_read_ahead_whose_declaration_is_refused_is_declared_whole() {
    // Its type's shapes are the tree's (no internal failure). The cast is
    // to `never`, which any value may be cast to: one to `any` would be
    // row `any-ban`'s error (PRF-015), no refusal.
    let found = messages(
        "const c = (): number | string => g(1);\nlet g: ((a: number) => number) | ((a: number) => string) = new (class {})() as never;\nfunction main(): number { return 0; }",
    );
    assert!(
        !found.is_empty()
            && found
                .iter()
                .all(|message| message.starts_with("this compiler cannot lower")),
        "{found:#?}"
    );
    // A `const` is none the script may rebind; a `let` is.
    let (typed_ast, _) = typecheck_to_typed_ast(
        "const f = (): number => g + h;\nconst g: number = new (class {})() as never;\nlet h: number = new (class {})() as never;\nfunction main(): number { return f(); }",
        FILE,
    );
    let rebindable: Vec<&str> = typed_ast
        .rebindable_globals
        .values()
        .map(String::as_str)
        .collect();
    assert_eq!(rebindable, ["h"]);
    // The global is assigned its placeholder where its declaration is.
    let assigned: Vec<&str> = typed_ast
        .top_level_statements
        .iter()
        .filter_map(|id| match stmt(&typed_ast, *id) {
            TypedStmtKind::AssignGlobal { ident, .. } => Some(ident.name.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(assigned, ["f", "g", "h"]);
}

#[test]
fn the_search_under_many_closures_leaves_the_trees_height_as_it_was() {
    // Each declaration's value has the checker's error (TS2322) and is
    // searched: the search of one closure ends before the next.
    let mut source = String::from("function main(): number {\n");
    for index in 0..1_100 {
        writeln!(source, "  const k{index}: number = () => 1;").unwrap();
    }
    source.push_str("  return 0;\n}\n");
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    assert_eq!(diagnostics.len(), 1_100);
    assert!(
        diagnostics.iter().all(|d| d
            .message
            .starts_with("Type '() => number' is not assignable")),
        "{:#?}",
        diagnostics.last()
    );
    assert_eq!(typed_ast.functions.len(), 1);
}

#[test]
fn a_call_of_a_value_is_by_the_type_typescript_reads_it_as() {
    // An alias's label is the function type it names.
    lowered(
        "type F = (n: number) => number;\nfunction main(): number { const fs: F[] = [(n: number): number => n]; return fs[0](1); }",
    );
    // Type arguments to a function of none are the pin's error
    // (TS2558), which no suppression directive hides; it covers the call.
    let found = messages(
        "function main(): number { const fs: ((n: number) => number)[] = [(n: number): number => n];\n // @ts-ignore\n const c = fs[0]<number>(1); return c; }",
    );
    assert_eq!(found, ["Expected 0 type arguments, but got 1.", IGNORED]);
}

#[test]
fn a_closure_argument_of_a_failed_call_or_new_is_searched_for_its_syntax_only() {
    // In parentheses too, and as an argument of `new`: the checker typed
    // the closure's body by the failure's candidate, so no read in it is
    // reported.
    for source in [
        "function g<T>(a: T, b: T, c: (t: T) => T): T { return a; }\nfunction main(): number { g(\"\", 3, ((a) => a)); return 0; }",
        "class Box<T> { constructor(a: T, b: T, c: (t: T) => T) {} }\nfunction main(): number { new Box(\"\", 3, (a) => a); return 0; }",
    ] {
        let found = messages(source);
        assert!(
            found
                .iter()
                .all(|message| !message.contains("the narrowing of")),
            "{source}\n{found:#?}"
        );
        assert!(!found.is_empty(), "{source}");
    }
}

/// The lowering's own diagnostics of `source`.
fn refusals(source: &str) -> Vec<String> {
    messages(source)
        .into_iter()
        .filter(|message| message.starts_with("this compiler cannot lower"))
        .collect()
}

#[test]
fn a_pattern_with_a_hole_and_a_statement_that_declares_nothing_are_no_failure() {
    // An omitted element of a pattern has no name to note (and reads
    // nothing, INT-057).
    assert_eq!(
        messages("function main(xs: number[]): number { const [, a] = xs; return 0; }"),
        Vec::<String>::new()
    );
    // A refused statement of the top level that is no `let` or `const`,
    // after a closure read a global ahead, declares none.
    let found = messages(
        "const f = (): number => x;\n({ get v() { return 1; } }).v;\nconst x = 1;\nfunction main(): number { return f(); }",
    );
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(refusals("const f = (): number => x;\n({ get v() { return 1; } }).v;\nconst x = 1;\nfunction main(): number { return f(); }").len(), 1);
}

#[test]
fn a_nested_function_waits_for_the_last_of_what_it_needs_by_its_place() {
    // `h` names `f` and `g`: it waits for `Two`, the later enum, so its
    // use between the two is refused.
    assert_eq!(
        messages(
            "function main(): number { function f(): number { return One.A; } function g(): number { return Two.A; } function h(): number { return f() + g(); } enum One { A = 1 } const b: number = h(); enum Two { A = 2 } return b; }"
        ),
        [not_lowered(
            "a use of `h` before `Two`, which it needs, is declared"
        )]
    );
    // `f` reads `x` and, after it, the enum `E`: it waits for `E`.
    assert_eq!(
        messages(
            "function main(): number { function f(): number { return x + E.A; } const x = 1; const r = f(); enum E { A = 2 } return r; }"
        ),
        [not_lowered(
            "a use of `f` before `E`, which it needs, is declared"
        )]
    );
    // `f` reads `E` and a local declared after it: it waits for `E`
    // alone, and reads the local by its name.
    let typed_ast = lowered(
        "function main(): number { function f(): number { return E.A + x; } enum E { A = 2 } const r = f(); const x = 1; return r + x; }",
    );
    assert_eq!(
        shapes(&typed_ast, "main"),
        [
            "let f = empty",
            "f = body",
            "const r = value",
            "const x = value",
            "return"
        ]
    );
}

#[test]
fn a_refusal_of_a_closures_type_is_at_the_part_that_has_it() {
    // A parameter of no annotation: at the parameter.
    let source = "declare const s: symbol;\nfunction main(): number { return ((x) => 1)(s); }";
    let at = offset(source, "x) =>");
    assert!(
        located(source).contains(&(at, at + 1, not_lowered("the type `symbol`"))),
        "{:#?}",
        located(source)
    );
    // A nested function's own type (one with a property): O-84's rule
    // reports the write (PRF-013), which covers the refusal at the name.
    let source = "function main(): number { function isS(x: unknown): number { return 1; } isS.extra = 2; return 0; }";
    let at = offset(source, "isS.extra");
    let found = located(source);
    assert_eq!(
        found
            .iter()
            .map(|(start, end, _)| (*start, *end))
            .collect::<Vec<_>>(),
        [(at, at + 9)],
        "{found:#?}"
    );
}

#[test]
fn a_closure_in_parentheses_reads_a_later_local_by_its_name() {
    // A `let` closure that calls itself and a `const` closure that calls a
    // nested function, each in parentheses (CD-014).
    for (source, name) in [
        (
            "function main(): number { let k = ((n: number): number => n ? k(n - 1) : 0); return k(2); }",
            "k",
        ),
        (
            "function main(): number { function f(): number { return v(); } const v = ((): number => f()); return f(); }",
            "v",
        ),
    ] {
        let typed_ast = lowered(source);
        assert!(!local_uses(&typed_ast, name).is_empty(), "{source}");
    }
}

#[test]
fn the_nodes_the_lowering_makes_for_closures_are_at_their_source() {
    let span_of = |source: &str, text: &str| {
        let start = offset(source, text);
        (start, start + u64::try_from(text.len()).unwrap())
    };
    let stmt_span = |typed_ast: &TypedAst, id: StmtId| {
        let span = typed_ast.try_stmt(id).unwrap().span;
        (u64::from(span.start), u64::from(span.end))
    };
    let expr_span = |typed_ast: &TypedAst, id: ExprId| {
        let span = expr(typed_ast, id).span;
        (u64::from(span.start), u64::from(span.end))
    };
    // A nested function's binding and its placeholder are at its name;
    // its closure and the closure's assignment at its declaration.
    let source =
        "function main(): number { const a = 1; function h(): number { return a; } return h(); }";
    let typed_ast = lowered(source);
    let name = {
        let start = offset(source, "h(): number");
        (start, start + 1)
    };
    let declaration = span_of(source, "function h(): number { return a; }");
    for id in body_of(&typed_ast, "main") {
        match stmt(&typed_ast, *id) {
            TypedStmtKind::Let {
                name: ident, value, ..
            } if ident.name == "h" => {
                assert_eq!(stmt_span(&typed_ast, *id), name);
                assert_eq!(expr_span(&typed_ast, *value), name);
                // The placeholder's empty body too.
                let TypedExprKind::Closure {
                    body: ClosureBody::Block(body),
                    ..
                } = &expr(&typed_ast, *value).kind
                else {
                    panic!()
                };
                assert_eq!(stmt_span(&typed_ast, *body), name);
            }
            TypedStmtKind::AssignLocal { ident, value, .. } if ident.name == "h" => {
                assert_eq!(stmt_span(&typed_ast, *id), declaration);
                assert_eq!(expr_span(&typed_ast, *value), declaration);
            }
            _ => {}
        }
    }
    assert_eq!(typed_ast.nested_function_names.len(), 1);
    // The placeholder has the function's parameters, each at its name.
    let source = "function main(): number {\n  function g(a: number, b: string): number { return a; }\n  return g(1, \"x\");\n}";
    let typed_ast = lowered(source);
    let placeholder = *typed_ast.placeholder_closures.iter().next().unwrap();
    let TypedExprKind::Closure { params, .. } = &expr(&typed_ast, placeholder).kind else {
        panic!()
    };
    let named: Vec<(&str, u64)> = params
        .iter()
        .map(|param| (param.name.name.as_str(), u64::from(param.name.span.start)))
        .collect();
    assert_eq!(
        named,
        [
            ("a", offset(source, "a: number")),
            ("b", offset(source, "b: string"))
        ]
    );
    // A local read ahead whose statement is refused is declared at its
    // declarator.
    let source = "function main(): number { function f(): number { return a + b; } const a = 1, b: number = Math.abs?.(1); return f() + a; }";
    let (typed_ast, _) = typecheck_to_typed_ast(source, FILE);
    let declared: Vec<(String, (u64, u64))> = body_of(&typed_ast, "main")
        .iter()
        .filter_map(|id| match stmt(&typed_ast, *id) {
            TypedStmtKind::Const { name, .. } => {
                Some((name.name.clone(), stmt_span(&typed_ast, *id)))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        declared,
        [
            ("a".to_string(), span_of(source, "a = 1")),
            (
                "b".to_string(),
                span_of(source, "b: number = Math.abs?.(1)")
            )
        ]
    );
    // A global read ahead, likewise, and a `let` is one.
    let source = "const f = (): number => x;\nlet x: number = Math.abs?.(1);\nfunction main(): number { return f(); }";
    let (typed_ast, _) = typecheck_to_typed_ast(source, FILE);
    let assigned: Vec<(u64, u64)> = typed_ast
        .top_level_statements
        .iter()
        .filter(|id| matches!(stmt(&typed_ast, **id), TypedStmtKind::AssignGlobal { ident, .. } if ident.name == "x"))
        .map(|id| stmt_span(&typed_ast, *id))
        .collect();
    assert_eq!(assigned, [span_of(source, "x: number = Math.abs?.(1)")]);
    let global = typed_ast
        .globals
        .iter()
        .find(|global| global.name.name == "x")
        .unwrap();
    assert_eq!(global.kind, submilli_front_end::typed_ast::GlobalKind::Let);
}

#[test]
fn the_search_of_a_covered_functions_header_reports_what_the_walk_would_first() {
    // The parameter's type has the pin's error, which covers `f`; each
    // function in its body is searched as the walk refuses it: the first
    // refusal of its header, and none for a documentation comment.
    for (body, expected) in [
        (
            "const k = [/** e */ function (): number { return 2; }];",
            vec![],
        ),
        (
            "const k = async function* () {};",
            vec![not_lowered("an `AsyncKeyword`")],
        ),
        (
            "const k = function* <T>() {};",
            vec![not_lowered("an `AsteriskToken`")],
        ),
        // (A generic closure lowers since INT-038.)
        ("const k = <T,>(b?: number) => 1;", vec![]),
        (
            "function g(b?: number): void; function g(): void {}",
            vec![not_lowered("a `FunctionDeclaration`")],
        ),
        // (A documentation comment lowers since INT-118.)
        ("/** d */ function g(b?: number): void {}", vec![]),
    ] {
        let source = format!(
            "function main(): number {{ function f(a: {{ s: keyof Missing }}): number {{ {body} return 1; }} return 0; }}"
        );
        assert_eq!(refusals(&source), expected, "{source}");
    }
}

#[test]
fn a_recursive_const_annotated_with_an_alias_binds_its_name() {
    // TypeScript reads the alias as the function type it names.
    let typed_ast = lowered(
        "type Fn = (n: number) => number;\nfunction main(): number { const f: Fn = (n: number): number => (n ? f(n - 1) : 0); return f(3); }",
    );
    let names: Vec<&str> = typed_ast
        .closure_names
        .values()
        .map(|name| name.name.as_str())
        .collect();
    assert_eq!(names, ["f"]);
}

/// The text of `source` each of its diagnostics is at, with the message.
fn at_text(source: &str) -> Vec<(String, String)> {
    located(source)
        .into_iter()
        .map(|(start, end, message)| {
            let start = usize::try_from(start).unwrap();
            let end = usize::try_from(end).unwrap();
            (source[start..end].to_string(), message)
        })
        .collect()
}

#[test]
fn a_type_and_a_variable_of_one_name_keep_the_variable_pending() {
    // An interface or an alias and a `let` or `const` of one name are one
    // symbol: the type's declaration does not declare the variable, which
    // a closure before it still reads by its name, a global or a local
    // (CD-014).
    for source in [
        "interface Config { n: number }\nconst read = (): number => Config.n;\nconst Config = { n: 1 };\nfunction main(): number { return read(); }",
        "type Status = \"on\" | \"off\";\nconst first = (): Status => Status.initial;\nconst Status: { initial: Status } = { initial: \"on\" };\nfunction main(): string { return first(); }",
        "interface Counter { n: number }\nconst bump = (): void => { Counter = { n: Counter.n + 1 }; };\nlet Counter: Counter = { n: 1 };\nbump();\nfunction main(): number { return Counter.n; }",
    ] {
        lowered(source);
    }
    let typed_ast = lowered(
        "function main(): number { interface Box { n: number } const get = (): number => Box.n; const Box = { n: 4 }; return get(); }",
    );
    assert_eq!(local_uses(&typed_ast, "Box").len(), 1);
}

#[test]
fn a_let_that_is_a_statements_body_is_no_local() {
    // The pin's error (TS1156): no block declares it, so it is left out
    // with its reads, in a function, a closure and a block of the top
    // level, and a closure it holds with it.
    for source in [
        "function main(): number { while (true) const late = 2; return late; }",
        "{ while (true) const late = 2; late; }\nfunction main(): number { return 0; }",
        "function main(): number { const f = (): number => { while (true) const late = 2; return late; }; return f(); }",
        "function main(): number { while (true) const f = (): number => 1; return f(); }",
    ] {
        // A statement after a loop that never ends is TypeScript's
        // unreachable code too (TS7027, INT-008), not counted here.
        let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
        let found: Vec<&str> = diagnostics
            .iter()
            .map(|d| d.message.as_str())
            .filter(|message| *message != "Unreachable code detected.")
            .collect();
        assert_eq!(
            found,
            ["'const' declarations can only be declared inside a block."],
            "{source}"
        );
        assert_eq!(typed_ast.functions.len(), 1, "{source}");
        assert!(typed_ast.closure_this.is_empty() && typed_ast.closure_names.is_empty());
    }
}

#[test]
fn a_function_expressions_name_is_kept_whether_its_body_reads_it_or_not() {
    let source =
        "function main(): number { const g = function f(): number { return 1; }; return g(); }";
    let typed_ast = lowered(source);
    let names: Vec<&str> = typed_ast
        .closure_names
        .values()
        .map(|name| name.name.as_str())
        .collect();
    assert_eq!(names, ["f"]);
    // The closure is at the whole function expression.
    let (_, closure) = closures(&typed_ast)[0];
    let text = "function f(): number { return 1; }";
    assert_eq!(
        (u64::from(closure.span.start), u64::from(closure.span.end)),
        (
            offset(source, text),
            offset(source, text) + u64::try_from(text.len()).unwrap()
        )
    );
}

#[test]
fn an_enum_read_in_the_frame_of_a_closure_that_declares_it_is_no_closures() {
    // The frame is the closure's own: the pin's error (TS2450), which no
    // suppression directive hides, and no refusal of a closure's read.
    assert_eq!(
        messages(
            "function main(): number { const f = (): number => {\n // @ts-ignore\n const a: number = E.A; enum E { A = 1 } return a; }; return f(); }",
        ),
        ["Enum 'E' used before its declaration.", IGNORED]
    );
}

#[test]
fn a_functions_use_in_the_value_of_a_local_it_reads_is_of_the_function() {
    // The call runs before `x` is declared: the back end's `ReferenceError`
    // (parity 400), no refusal.
    let typed_ast = lowered(
        "function main(): number { function f(): number { return x; } let x: number = f(); return x; }",
    );
    assert_eq!(
        shapes(&typed_ast, "main"),
        ["let f = empty", "f = body", "let x = value", "return"]
    );
}

#[test]
fn a_read_the_checker_typed_by_a_failed_calls_candidate_is_the_calls_error() {
    // The failed call's error (TS2345) stands under a suppression
    // directive (which hides nothing) and covers the closure whose
    // parameter has no declared type recorded: no refusal of its read,
    // no failure of the tree.
    let found = messages(
        "function g<T>(a: T, b: T, c: (t: T) => T): T { return a; }\nfunction main(): number {\n  // @ts-ignore\n  g(\"\", 3, (x) => x);\n  return nope;\n}",
    );
    assert_eq!(
        found,
        [
            "Argument of type '3' is not assignable to parameter of type '\"\"'.",
            "Cannot find name 'nope'.",
            IGNORED
        ]
    );
}

#[test]
fn each_refusal_of_closures_is_at_the_construct_it_names() {
    let covered = |body: &str| {
        format!(
            "function main(): number {{ function f(a: {{ s: keyof Missing }}): number {{ {body} return 1; }} return 0; }}"
        )
    };
    for (source, text, construct) in [
        // An enum's member read in a closure before the enum: the read.
        (
            "const f = (): number => E.A; enum E { A = 1 } function main(): number { return f(); }".to_string(),
            "E.A",
            "the enum member `E.A` read in a closure before the enum is declared",
        ),
        // A waiting function's name: at the name.
        (
            "function main(): number { function f(): number { return E.A; } const y = f() + 1; enum E { A = 1 } return y; }".to_string(),
            "f",
            "a use of `f` before `E`, which it needs, is declared",
        ),
        // The search of a covered function: the modifier, the `*`, the
        // parameter.
        (
            covered("const k = async function () {};"),
            "async",
            "an `AsyncKeyword`",
        ),
        (
            covered("const k = function* () {};"),
            "*",
            "an `AsteriskToken`",
        ),
        (
            covered("const k = ({ [({ get v() { return \"b\"; } }).v as \"b\"]: b }: { b: number }) => 1;"),
            "get v() { return \"b\"; }",
            "a `GetAccessor`",
        ),
    ] {
        let found = at_text(&source);
        assert!(
            found.contains(&(text.to_string(), not_lowered(construct))),
            "{source}\n{found:#?}"
        );
    }
    // A closure whose own type is more than its signature (a property,
    // O-84): the rule's error at the write (PRF-013), which covers the
    // lowering's refusal of the closure.
    let source = "function main(): number { const g = (): number => 1; g.x = 1; return 1; }";
    assert_eq!(
        at_text(source),
        [(
            "g.x".to_string(),
            "Properties on functions are excluded from this language profile.".to_string()
        )]
    );
}

#[test]
fn what_stands_for_a_variable_read_ahead_is_at_its_declarator() {
    let span_of = |source: &str, text: &str| {
        let start = offset(source, text);
        (start, start + u64::try_from(text.len()).unwrap())
    };
    let value_span = |typed_ast: &TypedAst, value: ExprId| {
        let span = expr(typed_ast, value).span;
        (u64::from(span.start), u64::from(span.end))
    };
    // A local: its `let`'s placeholder value.
    let source = "function main(): number { function f(): number { return g; } let g = 1, h = ({ get v() { return 1; } }).v; return f(); }";
    let (typed_ast, _) = typecheck_to_typed_ast(source, FILE);
    let values: Vec<(u64, u64)> = body_of(&typed_ast, "main")
        .iter()
        .filter_map(|id| match stmt(&typed_ast, *id) {
            TypedStmtKind::Let { name, value, .. } if name.name == "g" => {
                Some(value_span(&typed_ast, *value))
            }
            _ => None,
        })
        .collect();
    assert_eq!(values, [span_of(source, "g = 1")]);
    // A global: its assignment's.
    let source = "const f = (): number => g; let g = 1, h = ({ get v() { return 1; } }).v; function main(): number { return f(); }";
    let (typed_ast, _) = typecheck_to_typed_ast(source, FILE);
    let values: Vec<(u64, u64)> = typed_ast
        .top_level_statements
        .iter()
        .filter_map(|id| match stmt(&typed_ast, *id) {
            TypedStmtKind::AssignGlobal { ident, value, .. } if ident.name == "g" => {
                Some(value_span(&typed_ast, *value))
            }
            _ => None,
        })
        .collect();
    assert_eq!(values, [span_of(source, "g = 1")]);
}

#[test]
fn closures_and_variables_read_ahead_stand_in_the_order_of_their_declarations() {
    // The closures that wait for nothing.
    let typed_ast = lowered(
        "function main(): number { function a(): number { return 1; } function b(): number { return 2; } return a() + b(); }",
    );
    assert_eq!(
        shapes(&typed_ast, "main"),
        [
            "let a = empty",
            "let b = empty",
            "a = body",
            "b = body",
            "return"
        ]
    );
    // The closures of functions that read a refused statement's
    // declarators.
    let (typed_ast, _) = typecheck_to_typed_ast(
        "function main(): number { function f(): number { return a; } function g(): number { return b; } let a = 1, b = 2, c = ({ get v() { return 1; } }).v; return f() + g(); }",
        FILE,
    );
    let assigned: Vec<String> = shapes(&typed_ast, "main")
        .into_iter()
        .filter(|shape| shape.ends_with("= body"))
        .collect();
    assert_eq!(assigned, ["f = body", "g = body"]);
    // The globals read ahead of a refused statement.
    let (typed_ast, _) = typecheck_to_typed_ast(
        "const f = (): number => g + k; let g = 1, k = 2, h = ({ get v() { return 1; } }).v; function main(): number { return f(); }",
        FILE,
    );
    let globals: Vec<&str> = typed_ast
        .globals
        .iter()
        .map(|global| global.name.name.as_str())
        .collect();
    assert_eq!(globals, ["f", "g", "k"]);
    let assigned: Vec<&str> = typed_ast
        .top_level_statements
        .iter()
        .filter_map(|id| match stmt(&typed_ast, *id) {
            TypedStmtKind::AssignGlobal { ident, .. } => Some(ident.name.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(assigned, ["f", "g", "k"]);
}

#[test]
fn a_limit_a_closure_meets_is_reported_where_it_is_met() {
    let limit = |source: &str, message: &str| -> Vec<(u64, u64)> {
        located(source)
            .into_iter()
            .filter(|(_, _, found)| found.contains(message))
            .map(|(start, end, _)| (start, end))
            .collect()
    };
    let types = "type nesting exceeds the compiler limit";
    let height = "lowered expression nesting exceeds the compiler limit";
    let deep = "[]".repeat(511);
    // A closure's own type: at the closure, and at a nested function's
    // name.
    let source = format!(
        "function main(): number {{ const g = (x: number{deep}): number => 1; return 1; }}"
    );
    let start = offset(&source, "(x: number");
    assert_eq!(
        limit(&source, types),
        [(start, offset(&source, "; return 1; }"))],
        "an arrow function"
    );
    let source = format!(
        "function main(): number {{ function g(x: number{deep}): number {{ return 1; }} return 1; }}"
    );
    let start = offset(&source, "g(x: number");
    assert_eq!(
        limit(&source, types),
        [(start, start + 1)],
        "a nested function"
    );
    // A variable read ahead: at the read.
    let deep = "[]".repeat(512);
    let source = format!(
        "const g = (): number => x.length;\nlet x: number{deep} = [];\nfunction main(): number {{ return 1; }}"
    );
    let start = offset(&source, "x.length");
    assert_eq!(limit(&source, types), [(start, start + 1)], "a global");
    let source = format!(
        "function main(): number {{ function g(): number {{ return x.length; }} let x: number{deep} = []; return 1; }}"
    );
    let start = offset(&source, "x.length");
    assert_eq!(limit(&source, types), [(start, start + 1)], "a local");
    // The tree's height: at a closure's body, at a nested function, and
    // at a closure searched under a placeholder.
    let around = |count: usize, inner: &str| {
        format!(
            "function id(n: number): number {{ return n; }}\nfunction main(): number {{{}{inner}{} return 1; }}",
            "{".repeat(count),
            "}".repeat(count)
        )
    };
    let source = around(1021, " const f = (): number => { return 1; }; ");
    let start = offset(&source, "{ return 1; };");
    assert_eq!(limit(&source, height), [(start, start)], "a closure's body");
    let source = around(1022, " function g(): number { return 1; } ");
    let start = offset(&source, "function g");
    assert_eq!(
        limit(&source, height),
        [(start, start)],
        "a nested function"
    );
    let source = around(
        1022,
        " const v = id((): number => { return ({ get v() { return 1; } }).v; }, 2); ",
    );
    let start = offset(
        &source,
        "(): number => { return ({ get v() { return 1; } }).v",
    );
    assert_eq!(
        limit(&source, height),
        [(start, start)],
        "a searched closure"
    );
}

#[test]
fn a_function_of_an_inner_block_waits_with_the_functions_of_its_own_block() {
    // `b` names `d`, both of `a`'s block: `b` waits for the enum `Y` with
    // `d`, while `a`, of the block around, is being lowered.
    let typed_ast = lowered(
        "function main(): number { function a(): number { function b(): number { return d(); } function d(): number { return Y.A; } const y = 1; enum Y { A = 1 } return b() + y; } return a(); }",
    );
    let inner = body_of(&typed_ast, "main")
        .iter()
        .find_map(|id| match stmt(&typed_ast, *id) {
            TypedStmtKind::AssignLocal { ident, value, .. } if ident.name == "a" => {
                match &expr(&typed_ast, *value).kind {
                    TypedExprKind::Closure {
                        body: ClosureBody::Block(body),
                        ..
                    } => match stmt(&typed_ast, *body) {
                        TypedStmtKind::Block(statements) => Some(statements.clone()),
                        _ => None,
                    },
                    _ => None,
                }
            }
            _ => None,
        })
        .unwrap();
    let shapes: Vec<String> = inner.iter().map(|id| shape(&typed_ast, *id)).collect();
    assert_eq!(
        shapes,
        [
            "let b = empty",
            "let d = empty",
            "const y = value",
            "b = body",
            "d = body",
            "return"
        ]
    );
}

#[test]
fn a_closure_argument_of_a_call_that_matched_is_walked() {
    // The call matched its signature (the errors are its operands'): what
    // the walk of the closure refuses is still reported, a method read off
    // a value whose value is more than tested (INT-052).
    let found = messages(
        "function apply2(n: number, f: () => number): number { return f() + n; }\nfunction main(): number {\n  const v: number = wrong2 + apply2(wrong, (): number => [\"ab\".charAt].length);\n  return v;\n}",
    );
    assert!(
        found.contains(&not_lowered("the method `\"ab\".charAt` read as a value")),
        "{found:#?}"
    );
}

#[test]
fn a_call_the_checkers_error_covers_is_searched_for_what_it_holds() {
    // The variable holds a placeholder (TS7006): its call is covered,
    // and what the lowering would refuse in the call is still reported.
    assert_eq!(
        messages(
            "function main(): number {\n  const h = (a) => a;\n  h(({ get v() { return 1; } }).v);\n  return 0;\n}"
        ),
        [
            "Parameter 'a' implicitly has an 'any' type.".to_string(),
            not_lowered("a `GetAccessor`")
        ]
    );
}

#[test]
fn a_closures_read_before_a_statement_body_declaration_is_that_errors() {
    // The declaration is refused where it is (the pin's TS1156): a read
    // of it from a closure or a nested function created before is no
    // error of its own, in a function and at the top level.
    for source in [
        "function main(): number {\n  const g = (): number => x;\n  while (false) const x = 1;\n  return g();\n}",
        "function main(): number {\n  function h(): number { return z; }\n  if (true) const z = 1;\n  return h();\n}",
        "const tg = (): number => tx;\nif (true) const tx = 1;\nfunction main(): number { return tg(); }",
        "function main(): number {\n  const g = (): number => x + y;\n  if (true) if (true) const x = 1; else const y = 2;\n  return g();\n}",
        // The `else` alone (a refused `x` would end the walk before `y`).
        "function main(): number {\n  const g = (): number => y;\n  if (true) if (true) const x = 1; else const y = 2;\n  return g();\n}",
    ] {
        // A statement of a loop that never runs, or after one that never
        // ends, is TypeScript's unreachable code too (TS7027, INT-008).
        let found = messages(source);
        assert!(
            found.iter().all(|message| message
                == "'const' declarations can only be declared inside a block."
                || message == "Unreachable code detected."),
            "{source}\n{found:#?}"
        );
        assert!(!found.is_empty(), "{source}");
    }
    // The body of each statement that has one and is no scope of its
    // own, whatever the lowering makes of the statement itself.
    // The `return` after a loop that never ends is TypeScript's
    // unreachable code (TS7027, INT-008), not counted here.
    let read_before = |statement: &str| {
        let source = format!(
            "function main(): number {{\n  const g = (): number => x;\n  {statement}\n  return g();\n}}"
        );
        let mut found = messages(&source);
        found.retain(|message| message != "Unreachable code detected.");
        found
    };
    for statement in [
        "do const x = 1; while (false);",
        "here: const x = 1;",
        "with (Math) const x = 1;",
    ] {
        let found = read_before(statement);
        assert!(
            found
                .iter()
                .all(|message| !message.contains("the reference to")),
            "{statement}\n{found:#?}"
        );
        // (The pin's error: TS1156, a label's, or `with`'s.)
        assert!(!found.is_empty(), "{statement}");
    }
    // A `for` is a scope of its own: a `const` that is its body is no
    // name of the block around, so the closure's read is the pin's TS2304.
    for statement in [
        "for (;;) const x = 1;",
        "for (const k in { a: 1 }) const x = 1;",
        "for (const k of [1]) const x = 1;",
    ] {
        let found = read_before(statement);
        assert!(
            found.contains(&"Cannot find name 'x'.".to_string()),
            "{statement}\n{found:#?}"
        );
        assert!(
            found
                .iter()
                .all(|message| !message.contains("the reference to")),
            "{statement}\n{found:#?}"
        );
    }
    // A `var` is the function's name whatever statement holds it (no
    // error of the pin's): the syntax gate's error at it is the one error
    // (row `var`, PRF-001; the lowering's refusal of its statement is
    // dropped, D-859), in the body of a statement the lowering walks
    // (every loop since INT-022), in a block inside it and in a loop's
    // head (I-202), and in the body of one it does not.
    for statement in [
        "if (true) var x = 1;",
        "for (;;) var x = 1;",
        "for (const k in { a: 1 }) var x = 1;",
        "for (const k of [1]) var x = 1;",
        "do var x = 1; while (false);",
        "for (;;) { var x = 1; break; }",
        "while (true) { if (true) { var x = 1; } break; }",
        "for (var x = 1; ; ) break;",
        "for (var x of [1]) {}",
        "switch (1) { case 1: var x = 1; }",
        "switch (1) { default: { switch (2) { case 2: var x = 1; } } }",
    ] {
        assert_eq!(
            read_before(statement),
            ["'var' declarations are excluded from this language profile."],
            "{statement}"
        );
    }
}

#[test]
fn the_tables_are_the_same_in_any_order_of_forward_captures() {
    // The locals read ahead each have their runtime tests and shapes,
    // built from the set of the script's types: the order of the
    // functions that read them decides none (CD-014, INT-040).
    let statements = [
        "function a(): number {\n  const g = (): number => xs.length;\n  const xs: number[] = [1];\n  return g();\n}\n",
        "function b(): string {\n  const g = (): string => (typeof u === \"string\" ? u : String(u));\n  const u: string | bigint = 1n;\n  return g();\n}\n",
        "function c(): number {\n  function h(): number {\n    return t[0];\n  }\n  const t: [number, string] = [1, \"a\"];\n  return h();\n}\n",
        "function d(): number {\n  const g = (): number => o.v;\n  const o: { v: number; w: boolean[] } = { v: 1, w: [] };\n  return g();\n}\n",
        "function e(): boolean {\n  let f = (n: number): boolean => (n <= 0 ? typeof s === \"number\" : f(n - 1));\n  const s: number | string[] = [\"a\"];\n  return f(1);\n}\n",
    ];
    let tables = |order: &[usize]| {
        let body: String = order.iter().map(|index| statements[*index]).collect();
        let typed_ast = lowered(&body);
        (typed_ast.runtime_type_tests, typed_ast.shapes.len())
    };
    let first = tables(&[0, 1, 2, 3, 4]);
    for order in [[4, 3, 2, 1, 0], [1, 0, 4, 3, 2], [2, 4, 0, 3, 1]] {
        assert_eq!(tables(&order), first, "{order:?}");
    }
}

#[test]
fn a_forward_capture_in_a_program_with_errors_adds_no_error_of_the_lowerings() {
    // The checker's errors alone (INT-026): in the local's value, in the
    // closure, and in a nested function that reads the local.
    for (source, error) in [
        (
            "function main(): number { const g = (): number => x; const x: number = \"s\"; return g(); }",
            "Type 'string' is not assignable to type 'number'.",
        ),
        (
            "function main(): number { const g = (): number => x + missing; const x = 1; return g(); }",
            "Cannot find name 'missing'.",
        ),
        (
            "function main(): number { function f(): number { return x.nope; } const x = { a: 1 }; return f(); }",
            "Property 'nope' does not exist on type '{ a: number; }'.",
        ),
    ] {
        assert_eq!(messages(source), [error], "{source}");
    }
}
