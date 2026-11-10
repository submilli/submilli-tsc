//! The recording point in both modes (D-156) and every guard of the
//! validator.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use submilli_tsc_contract::typed_ast::{
    GlobalKind, TypedExpr, TypedExprKind, TypedFunction, TypedGlobal, TypedParam, TypedStmt,
    TypedStmtKind,
};
use submilli_tsc_contract::{
    ExprId, FileId, GenericParameters, Ident, MangledName, Span, StmtId, Type, TypedAst,
};
use submilli_tsc_core::options::Profile;

use crate::ast::Ast;
use crate::boundary;
use crate::front_end::{Library, SourceModule, program_options_with, submilli_options};
use crate::prelude::{CompilerOptions, ExpressionFacts, Node, SyntaxKind};

/// The nodes of `kind` under `node` of the file `root` whose text in the
/// file's text `file_text` is `text`, in order.
fn find(
    ast: &Ast,
    root: Node,
    node: Node,
    (kind, text, file_text): (SyntaxKind, &str, &str),
    found: &mut Vec<Node>,
) {
    node.for_each_child(ast, |child| {
        let start = crate::scanner_util::get_token_pos_of_node(ast, child, root, false);
        let range = usize::try_from(start).unwrap()..usize::try_from(child.end(ast)).unwrap();
        if child.kind(ast) == kind && file_text.get(range) == Some(text) {
            found.push(child);
        }
        find(ast, root, child, (kind, text, file_text), found);
        false
    });
}

/// Checks `source` with `options` and gives the facts recorded for the
/// nodes of `kind` spelled `text`, and how many expressions it recorded.
fn facts(
    source: &str,
    options: CompilerOptions,
    kind: SyntaxKind,
    text: &str,
) -> (Vec<Option<ExpressionFacts>>, usize, Vec<String>) {
    let modules = [SourceModule {
        path: "/script.ts",
        file: FileId(0),
        text: source,
    }];
    // The product's global scope, as the API checks a script.
    let runtime = crate::global_scope::RuntimeDeclarations::read().unwrap();
    let packages = runtime.packages();
    let scope = crate::global_scope::GlobalScope::new(&packages, &[]).unwrap();
    let resolution = crate::modules::Resolution::new(crate::modules::Modules::Script, &scope);
    let options = program_options_with(
        &modules,
        Library::Declarations(&scope),
        options,
        &resolution,
    )
    .unwrap();
    boundary::check_program_with_checker(options, |program, pool, diagnostics| {
        let ast = program.ast();
        let messages = diagnostics
            .iter()
            .map(|diagnostic| format!("{diagnostic:?}"))
            .collect();
        let root = crate::sources::Files::of(
            program,
            &modules,
            submilli_tsc_contract::compiler_error::CompilerStage::Infer,
        )
        .unwrap()
        .roots()
        .next()
        .unwrap();
        let file_text = crate::frontend::diagnosticwriter::FileLike::Source(root).text(ast);
        let mut nodes = Vec::new();
        find(ast, root, root, (kind, text, &file_text), &mut nodes);
        let checker = pool.checker();
        let recorded = nodes
            .iter()
            .map(|node| checker.typed_facts().expression(*node).copied())
            .collect();
        (recorded, checker.typed_facts().len(), messages)
    })
    .unwrap()
}

const SOURCE: &str =
    "function f(a: number): number {\n  return a + 1;\n}\nconst x = f(2);\nlet y = x;\n";

fn pin_options() -> CompilerOptions {
    CompilerOptions {
        profile: Profile::Pin,
        ..submilli_options()
    }
}

#[test]
fn pin_mode_records_nothing() {
    let (recorded, count, _) = facts(SOURCE, pin_options(), SyntaxKind::Identifier, "a");
    assert_eq!(count, 0);
    assert!(recorded.iter().all(Option::is_none));
}

