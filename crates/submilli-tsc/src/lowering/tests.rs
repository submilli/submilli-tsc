//! The recording point in both modes (D-156) and every guard of the
//! validator.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use submilli_tsc_contract::typed_ast::{
    FieldNarrowingTest, GlobalKind, TypedExpr, TypedExprKind, TypedFunction, TypedGlobal,
    TypedParam, TypedStmt, TypedStmtKind,
};
use submilli_tsc_contract::{
    ExprId, FileId, GenericParameters, Ident, MangledName, Span, StmtId, Type, TypedAst,
};
use submilli_tsc_core::options::Profile;

use super::validate::Externals;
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

/// How many type arguments the checker kept for the call spelled `text`
/// of `source` (`Checker::resolved_type_arguments`); `None` for a call
/// that instantiates no signature.
fn resolved_type_arguments(source: &str, text: &str) -> Option<usize> {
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
        let ast = program.ast();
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
        find(
            ast,
            root,
            root,
            (SyntaxKind::CallExpression, text, &file_text),
            &mut nodes,
        );
        let checker = pool.checker();
        let signature = checker
            .typed_facts()
            .expression(nodes[0])
            .and_then(|facts| facts.signature)
            .expect("the call's signature");
        checker
            .resolved_type_arguments(signature)
            .map(|resolved| resolved.len())
    })
    .unwrap()
}