#[test]
fn a_reference_records_its_symbol_and_declared_type() {
    let (recorded, count, diagnostics) =
        facts(SOURCE, submilli_options(), SyntaxKind::Identifier, "a");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert!(count > 0);
    // The parameter's name is no expression; its read in `a + 1` is.
    let read = recorded
        .iter()
        .flatten()
        .copied()
        .collect::<Vec<ExpressionFacts>>();
    assert_eq!(read.len(), 1, "{recorded:?}");
    let read = read[0];
    assert!(read.symbol.is_some());
    assert_eq!(read.declared, Some(read.ty));
    assert_eq!(read.signature, None);
}

#[test]
fn a_call_records_its_signature_and_an_argument_its_contextual_type() {
    let (calls, _, _) = facts(
        SOURCE,
        submilli_options(),
        SyntaxKind::CallExpression,
        "f(2)",
    );
    let call = calls[0].expect("the call's facts");
    assert!(call.signature.is_some());
    assert_eq!(call.symbol, None);
    let (arguments, _, _) = facts(SOURCE, submilli_options(), SyntaxKind::NumericLiteral, "2");
    let argument = arguments[0].expect("the argument's facts");
    assert!(argument.contextual.is_some());
    // An operand inside an argument has none either: the argument's is not
    // its.
    let source = "function f(a: number): number {\n  return a;\n}\nconst x = f(7 + 2);\n";
    let (operands, _, _) = facts(source, submilli_options(), SyntaxKind::NumericLiteral, "7");
    assert_eq!(operands[0].expect("the operand's facts").contextual, None);
    // An initializer is checked against no pushed contextual type.
    let (initializers, _, _) = facts(SOURCE, submilli_options(), SyntaxKind::NumericLiteral, "1");
    assert_eq!(
        initializers[0].expect("the operand's facts").contextual,
        None
    );
}

#[test]
fn a_narrowed_read_records_a_type_other_than_its_declared_one() {
    let source = "function f(a: number | string): number {\n  if (typeof a === \"number\") {\n    return a;\n  }\n  return 0;\n}\n";
    let (recorded, _, diagnostics) = facts(source, submilli_options(), SyntaxKind::Identifier, "a");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let reads: Vec<ExpressionFacts> = recorded.iter().flatten().copied().collect();
    assert_eq!(reads.len(), 2, "{recorded:?}");
    // `typeof a` reads the declared union; `return a` the narrowed number.
    assert_eq!(reads[0].declared, Some(reads[0].ty));
    assert!(
        reads[1]
            .declared
            .is_some_and(|declared| declared != reads[1].ty)
    );
}

/// The type parts `source`'s lowering charges (D-160, D-162).
fn charged_parts(source: &str) -> u64 {
    let (lowered, parts) = lowered_counting(source);
    assert!(lowered.is_ok(), "{lowered:?}");
    parts
}

/// `source` lowered, and the type parts its lowering charged; a limit is
/// the failure.
fn lowered_counting(
    source: &str,
) -> (
    Result<Result<TypedAst, Vec<submilli_tsc_contract::Diagnostic>>, String>,
    u64,
) {
    let modules = [SourceModule {
        path: "/script.ts",
        file: FileId(0),
        text: source,
    }];
    let runtime = crate::global_scope::RuntimeDeclarations::read().unwrap();
    let packages = runtime.packages();
    let scope = crate::global_scope::GlobalScope::new(&packages, &[]).unwrap();
    let resolution = crate::modules::Resolution::new(crate::modules::Modules::Script, &scope);
    let options = program_options_with(
        &modules,
        Library::Declarations(&scope),
        submilli_options(),
        &resolution,
    )
    .unwrap();
    boundary::check_program_with_checker(options, |program, pool, diagnostics| {
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let files = crate::sources::Files::of(
            program,
            &modules,
            submilli_tsc_contract::compiler_error::CompilerStage::Infer,
        )
        .unwrap();
        let root = files.roots().next().unwrap();
        let ast = pool.program().ast();
        match super::script::lower_script_counting(ast, pool.checker(), &files, root, "main") {
            Ok((lowered, parts)) => (Ok(lowered), parts),
            Err(failure) => (Err(format!("{failure:?}")), 0),
        }
    })
    .unwrap()
}

/// A script of `big` reads of a parameter of a long literal type, `small`
/// reads of a `number` parameter and `lets` locals of a literal, after one of
/// each; its charge grows by fixed steps of each.
fn budget_script(big: usize, small: usize, lets: usize) -> String {
    let literal = "a".repeat(32 * 1023);
    let mut source =
        format!("function g(x: \"{literal}\", y: number): number {{\n  x;\n  y;\n  let n = 1;\n");
    source.push_str(&"  x;\n".repeat(big));
    source.push_str(&"  y;\n".repeat(small));
    for i in 0..lets {
        source.push_str(&format!("  let n{i} = 1;\n"));
    }
    source.push_str("  return 1;\n}\n");
    source
}

/// The `budget_script` that charges exactly `target` parts.
fn script_charging(target: u64) -> String {
    let base = charged_parts(&budget_script(0, 0, 0));
    let step = |script: String| charged_parts(&script).checked_sub(base).unwrap();
    let (big, small, local) = (
        step(budget_script(1, 0, 0)),
        step(budget_script(0, 1, 0)),
        step(budget_script(0, 0, 1)),
    );
    // A read of `x` is 2 × 1,024 parts, of `y` 2, a local 5: any rest of at
    // least 5 is reads of `y` and at most one local.
    assert_eq!((big, small, local), (2048, 2, 5));
    let above = target.checked_sub(base).unwrap();
    let mut bigs = above.checked_div(big).unwrap();
    let rest = |bigs: u64| above.checked_sub(bigs.checked_mul(big).unwrap()).unwrap();
    if rest(bigs) < 5 {
        bigs = bigs.checked_sub(1).unwrap();
    }
    let lets = rest(bigs).checked_rem(2).unwrap();
    let smalls = rest(bigs)
        .checked_sub(lets.checked_mul(5).unwrap())
        .unwrap()
        / 2;
    let to_usize = |n: u64| usize::try_from(n).unwrap();
    budget_script(to_usize(bigs), to_usize(smalls), to_usize(lets))
}

#[test]
fn the_copy_budget_admits_its_bound_and_not_a_part_more() {
    let budget = super::types::MAX_COPIED_TYPE_PARTS;
    let (lowered, parts) = lowered_counting(&script_charging(budget));
    assert!(matches!(lowered, Ok(Ok(_))), "{lowered:?}");
    assert_eq!(parts, budget);
    let (lowered, _) = lowered_counting(&script_charging(budget.checked_add(1).unwrap()));
    let failure = lowered.expect_err("past the budget");
    assert!(
        failure.contains("lowering copies more than the compiler limit of 4194304 type parts"),
        "{failure}"
    );
}