#[test]
fn a_calls_type_arguments_are_read_where_the_check_kept_them() {
    // One per type parameter of the generic signature the call's
    // signature instantiates; a call of a function of none instantiates
    // nothing.
    let source = "function plain(x: number): number {\n  return x;\n}\nfunction one<T>(x: T): T {\n  return x;\n}\nfunction two<T, U>(x: T, y: U): T {\n  return x;\n}\nconst a = plain(1);\nconst b = one(1);\nconst c = two(1, \"s\");\nconst d = two<number, string>(1, \"s\");\n";
    assert_eq!(resolved_type_arguments(source, "plain(1)"), None);
    assert_eq!(resolved_type_arguments(source, "one(1)"), Some(1));
    assert_eq!(resolved_type_arguments(source, "two(1, \"s\")"), Some(2));
    assert_eq!(
        resolved_type_arguments(source, "two<number, string>(1, \"s\")"),
        Some(2)
    );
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
fn a_property_access_records_the_member_it_resolved_to() {
    // INT-014: the member of `a.b`, as the check left it in the links; a
    // read through an index signature has none, and `pin` mode records
    // nothing.
    let source = "const s = \"abc\";\nconst n = s.length;\nconst c = s[0];\nconst p = Math.PI;\ninterface Bag {\n  [key: string]: number;\n  kind: number;\n}\nfunction g(o: Bag): number {\n  return o.other + o.kind;\n}\n";
    let member = |options, text| {
        let (recorded, _, diagnostics) =
            facts(source, options, SyntaxKind::PropertyAccessExpression, text);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        recorded[0]
    };
    let length = member(submilli_options(), "s.length").expect("the read's facts");
    let pi = member(submilli_options(), "Math.PI").expect("the read's facts");
    assert!(length.symbol.is_some() && pi.symbol.is_some());
    assert_ne!(length.symbol, pi.symbol);
    // A member has no declared type to narrow from, and is no call.
    assert_eq!((length.declared, length.signature), (None, None));
    assert_eq!(member(pin_options(), "s.length"), None);
    let (indexed, _, _) = facts(
        source,
        submilli_options(),
        SyntaxKind::ElementAccessExpression,
        "s[0]",
    );
    assert_eq!(indexed[0].expect("the read's facts").symbol, None);
    // A property access the check read through an index signature.
    let other = member(submilli_options(), "o.other").expect("the read's facts");
    assert_eq!(other.symbol, None);
    let kind = member(submilli_options(), "o.kind").expect("the read's facts");
    assert!(kind.symbol.is_some());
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
    lowered_counting_with(source, &[])
}

/// [`lowered_counting`] with the caller's `extra` packages beside the
/// runtime's.
fn lowered_counting_with(
    source: &str,
    extra: &[submilli_tsc_contract::PackageDeclaration],
) -> (
    Result<Result<TypedAst, Vec<submilli_tsc_contract::Diagnostic>>, String>,
    u64,
) {
    let (lowered, work) = lowered_with_externals(source, extra);
    (
        lowered.map(|lowered| lowered.map(|(typed_ast, _)| typed_ast)),
        work.copied_parts,
    )
}

/// What `source`'s lowering gives the validator: the tree and what it
/// names outside itself, with the work it did.
#[expect(clippy::type_complexity, reason = "a test helper's whole outcome")]
fn lowered_with_externals(
    source: &str,
    extra: &[submilli_tsc_contract::PackageDeclaration],
) -> (
    Result<Result<(TypedAst, Externals), Vec<submilli_tsc_contract::Diagnostic>>, String>,
    super::script::Work,
) {
    let modules = [SourceModule {
        path: "/script.ts",
        file: FileId(0),
        text: source,
    }];
    let runtime = crate::global_scope::RuntimeDeclarations::read().unwrap();
    let mut packages = runtime.packages();
    packages.extend(extra);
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
        let library = super::declared::Library::new(pool.program(), &scope);
        match super::script::lower_script_counting(
            ast,
            pool.checker(),
            &files,
            library,
            root,
            "main",
        ) {
            Ok((lowered, work)) => (Ok(lowered), work),
            Err(failure) => (Err(format!("{failure:?}")), super::script::Work::default()),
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

/// An expression of `kind` and `ty`, with the runtime test and the shape
/// the lowering records for its type.
fn expr(typed_ast: &mut TypedAst, kind: TypedExprKind, ty: Type) -> ExprId {
    typed_ast
        .runtime_type_tests
        .entry(ty.peel().clone())
        .or_insert_with(|| FieldNarrowingTest::Shape(ty.peel().clone()));
    if let Some(shape) = submilli_tsc_contract::Shape::from_type(&ty)
        && !typed_ast.shapes.contains(&shape)
    {
        typed_ast.shapes.push(shape);
    }
    bare_expr(typed_ast, kind, ty)
}

/// An expression of `kind` and `ty`, and nothing recorded for its type.
fn bare_expr(typed_ast: &mut TypedAst, kind: TypedExprKind, ty: Type) -> ExprId {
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
    defect_with(typed_ast, &Externals::default())
}

/// The defect of `typed_ast`, which names `externals` of the global scope.
fn defect_with(typed_ast: &TypedAst, externals: &Externals) -> String {
    match super::validate::validate(typed_ast, externals) {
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
        "a global reference names no global of the tree or of the global scope"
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
        "a global reference names no global of the tree or of the global scope"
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
            let this = expr(t, TypedExprKind::This, Type::Number);
            vec![stmt(t, TypedStmtKind::Expr(this))]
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

// ----------------------------------------------------------------------
// The nodes of the global scope (INT-014)
// ----------------------------------------------------------------------

fn prelude(text: &str) -> MangledName {
    submilli_tsc_contract::mangle::prelude(text)
}

/// The values, functions and methods of the global scope the trees below
/// name: `console`, `parseInt(string, radix)`, `Console#log(...rest)`,
/// `Console#count(label)`.
fn externals() -> Externals {
    use super::validate::Arity;
    let taking = |params, packs_rest| [Arity { params, packs_rest }].into();
    let mut externals = Externals::default();
    externals.values.insert(prelude("console"));
    externals
        .functions
        .insert(prelude("parseInt"), taking(2, false));
    externals
        .methods
        .insert((prelude("Console"), "log".to_string()), taking(1, true));
    externals
        .methods
        .insert((prelude("Console"), "count".to_string()), taking(1, false));
    externals
        .properties
        .insert((prelude("String"), "length".to_string()));
    externals
        .constants
        .insert((prelude("NumberConstructor"), "EPSILON".to_string()));
    externals.fields.insert("size".to_string());
    externals
}

fn string(t: &mut TypedAst) -> ExprId {
    expr(t, TypedExprKind::String("s".to_string()), Type::String)
}

fn console(t: &mut TypedAst) -> ExprId {
    expr(
        t,
        TypedExprKind::GlobalRef {
            mangled: prelude("console"),
            name: ident("console"),
        },
        Type::Unknown,
    )
}

fn rest_array(t: &mut TypedAst, elements: Vec<ExprId>) -> ExprId {
    expr(
        t,
        TypedExprKind::ArrayLiteral {
            elements: elements
                .into_iter()
                .map(submilli_tsc_contract::typed_ast::TypedArrayElement::Value)
                .collect(),
            element_ty: Type::Unknown,
        },
        Type::Array(Box::new(Type::Unknown)),
    )
}

fn log(t: &mut TypedAst, receiver: ExprId, args: Vec<ExprId>) -> ExprId {
    expr(
        t,
        TypedExprKind::MethodCall {
            receiver,
            iface: prelude("Console"),
            name: ident("log"),
            args,
            type_predicate: None,
        },
        Type::Void,
    )
}

/// `p`, the parameter of the tree's function, as a value of its type
/// parameter `T`.
fn generic_value(t: &mut TypedAst) -> ExprId {
    expr(
        t,
        TypedExprKind::LocalRef {
            ident: ident("p"),
            boxed: false,
        },
        Type::TypeVar("T".to_string()),
    )
}

fn refined() -> Type {
    Type::Refined {
        original: Box::new(Type::TypeVar("T".to_string())),
        ty: Box::new(Type::String),
    }
}

/// A tree whose generic function `f<T>(p)` has the one statement the
/// expression `value(typed_ast)` makes.
fn generic_tree(value: impl FnOnce(&mut TypedAst) -> ExprId) -> TypedAst {
    let mut typed_ast = tree(|t| {
        let value = value(t);
        vec![stmt(t, TypedStmtKind::Expr(value))]
    });
    typed_ast.functions[0].generics.names.push("T".to_string());
    typed_ast
}

fn defect_of(value: impl FnOnce(&mut TypedAst) -> ExprId) -> String {
    defect_with(&generic_tree(value), &externals())
}

#[test]
fn a_tree_of_every_kind_of_the_global_scope_is_valid() {
    use submilli_tsc_contract::typed_ast::{GenericArgument, Intrinsic, TypedChainPart};
    let typed_ast = tree(|t| {
        // `console.log("s", 1)`: the rest arguments packed.
        let receiver = console(t);
        let (text, one) = (string(t), number(t));
        let packed = rest_array(t, vec![text, one]);
        t.record_authored_arguments(span(), vec![text, one]);
        let logged = log(t, receiver, vec![packed]);
        // `parseInt("s")`: the radix spliced.
        let text = string(t);
        let radix = number(t);
        let parsed = expr(
            t,
            TypedExprKind::Call {
                mangled: prelude("parseInt"),
                args: vec![text, radix],
                type_predicate: None,
            },
            Type::Number,
        );
        // A method whose argument is boxed, with `undefined` and `null`.
        let receiver = console(t);
        let undefined = expr(t, TypedExprKind::Undefined, Type::Undefined);
        let boxed = expr(
            t,
            TypedExprKind::GenericMethodCall {
                receiver,
                iface: prelude("Console"),
                name: ident("count"),
                type_args: Vec::new(),
                args: vec![GenericArgument {
                    expr: undefined,
                    is_generic: true,
                }],
                return_cast: None,
                type_predicate: None,
            },
            Type::Void,
        );
        // A spliced `null`: an argument of a call into the global scope.
        let null = expr(t, TypedExprKind::Null, Type::Null);
        let text = string(t);
        let null = expr(
            t,
            TypedExprKind::Call {
                mangled: prelude("parseInt"),
                args: vec![text, null],
                type_predicate: None,
            },
            Type::Number,
        );
        // `assert(true, "s")`, `JSON.parse("s")`, `JSON.stringify(1)`.
        let (flag, message) = (
            expr(t, TypedExprKind::Boolean(true), Type::Boolean),
            string(t),
        );
        let asserted = expr(
            t,
            TypedExprKind::IntrinsicCall {
                kind: Intrinsic::Assert,
                args: vec![flag, message],
            },
            Type::Void,
        );
        let text = string(t);
        let parsed_json = expr(
            t,
            TypedExprKind::IntrinsicCall {
                kind: Intrinsic::JsonParse,
                args: vec![text],
            },
            Type::Unknown,
        );
        let one = number(t);
        let stringified = expr(
            t,
            TypedExprKind::IntrinsicCall {
                kind: Intrinsic::JsonStringify,
                args: vec![one],
            },
            Type::String,
        );
        // `"s".length`.
        let text = string(t);
        let length = expr(
            t,
            TypedExprKind::InterfacePropertyAccess {
                receiver: text,
                iface: prelude("String"),
                name: ident("length"),
            },
            Type::Number,
        );
        // `f<number>(1)`, and `p` viewed through a bound, read with `?.`.
        let one = number(t);
        let generic = expr(
            t,
            TypedExprKind::GenericCall {
                mangled: name("f"),
                type_args: vec![Type::Number],
                args: vec![GenericArgument {
                    expr: one,
                    is_generic: true,
                }],
                return_cast: Some(Type::Number),
                type_predicate: None,
            },
            Type::Number,
        );
        let param = |t: &mut TypedAst| {
            expr(
                t,
                TypedExprKind::LocalRef {
                    ident: ident("p"),
                    boxed: false,
                },
                Type::TypeVar("T".to_string()),
            )
        };
        let value = param(t);
        let view = expr(
            t,
            TypedExprKind::Cast {
                value,
                target_ty: refined(),
                check: None,
            },
            refined(),
        );
        // The view is a member's receiver.
        let view = expr(
            t,
            TypedExprKind::InterfacePropertyAccess {
                receiver: view,
                iface: prelude("String"),
                name: ident("length"),
            },
            Type::Number,
        );
        let base = param(t);
        let chain = expr(
            t,
            TypedExprKind::OptionalChain {
                base,
                parts: vec![
                    TypedChainPart::Constraint {
                        result_ty: refined(),
                        span: span(),
                    },
                    TypedChainPart::InterfaceProperty {
                        iface: prelude("String"),
                        name: ident("length"),
                        optional: false,
                        result_ty: Type::Number,
                        span: span(),
                    },
                ],
            },
            Type::Number,
        );
        // A field of an object of a vtable interface's shape, read plainly
        // and through a bound.
        let object = console(t);
        let field = expr(
            t,
            TypedExprKind::FieldAccess {
                receiver: object,
                name: ident("size"),
            },
            Type::Number,
        );
        let base = param(t);
        let field_chain = expr(
            t,
            TypedExprKind::OptionalChain {
                base,
                parts: vec![
                    TypedChainPart::Constraint {
                        result_ty: refined(),
                        span: span(),
                    },
                    TypedChainPart::Field {
                        name: ident("size"),
                        optional: false,
                        result_ty: Type::Number,
                        span: span(),
                    },
                ],
            },
            Type::Number,
        );
        [
            logged,
            parsed,
            boxed,
            null,
            asserted,
            parsed_json,
            stringified,
            length,
            generic,
            view,
            chain,
            field,
            field_chain,
        ]
        .into_iter()
        .map(|value| stmt(t, TypedStmtKind::Expr(value)))
        .collect()
    });
    let mut typed_ast = typed_ast;
    typed_ast.functions[0].generics.names.push("T".to_string());
    assert_eq!(defect_with(&typed_ast, &externals()), "valid");
}

#[test]
fn each_defect_of_a_node_of_the_global_scope_is_found() {
    use submilli_tsc_contract::typed_ast::{
        GenericArgument, Intrinsic, TypedArrayElement, TypedChainPart,
    };
    let generic_cast = |t: &mut TypedAst,
                        mangled: MangledName,
                        type_args: Vec<Type>,
                        args: usize,
                        return_cast: Option<Type>| {
        let args = (0..args)
            .map(|_| GenericArgument {
                expr: number(t),
                is_generic: true,
            })
            .collect();
        expr(
            t,
            TypedExprKind::GenericCall {
                mangled,
                type_args,
                args,
                return_cast,
                type_predicate: None,
            },
            Type::Number,
        )
    };
    let generic = |t: &mut TypedAst, mangled: MangledName, type_args: Vec<Type>, args: usize| {
        generic_cast(t, mangled, type_args, args, None)
    };
    // A result that comes back in the erased slot is cast to the call's
    // type.
    assert_eq!(
        defect_of(|t| generic_cast(t, name("f"), vec![Type::Number], 1, Some(Type::Number))),
        "valid"
    );
    assert_eq!(
        defect_of(|t| generic_cast(t, name("f"), vec![Type::Number], 1, Some(Type::String))),
        "a result cast is not to the call's type"
    );
    // A name outside the tree and outside what the lowering read.
    assert_eq!(
        defect(&generic_tree(console)),
        "a global reference names no global of the tree or of the global scope"
    );
    let call = |t: &mut TypedAst, mangled: MangledName, args: usize| {
        let args = (0..args).map(|_| number(t)).collect();
        expr(
            t,
            TypedExprKind::Call {
                mangled,
                args,
                type_predicate: None,
            },
            Type::Number,
        )
    };
    assert_eq!(
        defect_of(|t| call(t, prelude("parseFloat"), 1)),
        "a call names no function of the tree or of the global scope"
    );
    assert_eq!(
        defect_of(|t| call(t, prelude("parseInt"), 1)),
        "a call's arguments do not match its parameters"
    );
    // A generic function is called with its type arguments.
    assert_eq!(
        defect_of(|t| call(t, name("f"), 1)),
        "a plain call of a generic function"
    );
    assert_eq!(
        defect_of(|t| generic(t, name("f"), vec![Type::Number], 1)),
        "valid"
    );
    assert_eq!(
        defect_of(|t| generic(t, name("f"), Vec::new(), 1)),
        "a generic call's type arguments do not match its type parameters"
    );
    assert_eq!(
        defect_of(|t| generic(t, name("f"), vec![Type::Number], 2)),
        "a call's arguments do not match its parameters"
    );
    assert_eq!(
        defect_of(|t| generic(t, name("h"), vec![Type::Number], 1)),
        "a function reference names no function of the tree"
    );
    // A function of no type parameter takes no type argument.
    assert_eq!(
        defect_with(
            &tree(|t| {
                let value = generic(t, name("f"), vec![Type::Number], 1);
                vec![stmt(t, TypedStmtKind::Expr(value))]
            }),
            &externals()
        ),
        "a generic call's type arguments do not match its type parameters"
    );
    assert_eq!(
        defect_with(
            &tree(|t| {
                let value = generic(t, name("f"), Vec::new(), 1);
                vec![stmt(t, TypedStmtKind::Expr(value))]
            }),
            &externals()
        ),
        "a generic call's type arguments do not match its type parameters"
    );
    // A property is one the lowering read: by its interface through a
    // getter, by its name as a field.
    let property = |t: &mut TypedAst, iface: &str, name_text: &str| {
        let receiver = string(t);
        expr(
            t,
            TypedExprKind::InterfacePropertyAccess {
                receiver,
                iface: prelude(iface),
                name: ident(name_text),
            },
            Type::Number,
        )
    };
    assert_eq!(defect_of(|t| property(t, "String", "length")), "valid");
    for (iface, name_text) in [("String", "size"), ("Number", "length")] {
        assert_eq!(
            defect_of(|t| property(t, iface, name_text)),
            "a property read names no property of the global scope"
        );
    }
    // A constant of an interface of static dispatch is read from any
    // receiver: a name, the view of one through a bound, or a computed
    // value; one the lowering did not read is no property.
    let constant = |t: &mut TypedAst, receiver: ExprId| {
        expr(
            t,
            TypedExprKind::InterfacePropertyAccess {
                receiver,
                iface: prelude("NumberConstructor"),
                name: ident("EPSILON"),
            },
            Type::Number,
        )
    };
    assert_eq!(
        defect_of(|t| {
            let receiver = console(t);
            constant(t, receiver)
        }),
        "valid"
    );
    assert_eq!(
        defect_of(|t| {
            let value = generic_value(t);
            let receiver = expr(
                t,
                TypedExprKind::Cast {
                    value,
                    target_ty: refined(),
                    check: None,
                },
                refined(),
            );
            constant(t, receiver)
        }),
        "valid"
    );
    assert_eq!(
        defect_of(|t| {
            let receiver = string(t);
            constant(t, receiver)
        }),
        "valid"
    );
    assert_eq!(
        defect_of(|t| property(t, "NumberConstructor", "MAX_VALUE")),
        "a property read names no property of the global scope"
    );
    let field = |t: &mut TypedAst, name_text: &str| {
        let receiver = string(t);
        expr(
            t,
            TypedExprKind::FieldAccess {
                receiver,
                name: ident(name_text),
            },
            Type::Number,
        )
    };
    assert_eq!(defect_of(|t| field(t, "size")), "valid");
    assert_eq!(
        defect_of(|t| field(t, "length")),
        "a field read names no property of the global scope"
    );
    // Methods.
    assert_eq!(
        defect_of(|t| {
            let receiver = console(t);
            expr(
                t,
                TypedExprKind::MethodCall {
                    receiver,
                    iface: prelude("Console"),
                    name: ident("error"),
                    args: Vec::new(),
                    type_predicate: None,
                },
                Type::Void,
            )
        }),
        "a method call names no method of the global scope"
    );
    assert_eq!(
        defect_of(|t| {
            let receiver = console(t);
            log(t, receiver, Vec::new())
        }),
        "a call's arguments do not match its parameters"
    );
    let boxing = |t: &mut TypedAst,
                  type_args: Vec<Type>,
                  args: usize,
                  is_generic: bool,
                  return_cast: Option<Type>| {
        let receiver = console(t);
        let args = (0..args)
            .map(|_| GenericArgument {
                expr: number(t),
                is_generic,
            })
            .collect();
        expr(
            t,
            TypedExprKind::GenericMethodCall {
                receiver,
                iface: prelude("Console"),
                name: ident("count"),
                type_args,
                args,
                return_cast,
                type_predicate: None,
            },
            Type::Void,
        )
    };
    let boxed = |t: &mut TypedAst, type_args: Vec<Type>, args: usize| {
        boxing(t, type_args, args, true, None)
    };
    assert_eq!(defect_of(|t| boxed(t, Vec::new(), 1)), "valid");
    // A generic method call boxes an argument or its result, which it
    // casts to its own type.
    assert_eq!(
        defect_of(|t| boxing(t, Vec::new(), 1, false, Some(Type::Void))),
        "valid"
    );
    assert_eq!(
        defect_of(|t| boxing(t, Vec::new(), 1, false, None)),
        "a generic method call boxes nothing"
    );
    assert_eq!(
        defect_of(|t| boxing(t, Vec::new(), 1, true, Some(Type::Number))),
        "a result cast is not to the call's type"
    );
    assert_eq!(
        defect_of(|t| boxed(t, vec![Type::Number], 1)),
        "a method call has type arguments"
    );
    assert_eq!(
        defect_of(|t| boxed(t, Vec::new(), 2)),
        "a call's arguments do not match its parameters"
    );
    // No call has a type predicate: the lowering refuses a type guard.
    let predicate = || {
        Some(Box::new(submilli_tsc_contract::TypePredicate {
            parameter_index: 0,
            asserted_type: Type::String,
        }))
    };
    for build in [
        (|t: &mut TypedAst, type_predicate| {
            let (text, radix) = (string(t), number(t));
            expr(
                t,
                TypedExprKind::Call {
                    mangled: prelude("parseInt"),
                    args: vec![text, radix],
                    type_predicate,
                },
                Type::Number,
            )
        })
            as fn(&mut TypedAst, Option<Box<submilli_tsc_contract::TypePredicate>>) -> ExprId,
        |t, type_predicate| {
            let one = number(t);
            expr(
                t,
                TypedExprKind::GenericCall {
                    mangled: name("f"),
                    type_args: vec![Type::Number],
                    args: vec![GenericArgument {
                        expr: one,
                        is_generic: true,
                    }],
                    return_cast: None,
                    type_predicate,
                },
                Type::Number,
            )
        },
        |t, type_predicate| {
            let (receiver, one) = (console(t), number(t));
            expr(
                t,
                TypedExprKind::MethodCall {
                    receiver,
                    iface: prelude("Console"),
                    name: ident("count"),
                    args: vec![one],
                    type_predicate,
                },
                Type::Void,
            )
        },
        |t, type_predicate| {
            let (receiver, one) = (console(t), number(t));
            expr(
                t,
                TypedExprKind::GenericMethodCall {
                    receiver,
                    iface: prelude("Console"),
                    name: ident("count"),
                    type_args: Vec::new(),
                    args: vec![GenericArgument {
                        expr: one,
                        is_generic: true,
                    }],
                    return_cast: None,
                    type_predicate,
                },
                Type::Void,
            )
        },
    ] {
        assert_eq!(defect_of(|t| build(t, None)), "valid");
        assert_eq!(
            defect_of(|t| build(t, predicate())),
            "a call has a type predicate"
        );
    }
    // Intrinsics.
    let intrinsic = |t: &mut TypedAst, kind: Intrinsic, args: usize| {
        let args = (0..args).map(|_| number(t)).collect();
        expr(t, TypedExprKind::IntrinsicCall { kind, args }, Type::Void)
    };
    for (kind, params) in [
        (Intrinsic::Assert, 2),
        (Intrinsic::JsonParse, 1),
        (Intrinsic::JsonStringify, 1),
    ] {
        assert_eq!(defect_of(|t| intrinsic(t, kind, params)), "valid");
        assert_eq!(
            defect_of(|t| intrinsic(t, kind, params + 1)),
            "a call's arguments do not match its parameters"
        );
    }
    assert_eq!(
        defect_of(|t| intrinsic(t, Intrinsic::ToString, 1)),
        "an intrinsic the lowering does not produce"
    );
    // An array is the packed rest arguments: the last argument of a call
    // into the global scope.
    let logged = |t: &mut TypedAst, array: ExprId| {
        let receiver = console(t);
        log(t, receiver, vec![array])
    };
    assert_eq!(
        defect_of(|t| {
            let one = number(t);
            let array = expr(
                t,
                TypedExprKind::ArrayLiteral {
                    elements: vec![TypedArrayElement::Value(one)],
                    element_ty: Type::Number,
                },
                Type::Array(Box::new(Type::Unknown)),
            );
            logged(t, array)
        }),
        "an array literal is no array of its elements' type"
    );
    assert_eq!(
        defect_of(|t| {
            let one = number(t);
            let array = expr(
                t,
                TypedExprKind::ArrayLiteral {
                    elements: vec![TypedArrayElement::Spread(one)],
                    element_ty: Type::Unknown,
                },
                Type::Array(Box::new(Type::Unknown)),
            );
            logged(t, array)
        }),
        "an array element the lowering does not produce"
    );
    let parse_int = |t: &mut TypedAst, args: Vec<ExprId>| {
        expr(
            t,
            TypedExprKind::Call {
                mangled: prelude("parseInt"),
                args,
                type_predicate: None,
            },
            Type::Number,
        )
    };
    // Exactly where the callee packs them: an array is no argument of a
    // function that packs none, and a method that packs takes one.
    assert_eq!(
        defect_of(|t| {
            let text = string(t);
            let array = rest_array(t, Vec::new());
            parse_int(t, vec![text, array])
        }),
        "an array literal is no packed rest argument of a call"
    );
    assert_eq!(
        defect_of(|t| {
            let receiver = console(t);
            let one = number(t);
            log(t, receiver, vec![one])
        }),
        "a call does not pack its rest arguments"
    );
    // The packed arguments are the last argument.
    let mut packing = externals();
    packing.functions.insert(
        prelude("pack"),
        [super::validate::Arity {
            params: 2,
            packs_rest: true,
        }]
        .into(),
    );
    let pack = |t: &mut TypedAst, first_is_array: bool| {
        let first = if first_is_array {
            rest_array(t, Vec::new())
        } else {
            number(t)
        };
        let rest = rest_array(t, Vec::new());
        expr(
            t,
            TypedExprKind::Call {
                mangled: prelude("pack"),
                args: vec![first, rest],
                type_predicate: None,
            },
            Type::Number,
        )
    };
    assert_eq!(
        defect_with(&generic_tree(|t| pack(t, false)), &packing),
        "valid"
    );
    assert_eq!(
        defect_with(&generic_tree(|t| pack(t, true)), &packing),
        "an array literal is no packed rest argument of a call"
    );
    // Two declarations of one name are told apart by what they take.
    let mut twins = externals();
    twins
        .functions
        .entry(prelude("parseInt"))
        .or_default()
        .insert(super::validate::Arity {
            params: 1,
            packs_rest: true,
        });
    for (args, defect) in [
        (2, "valid"),
        (1, "a call does not pack its rest arguments"),
        (3, "a call's arguments do not match its parameters"),
    ] {
        let typed_ast = generic_tree(|t| {
            let args = (0..args).map(|_| number(t)).collect();
            parse_int(t, args)
        });
        assert_eq!(defect_with(&typed_ast, &twins), defect, "{args}");
    }
    let typed_ast = generic_tree(|t| {
        let array = rest_array(t, Vec::new());
        parse_int(t, vec![array])
    });
    assert_eq!(defect_with(&typed_ast, &twins), "valid");
    for build in [
        // A statement's expression.
        (|t: &mut TypedAst| rest_array(t, Vec::new())) as fn(&mut TypedAst) -> ExprId,
        // An argument before the last.
        |t| {
            let array = rest_array(t, Vec::new());
            let radix = number(t);
            expr(
                t,
                TypedExprKind::Call {
                    mangled: prelude("parseInt"),
                    args: vec![array, radix],
                    type_predicate: None,
                },
                Type::Number,
            )
        },
        // The last argument of a call of a function of the tree.
        |t| {
            let array = rest_array(t, Vec::new());
            expr(
                t,
                TypedExprKind::GenericCall {
                    mangled: name("f"),
                    type_args: vec![Type::Number],
                    args: vec![GenericArgument {
                        expr: array,
                        is_generic: true,
                    }],
                    return_cast: None,
                    type_predicate: None,
                },
                Type::Number,
            )
        },
        // The last argument of an intrinsic.
        |t| {
            let array = rest_array(t, Vec::new());
            expr(
                t,
                TypedExprKind::IntrinsicCall {
                    kind: Intrinsic::JsonParse,
                    args: vec![array],
                },
                Type::Unknown,
            )
        },
        // An operand.
        |t| {
            let array = rest_array(t, Vec::new());
            expr(
                t,
                TypedExprKind::Unary {
                    op: submilli_tsc_contract::UnOp::Neg,
                    operand: array,
                },
                Type::Number,
            )
        },
    ] {
        assert_eq!(
            defect_of(build),
            "an array literal is no packed rest argument of a call"
        );
    }
    // The last argument of a plain call of a function of the tree.
    assert_eq!(
        defect_with(
            &tree(|t| {
                let array = rest_array(t, Vec::new());
                let call = expr(
                    t,
                    TypedExprKind::Call {
                        mangled: name("f"),
                        args: vec![array],
                        type_predicate: None,
                    },
                    Type::Number,
                );
                vec![stmt(t, TypedStmtKind::Expr(call))]
            }),
            &externals()
        ),
        "an array literal is no packed rest argument of a call"
    );
    // The nodes the lowering makes itself are in their places only: a
    // view is the receiver of a member, `null` and `undefined` a spliced
    // argument of a call into the global scope.
    let received = |t: &mut TypedAst, receiver: ExprId| {
        expr(
            t,
            TypedExprKind::InterfacePropertyAccess {
                receiver,
                iface: prelude("String"),
                name: ident("length"),
            },
            Type::Number,
        )
    };
    let passed = |t: &mut TypedAst, argument: ExprId| {
        let text = string(t);
        expr(
            t,
            TypedExprKind::Call {
                mangled: prelude("parseInt"),
                args: vec![text, argument],
                type_predicate: None,
            },
            Type::Number,
        )
    };
    let view = |t: &mut TypedAst| {
        let value = generic_value(t);
        expr(
            t,
            TypedExprKind::Cast {
                value,
                target_ty: refined(),
                check: None,
            },
            refined(),
        )
    };
    assert_eq!(defect_of(view), "a cast that is no receiver's view");
    assert_eq!(
        defect_of(|t| {
            let cast = view(t);
            passed(t, cast)
        }),
        "a cast that is no receiver's view"
    );
    for kind in [TypedExprKind::Null, TypedExprKind::Undefined] {
        let ty = match kind {
            TypedExprKind::Null => Type::Null,
            _ => Type::Undefined,
        };
        let spliced = "`null` or `undefined` is no spliced default";
        assert_eq!(defect_of(|t| expr(t, kind.clone(), ty.clone())), spliced);
        assert_eq!(
            defect_of(|t| {
                let value = expr(t, kind.clone(), ty.clone());
                received(t, value)
            }),
            spliced
        );
    }
    // A cast is a view through a bound: no check, a refinement, its type.
    let cast = |t: &mut TypedAst, target_ty: Type, check: Option<Box<Type>>, ty: Type| {
        let value = generic_value(t);
        let cast = expr(
            t,
            TypedExprKind::Cast {
                value,
                target_ty,
                check,
            },
            ty,
        );
        received(t, cast)
    };
    assert_eq!(defect_of(|t| cast(t, refined(), None, refined())), "valid");
    for (target, check, ty) in [
        (refined(), Some(Box::new(Type::String)), refined()),
        (Type::String, None, Type::String),
        (refined(), None, Type::String),
    ] {
        assert_eq!(
            defect_of(|t| cast(t, target, check, ty)),
            "a cast that is no view through a bound"
        );
    }
    // `null` and `undefined` are of their own types.
    for (kind, ty, defect) in [
        (TypedExprKind::Null, Type::Null, "valid"),
        (TypedExprKind::Undefined, Type::Undefined, "valid"),
        (
            TypedExprKind::Null,
            Type::Number,
            "`null` or `undefined` is not of its own type",
        ),
        (
            TypedExprKind::Undefined,
            Type::Number,
            "`null` or `undefined` is not of its own type",
        ),
    ] {
        assert_eq!(
            defect_of(|t| {
                let value = expr(t, kind, ty);
                passed(t, value)
            }),
            defect
        );
    }
    // The view is of a value of a type parameter: no other type has a
    // bound to refine it by.
    let of_number = Type::Refined {
        original: Box::new(Type::Number),
        ty: Box::new(Type::String),
    };
    assert_eq!(
        defect_of(|t| {
            let value = number(t);
            let cast = expr(
                t,
                TypedExprKind::Cast {
                    value,
                    target_ty: of_number.clone(),
                    check: None,
                },
                of_number.clone(),
            );
            received(t, cast)
        }),
        "a cast that is no view through a bound"
    );
    assert_eq!(
        defect_of(|t| {
            let base = number(t);
            expr(
                t,
                TypedExprKind::OptionalChain {
                    base,
                    parts: vec![
                        TypedChainPart::Constraint {
                            result_ty: of_number.clone(),
                            span: span(),
                        },
                        TypedChainPart::InterfaceProperty {
                            iface: prelude("String"),
                            name: ident("length"),
                            optional: false,
                            result_ty: Type::Number,
                            span: span(),
                        },
                    ],
                },
                Type::Number,
            )
        }),
        "an optional chain the lowering does not produce"
    );
    // The view refines its value's own type.
    assert_eq!(
        defect_of(|t| {
            let value = number(t);
            let cast = expr(
                t,
                TypedExprKind::Cast {
                    value,
                    target_ty: refined(),
                    check: None,
                },
                refined(),
            );
            received(t, cast)
        }),
        "a cast that is no view through a bound"
    );
    // An optional chain is a property read through a bound: the view,
    // a refinement, then the property or field the lowering read, which
    // never short-circuits.
    let constraint = || TypedChainPart::Constraint {
        result_ty: refined(),
        span: span(),
    };
    let property_part =
        |iface: &str, name_text: &str, optional| TypedChainPart::InterfaceProperty {
            iface: prelude(iface),
            name: ident(name_text),
            optional,
            result_ty: Type::Number,
            span: span(),
        };
    let field_part = |name_text: &str, optional| TypedChainPart::Field {
        name: ident(name_text),
        optional,
        result_ty: Type::Number,
        span: span(),
    };
    let chain_of = |t: &mut TypedAst, parts: Vec<TypedChainPart>, ty: Type| {
        let base = generic_value(t);
        expr(t, TypedExprKind::OptionalChain { base, parts }, ty)
    };
    // The chain's view refines its base's own type.
    assert_eq!(
        defect_of(|t| {
            let base = number(t);
            expr(
                t,
                TypedExprKind::OptionalChain {
                    base,
                    parts: vec![constraint(), property_part("String", "length", false)],
                },
                Type::Number,
            )
        }),
        "an optional chain the lowering does not produce"
    );
    let chain = |t: &mut TypedAst, parts: Vec<TypedChainPart>| chain_of(t, parts, Type::Number);
    let length = || property_part("String", "length", false);
    for parts in [
        vec![constraint(), length()],
        vec![constraint(), field_part("size", false)],
    ] {
        assert_eq!(defect_of(|t| chain(t, parts)), "valid");
    }
    for parts in [
        vec![constraint(), property_part("String", "length", true)],
        vec![constraint(), field_part("size", true)],
        vec![length()],
        vec![constraint()],
        vec![constraint(), length(), length()],
        vec![constraint(), constraint()],
        // The view is a refinement.
        vec![
            TypedChainPart::Constraint {
                result_ty: Type::String,
                span: span(),
            },
            length(),
        ],
    ] {
        assert_eq!(
            defect_of(|t| chain(t, parts)),
            "an optional chain the lowering does not produce"
        );
    }
    assert_eq!(
        defect_of(|t| chain(
            t,
            vec![constraint(), property_part("String", "size", false)]
        )),
        "a property read names no property of the global scope"
    );
    assert_eq!(
        defect_of(|t| chain(t, vec![constraint(), field_part("length", false)])),
        "a field read names no property of the global scope"
    );
    // A constant is the plain read, never a chain's part.
    assert_eq!(
        defect_of(|t| chain(
            t,
            vec![
                constraint(),
                property_part("NumberConstructor", "EPSILON", false)
            ]
        )),
        "a property read names no property of the global scope"
    );
    // The read is the chain's value.
    for parts in [
        vec![constraint(), length()],
        vec![constraint(), field_part("size", false)],
    ] {
        assert_eq!(
            defect_of(|t| chain_of(t, parts, Type::String)),
            "an optional chain's read is not of the chain's type"
        );
    }
    // Every expression's type has its runtime test and its shape.
    assert_eq!(
        defect_of(|t| bare_expr(t, TypedExprKind::Undefined, Type::Undefined)),
        "an expression's type has no runtime test"
    );
    assert_eq!(
        defect_of(|t| {
            t.runtime_type_tests.insert(
                Type::Array(Box::new(Type::Number)),
                FieldNarrowingTest::Representation,
            );
            bare_expr(
                t,
                TypedExprKind::ArrayLiteral {
                    elements: Vec::new(),
                    element_ty: Type::Number,
                },
                Type::Array(Box::new(Type::Number)),
            )
        }),
        "an expression's type has no shape"
    );
    // A call's authored arguments are expressions of the tree.
    let mut typed_ast = generic_tree(number);
    typed_ast.record_authored_arguments(span(), vec![ExprId(0)]);
    assert_eq!(defect_with(&typed_ast, &externals()), "valid");
    let unreached = ExprId(typed_ast.exprs_len().try_into().unwrap());
    typed_ast.record_authored_arguments(span(), vec![unreached]);
    assert_eq!(
        defect_with(&typed_ast, &externals()),
        "an authored argument is no expression of the tree"
    );
    // The children of the new kinds are walked: a node of two parents.
    for build in [
        (|t: &mut TypedAst, one: ExprId| {
            let args = rest_array(t, vec![one]);
            log(t, one, vec![args])
        }) as fn(&mut TypedAst, ExprId) -> ExprId,
        |t, one| {
            let receiver = console(t);
            let args = rest_array(t, vec![one, one]);
            log(t, receiver, vec![args])
        },
        |t, one| {
            let access = expr(
                t,
                TypedExprKind::InterfacePropertyAccess {
                    receiver: one,
                    iface: prelude("String"),
                    name: ident("length"),
                },
                Type::Number,
            );
            expr(
                t,
                TypedExprKind::Binary {
                    op: submilli_tsc_contract::BinOp::Add,
                    lhs: access,
                    rhs: one,
                },
                Type::Number,
            )
        },
    ] {
        assert_eq!(
            defect_of(|t| {
                let one = number(t);
                build(t, one)
            }),
            "a node has two parents"
        );
    }
}

#[test]
fn a_refusal_prints_a_type_once() {
    // A refusal names a type by the checker's text, which costs the
    // type's size to print though it is shortened (5.5 s for 20,000
    // refused reads of a declaration's union of 60,000 members): printed
    // once per type, not at each refused use.
    let source = "\"a,b\".split(\",\");\n".repeat(200);
    let (lowered, work) = lowered_with_externals(&source, &[]);
    let refusals = lowered.unwrap().unwrap_err();
    assert_eq!(refusals.len(), 200);
    assert!(
        refusals
            .iter()
            .all(|refusal| refusal.message.contains("the type `string[]`"))
    );
    assert_eq!(work.printed_types, 1);
}

#[test]
fn a_members_owner_is_looked_up_once_per_declaration() {
    // A member is found through the interface that declares it, by the
    // interface's name, which is as long as its author made it: looked
    // up once per interface, however many of its members a script reads,
    // lowered or refused (a method read as a value). (Looked up for each
    // member, 200,000 members of an interface of a 2 MB name took 12.6 s
    // in the lowering, uncharged, where they take 0.15 s.)
    let lookups = |source: &str| {
        let (_, work) = lowered_with_externals(source, &[kit(0)]);
        work.entry_lookups
    };
    let import = "import * as kit from \"@acme/kit\";\n";
    // The value `tool`, and the interface that declares `tag`.
    let one = lookups(&format!("{import}kit.tool.tag;\n"));
    assert_eq!(one, 2);
    assert_eq!(
        lookups(&format!(
            "{import}kit.tool.tag;\nkit.tool.run(1);\nkit.tool.run;\nkit.tool.tag;\n"
        )),
        one
    );
    // Another value of another interface is two more.
    assert_eq!(
        lookups(&format!("{import}kit.tool.tag;\nkit.host.tag;\n")),
        4
    );
}

/// `count` statements, the `i`th made by `statement`.
fn statements(count: usize, statement: impl Fn(usize) -> String) -> String {
    (0..count).map(statement).collect()
}

#[test]
fn a_symbols_declarations_are_walked_once_for_all_its_instantiations() {
    // The checker makes a symbol of its own for a member of each
    // instantiation of a generic type (`g<1>().a`, `g<2>().a`), each with
    // the declarations of the member it instantiates: one list, shared.
    // What the list stands for is kept by the list, so a name that many
    // declarations merge into costs them once, not once per
    // instantiation. (Kept by symbol, 150,000 reads of a member of
    // 20,000 declarations took 14.7 s in the lowering, uncharged, where
    // they take 0.1 s.)
    let merged = "interface I<T> { a: T; m(): T; }\n".repeat(3);
    let header = format!("{merged}function g<T>(): I<T> {{ return g<T>(); }}\n");
    let walked = |uses: &str| {
        let (lowered, work) = lowered_with_externals(&format!("{header}{uses}"), &[]);
        let refusals = lowered.unwrap().err().map_or(0, |refusals| refusals.len());
        (work.listed_declarations, refusals)
    };
    // The interface's three declarations are walked once for its type.
    // A read asks whether the member is a value of the global scope and
    // whether it is a member of one of its interfaces: its three
    // declarations, twice.
    let (none, declared) = walked("");
    assert_eq!(none, 3);
    let (one, _) = walked("g<0>().a;\n");
    assert_eq!(one, none + 6);
    assert_eq!(
        walked(&statements(40, |i| format!("g<{i}>().a;\n"))),
        (one, declared + 40)
    );
    // A call asks the same of the method.
    assert_eq!(
        walked(&statements(40, |i| format!("g<{i}>().m();\n"))),
        (one, declared + 40)
    );
    // A symbol of one declaration has no list to walk.
    let single = "interface J<T> { a: T; }\nfunction h<T>(): J<T> { return h<T>(); }\n";
    let (lowered, work) = lowered_with_externals(
        &format!("{single}{}", statements(40, |i| format!("h<{i}>().a;\n"))),
        &[],
    );
    // The interface's declaration and the function's are refused too.
    assert_eq!(lowered.unwrap().unwrap_err().len(), 2 + 40);
    assert_eq!(work.listed_declarations, 0);
}

#[test]
fn a_declarations_entry_is_looked_up_once_for_all_the_symbols_made_of_it() {
    // A property of a mapped type is a symbol of its own for each
    // instantiation of the type (`R<typeof kit, 1>`, `R<typeof kit, 2>`),
    // with the declaration of the property it maps. That declaration's
    // entry is found by its path, the names of the namespaces around it,
    // each as long as its author made it: looked up once per
    // declaration, not once per symbol. (Looked up for each, 200,000
    // reads through a namespace of a 900,000-byte name took 5.6 s in the
    // lowering, uncharged, where they take 0.09 s.)
    let header = "import * as kit from \"@acme/kit\";\ntype R<T, U> = { [K in keyof T]: [T[K], U] };\nfunction g<U>(): R<typeof kit, U> { return g<U>(); }\n";
    let lookups = |uses: &str| {
        let (lowered, work) = lowered_with_externals(&format!("{header}{uses}"), &[kit(0)]);
        let refusals = lowered.unwrap().err().map_or(0, |refusals| refusals.len());
        (work.entry_lookups, refusals)
    };
    let (none, declared) = lookups("");
    assert_eq!(none, 0);
    let (one, _) = lookups("g<0>().named;\n");
    assert_eq!(one, 1);
    assert_eq!(
        lookups(&statements(40, |i| format!("g<{i}>().named;\n"))),
        (one, declared + 40)
    );
    // Another declaration is another lookup.
    assert_eq!(
        lookups(&statements(40, |i| format!(
            "g<{i}>().named;\ng<{i}>().limit;\n"
        ))),
        (2, declared + 80)
    );
}

/// A script of two generic interfaces, each written `declarations`
/// times, and `uses` reads of a property of their union: the checker
/// makes the union's property a symbol for each union, with a list of
/// its own of the declarations of both interfaces' property.
fn union_property_script(declarations: usize, uses: usize) -> String {
    format!(
        "{}{}function g<T>(): I<T> | J<T> {{ return g<T>(); }}\n{}",
        "interface I<T> { a: T; }\n".repeat(declarations),
        "interface J<T> { a: T; }\n".repeat(declarations),
        statements(uses, |i| format!("g<{i}>().a;\n"))
    )
}

#[test]
fn each_walk_of_a_declaration_list_is_charged() {
    // A list that symbols share is walked once. A list the checker
    // builds for one symbol is walked for that symbol, so the walk is
    // charged before it is made: a part per eight declarations. A read
    // walks its member's list twice (for a value of the global scope and
    // for a member of one of its interfaces): 2 × 32 / 8 parts where each
    // interface is written sixteen times, and none where it is written
    // once, a list of two.
    let per_use = |declarations: usize| {
        let parts = |uses: usize| lowered_counting(&union_property_script(declarations, uses)).1;
        (parts(41) - parts(1)) / 40
    };
    assert_eq!(per_use(16) - per_use(1), 8);
}

#[test]
fn refused_reads_of_a_union_property_meet_the_copy_budget() {
    // Each read walks a list of 4,000 declarations that no other symbol
    // shares, twice: 1,000 parts, so the reads end at the budget, where
    // their walks would grow with the declarations times the reads.
    // (Uncharged, 5,000 such reads of 10,000 declarations took 0.3 s in
    // the lowering, and four times that for twice of each.)
    let (lowered, _) = lowered_counting(&union_property_script(2000, 10));
    assert_eq!(lowered.unwrap().unwrap_err().len(), 4001 + 10);
    let (lowered, _) = lowered_counting(&union_property_script(2000, 4300));
    let failure = lowered.unwrap_err();
    assert!(
        failure.contains("lowering copies more than the compiler limit of 4194304 type parts"),
        "{failure}"
    );
}

#[test]
fn an_instantiation_of_a_generic_interface_asks_nothing_by_its_name() {
    // An interface's runtime test is kept by the interface's name, which
    // is as long as its author made it. Each instantiation of a generic
    // interface (`Box<1>`, `Box<2>`) is another checker type: it is
    // outside the subset, decided before anything is asked by the name.
    // (Asked for each, 200,000 instantiations of an interface of a 2 MB
    // mangled name took 51 s in the lowering, uncharged.)
    let mut package = kit(0);
    let mut generic = package.types["Tool"].clone();
    generic.name = "Box".to_string();
    generic.mangled_name = kit_name("Box");
    if let submilli_tsc_contract::TypeKind::Interface { generics, .. } = &mut generic.kind {
        *generics = GenericParameters::unconstrained(vec!["T".to_string()]);
    }
    package.types.insert("Box".to_string(), generic);
    let import = "import * as kit from \"@acme/kit\";\nfunction f<T>(): void {}\n";
    let work = |statements: &str| {
        let (lowered, work) =
            lowered_with_externals(&format!("{import}{statements}"), &[package.clone()]);
        let refusals = lowered.unwrap().err().map_or(0, |refusals| refusals.len());
        (work.interface_tests_asked, refusals)
    };
    assert_eq!(
        work("f<kit.Box<1>>();\nf<kit.Box<2>>();\nf<kit.Box<3>>();\n"),
        (0, 3)
    );
    // The interface's own type is asked once, however often it is used.
    assert_eq!(
        work("kit.tool.tag;\nkit.tool.tag;\nkit.tool.run(1);\n"),
        (1, 0)
    );
}

#[test]
fn a_node_the_script_did_not_write_is_charged_as_a_node() {
    // An omitted argument's default is a node of the tree that no byte of
    // the script stands for, and a declaration can name thousands: it
    // counts eight parts beside its type's one. The second call of each
    // script passes `slice`'s two parameters: with one written (two
    // parts: its type as the lowering keeps it, and the node's copy) and
    // one default, or with two defaults.
    let written = charged_parts("\"abc\".slice(1);\n\"abc\".slice(1);\n");
    let spliced = charged_parts("\"abc\".slice(1);\n\"abc\".slice();\n");
    assert_eq!(spliced - written, (8 + 1) - 2);
}

#[test]
fn the_lowering_tells_the_validator_how_each_property_is_read() {
    // A getter, a constant and a field are three sets.
    let source = "import { stat } from \"submilli:fs\";\nconst n = \"a\".length;\nconst e = Number.EPSILON;\nconst s = stat(\"f\").size;\n";
    let (lowered, _) = lowered_with_externals(source, &[]);
    let (_, externals) = lowered.unwrap().unwrap();
    assert_eq!(
        externals.properties.iter().collect::<Vec<_>>(),
        [&(prelude("String"), "length".to_string())]
    );
    assert_eq!(
        externals.constants.iter().collect::<Vec<_>>(),
        [&(prelude("NumberConstructor"), "EPSILON".to_string())]
    );
    assert_eq!(externals.fields.iter().collect::<Vec<_>>(), ["size"]);
}

// ----------------------------------------------------------------------
// The copies of declarations' names, strings and types (INT-014)
// ----------------------------------------------------------------------

/// The bytes a text of the tests below grows by: 1,000 parts a copy.
const GROWN: usize = 32 * 1000;

const KIT: &str = "@acme/kit";

fn kit_name(text: &str) -> MangledName {
    submilli_tsc_contract::mangle::package_symbol(KIT, text)
}

/// `name` with `grown` more bytes.
fn grown_name(text: &str, grown: usize) -> MangledName {
    kit_name(&format!("{text}{}", "x".repeat(grown)))
}

fn kit_value(
    text: &str,
    mangled_name: MangledName,
    kind: submilli_tsc_contract::ValueKind,
) -> (String, submilli_tsc_contract::ValueSymbol) {
    (
        text.to_string(),
        submilli_tsc_contract::ValueSymbol {
            name: text.to_string(),
            mangled_name,
            declaration_span: Span::at(FileId(0)),
            kind,
        },
    )
}

fn kit_function(
    params: Vec<submilli_tsc_contract::Param>,
    ret: Type,
) -> submilli_tsc_contract::ValueKind {
    submilli_tsc_contract::ValueKind::Function {
        generics: GenericParameters::default(),
        params,
        ret,
        type_predicate: None,
        doc: None,
    }
}

fn kit_const(ty: Type) -> submilli_tsc_contract::ValueKind {
    submilli_tsc_contract::ValueKind::Const { ty, doc: None }
}

/// A method of no parameter that returns `ret`.
fn returning(ret: Type) -> submilli_tsc_contract::MethodSig {
    submilli_tsc_contract::MethodSig {
        optional: false,
        generics: GenericParameters::default(),
        params: Vec::new(),
        ret,
        predicate: None,
        doc: None,
    }
}

/// An interface `text` of `@acme/kit` with a method `run(n: number):
/// number` and a property `tag` of type `tag`, dispatched as `dispatch`
/// says, and a reference to it.
fn kit_interface(
    text: &str,
    mangled_name: MangledName,
    tag: Type,
    dispatch: submilli_tsc_contract::Dispatch,
) -> ((String, submilli_tsc_contract::TypeSymbol), Type) {
    let run = submilli_tsc_contract::MethodSig {
        optional: false,
        generics: GenericParameters::default(),
        params: vec![submilli_tsc_contract::Param::new("n", Type::Number)],
        ret: Type::Number,
        predicate: None,
        doc: None,
    };
    let property = submilli_tsc_contract::PropertySig {
        ty: tag,
        readonly: true,
        optional: false,
        intrinsic: false,
        doc: None,
    };
    let reference = Type::InterfaceRef {
        mangled: mangled_name.clone(),
        package: submilli_tsc_contract::Package(KIT.to_string()),
        name: text.to_string(),
        args: Vec::new(),
    };
    let symbol = submilli_tsc_contract::TypeSymbol {
        name: text.to_string(),
        mangled_name,
        declaration_span: Span::at(FileId(0)),
        kind: submilli_tsc_contract::TypeKind::Interface {
            generics: GenericParameters::default(),
            methods: [
                ("run".to_string(), run),
                ("anything".to_string(), returning(Type::Unknown)),
                ("nothing".to_string(), returning(Type::Number)),
            ]
            .into(),
            properties: [("tag".to_string(), property)].into(),
            index: None,
            dispatch,
            doc: None,
        },
    };
    ((text.to_string(), symbol), reference)
}

/// `@acme/kit`, whose texts the tests grow by `grown` bytes each: a
/// default string, a function's, a constant's and two interfaces' mangled
/// names, a rest parameter's element (a string literal type) and a
/// property's type (one too).
fn kit(grown: usize) -> submilli_tsc_contract::PackageDeclaration {
    use submilli_tsc_contract::{DefaultValue, Dispatch, Param};
    let text = "x".repeat(grown);
    let mut declaration = submilli_tsc_contract::PackageDeclaration::with_package(KIT);
    let (tool, tool_ref) = kit_interface(
        "Tool",
        grown_name("Tool", grown),
        Type::Number,
        Dispatch::VTable,
    );
    let (host, host_ref) = kit_interface(
        "Host",
        grown_name("Host", grown),
        Type::Number,
        Dispatch::Direct,
    );
    let (tagged, tagged_ref) = kit_interface(
        "Tagged",
        kit_name("Tagged"),
        Type::StringLiteral(text.clone()),
        Dispatch::VTable,
    );
    declaration.types.extend([tool, host, tagged]);
    declaration.values.extend([
        kit_value(
            "greet",
            kit_name("greet"),
            kit_function(
                vec![Param::with_default(
                    "s",
                    Type::String,
                    DefaultValue::String(text.clone()),
                )],
                Type::Number,
            ),
        ),
        kit_value(
            "named",
            grown_name("named", grown),
            kit_function(Vec::new(), Type::Number),
        ),
        kit_value("limit", grown_name("limit", grown), kit_const(Type::Number)),
        kit_value(
            "packs",
            kit_name("packs"),
            kit_function(
                vec![Param::rest(
                    "xs",
                    Type::Array(Box::new(Type::StringLiteral(text))),
                )],
                Type::Number,
            ),
        ),
        kit_value(
            "after",
            kit_name("after"),
            kit_function(
                vec![
                    Param::new("n", Type::Number),
                    Param::rest(
                        "xs",
                        Type::Array(Box::new(Type::StringLiteral("x".repeat(grown)))),
                    ),
                ],
                Type::Number,
            ),
        ),
        kit_value("tool", kit_name("tool"), kit_const(tool_ref)),
        kit_value("host", kit_name("host"), kit_const(host_ref)),
        kit_value("tagged", kit_name("tagged"), kit_const(tagged_ref)),
    ]);
    declaration
}

/// How many copies of a grown text the lowering of `statements` (after an
/// import of `@acme/kit` as `kit`) charges: the parts it charges with the
/// grown declarations, less those with the plain ones, by the 1,000 parts
/// of a copy.
fn copies_charged(statements: &str) -> u64 {
    copies_charged_of(statements, true)
}

/// [`copies_charged`] for `statements` that lower (`lowers`) or that the
/// lowering refuses.
fn copies_charged_of(statements: &str, lowers: bool) -> u64 {
    let source = format!("import * as kit from \"@acme/kit\";\n{statements}");
    let charged = |grown: usize| {
        let (lowered, parts) = lowered_counting_with(&source, &[kit(grown)]);
        match lowered {
            Ok(lowered) => assert_eq!(lowered.is_ok(), lowers, "{statements}: {lowered:?}"),
            Err(failure) => panic!("{statements}: {failure}"),
        }
        parts
    };
    let more = charged(GROWN).checked_sub(charged(0)).unwrap();
    assert_eq!(more % 1000, 0, "{statements}: {more}");
    more / 1000
}

#[test]
fn a_part_counts_the_texts_and_fields_a_type_holds() {
    use super::types::copy_parts;
    let name = "n".repeat(64);
    assert_eq!(copy_parts(&Type::TypeVar(name.clone())), 3);
    assert_eq!(copy_parts(&Type::TypeVar("T".to_string())), 1);
    // The mangled name, the package and the name: 96 bytes together.
    let reference = Type::InterfaceRef {
        mangled: submilli_tsc_contract::mangle::package_symbol(&"p".repeat(31), &"n".repeat(32)),
        package: submilli_tsc_contract::Package("p".repeat(16)),
        name: "n".repeat(16),
        args: vec![Type::Number],
    };
    assert_eq!(copy_parts(&reference), 1 + 3 + 1);
    // An object: itself, two parts a field, the field names' bytes and
    // the fields' types.
    let field = |ty| submilli_tsc_contract::ObjectField {
        ty,
        optional: false,
        readonly: false,
        method: false,
    };
    let object = Type::Object {
        fields: [
            (name.clone(), field(Type::Number)),
            (format!("{name}2"), field(Type::TypeVar(name))),
        ]
        .into(),
        index: None,
    };
    assert_eq!(copy_parts(&object), 1 + 2 * 2 + 4 + 1 + 3);
}

#[test]
fn each_copy_of_a_declarations_text_is_charged() {
    // A default string: once at each call that leaves the argument out.
    assert_eq!(
        copies_charged("kit.greet();\nkit.greet();\nkit.greet(\"s\");\n"),
        2
    );
    // A function's mangled name: once a call.
    assert_eq!(
        copies_charged("kit.named();\nkit.named();\nkit.named();\n"),
        3
    );
    // A value's mangled name: once a read.
    assert_eq!(copies_charged("kit.limit;\nkit.limit;\n"), 2);
    // An interface's mangled name, which its type holds: the type the
    // lowering keeps, the read's own, the key and the test of its runtime
    // test, and a method call's interface; a second call lowers the type
    // from the kept one, and has its read's and its interface's.
    assert_eq!(copies_charged("kit.tool.run(1);\n"), 5);
    assert_eq!(copies_charged("kit.tool.run(1);\nkit.tool.run(1);\n"), 8);
    // A property read through a getter names the interface too; a field
    // read (an interface dispatched through a vtable) names none.
    assert_eq!(copies_charged("kit.host;\n"), 4);
    assert_eq!(copies_charged("kit.host.tag;\n"), 5);
    assert_eq!(copies_charged("kit.tool.tag;\n"), 4);
}

#[test]
fn each_copy_of_a_declarations_type_is_charged() {
    // A rest parameter's element type: in the array's type and beside it
    // at each call; and at the first, the key and the test of the array's
    // runtime test and of the element's, and the array's shape and its
    // type among the shaped.
    assert_eq!(copies_charged("kit.packs();\n"), 2 + 4 + 2);
    assert_eq!(
        copies_charged("kit.packs();\nkit.packs();\nkit.packs();\n"),
        3 * 2 + 4 + 2
    );
    // A call refused at an argument has read the element type, and no
    // more: once a call.
    let refused = "kit.after(1 ? 2 : 3);\n";
    assert_eq!(copies_charged_of(refused, false), 1);
    assert_eq!(copies_charged_of(&refused.repeat(3), false), 3);
    // An interface's member: in the interface's test as it is built and as
    // the table keeps it, and the key and the test of its own.
    assert_eq!(copies_charged("kit.tagged;\n"), 4);
    assert_eq!(copies_charged("kit.tagged;\nkit.tagged;\n"), 4);
}

#[test]
fn a_result_in_the_erased_slot_charges_its_cast() {
    // Two methods of no argument, one declared `unknown`: a call of it
    // keeps its type once more, in the cast of its result.
    let parts = |statement: &str, calls: usize| {
        let source = format!(
            "import * as kit from \"@acme/kit\";\n{}",
            statement.repeat(calls)
        );
        let (lowered, parts) = lowered_counting_with(&source, &[kit(0)]);
        assert!(matches!(lowered, Ok(Ok(_))), "{lowered:?}");
        parts
    };
    let a_call = |statement: &str| {
        parts(statement, 3)
            .checked_sub(parts(statement, 2))
            .unwrap()
    };
    assert_eq!(
        a_call("kit.tool.anything();\n"),
        a_call("kit.tool.nothing();\n") + 1
    );
}

/// How many copies of a string literal type the lowering of `script(text)`
/// charges, where `script` writes the literal `text` as a type.
fn literal_copies_charged(script: impl Fn(&str) -> String) -> u64 {
    let charged = |grown: usize| charged_parts(&script(&format!("\"{}\"", "x".repeat(grown))));
    let more = charged(GROWN).checked_sub(charged(0)).unwrap();
    assert_eq!(more % 1000, 0, "{more}");
    more / 1000
}

#[test]
fn each_copy_of_a_generic_functions_types_is_charged() {
    // A parameter's type: the type the lowering keeps, the parameter's
    // from it, the parameter, its authored type and its binding; a generic
    // function's signature keeps one more for its calls.
    assert_eq!(
        literal_copies_charged(|text| format!("function f(s: {text}): void {{}}\n")),
        5
    );
    assert_eq!(
        literal_copies_charged(|text| format!("function f<T>(x: T, s: {text}): void {{}}\n")),
        6
    );
    // A type argument: the kept type, the call's copy, the key and the
    // test of its runtime test; the argument's type from the kept one and
    // its expression's; the result's from the kept one, the cast's and the
    // call expression's.
    assert_eq!(
        literal_copies_charged(|text| format!(
            "function id<T>(x: T): T {{\n  return x;\n}}\nid<{text}>({text});\n"
        )),
        9
    );
    // A bound: the kept type, the function's from it and the function's
    // own; a chain through it lowers it from the kept one and keeps the
    // refinement.
    assert_eq!(
        literal_copies_charged(|text| format!(
            "function f<T extends {text}>(x: T): number {{\n  return 1;\n}}\n"
        )),
        3
    );
    assert_eq!(
        literal_copies_charged(|text| format!(
            "function f<T extends {text}>(x: T): number {{\n  return x?.length;\n}}\n"
        )),
        5
    );
    // A plain member through it: the bound from the kept one, the
    // refinement, the view's expression, and the key and the test of the
    // bound's runtime test.
    assert_eq!(
        literal_copies_charged(|text| format!(
            "function f<T extends {text}>(x: T): number {{\n  return x.length;\n}}\n"
        )),
        3 + 5
    );
}

#[test]
fn each_copy_a_chain_through_a_bound_keeps_is_charged() {
    // The bound is an interface whose name grows: the kept type, the
    // function's from it and the function's own; the chain's from the kept
    // one, the refinement, and, for a property read through a getter, the
    // interface's name in the part (a field read names none).
    let chain = |interface: &str| {
        format!("function f<T extends kit.{interface}>(x: T): number {{\n  return x?.tag;\n}}\n")
    };
    assert_eq!(copies_charged(&chain("Host")), 6);
    assert_eq!(copies_charged(&chain("Tool")), 5);
    // The property's type grows: as the interface's member where its test
    // is built, the read's type, the part's copy of it, the chain's
    // expression, and the key and the test of its runtime test.
    assert_eq!(
        copies_charged("function f<T extends kit.Tagged>(x: T): string {\n  return x?.tag;\n}\n"),
        6
    );
}