#[test]
fn each_copy_of_a_type_is_charged_once() {
    // A parameter and a read. The signature's pre-pass: `number` built (its
    // memo copy, 1) and copied for the return type (1). The function: the
    // parameter's type copied (1) and kept three times (3), the return type
    // copied (1) and kept (1). `return x`: the binding's read (1), the
    // expression (1), and `number`'s runtime test, key and shape (2).
    assert_eq!(
        charged_parts("function f(x: number): number {\n  return x;\n}\n"),
        12
    );
    // A global of a 64-byte string literal: each copy of its type is a node
    // and two parts of 32 bytes. The initializer's literal type built (3),
    // the expression (3) and its runtime test (6); the declared type, the
    // literal's regular type, built (3); the global and its binding (6),
    // the `AssignGlobal` (3).
    let text = "a".repeat(64);
    assert_eq!(charged_parts(&format!("const s = \"{text}\";\n")), 24);
    // A local and an assignment. `void` built (1) and copied (1), kept (1).
    // `let n = 1`: the literal's type built (1), the expression (1) and its
    // test (2), `number` built (1), the `Let` (1) and the binding (1). `n =
    // 2`: the target's read (1), the literal's type built (1), the
    // expression (1) and its test (2), the `AssignLocal` (1).
    assert_eq!(
        charged_parts("function g(): void {\n  let n = 1;\n  n = 2;\n}\n"),
        16
    );
    // A direct call. Signatures: `number` built (1), copied (1). `h`: its
    // return type copied (1), kept (1); `return 1`: the literal's type built
    // (1), the expression (1) and its test (2). `k`: the same return type
    // (2); `return h()`: the callee's type `() => number` built (`number`
    // copied, 1, the function type's memo copy, 2), the call's type copied
    // (1), kept by the expression (1), and `number`'s test (2).
    assert_eq!(
        charged_parts(
            "function h(): number {\n  return 1;\n}\nfunction k(): number {\n  return h();\n}\n"
        ),
        17
    );
    // A call through a value (`CallClosure`). Signatures: `() => number`
    // built (`number` 1, the function type 2) and `number` copied (1). The
    // parameter: its type copied (2) and kept three times (6); the return
    // type copied (1) and kept (1). `return g()`: the callee: the binding's
    // read (2), the callee's type (2), the expression (2), its runtime test
    // (4) and `number`'s (2); the call's type copied (1) and kept by the
    // expression (1).
    assert_eq!(
        charged_parts("function k(g: () => number): number {\n  return g();\n}\n"),
        28
    );
}

// ----------------------------------------------------------------------
// The validator
// ----------------------------------------------------------------------

fn span() -> Span {
    Span::new(FileId(0), 0, 1).unwrap()
}

fn ident(name: &str) -> Ident {
    Ident {
        name: name.to_string(),
        span: span(),
    }
}

fn name(text: &str) -> MangledName {
    submilli_tsc_contract::mangle::package_symbol("main", text)
}

fn expr(typed_ast: &mut TypedAst, kind: TypedExprKind, ty: Type) -> ExprId {
    typed_ast
        .try_push_expr(TypedExpr {
            kind,
            span: span(),
            ty,
        })
        .unwrap()
}

fn stmt(typed_ast: &mut TypedAst, kind: TypedStmtKind) -> StmtId {
    typed_ast
        .try_push_stmt(TypedStmt { kind, span: span() })
        .unwrap()
}

fn number(typed_ast: &mut TypedAst) -> ExprId {
    expr(typed_ast, TypedExprKind::Number(1.0), Type::Number)
}

/// A function `name` of `params` number parameters whose body is `body`.
fn function(name_text: &str, params: &[&str], body: StmtId) -> TypedFunction {
    TypedFunction {
        name: ident(name_text),
        mangled_name: name(name_text),
        generics: GenericParameters::default(),
        params: params
            .iter()
            .map(|param| TypedParam {
                name: ident(param),
                optional: false,
                ty: Type::Number,
                boxed: false,
                rest: false,
                default: None,
            })
            .collect(),
        return_type: Type::Number,
        type_predicate: None,
        body,
        doc: None,
        span: span(),
    }
}

fn global(name_text: &str) -> TypedGlobal {
    TypedGlobal {
        name: ident(name_text),
        mangled_name: name(name_text),
        ty: Type::Number,
        kind: GlobalKind::Let,
        doc: None,
        span: span(),
    }
}

fn function_type(params: usize) -> Type {
    Type::Function {
        params: vec![Type::Number; params],
        optional: 0,
        ret: Box::new(Type::Number),
        predicate: None,
        has_rest: false,
    }
}

/// A tree whose one function `f(p)` has the body `statements(typed_ast)`.
fn tree(statements: impl FnOnce(&mut TypedAst) -> Vec<StmtId>) -> TypedAst {
    let mut typed_ast = TypedAst::with_package("main");
    let body = statements(&mut typed_ast);
    let body = stmt(&mut typed_ast, TypedStmtKind::Block(body));
    typed_ast.functions.push(function("f", &["p"], body));
    typed_ast.globals.push(global("g"));
    typed_ast
}

fn defect(typed_ast: &TypedAst) -> String {
    match super::validate::validate(typed_ast) {
        Ok(()) => "valid".to_string(),
        Err(submilli_tsc_contract::compiler_error::CompilerFailure::Internal {
            message, ..
        }) => message
            .strip_prefix("lowering: the typed AST is invalid: ")
            .unwrap_or(&message)
            .to_string(),
        Err(submilli_tsc_contract::compiler_error::CompilerFailure::Limit { .. }) => {
            "limit".to_string()
        }
    }
}

#[test]
fn a_tree_of_every_produced_kind_is_valid() {
    let typed_ast = tree(|t| {
        let one = number(t);
        let local = stmt(
            t,
            TypedStmtKind::Let {
                name: ident("x"),
                ty: Type::Number,
                value: one,
                boxed: false,
                doc: None,
            },
        );
        let read = expr(
            t,
            TypedExprKind::LocalRef {
                ident: ident("x"),
                boxed: false,
            },
            Type::Number,
        );
        let param = expr(
            t,
            TypedExprKind::LocalRef {
                ident: ident("p"),
                boxed: false,
            },
            Type::Number,
        );
        let sum = expr(
            t,
            TypedExprKind::Binary {
                op: submilli_tsc_contract::BinOp::Add,
                lhs: read,
                rhs: param,
            },
            Type::Number,
        );
        let call = expr(
            t,
            TypedExprKind::Call {
                mangled: name("f"),
                args: vec![sum],
                type_predicate: None,
            },
            Type::Number,
        );
        let callee = expr(
            t,
            TypedExprKind::FunctionRef {
                mangled: name("f"),
                name: ident("f"),
            },
            function_type(1),
        );
        let argument = number(t);
        let closure = expr(
            t,
            TypedExprKind::CallClosure {
                callee,
                args: vec![argument],
            },
            Type::Number,
        );
        let global = expr(
            t,
            TypedExprKind::GlobalRef {
                mangled: name("g"),
                name: ident("g"),
            },
            Type::Number,
        );
        let negated = expr(
            t,
            TypedExprKind::Unary {
                op: submilli_tsc_contract::UnOp::Neg,
                operand: global,
            },
            Type::Number,
        );
        let assign = stmt(
            t,
            TypedStmtKind::AssignGlobal {
                ident: ident("g"),
                mangled: name("g"),
                target_ty: Type::Number,
                value: negated,
            },
        );
        let flag = expr(t, TypedExprKind::Boolean(true), Type::Boolean);
        let stop = stmt(t, TypedStmtKind::Break);
        let next = stmt(t, TypedStmtKind::Continue);
        let body = stmt(t, TypedStmtKind::Block(vec![stop, next]));
        let looping = stmt(
            t,
            TypedStmtKind::While {
                condition: flag,
                body,
            },
        );
        let effect = stmt(t, TypedStmtKind::Expr(call));
        let other = stmt(t, TypedStmtKind::Expr(closure));
        let returned = stmt(t, TypedStmtKind::Return(None));
        vec![local, assign, looping, effect, other, returned]
    });
    assert_eq!(defect(&typed_ast), "valid");
}

#[test]
fn each_defect_is_found() {
    let local_read = |t: &mut TypedAst, name_text: &str| {
        let read = expr(
            t,
            TypedExprKind::LocalRef {
                ident: ident(name_text),
                boxed: false,
            },
            Type::Number,
        );
        vec![stmt(t, TypedStmtKind::Expr(read))]
    };
    assert_eq!(
        defect(&tree(|t| local_read(t, "q"))),
        "a local is used outside its scope"
    );
    assert_eq!(defect(&tree(|t| local_read(t, "p"))), "valid");
    // A local of an inner block is out of scope after it.
    let typed_ast = tree(|t| {
        let one = number(t);
        let inner = stmt(
            t,
            TypedStmtKind::Const {
                name: ident("x"),
                ty: Type::Number,
                value: one,
                doc: None,
            },
        );
        let block = stmt(t, TypedStmtKind::Block(vec![inner]));
        let mut after = local_read(t, "x");
        after.insert(0, block);
        after
    });
    assert_eq!(defect(&typed_ast), "a local is used outside its scope");
    assert_eq!(
        defect(&tree(|t| {
            let read = expr(
                t,
                TypedExprKind::GlobalRef {
                    mangled: name("h"),
                    name: ident("h"),
                },
                Type::Number,
            );
            vec![stmt(t, TypedStmtKind::Expr(read))]
        })),
        "a global reference names no global of the tree"
    );
    assert_eq!(
        defect(&tree(|t| {
            let value = number(t);
            vec![stmt(
                t,
                TypedStmtKind::AssignGlobal {
                    ident: ident("h"),
                    mangled: name("h"),
                    target_ty: Type::Number,
                    value,
                },
            )]
        })),
        "a global reference names no global of the tree"
    );
    assert_eq!(
        defect(&tree(|t| {
            let value = number(t);
            vec![stmt(
                t,
                TypedStmtKind::AssignLocal {
                    ident: ident("q"),
                    target_ty: Type::Number,
                    value,
                    boxed: false,
                    narrowed_shadow_ty: None,
                },
            )]
        })),
        "a local is used outside its scope"
    );
    assert_eq!(
        defect(&tree(|t| {
            let read = expr(
                t,
                TypedExprKind::FunctionRef {
                    mangled: name("h"),
                    name: ident("h"),
                },
                function_type(0),
            );
            vec![stmt(t, TypedStmtKind::Expr(read))]
        })),
        "a function reference names no function of the tree"
    );
    for args in [0, 2] {
        assert_eq!(
            defect(&tree(|t| {
                let args = (0..args).map(|_| number(t)).collect();
                let call = expr(
                    t,
                    TypedExprKind::Call {
                        mangled: name("f"),
                        args,
                        type_predicate: None,
                    },
                    Type::Number,
                );
                vec![stmt(t, TypedStmtKind::Expr(call))]
            })),
            "a call's arguments do not match its parameters"
        );
    }
    for (callee_ty, expected) in [
        (Type::Number, "a closure call's callee is no function"),
        (
            function_type(2),
            "a call's arguments do not match its parameters",
        ),
    ] {
        assert_eq!(
            defect(&tree(|t| {
                let callee = expr(
                    t,
                    TypedExprKind::LocalRef {
                        ident: ident("p"),
                        boxed: false,
                    },
                    callee_ty,
                );
                let argument = number(t);
                let call = expr(
                    t,
                    TypedExprKind::CallClosure {
                        callee,
                        args: vec![argument],
                    },
                    Type::Number,
                );
                vec![stmt(t, TypedStmtKind::Expr(call))]
            })),
            expected
        );
    }
    for kind in [TypedStmtKind::Break, TypedStmtKind::Continue] {
        assert_eq!(
            defect(&tree(|t| vec![stmt(t, kind)])),
            "`break` or `continue` outside a loop"
        );
    }
    // A child that does not come before its parent, in either arena.
    let mut typed_ast = tree(|_| Vec::new());
    let late = StmtId(typed_ast.stmts_len().try_into().unwrap());
    let block = stmt(&mut typed_ast, TypedStmtKind::Block(vec![late]));
    typed_ast.functions[0].body = block;
    stmt(&mut typed_ast, TypedStmtKind::Break);
    assert_eq!(
        defect(&typed_ast),
        "a statement does not come before its parent"
    );
    let typed_ast = tree(|t| {
        let late = ExprId(t.exprs_len().try_into().unwrap());
        let unary = expr(
            t,
            TypedExprKind::Unary {
                op: submilli_tsc_contract::UnOp::Neg,
                operand: late,
            },
            Type::Number,
        );
        vec![stmt(t, TypedStmtKind::Expr(unary))]
    });
    assert_eq!(
        defect(&typed_ast),
        "an expression does not come before its parent"
    );
    // An id past its arena, as a root or a child.
    let mut typed_ast = tree(|_| Vec::new());
    typed_ast
        .top_level_statements
        .push(StmtId(typed_ast.stmts_len().try_into().unwrap()));
    assert!(
        defect(&typed_ast).contains("invalid node ID"),
        "{}",
        defect(&typed_ast)
    );
    let typed_ast = tree(|t| {
        let late = ExprId(t.exprs_len().try_into().unwrap());
        vec![stmt(t, TypedStmtKind::Expr(late))]
    });
    assert!(
        defect(&typed_ast).contains("invalid node ID"),
        "{}",
        defect(&typed_ast)
    );
    // A node of two parents.
    let typed_ast = tree(|t| {
        let one = number(t);
        let sum = expr(
            t,
            TypedExprKind::Binary {
                op: submilli_tsc_contract::BinOp::Add,
                lhs: one,
                rhs: one,
            },
            Type::Number,
        );
        vec![stmt(t, TypedStmtKind::Expr(sum))]
    });
    assert_eq!(defect(&typed_ast), "a node has two parents");
    // A kind the lowering does not produce.
    assert_eq!(
        defect(&tree(|t| {
            let null = expr(t, TypedExprKind::Null, Type::Null);
            vec![stmt(t, TypedStmtKind::Expr(null))]
        })),
        "an expression of a kind the lowering does not produce"
    );
    assert_eq!(
        defect(&tree(|t| {
            let value = number(t);
            vec![stmt(t, TypedStmtKind::Throw { value })]
        })),
        "a statement of a kind the lowering does not produce"
    );
}

#[test]
fn the_top_level_and_the_bodies_are_checked_too() {
    let top_level = |kind: fn(ExprId) -> TypedStmtKind| {
        let mut typed_ast = tree(|_| Vec::new());
        let value = number(&mut typed_ast);
        let statement = stmt(&mut typed_ast, kind(value));
        typed_ast.top_level_statements.push(statement);
        defect(&typed_ast)
    };
    assert_eq!(
        top_level(|value| TypedStmtKind::Return(Some(value))),
        "`return` outside a function"
    );
    assert_eq!(
        top_level(|value| TypedStmtKind::Let {
            name: ident("x"),
            ty: Type::Number,
            value,
            boxed: false,
            doc: None,
        }),
        "a local declaration outside a function"
    );
    assert_eq!(top_level(TypedStmtKind::Expr), "valid");
    // A function's body must be a block.
    let mut typed_ast = tree(|_| Vec::new());
    let body = stmt(&mut typed_ast, TypedStmtKind::Break);
    typed_ast.functions[0].body = body;
    assert_eq!(defect(&typed_ast), "a function's body is no block");
    // Two globals, or two functions, of one name.
    let mut typed_ast = tree(|_| Vec::new());
    typed_ast.globals.push(global("g"));
    assert_eq!(
        defect(&typed_ast),
        "two globals or two functions share a mangled name"
    );
    let mut typed_ast = tree(|_| Vec::new());
    let body = typed_ast.functions[0].body;
    typed_ast.functions.push(function("f", &[], body));
    assert_eq!(
        defect(&typed_ast),
        "two globals or two functions share a mangled name"
    );
}

#[test]
fn a_tree_taller_than_the_lowering_allows_is_a_defect() {
    let typed_ast = tree(|t| {
        let mut value = number(t);
        for _ in 0..2100 {
            value = expr(
                t,
                TypedExprKind::Unary {
                    op: submilli_tsc_contract::UnOp::Neg,
                    operand: value,
                },
                Type::Number,
            );
        }
        vec![stmt(t, TypedStmtKind::Expr(value))]
    });
    let outcome = std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(move || defect(&typed_ast))
        .unwrap()
        .join()
        .unwrap();
    assert_eq!(outcome, "the tree is taller than the lowering allows");
}
